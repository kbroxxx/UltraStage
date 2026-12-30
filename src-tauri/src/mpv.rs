use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::models::{AppSettings, PlaybackSnapshot, Song};
use crate::paths;

const CREATE_NO_WINDOW: u32 = 0x08000000;

static PIPE_SEQ: AtomicU64 = AtomicU64::new(1);

fn next_pipe_name(tag: &str) -> String {
    let n = PIPE_SEQ.fetch_add(1, Ordering::Relaxed);
    format!(r"\\.\pipe\ultrastage_{}_{}_{}", tag, std::process::id(), n)
}

fn pitch_scale(semitones: i32) -> String {
    let clamped = semitones.clamp(-6, 6);
    format!("{:.8}", 2.0_f64.powf(clamped as f64 / 12.0))
}

fn pitch_filter_arg(semitones: i32) -> String {
    format!(
        "@karaoke_pitch:rubberband=engine=finer:pitch-scale={}",
        pitch_scale(semitones)
    )
}

fn pitch_ipc_command(semitones: i32) -> String {
    format!(
        r#"{{"command":["af-command","karaoke_pitch","set-pitch","{}"]}}"#,
        pitch_scale(semitones)
    )
}

/// Conexión IPC persistente sobre un Named Pipe de Windows para `mpv`.
/// Mantiene UN solo handle abierto durante toda la vida del proceso `mpv` (igual que `MpvIpcClient` en v4),
/// desactiva eventos no solicitados (`disable_event all`) y espera ACK por `request_id` para evitar
/// `ERROR_PIPE_BUSY`, pérdida de comandos (`pause=false`, `volume`, `seek`) y bloqueos.
struct MpvIpcConn {
    reader: BufReader<File>,
    next_id: u64,
    alive: bool,
}

impl MpvIpcConn {
    fn connect(pipe: &str, timeout: Duration) -> Option<Self> {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if let Ok(file) = OpenOptions::new().read(true).write(true).open(pipe) {
                let mut conn = Self {
                    reader: BufReader::with_capacity(4096, file),
                    next_id: 1,
                    alive: true,
                };
                // Desactivar todos los eventos asíncronos de mpv para que solo lleguen respuestas con request_id
                let _ = conn.send_cmd(r#"{"command":["disable_event","all"]}"#);
                return Some(conn);
            }
            thread::sleep(Duration::from_millis(25));
        }
        None
    }

    fn send_cmd(&mut self, json: &str) -> Option<serde_json::Value> {
        if !self.alive {
            return None;
        }
        let req_id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);

        let trimmed = json.trim();
        let payload = if let Some(prefix) = trimmed.strip_suffix('}') {
            format!(r#"{},"request_id":{}}}"#, prefix, req_id)
        } else {
            return None;
        };

        {
            let file = self.reader.get_mut();
            if file.write_all(payload.as_bytes()).is_err()
                || file.write_all(b"\n").is_err()
                || file.flush().is_err()
            {
                self.alive = false;
                return None;
            }
        }

        let mut line = String::new();
        for _ in 0..32 {
            line.clear();
            match self.reader.read_line(&mut line) {
                Ok(0) | Err(_) => {
                    self.alive = false;
                    return None;
                }
                Ok(_) => {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                        if v.get("request_id").and_then(|x| x.as_u64()) == Some(req_id) {
                            return Some(v);
                        }
                    }
                }
            }
        }
        None
    }

    fn query_f64(&mut self, prop: &str) -> Option<f64> {
        let cmd = format!(r#"{{"command":["get_property","{}"]}}"#, prop);
        let v = self.send_cmd(&cmd)?;
        v.get("data")
            .and_then(|d| d.as_f64())
            .filter(|x| x.is_finite())
    }
}

pub fn playable_offset(song: &Song) -> f64 {
    if song.is_youtube {
        0.0
    } else if song.start_tag > 0.0 {
        song.start_tag
    } else {
        0.0
    }
}

fn playback_offset(song: &Song) -> f64 {
    if song.is_youtube {
        0.0
    } else if song.start_tag > 0.0 {
        song.start_tag
    } else if song.video_gap != 0.0 {
        song.video_gap
    } else {
        0.0
    }
}

fn audio_position(video_or_main_sec: f64, song: &Song) -> f64 {
    if song.is_youtube || song.start_tag > 0.0 {
        video_or_main_sec
    } else if song.video_gap > 0.0 {
        (video_or_main_sec - song.video_gap).max(0.0)
    } else {
        video_or_main_sec.max(0.0)
    }
}

fn mpv_time_from_audio(audio_sec: f64, song: &Song) -> f64 {
    if song.is_youtube || song.start_tag > 0.0 {
        audio_sec.max(0.0)
    } else if song.video_gap > 0.0 {
        (audio_sec + song.video_gap).max(0.0)
    } else {
        audio_sec.max(0.0)
    }
}

fn effective_stem_vol(master: i32, stem: i32) -> i32 {
    ((master as f64) * (stem as f64) / 100.0)
        .round()
        .clamp(0.0, 130.0) as i32
}

pub struct MpvEngine {
    main_proc: Option<Child>,
    main_ipc: Option<MpvIpcConn>,
    voc_proc: Option<Child>,
    voc_ipc: Option<MpvIpcConn>,
    inst_proc: Option<Child>,
    inst_ipc: Option<MpvIpcConn>,
    preview_proc: Option<Child>,
    preview_ipc: Option<MpvIpcConn>,
    pub preview_is_video: bool,

    pub current_song: Option<Song>,
    pub paused: bool,
    pub voice_off_mode: bool,
    pub loop_mode: bool,
    pub loop_video_path: Option<PathBuf>,
    pub duration: f64,
    pub last_pos: f64,
    last_drift_check: Instant,
    last_drift_primary_pos: f64,
}

impl MpvEngine {
    pub fn new() -> Self {
        Self {
            main_proc: None,
            main_ipc: None,
            voc_proc: None,
            voc_ipc: None,
            inst_proc: None,
            inst_ipc: None,
            preview_proc: None,
            preview_ipc: None,
            preview_is_video: false,
            current_song: None,
            paused: false,
            voice_off_mode: false,
            loop_mode: false,
            loop_video_path: None,
            duration: 0.0,
            last_pos: 0.0,
            last_drift_check: Instant::now(),
            last_drift_primary_pos: -1.0,
        }
    }

    pub fn stop_preview(&mut self) {
        self.preview_ipc = None;
        if let Some(mut c) = self.preview_proc.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.preview_is_video = false;
    }

    /// Inicia la vista previa de la canción:
    /// - Si `song.is_video && preview_hwnd != 0`: reproduce vídeo + audio embebido en `preview_hwnd` (igual que v4).
    /// - Si es solo audio: reproduce audio limpio con `--vo=null` sin abrir ventana alguna.
    pub fn start_preview(&mut self, song: &Song, preview_hwnd: isize, volume: i32) {
        self.stop_preview();
        if song.is_youtube {
            return;
        }
        let Some(mpv) = paths::find_tool("mpv.exe") else {
            return;
        };

        let pipe = next_pipe_name("prev");
        let mut start = if song.preview_start > 0.0 {
            song.preview_start
        } else {
            30.0
        };
        if song.video_gap > 0.0 {
            start += song.video_gap;
        }

        let embed_video = song.is_video && preview_hwnd != 0 && !song.media.is_empty();
        let has_separate_audio =
            !song.audio.is_empty() && !song.audio.eq_ignore_ascii_case(&song.media);

        let mut cmd = Command::new(&mpv);
        if embed_video {
            cmd.args([
                "--no-config",
                &format!("--wid={}", preview_hwnd),
                "--force-window=yes",
                "--no-terminal",
                "--no-osc",
                "--no-input-default-bindings",
                "--vo=gpu,direct3d",
                "--hwdec=auto-safe",
                "--ao=wasapi,dsound,win32",
                "--audio-exclusive=no",
                "--panscan=0",
                "--video-zoom=0",
                "--background-color=#0a0c14",
                "--loop-file=inf",
                "--mute=no",
                &format!("--volume={}", volume.clamp(0, 100)),
                &format!("--start={:.2}", start),
                &format!("--input-ipc-server={}", pipe),
            ]);
            if has_separate_audio {
                cmd.arg(format!("--audio-file={}", song.audio));
            }
            cmd.arg(&song.media);
        } else {
            let source = if !song.audio.is_empty() {
                &song.audio
            } else {
                &song.media
            };
            if source.is_empty() {
                return;
            }
            cmd.args([
                "--no-config",
                "--no-terminal",
                "--no-osc",
                "--no-video",
                "--vid=no",
                "--vo=null",
                "--audio-display=no",
                "--force-window=no",
                "--ao=wasapi,dsound,win32",
                "--audio-exclusive=no",
                "--loop-file=inf",
                "--mute=no",
                &format!("--start={:.2}", start),
                &format!("--volume={}", volume.clamp(0, 100)),
                &format!("--input-ipc-server={}", pipe),
                source,
            ]);
        }
        cmd.creation_flags(CREATE_NO_WINDOW);

        if let Ok(child) = cmd.spawn() {
            self.preview_proc = Some(child);
            self.preview_is_video = embed_video;
            self.preview_ipc = MpvIpcConn::connect(&pipe, Duration::from_millis(2000));
        }
    }

    pub fn set_preview_volume(&mut self, volume: i32) {
        if let Some(ipc) = self.preview_ipc.as_mut() {
            let cmd = format!(
                r#"{{"command":["set_property","volume",{}]}}"#,
                volume.clamp(0, 100)
            );
            let _ = ipc.send_cmd(&cmd);
        }
    }

    pub fn stop_playback(&mut self) {
        self.main_ipc = None;
        self.voc_ipc = None;
        self.inst_ipc = None;
        for proc_slot in [&mut self.main_proc, &mut self.voc_proc, &mut self.inst_proc] {
            if let Some(mut c) = proc_slot.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
        self.current_song = None;
        self.paused = false;
        self.voice_off_mode = false;
        self.loop_mode = false;
        self.duration = 0.0;
        self.last_pos = 0.0;
        self.last_drift_primary_pos = -1.0;
    }

    pub fn stop_all(&mut self) {
        self.stop_preview();
        self.stop_playback();
    }

    pub fn start_song(
        &mut self,
        song: Song,
        host_hwnd: isize,
        settings: &AppSettings,
    ) -> Result<(), String> {
        self.stop_preview();
        self.stop_playback();

        let mpv = paths::find_tool("mpv.exe")
            .ok_or_else(|| "No se encontró mpv.exe junto al ejecutable.".to_string())?;

        self.loop_video_path = if song.is_youtube {
            None
        } else {
            paths::find_loop_video()
        };

        let voice_off = !song.is_youtube
            && song.has_voice_off
            && !song.vocals.is_empty()
            && !song.instrumental.is_empty();
        let main_pipe = next_pipe_name("main");
        let start_audio = playable_offset(&song);
        let pboff = playback_offset(&song);
        let has_separate_audio =
            !song.audio.is_empty() && !song.audio.eq_ignore_ascii_case(&song.media);

        // Proceso principal (vídeo o media completo), arrancando pausado para sincronizar igual que v4
        let mut main_cmd = Command::new(&mpv);
        main_cmd
            .args([
                "--no-config",
                &format!("--wid={}", host_hwnd),
                "--pause=yes",
                "--force-window=yes",
                "--no-osc",
                "--no-input-default-bindings",
                "--no-terminal",
                "--keep-open=no",
                "--vo=gpu,direct3d",
                "--hwdec=auto-safe",
                "--ao=wasapi,dsound,win32",
                "--audio-exclusive=no",
                "--panscan=0",
                "--video-zoom=0",
                "--background-color=#000000",
                &format!("--input-ipc-server={}", main_pipe),
            ])
            .creation_flags(CREATE_NO_WINDOW);

        if song.is_youtube {
            let ytdlp = paths::find_tool("yt-dlp.exe")
                .ok_or_else(|| "Falta yt-dlp.exe para reproducir desde YouTube.".to_string())?;
            main_cmd.args([
                "--ytdl=yes",
                &format!(
                    "--script-opts=ytdl_hook-ytdl_path={}",
                    ytdlp.to_string_lossy().replace('\\', "/")
                ),
                "--ytdl-format=bestvideo[height<=1080][vcodec^=avc1]+bestaudio/best[height<=1080]/best",
                "--cache=yes",
                "--demuxer-max-bytes=50MiB",
                &format!("--volume={}", settings.volume.clamp(0, 100)),
                "--mute=no",
                &format!("--af={}", pitch_filter_arg(settings.pitch)),
                &song.youtube_url,
            ]);
        } else if voice_off {
            if (song.start_tag > 0.0 || song.video_gap > 0.0) && pboff > 0.05 {
                main_cmd.arg(format!("--start={:.2}", pboff));
            }
            main_cmd.args(["--mute=yes", "--aid=no", &song.media]);
        } else {
            if (song.start_tag > 0.0 || song.video_gap > 0.0) && pboff > 0.05 {
                main_cmd.arg(format!("--start={:.2}", pboff));
            }
            if has_separate_audio {
                if song.start_tag <= 0.0 && song.video_gap > 0.0 {
                    main_cmd.arg(format!("--audio-delay={:.2}", pboff));
                }
                main_cmd.arg(format!("--audio-file={}", song.audio));
            }
            if !song.is_video && !song.cover.is_empty() {
                main_cmd.args([
                    "--audio-display=embedded-first",
                    &format!("--external-file={}", song.cover),
                ]);
            }
            main_cmd.args([
                &format!("--volume={}", settings.volume.clamp(0, 100)),
                "--mute=no",
                &format!("--af={}", pitch_filter_arg(settings.pitch)),
                &song.media,
            ]);
        }

        let main_child = main_cmd
            .spawn()
            .map_err(|e| format!("No se pudo iniciar mpv: {}", e))?;
        self.main_proc = Some(main_child);

        if voice_off {
            let voc_pipe = next_pipe_name("voc");
            let inst_pipe = next_pipe_name("inst");
            let voc_vol = effective_stem_vol(settings.volume, settings.vocals_volume);
            let inst_vol = effective_stem_vol(settings.volume, settings.instrumental_volume);

            let mut voc_cmd = Command::new(&mpv);
            voc_cmd
                .args([
                    "--no-config",
                    "--pause=yes",
                    "--no-video",
                    "--vid=no",
                    "--vo=null",
                    "--audio-display=no",
                    "--force-window=no",
                    "--ao=wasapi,dsound,win32",
                    "--audio-exclusive=no",
                    "--no-terminal",
                    "--keep-open=no",
                    "--mute=no",
                    &format!("--volume={}", voc_vol),
                    &format!("--af={}", pitch_filter_arg(settings.pitch)),
                    &format!("--input-ipc-server={}", voc_pipe),
                    &song.vocals,
                ])
                .creation_flags(CREATE_NO_WINDOW);

            let mut inst_cmd = Command::new(&mpv);
            inst_cmd
                .args([
                    "--no-config",
                    "--pause=yes",
                    "--no-video",
                    "--vid=no",
                    "--vo=null",
                    "--audio-display=no",
                    "--force-window=no",
                    "--ao=wasapi,dsound,win32",
                    "--audio-exclusive=no",
                    "--no-terminal",
                    "--keep-open=no",
                    "--mute=no",
                    &format!("--volume={}", inst_vol),
                    &format!("--af={}", pitch_filter_arg(settings.pitch)),
                    &format!("--input-ipc-server={}", inst_pipe),
                    &song.instrumental,
                ])
                .creation_flags(CREATE_NO_WINDOW);

            self.voc_proc = Some(
                voc_cmd
                    .spawn()
                    .map_err(|e| format!("No se pudo iniciar pista vocal: {}", e))?,
            );
            self.inst_proc = Some(
                inst_cmd
                    .spawn()
                    .map_err(|e| format!("No se pudo iniciar pista instrumental: {}", e))?,
            );

            // Conectar los 3 Named Pipes persistentes en paralelo (igual que Task.WhenAll en v4)
            let timeout = Duration::from_millis(4000);
            let (m_ipc, i_ipc, v_ipc) = thread::scope(|s| {
                let hm = s.spawn(|| MpvIpcConn::connect(&main_pipe, timeout));
                let hi = s.spawn(|| MpvIpcConn::connect(&inst_pipe, timeout));
                let hv = s.spawn(|| MpvIpcConn::connect(&voc_pipe, timeout));
                (
                    hm.join().ok().flatten(),
                    hi.join().ok().flatten(),
                    hv.join().ok().flatten(),
                )
            });

            let (mut main_ipc, mut inst_ipc, mut voc_ipc) = match (m_ipc, i_ipc, v_ipc) {
                (Some(m), Some(i), Some(v)) => (m, i, v),
                _ => {
                    self.stop_playback();
                    return Err("El reproductor no respondió al iniciar las pistas Voice-Off.".to_string());
                }
            };

            let video_pos = main_ipc.query_f64("time-pos").unwrap_or(0.0).max(0.0);
            let audio_pos = audio_position(video_pos, &song);
            if audio_pos > 0.05 {
                let pos_cmd = format!(r#"{{"command":["set_property","time-pos",{:.2}]}}"#, audio_pos);
                let _ = inst_ipc.send_cmd(&pos_cmd);
                let _ = voc_ipc.send_cmd(&pos_cmd);
            }

            // Aplicar volúmenes y tono con ACK antes de arrancar
            let _ = inst_ipc.send_cmd(&format!(
                r#"{{"command":["set_property","volume",{}]}}"#,
                inst_vol
            ));
            let _ = voc_ipc.send_cmd(&format!(
                r#"{{"command":["set_property","volume",{}]}}"#,
                voc_vol
            ));
            let p_cmd = pitch_ipc_command(settings.pitch);
            let _ = inst_ipc.send_cmd(&p_cmd);
            let _ = voc_ipc.send_cmd(&p_cmd);

            // Despausar los 3 procesos con ACK garantizado (nunca se pierde un unpause)
            let unpause = r#"{"command":["set_property","pause",false]}"#;
            let _ = inst_ipc.send_cmd(unpause);
            let _ = voc_ipc.send_cmd(unpause);
            let _ = main_ipc.send_cmd(unpause);

            self.main_ipc = Some(main_ipc);
            self.inst_ipc = Some(inst_ipc);
            self.voc_ipc = Some(voc_ipc);
            self.voice_off_mode = true;
        } else {
            let timeout = if song.is_youtube {
                Duration::from_millis(12000)
            } else {
                Duration::from_millis(4000)
            };
            let Some(mut main_ipc) = MpvIpcConn::connect(&main_pipe, timeout) else {
                self.stop_playback();
                return Err("No se pudo conectar con mpv para iniciar la reproducción.".to_string());
            };
            let _ = main_ipc.send_cmd(&format!(
                r#"{{"command":["set_property","volume",{}]}}"#,
                settings.volume.clamp(0, 100)
            ));
            let _ = main_ipc.send_cmd(&pitch_ipc_command(settings.pitch));
            let _ = main_ipc.send_cmd(r#"{"command":["set_property","pause",false]}"#);

            self.main_ipc = Some(main_ipc);
            self.voice_off_mode = false;
        }

        self.paused = false;
        self.loop_mode = false;
        self.duration = 0.0;
        self.last_pos = start_audio;
        self.last_drift_check = Instant::now();
        self.last_drift_primary_pos = -1.0;
        self.current_song = Some(song);
        Ok(())
    }

    pub fn toggle_pause(&mut self) -> bool {
        self.paused = !self.paused;
        let cmd = format!(r#"{{"command":["set_property","pause",{}]}}"#, self.paused);
        if let Some(ipc) = self.main_ipc.as_mut() {
            let _ = ipc.send_cmd(&cmd);
        }
        if self.voice_off_mode {
            if let Some(ipc) = self.inst_ipc.as_mut() {
                let _ = ipc.send_cmd(&cmd);
            }
            if let Some(ipc) = self.voc_ipc.as_mut() {
                let _ = ipc.send_cmd(&cmd);
            }
        }
        self.paused
    }

    pub fn apply_volumes(&mut self, settings: &AppSettings) {
        if self.voice_off_mode {
            let v_vol = effective_stem_vol(settings.volume, settings.vocals_volume);
            let i_vol = effective_stem_vol(settings.volume, settings.instrumental_volume);
            if let Some(ipc) = self.inst_ipc.as_mut() {
                let _ = ipc.send_cmd(&format!(
                    r#"{{"command":["set_property","volume",{}]}}"#,
                    i_vol
                ));
            }
            if let Some(ipc) = self.voc_ipc.as_mut() {
                let _ = ipc.send_cmd(&format!(
                    r#"{{"command":["set_property","volume",{}]}}"#,
                    v_vol
                ));
            }
        } else if let Some(ipc) = self.main_ipc.as_mut() {
            let _ = ipc.send_cmd(&format!(
                r#"{{"command":["set_property","volume",{}]}}"#,
                settings.volume.clamp(0, 100)
            ));
        }
    }

    pub fn apply_pitch(&mut self, semitones: i32) {
        let cmd = pitch_ipc_command(semitones);
        if self.voice_off_mode {
            if let Some(ipc) = self.inst_ipc.as_mut() {
                let _ = ipc.send_cmd(&cmd);
            }
            if let Some(ipc) = self.voc_ipc.as_mut() {
                let _ = ipc.send_cmd(&cmd);
            }
        } else if let Some(ipc) = self.main_ipc.as_mut() {
            let _ = ipc.send_cmd(&cmd);
        }
    }

    pub fn seek(&mut self, desired_audio_sec: f64) {
        let Some(song) = self.current_song.clone() else {
            return;
        };
        let target_audio = desired_audio_sec.max(0.0);
        let main_target = mpv_time_from_audio(target_audio, &song);
        let cmd_main = format!(
            r#"{{"command":["set_property","time-pos",{:.2}]}}"#,
            main_target
        );

        if self.voice_off_mode {
            let track_target = audio_position(main_target, &song);
            let cmd_track = format!(
                r#"{{"command":["set_property","time-pos",{:.2}]}}"#,
                track_target
            );
            if !self.loop_mode {
                if let Some(ipc) = self.main_ipc.as_mut() {
                    let _ = ipc.send_cmd(&cmd_main);
                }
            }
            if let Some(ipc) = self.inst_ipc.as_mut() {
                let _ = ipc.send_cmd(&cmd_track);
            }
            if let Some(ipc) = self.voc_ipc.as_mut() {
                let _ = ipc.send_cmd(&cmd_track);
            }
            self.last_pos = track_target;
        } else {
            if let Some(ipc) = self.main_ipc.as_mut() {
                let _ = ipc.send_cmd(&cmd_main);
            }
            self.last_pos = target_audio;
        }
        self.last_drift_check = Instant::now();
        self.last_drift_primary_pos = self.last_pos;
    }

    pub fn toggle_loop_video(&mut self) -> bool {
        let Some(loop_path) = self.loop_video_path.clone() else {
            return false;
        };
        let Some(song) = self.current_song.clone() else {
            return false;
        };
        let Some(main_ipc) = self.main_ipc.as_mut() else {
            return false;
        };

        self.loop_mode = !self.loop_mode;
        if self.loop_mode {
            let p = loop_path.to_string_lossy().replace('\\', "\\\\");
            let _ = main_ipc.send_cmd(&format!(
                r#"{{"command":["loadfile","{}","replace"]}}"#,
                p
            ));
            let _ = main_ipc.send_cmd(r#"{"command":["set_property","loop-file","inf"]}"#);
            if !self.voice_off_mode && !song.audio.is_empty() {
                thread::sleep(Duration::from_millis(120));
                let a = song.audio.replace('\\', "\\\\");
                let _ = main_ipc.send_cmd(&format!(
                    r#"{{"command":["audio-add","{}","select","auto"]}}"#,
                    a
                ));
            }
        } else {
            let p = song.media.replace('\\', "\\\\");
            let _ = main_ipc.send_cmd(r#"{"command":["set_property","loop-file","no"]}"#);
            let _ = main_ipc.send_cmd(&format!(
                r#"{{"command":["loadfile","{}","replace"]}}"#,
                p
            ));
            let pos = mpv_time_from_audio(self.last_pos, &song);
            let _ = main_ipc.send_cmd(&format!(
                r#"{{"command":["set_property","time-pos",{:.2}]}}"#,
                pos
            ));
        }
        self.loop_mode
    }

    fn is_proc_exited(slot: &mut Option<Child>) -> bool {
        if let Some(child) = slot.as_mut() {
            matches!(child.try_wait(), Ok(Some(_)))
        } else {
            true
        }
    }

    pub fn poll_snapshot(&mut self, settings: &AppSettings) -> PlaybackSnapshot {
        let Some(song) = self.current_song.clone() else {
            return PlaybackSnapshot {
                playing: false,
                paused: false,
                current_time: 0.0,
                duration: 0.0,
                playable_offset: 0.0,
                voice_off_mode: false,
                loop_mode: false,
                has_loop_video: false,
                is_youtube: false,
                song_title: String::new(),
                song_artist: String::new(),
                finished: false,
            };
        };

        let finished = if self.voice_off_mode {
            let inst_dead = Self::is_proc_exited(&mut self.inst_proc);
            let voc_dead = Self::is_proc_exited(&mut self.voc_proc);
            let vid_dead = Self::is_proc_exited(&mut self.main_proc);
            (inst_dead && voc_dead) || (vid_dead && inst_dead)
        } else {
            Self::is_proc_exited(&mut self.main_proc)
        };

        if !finished {
            if self.voice_off_mode {
                let use_inst_primary =
                    settings.instrumental_volume > 0 || self.voc_ipc.is_none();

                let primary_pos = if use_inst_primary {
                    self.inst_ipc.as_mut().and_then(|c| c.query_f64("time-pos"))
                } else {
                    self.voc_ipc.as_mut().and_then(|c| c.query_f64("time-pos"))
                };

                if let Some(pos) = primary_pos {
                    self.last_pos = pos;
                    if self.duration <= 0.0 {
                        if let Some(d) = self.inst_ipc.as_mut().and_then(|c| c.query_f64("duration"))
                        {
                            if d > 0.0 {
                                self.duration = d;
                            }
                        }
                    }

                    // Corrección suave de drift cada 2s (igual que v4: umbral 0.12s y solo si el primario avanzó)
                    if !self.paused
                        && self.last_drift_check.elapsed() >= Duration::from_secs(2)
                    {
                        self.last_drift_check = Instant::now();
                        let advanced = self.last_drift_primary_pos >= 0.0
                            && pos > self.last_drift_primary_pos + 0.25;
                        self.last_drift_primary_pos = pos;

                        if advanced {
                            let secondary = if use_inst_primary {
                                self.voc_ipc.as_mut()
                            } else {
                                self.inst_ipc.as_mut()
                            };
                            if let Some(sec_ipc) = secondary {
                                if let Some(sec_pos) = sec_ipc.query_f64("time-pos") {
                                    if (sec_pos - pos).abs() > 0.12 {
                                        let _ = sec_ipc.send_cmd(&format!(
                                            r#"{{"command":["set_property","time-pos",{:.2}]}}"#,
                                            pos
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            } else if let Some(main_ipc) = self.main_ipc.as_mut() {
                if let Some(raw) = main_ipc.query_f64("time-pos") {
                    self.last_pos = audio_position(raw, &song);
                }
                if self.duration <= 0.0 {
                    if let Some(d) = main_ipc.query_f64("duration") {
                        if d > 0.0 {
                            self.duration = d;
                        }
                    }
                }
            }
        }

        let end_reached = song.end_tag > 0.0 && self.last_pos >= song.end_tag / 1000.0;

        PlaybackSnapshot {
            playing: true,
            paused: self.paused,
            current_time: self.last_pos,
            duration: self.duration,
            playable_offset: playable_offset(&song),
            voice_off_mode: self.voice_off_mode,
            loop_mode: self.loop_mode,
            has_loop_video: self.loop_video_path.is_some(),
            is_youtube: song.is_youtube,
            song_title: song.title,
            song_artist: song.artist,
            finished: finished || end_reached,
        }
    }
}

impl Drop for MpvEngine {
    fn drop(&mut self) {
        self.stop_all();
    }
}
