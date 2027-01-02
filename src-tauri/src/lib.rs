mod library;
mod models;
mod mpv;
mod parser;
mod paths;
mod store;
mod youtube;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use tauri::{Emitter, Manager, PhysicalPosition, PhysicalSize, WindowEvent};

use models::{
    AppSettings, DeleteSongResult, DuplicateGroup, LibraryPayload, ParsedLyrics, PlaybackSnapshot, Song, SongStats,
    YouTubeResult,
};
use mpv::MpvEngine;

pub struct AppState {
    pub songs: Mutex<Vec<Song>>,
    pub favorites: Mutex<Vec<String>>,
    pub play_stats: Mutex<HashMap<String, SongStats>>,
    pub settings: Mutex<AppSettings>,
    pub songs_root: Mutex<PathBuf>,
    pub engine: Mutex<MpvEngine>,
    pub queue: Mutex<Vec<Song>>,
    pub video_host_hwnd: Mutex<isize>,
    pub preview_host_hwnd: Mutex<isize>,
    pub preview_rect: Mutex<(i32, i32, i32, i32)>,
    pub preview_allowed: Mutex<bool>,
    pub player_active: Mutex<bool>,
    pub current_lyrics: Mutex<ParsedLyrics>,
}

// ── Helpers Win32 para el host de video mpv y Z-order de player-overlay ──────

#[cfg(windows)]
mod win_host {
    use std::ptr;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
    use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, GetStockObject, BLACK_BRUSH};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, GetClientRect, RegisterClassW, SetWindowLongPtrW,
        SetWindowPos, ShowWindow, GWLP_HWNDPARENT, HWND_TOP, SWP_NOACTIVATE, SWP_SHOWWINDOW,
        SW_HIDE, SW_SHOW, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS,
    };

    unsafe extern "system" fn video_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    pub fn apply_dark_titlebar(hwnd: isize) {
        unsafe {
            let dark: i32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd as HWND,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                &dark as *const _ as *const _,
                std::mem::size_of::<i32>() as u32,
            );
        }
    }

    pub fn set_owner(child_hwnd: isize, owner_hwnd: isize) {
        unsafe {
            SetWindowLongPtrW(child_hwnd as HWND, GWLP_HWNDPARENT, owner_hwnd);
        }
    }

    pub fn create_video_child(parent_hwnd: isize) -> isize {
        unsafe {
            let class_name: Vec<u16> = "UltraStageVideoHost\0".encode_utf16().collect();
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(video_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: ptr::null_mut(),
                hIcon: ptr::null_mut(),
                hCursor: ptr::null_mut(),
                hbrBackground: GetStockObject(BLACK_BRUSH),
                lpszMenuName: ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };
            RegisterClassW(&wc);

            let mut rc = RECT {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 720,
            };
            GetClientRect(parent_hwnd as HWND, &mut rc);

            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                ptr::null(),
                WS_CHILD | WS_CLIPSIBLINGS,
                0,
                0,
                (rc.right - rc.left).max(1),
                (rc.bottom - rc.top).max(1),
                parent_hwnd as HWND,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            );
            hwnd as isize
        }
    }

    pub fn show_and_resize_video_child(parent_hwnd: isize, child_hwnd: isize, visible: bool) {
        if child_hwnd == 0 {
            return;
        }
        unsafe {
            if !visible {
                ShowWindow(child_hwnd as HWND, SW_HIDE);
                return;
            }
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            GetClientRect(parent_hwnd as HWND, &mut rc);
            let w = (rc.right - rc.left).max(1);
            let h = (rc.bottom - rc.top).max(1);
            SetWindowPos(
                child_hwnd as HWND,
                HWND_TOP,
                0,
                0,
                w,
                h,
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
            ShowWindow(child_hwnd as HWND, SW_SHOW);
        }
    }

    pub fn set_child_rect(child_hwnd: isize, x: i32, y: i32, w: i32, h: i32, visible: bool) {
        if child_hwnd == 0 {
            return;
        }
        unsafe {
            if !visible || w < 10 || h < 10 {
                ShowWindow(child_hwnd as HWND, SW_HIDE);
                return;
            }
            SetWindowPos(
                child_hwnd as HWND,
                HWND_TOP,
                x,
                y,
                w,
                h,
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
            ShowWindow(child_hwnd as HWND, SW_SHOW);
        }
    }

    /// Devuelve el rectángulo de pantalla exacto (x, y, w, h) del área cliente de `parent_hwnd`.
    pub fn client_screen_rect(parent_hwnd: isize) -> Option<(i32, i32, u32, u32)> {
        unsafe {
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetClientRect(parent_hwnd as HWND, &mut rc) == 0 {
                return None;
            }
            let w = (rc.right - rc.left).max(0) as u32;
            let h = (rc.bottom - rc.top).max(0) as u32;
            if w < 10 || h < 10 {
                return None;
            }
            let mut pt = POINT { x: 0, y: 0 };
            ClientToScreen(parent_hwnd as HWND, &mut pt);
            Some((pt.x, pt.y, w, h))
        }
    }
}

fn sync_player_windows(app: &tauri::AppHandle) {
    let state = app.state::<Arc<AppState>>();
    let active = *state.player_active.lock().unwrap();
    let Some(main_win) = app.get_webview_window("main") else {
        return;
    };
    let Some(overlay_win) = app.get_webview_window("player-overlay") else {
        return;
    };

    let minimized = main_win.is_minimized().unwrap_or(false);
    let main_visible = main_win.is_visible().unwrap_or(true);

    #[cfg(windows)]
    {
        let main_hwnd = main_win.hwnd().map(|h| h.0 as isize).unwrap_or(0);
        let child_hwnd = *state.video_host_hwnd.lock().unwrap();
        let preview_hwnd = *state.preview_host_hwnd.lock().unwrap();

        if !active || minimized || !main_visible {
            win_host::show_and_resize_video_child(main_hwnd, child_hwnd, false);
            let _ = overlay_win.hide();
            if minimized || !main_visible {
                win_host::set_child_rect(preview_hwnd, 0, 0, 0, 0, false);
            }
            return;
        }

        // Al entrar al reproductor, ocultar siempre el vídeo de vista previa
        win_host::set_child_rect(preview_hwnd, 0, 0, 0, 0, false);
        win_host::show_and_resize_video_child(main_hwnd, child_hwnd, true);
        if let Some((x, y, w, h)) = win_host::client_screen_rect(main_hwnd) {
            let _ = overlay_win.set_position(PhysicalPosition::new(x, y));
            let _ = overlay_win.set_size(PhysicalSize::new(w, h));
            let _ = overlay_win.show();
        }
    }
}

// ── Comandos Tauri ───────────────────────────────────────────────────────────

#[tauri::command]
async fn load_library(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
    force_rescan: bool,
) -> Result<LibraryPayload, String> {
    let state_arc = state.inner().clone();
    let app_clone = app.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let t0 = Instant::now();
        if force_rescan {
            library::delete_cache();
        }
        let root = state_arc.songs_root.lock().unwrap().clone();
        let favorites = store::load_favorites();
        let play_stats = store::load_play_stats();
        let settings = store::load_settings();

        // Arranque instantáneo: si hay caché caliente, devolverla en <80 ms y validar cambios en segundo plano
        let (songs, needs_bg_sync) = if !force_rescan {
            if let Some(cached) = library::read_warm_cache(&root) {
                (cached, true)
            } else {
                let app_prog = app_clone.clone();
                let scanned = library::scan_library(&root, false, move |n| {
                    let _ = app_prog.emit("library-progress", n);
                });
                (scanned, false)
            }
        } else {
            let app_prog = app_clone.clone();
            let scanned = library::scan_library(&root, true, move |n| {
                let _ = app_prog.emit("library-progress", n);
            });
            (scanned, false)
        };

        *state_arc.songs.lock().unwrap() = songs.clone();
        *state_arc.favorites.lock().unwrap() = favorites.clone();
        *state_arc.play_stats.lock().unwrap() = play_stats.clone();
        *state_arc.settings.lock().unwrap() = settings.clone();

        // Si arrancamos desde caché caliente, comprobar altas/cambios/bajas en segundo plano sin bloquear la UI
        if needs_bg_sync {
            let state_bg = state_arc.clone();
            let app_bg = app_clone.clone();
            let root_bg = root.clone();
            let prev_len = songs.len();
            std::thread::spawn(move || {
                let fresh = library::scan_library(&root_bg, false, |_| {});
                let changed = fresh.len() != prev_len || {
                    let cur = state_bg.songs.lock().unwrap();
                    fresh.iter().zip(cur.iter()).any(|(a, b)| a.txt_path != b.txt_path || a.mtime_secs != b.mtime_secs)
                };
                if changed {
                    *state_bg.songs.lock().unwrap() = fresh.clone();
                    let _ = app_bg.emit("library-updated", &fresh);
                }
            });
        } else {
            // Solo generar miniaturas faltantes tras un escaneo real (en baja prioridad)
            let root_bg = root.clone();
            let missing_covers: Vec<String> = songs
                .iter()
                .filter(|s| !s.cover.is_empty() && s.thumb_path == s.cover)
                .map(|s| s.cover.clone())
                .collect();
            if !missing_covers.is_empty() {
                std::thread::spawn(move || {
                    for cover in missing_covers {
                        let _ = library::ensure_thumb(&cover, &root_bg);
                    }
                });
            }
        }

        Ok(LibraryPayload {
            songs,
            favorites,
            play_stats,
            songs_root: root.to_string_lossy().to_string(),
            has_mpv: paths::find_tool("mpv.exe").is_some(),
            has_yt_dlp: paths::find_tool("yt-dlp.exe").is_some(),
            load_ms: t0.elapsed().as_millis() as u64,
            settings,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_songs_root(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
    folder: String,
) -> Result<LibraryPayload, String> {
    let p = PathBuf::from(folder.trim());
    if p.is_dir() {
        paths::save_songs_root(&p);
        *state.songs_root.lock().unwrap() = p;
    }
    load_library(app, state, false).await
}

#[tauri::command]
async fn find_duplicates(state: tauri::State<'_, Arc<AppState>>) -> Result<Vec<DuplicateGroup>, String> {
    let state_arc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let songs = state_arc.songs.lock().unwrap().clone();
        Ok(library::find_duplicates(&songs))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn delete_song_copy(
    state: tauri::State<'_, Arc<AppState>>,
    txt_path: String,
) -> Result<DeleteSongResult, String> {
    let state_arc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if *state_arc.player_active.lock().unwrap() {
            return Err("Detén la canción antes de borrar una copia.".into());
        }
        state_arc.engine.lock().unwrap().stop_preview();
        let root = state_arc.songs_root.lock().unwrap().clone();
        let result = library::delete_song_copy(&root, &txt_path)?;
        {
            let mut songs = state_arc.songs.lock().unwrap();
            songs.retain(|s| !s.txt_path.eq_ignore_ascii_case(&txt_path));
        }
        {
            let mut queue = state_arc.queue.lock().unwrap();
            queue.retain(|s| !s.txt_path.eq_ignore_ascii_case(&txt_path));
        }
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn delete_song(
    state: tauri::State<'_, Arc<AppState>>,
    txt_path: String,
) -> Result<DeleteSongResult, String> {
    let state_arc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if *state_arc.player_active.lock().unwrap() {
            return Err("Detén la canción antes de eliminarla.".into());
        }
        state_arc.engine.lock().unwrap().stop_preview();
        let root = state_arc.songs_root.lock().unwrap().clone();
        let result = library::delete_song_forever(&root, &txt_path)?;
        {
            let mut songs = state_arc.songs.lock().unwrap();
            songs.retain(|s| !s.txt_path.eq_ignore_ascii_case(&txt_path));
        }
        {
            let mut queue = state_arc.queue.lock().unwrap();
            queue.retain(|s| !s.txt_path.eq_ignore_ascii_case(&txt_path));
        }
        Ok(result)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn update_song_cover(
    state: tauri::State<'_, Arc<AppState>>,
    txt_path: String,
    image_path: String,
) -> Result<Song, String> {
    let state_arc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let root = state_arc.songs_root.lock().unwrap().clone();
        let song = library::update_song_cover(&root, &txt_path, &image_path)?;
        {
            let mut songs = state_arc.songs.lock().unwrap();
            if let Some(current) = songs.iter_mut().find(|s| s.txt_path.eq_ignore_ascii_case(&txt_path)) {
                *current = song.clone();
            }
        }
        Ok(song)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn toggle_favorite(state: tauri::State<'_, Arc<AppState>>, txt_path: String) -> Vec<String> {
    let mut favs = state.favorites.lock().unwrap();
    store::toggle_favorite(&txt_path, &mut favs);
    favs.clone()
}

#[tauri::command]
fn save_settings(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
    settings: AppSettings,
) {
    store::save_settings(&settings);
    {
        let mut s = state.settings.lock().unwrap();
        *s = settings.clone();
    }
    {
        let mut eng = state.engine.lock().unwrap();
        eng.apply_volumes(&settings);
        eng.apply_pitch(settings.pitch);
        eng.set_preview_volume(settings.preview_volume);
    }
    let _ = app.emit("settings-updated", &settings);
}

#[tauri::command]
fn set_preview_rect(
    state: tauri::State<'_, Arc<AppState>>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    visible: bool,
) {
    *state.preview_rect.lock().unwrap() = (x, y, w, h);
    *state.preview_allowed.lock().unwrap() = visible;

    #[cfg(windows)]
    {
        let preview_hwnd = *state.preview_host_hwnd.lock().unwrap();
        let player_active = *state.player_active.lock().unwrap();
        let has_video_preview = state.engine.lock().unwrap().preview_is_video;
        let show = visible && !player_active && has_video_preview && w > 10 && h > 10;
        win_host::set_child_rect(preview_hwnd, x, y, w, h, show);
    }
}

#[tauri::command]
async fn preview_duplicate(
    state: tauri::State<'_, Arc<AppState>>,
    txt_path: String,
) -> Result<(), String> {
    let state_arc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if *state_arc.player_active.lock().unwrap() {
            return Err("Detén la canción antes de escuchar una copia.".into());
        }
        let song = {
            let songs = state_arc.songs.lock().unwrap();
            songs
                .iter()
                .find(|s| s.txt_path.eq_ignore_ascii_case(&txt_path))
                .cloned()
        }
        .ok_or_else(|| "No encontré esa copia en la biblioteca.".to_string())?;

        let mut vol = state_arc.settings.lock().unwrap().preview_volume;
        if vol <= 0 {
            vol = 52;
        }

        *state_arc.preview_allowed.lock().unwrap() = false;
        *state_arc.preview_rect.lock().unwrap() = (0, 0, 0, 0);
        #[cfg(windows)]
        {
            let preview_hwnd = *state_arc.preview_host_hwnd.lock().unwrap();
            win_host::set_child_rect(preview_hwnd, 0, 0, 0, 0, false);
        }

        state_arc
            .engine
            .lock()
            .unwrap()
            .start_preview(&song, 0, vol);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn start_preview(state: tauri::State<'_, Arc<AppState>>, song: Song) -> Result<(), String> {
    let state_arc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if *state_arc.player_active.lock().unwrap() {
            return;
        }
        let vol = state_arc.settings.lock().unwrap().preview_volume;
        let preview_hwnd = *state_arc.preview_host_hwnd.lock().unwrap();
        let (x, y, w, h) = *state_arc.preview_rect.lock().unwrap();
        let allowed = *state_arc.preview_allowed.lock().unwrap();

        let use_video_host = song.is_video && preview_hwnd != 0 && allowed && w > 10 && h > 10;
        #[cfg(windows)]
        {
            win_host::set_child_rect(preview_hwnd, x, y, w, h, use_video_host);
        }

        let target_hwnd = if use_video_host { preview_hwnd } else { 0 };
        state_arc
            .engine
            .lock()
            .unwrap()
            .start_preview(&song, target_hwnd, vol);
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn stop_preview(state: tauri::State<'_, Arc<AppState>>) -> Result<(), String> {
    let state_arc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        {
            let preview_hwnd = *state_arc.preview_host_hwnd.lock().unwrap();
            win_host::set_child_rect(preview_hwnd, 0, 0, 0, 0, false);
        }
        state_arc.engine.lock().unwrap().stop_preview();
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn set_preview_volume(state: tauri::State<'_, Arc<AppState>>, volume: i32) {
    {
        let mut s = state.settings.lock().unwrap();
        s.preview_volume = volume.clamp(0, 100);
        store::save_settings(&s);
    }
    state.engine.lock().unwrap().set_preview_volume(volume);
}

#[tauri::command]
fn get_queue(state: tauri::State<'_, Arc<AppState>>) -> Vec<Song> {
    state.queue.lock().unwrap().clone()
}

#[tauri::command]
fn enqueue_song(app: tauri::AppHandle, state: tauri::State<'_, Arc<AppState>>, song: Song) -> Vec<Song> {
    let mut q = state.queue.lock().unwrap();
    q.push(song);
    let cloned = q.clone();
    let _ = app.emit("queue-updated", &cloned);
    cloned
}

#[tauri::command]
fn remove_queue_at(app: tauri::AppHandle, state: tauri::State<'_, Arc<AppState>>, index: usize) -> Vec<Song> {
    let mut q = state.queue.lock().unwrap();
    if index < q.len() {
        q.remove(index);
    }
    let cloned = q.clone();
    let _ = app.emit("queue-updated", &cloned);
    cloned
}

#[tauri::command]
fn move_queue_item(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
    from: usize,
    to: usize,
) -> Vec<Song> {
    let mut q = state.queue.lock().unwrap();
    if from < q.len() && to < q.len() && from != to {
        let item = q.remove(from);
        q.insert(to, item);
    }
    let cloned = q.clone();
    let _ = app.emit("queue-updated", &cloned);
    cloned
}

#[tauri::command]
fn clear_queue(app: tauri::AppHandle, state: tauri::State<'_, Arc<AppState>>) -> Vec<Song> {
    let mut q = state.queue.lock().unwrap();
    q.clear();
    let cloned = q.clone();
    let _ = app.emit("queue-updated", &cloned);
    cloned
}

#[tauri::command]
async fn play_song(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
    song: Song,
) -> Result<ParsedLyrics, String> {
    let state_arc = state.inner().clone();
    let app_clone = app.clone();

    let settings = state_arc.settings.lock().unwrap().clone();
    *state_arc.player_active.lock().unwrap() = true;
    sync_player_windows(&app_clone);

    let host_hwnd = *state_arc.video_host_hwnd.lock().unwrap();
    if host_hwnd == 0 {
        *state_arc.player_active.lock().unwrap() = false;
        sync_player_windows(&app_clone);
        return Err("No se pudo inicializar la ventana de video.".to_string());
    }

    let result = tauri::async_runtime::spawn_blocking(move || {
        let lyrics = if song.is_youtube {
            ParsedLyrics::default()
        } else {
            parser::parse_lyrics(Path::new(&song.txt_path))
        };

        *state_arc.current_lyrics.lock().unwrap() = lyrics.clone();

        let res = state_arc.engine.lock().unwrap().start_song(song.clone(), host_hwnd, &settings);
        if let Err(err) = res {
            *state_arc.player_active.lock().unwrap() = false;
            return Err(err);
        }

        if !song.is_youtube {
            let mut stats = state_arc.play_stats.lock().unwrap();
            store::record_song_play(&song.txt_path, &mut stats);
            let _ = app_clone.emit("stats-updated", &*stats);
        }

        let queue_len = state_arc.queue.lock().unwrap().len();
        let voice_off = state_arc.engine.lock().unwrap().voice_off_mode;
        let has_loop = state_arc.engine.lock().unwrap().loop_video_path.is_some();
        let _ = app_clone.emit(
            "player-started",
            serde_json::json!({
                "song": song,
                "lyrics": lyrics,
                "settings": settings,
                "queueCount": queue_len,
                "voiceOffMode": voice_off,
                "hasLoopVideo": has_loop,
            }),
        );
        Ok(lyrics)
    })
    .await
    .map_err(|e| e.to_string())?;

    if result.is_err() {
        sync_player_windows(&app);
    }
    result
}

#[tauri::command]
fn stop_song(app: tauri::AppHandle, state: tauri::State<'_, Arc<AppState>>) {
    state.engine.lock().unwrap().stop_playback();
    *state.player_active.lock().unwrap() = false;
    sync_player_windows(&app);
    let _ = app.emit("player-stopped", ());
}

#[tauri::command]
async fn play_next_in_queue(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<AppState>>,
) -> Result<bool, String> {
    let next = {
        let mut q = state.queue.lock().unwrap();
        if q.is_empty() {
            None
        } else {
            let item = q.remove(0);
            let _ = app.emit("queue-updated", &*q);
            Some(item)
        }
    };
    if let Some(song) = next {
        play_song(app, state, song).await?;
        Ok(true)
    } else {
        stop_song(app, state);
        Ok(false)
    }
}

#[tauri::command]
fn toggle_pause(state: tauri::State<'_, Arc<AppState>>) -> bool {
    state.engine.lock().unwrap().toggle_pause()
}

#[tauri::command]
fn seek_song(state: tauri::State<'_, Arc<AppState>>, seconds: f64) {
    state.engine.lock().unwrap().seek(seconds);
}

#[tauri::command]
fn toggle_loop_video(state: tauri::State<'_, Arc<AppState>>) -> bool {
    state.engine.lock().unwrap().toggle_loop_video()
}

#[tauri::command]
fn toggle_fullscreen(app: tauri::AppHandle) -> bool {
    if let Some(win) = app.get_webview_window("main") {
        let current = win.is_fullscreen().unwrap_or(false);
        let next = !current;
        let _ = win.set_fullscreen(next);
        sync_player_windows(&app);
        return next;
    }
    false
}

#[tauri::command]
async fn poll_playback(state: tauri::State<'_, Arc<AppState>>) -> Result<PlaybackSnapshot, String> {
    let state_arc = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let settings = state_arc.settings.lock().unwrap().clone();
        state_arc.engine.lock().unwrap().poll_snapshot(&settings)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn search_youtube(query: String, auto_karaoke: bool) -> Result<Vec<YouTubeResult>, String> {
    tauri::async_runtime::spawn_blocking(move || youtube::search_youtube(&query, auto_karaoke))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn download_yt_dlp() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(youtube::download_yt_dlp)
        .await
        .map_err(|e| e.to_string())?
        .map(|p| p.to_string_lossy().to_string())
}

// ── Arranque de Tauri ────────────────────────────────────────────────────────

pub fn run() {
    let initial_root = paths::find_songs_root();
    let app_state = Arc::new(AppState {
        songs: Mutex::new(Vec::new()),
        favorites: Mutex::new(Vec::new()),
        play_stats: Mutex::new(HashMap::new()),
        settings: Mutex::new(store::load_settings()),
        songs_root: Mutex::new(initial_root),
        engine: Mutex::new(MpvEngine::new()),
        queue: Mutex::new(Vec::new()),
        video_host_hwnd: Mutex::new(0),
        preview_host_hwnd: Mutex::new(0),
        preview_rect: Mutex::new((0, 0, 0, 0)),
        preview_allowed: Mutex::new(false),
        player_active: Mutex::new(false),
        current_lyrics: Mutex::new(ParsedLyrics::default()),
    });

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(app_state.clone())
        // Protocolo personalizado `cover://localhost/<encoded-path>` para servir carátulas instantáneas
        .register_uri_scheme_protocol("cover", |_ctx, request| {
            let uri_path = request.uri().path().trim_start_matches('/');
            let decoded = urlencoding::decode(uri_path).unwrap_or_default().into_owned();
            let path = PathBuf::from(&decoded);

            let bytes = if path.is_file() {
                fs::read(&path).ok()
            } else {
                None
            };

            if let Some(data) = bytes {
                let lower = decoded.to_lowercase();
                let mime = if lower.ends_with(".png") {
                    "image/png"
                } else if lower.ends_with(".webp") {
                    "image/webp"
                } else {
                    "image/jpeg"
                };
                tauri::http::Response::builder()
                    .status(200)
                    .header("Content-Type", mime)
                    .header("Cache-Control", "public, max-age=86400")
                    .header("Access-Control-Allow-Origin", "*")
                    .body(data)
                    .unwrap()
            } else {
                tauri::http::Response::builder()
                    .status(404)
                    .body(Vec::new())
                    .unwrap()
            }
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            if let Some(main_win) = app.get_webview_window("main") {
                #[cfg(windows)]
                {
                    if let Ok(hwnd) = main_win.hwnd() {
                        let main_h = hwnd.0 as isize;
                        win_host::apply_dark_titlebar(main_h);
                        let video_h = win_host::create_video_child(main_h);
                        *app_state.video_host_hwnd.lock().unwrap() = video_h;
                        let preview_h = win_host::create_video_child(main_h);
                        *app_state.preview_host_hwnd.lock().unwrap() = preview_h;

                        if let Some(overlay_win) = app.get_webview_window("player-overlay") {
                            if let Ok(oh) = overlay_win.hwnd() {
                                win_host::set_owner(oh.0 as isize, main_h);
                            }
                        }
                    }
                }

                let h_events = handle.clone();
                let state_close = app_state.clone();
                main_win.on_window_event(move |event| match event {
                    WindowEvent::Moved(_) | WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                        sync_player_windows(&h_events);
                    }
                    WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
                        state_close.engine.lock().unwrap().stop_all();
                        if let Some(ov) = h_events.get_webview_window("player-overlay") {
                            let _ = ov.close();
                        }
                    }
                    _ => {}
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_library,
            set_songs_root,
            find_duplicates,
            preview_duplicate,
            delete_song_copy,
            delete_song,
            update_song_cover,
            toggle_favorite,
            save_settings,
            set_preview_rect,
            start_preview,
            stop_preview,
            set_preview_volume,
            get_queue,
            enqueue_song,
            remove_queue_at,
            move_queue_item,
            clear_queue,
            play_song,
            stop_song,
            play_next_in_queue,
            toggle_pause,
            seek_song,
            toggle_loop_video,
            toggle_fullscreen,
            poll_playback,
            search_youtube,
            download_yt_dlp,
        ])
        .run(tauri::generate_context!())
        .expect("error running UltraStage");
}
