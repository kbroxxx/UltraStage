use std::fs;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

use crate::models::{Note, ParsedLyrics, Phrase, Song};
use crate::paths;

pub fn normalize_search(input: &str) -> String {
    input
        .nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .map(|c| c.to_ascii_lowercase())
        .collect::<String>()
}

pub fn read_text_smart(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    if bytes.is_empty() {
        return Some(String::new());
    }
    // UTF-8 BOM
    if bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF {
        return Some(String::from_utf8_lossy(&bytes[3..]).into_owned());
    }
    // Intentar UTF-8 estricto primero
    if let Ok(s) = std::str::from_utf8(&bytes) {
        return Some(s.to_string());
    }
    // Fallback Windows-1252 (muy común en canciones UltraStar clásicas en español)
    let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(&bytes);
    Some(cow.into_owned())
}

fn parse_f64_locale(val: &str) -> f64 {
    let cleaned = val.trim().replace(',', ".");
    let parsed = cleaned.parse::<f64>().unwrap_or(0.0);
    if parsed.is_finite() {
        parsed
    } else {
        0.0
    }
}

fn resolve_in_dir(folder: &Path, dir_files: &[(String, String)], filename: &str) -> String {
    let trimmed = filename.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let direct = folder.join(trimmed);
    if direct.is_file() {
        return direct.to_string_lossy().to_string();
    }
    let target = trimmed.to_lowercase();
    for (lower, full) in dir_files {
        if *lower == target {
            return full.clone();
        }
    }
    String::new()
}

fn first_exact(dir_files: &[(String, String)], names: &[&str]) -> String {
    for want in names {
        for (lower, full) in dir_files {
            if lower == want {
                return full.clone();
            }
        }
    }
    String::new()
}

fn is_stem_filename(lower: &str) -> bool {
    lower.starts_with("vocals_voiceoff.")
        || lower.starts_with("instrumental_voiceoff.")
        || lower == "instrumental.mp3"
        || lower == "instrumental.wav"
        || lower == "instrumental_normalizado.mp3"
        || lower == "karaoke.mp3"
        || lower == "no_vocals.mp3"
}

fn first_by_ext(dir_files: &[(String, String)], exts: &[&str], skip_stems: bool) -> String {
    for ext in exts {
        for (lower, full) in dir_files {
            if skip_stems && is_stem_filename(lower) {
                continue;
            }
            if lower.ends_with(ext) {
                return full.clone();
            }
        }
    }
    String::new()
}

fn is_video_ext(path: &str) -> bool {
    let lower = path.to_lowercase();
    lower.ends_with(".mp4")
        || lower.ends_with(".mkv")
        || lower.ends_with(".avi")
        || lower.ends_with(".divx")
        || lower.ends_with(".webm")
        || lower.ends_with(".mov")
        || lower.ends_with(".mpg")
        || lower.ends_with(".mpeg")
        || lower.ends_with(".flv")
        || lower.ends_with(".wmv")
        || lower.ends_with(".m4v")
}

/// Parsea solo las cabeceras `#...` de un archivo UltraStar `.txt` para construir `Song`.
pub fn parse_song_header(txt_path: &Path, mtime_secs: u64, added_secs: u64) -> Option<Song> {
    let content = read_text_smart(txt_path)?;
    let folder = txt_path.parent()?;

    let mut artist = String::new();
    let mut title = String::new();
    let mut genre = String::new();
    let mut year = String::new();
    let mut language = String::new();
    let mut video_tag = String::new();
    let mut mp3_tag = String::new();
    let mut audio_tag = String::new();
    let mut cover_tag = String::new();
    let mut bg_tag = String::new();
    let mut vocals_tag = String::new();
    let mut inst_tag = String::new();
    let mut bpm = 0.0f64;
    let mut gap = 0.0f64;
    let mut video_gap = 0.0f64;
    let mut start_tag = 0.0f64;
    let mut end_tag = 0.0f64;
    let mut preview_start = -1.0f64;
    let mut has_notes = false;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('#') {
            if let Some((k, v)) = rest.split_once(':') {
                let key = k.trim().to_ascii_uppercase();
                let val = v.trim();
                match key.as_str() {
                    "ARTIST" => artist = val.to_string(),
                    "TITLE" => title = val.to_string(),
                    "GENRE" => genre = val.to_string(),
                    "YEAR" => year = val.to_string(),
                    "LANGUAGE" => language = val.to_string(),
                    "VIDEO" => video_tag = val.to_string(),
                    "MP3" => mp3_tag = val.to_string(),
                    "AUDIO" => audio_tag = val.to_string(),
                    "COVER" => cover_tag = val.to_string(),
                    "BACKGROUND" => bg_tag = val.to_string(),
                    "VOCALS" => vocals_tag = val.to_string(),
                    "INSTRUMENTAL" => inst_tag = val.to_string(),
                    "BPM" => bpm = parse_f64_locale(val),
                    "GAP" => gap = parse_f64_locale(val),
                    "VIDEOGAP" => video_gap = parse_f64_locale(val),
                    "START" => start_tag = parse_f64_locale(val),
                    "END" => end_tag = parse_f64_locale(val),
                    "PREVIEWSTART" => preview_start = parse_f64_locale(val),
                    _ => {}
                }
            }
        } else {
            let first = line.as_bytes()[0];
            if matches!(first, b':' | b'*' | b'F' | b'R' | b'G') {
                has_notes = true;
                break;
            }
        }
    }

    if title.is_empty() && artist.is_empty() {
        return None;
    }
    if !has_notes && bpm <= 0.0 {
        return None;
    }

    // Leer el listado de archivos de la carpeta una sola vez (rápido en USB)
    let dir_files: Vec<(String, String)> = fs::read_dir(folder)
        .ok()
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let p = e.path();
                    if !p.is_file() {
                        return None;
                    }
                    let name = e.file_name().to_str()?.to_lowercase();
                    Some((name, p.to_string_lossy().to_string()))
                })
                .collect()
        })
        .unwrap_or_default();

    let mut video_path = resolve_in_dir(folder, &dir_files, &video_tag);
    if video_path.is_empty() {
        video_path = first_by_ext(
            &dir_files,
            &[".mp4", ".avi", ".divx", ".mkv", ".webm", ".mov", ".flv", ".m4v", ".mpg", ".mpeg", ".wmv"],
            false,
        );
    }

    let mut audio_path = {
        let a = resolve_in_dir(folder, &dir_files, &audio_tag);
        if !a.is_empty() {
            a
        } else {
            resolve_in_dir(folder, &dir_files, &mp3_tag)
        }
    };
    if audio_path.is_empty() {
        audio_path = first_by_ext(&dir_files, &[".mp3", ".m4a", ".ogg", ".wav"], true);
    }
    // Prioridad a audio_normalizado.mp3 igual que v4
    let normalized_audio = first_exact(&dir_files, &["audio_normalizado.mp3"]);
    if !normalized_audio.is_empty() {
        audio_path = normalized_audio;
    }

    let media = if !video_path.is_empty() {
        video_path.clone()
    } else {
        audio_path.clone()
    };
    if media.is_empty() {
        return None;
    }

    // Voice-Off: primero cabeceras explícitas, si no los archivos estándar de v4 (*_voiceoff.*)
    let mut vocals = resolve_in_dir(folder, &dir_files, &vocals_tag);
    if vocals.is_empty() {
        vocals = first_exact(
            &dir_files,
            &["vocals_voiceoff.mp3", "vocals_voiceoff.wav", "vocals_voiceoff.m4a"],
        );
    }
    let mut instrumental = resolve_in_dir(folder, &dir_files, &inst_tag);
    if instrumental.is_empty() {
        instrumental = first_exact(
            &dir_files,
            &["instrumental_voiceoff.mp3", "instrumental_voiceoff.wav", "instrumental_voiceoff.m4a"],
        );
    }
    let has_voice_off = !vocals.is_empty() && !instrumental.is_empty();

    let mut cover = resolve_in_dir(folder, &dir_files, &cover_tag);
    if cover.is_empty() {
        cover = resolve_in_dir(folder, &dir_files, &bg_tag);
    }
    if cover.is_empty() {
        // Preferencia igual que v4: cover*.jpg/png, *[CO].jpg, o primera imagen
        for (lower, full) in &dir_files {
            if (lower.starts_with("cover") || lower.contains("[co]"))
                && (lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".png") || lower.ends_with(".webp"))
            {
                cover = full.clone();
                break;
            }
        }
    }
    if cover.is_empty() {
        cover = first_by_ext(&dir_files, &[".jpg", ".jpeg", ".png", ".webp"], false);
    }

    let is_video = is_video_ext(&media);
    let search_text = normalize_search(&format!("{} {} {} {} {}", artist, title, genre, year, language));
    let rel_key = paths::to_portable_key(txt_path);

    Some(Song {
        txt_path: txt_path.to_string_lossy().to_string(),
        rel_key,
        artist,
        title,
        genre,
        year,
        language,
        media,
        audio: audio_path,
        cover,
        thumb_path: String::new(),
        vocals,
        instrumental,
        is_video,
        has_voice_off,
        bpm,
        gap,
        video_gap,
        start_tag,
        end_tag,
        preview_start,
        search_text,
        is_youtube: false,
        youtube_url: String::new(),
        duration_label: String::new(),
        mtime_secs,
        added_secs,
    })
}

/// Parsea todas las frases y sílabas de un `.txt` UltraStar (con soporte completo de duetos `P1`/`P2` y `#RELATIVE:YES`).
pub fn parse_lyrics(txt_path: &Path) -> ParsedLyrics {
    let Some(content) = read_text_smart(txt_path) else {
        return ParsedLyrics::default();
    };

    let mut bpm = 0.0f64;
    let mut gap = 0.0f64;
    let mut relative = false;

    for raw in content.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix('#') {
            if let Some((k, v)) = rest.split_once(':') {
                match k.trim().to_ascii_uppercase().as_str() {
                    "BPM" => bpm = parse_f64_locale(v),
                    "GAP" => gap = parse_f64_locale(v),
                    "RELATIVE" => relative = v.trim().eq_ignore_ascii_case("YES"),
                    _ => {}
                }
            }
        }
    }

    if bpm <= 0.0 || !bpm.is_finite() {
        return ParsedLyrics::default();
    }

    let beat_to_sec = |beat: f64| -> f64 { gap / 1000.0 + (beat * 15.0) / bpm };

    let mut phrases: Vec<Phrase> = Vec::new();
    let mut current_notes: Vec<Note> = Vec::new();
    let mut current_player: u8 = 0;
    let mut is_duet = false;
    let mut relative_offset = 0.0f64;

    let flush_phrase = |notes: &mut Vec<Note>, player: u8, out: &mut Vec<Phrase>| {
        if notes.is_empty() {
            return;
        }
        let start_sec = notes.first().map(|n| n.start_sec).unwrap_or(0.0);
        let end_sec = notes.last().map(|n| n.end_sec).unwrap_or(start_sec);
        let full_text: String = notes.iter().map(|n| n.text.as_str()).collect();
        if !full_text.trim().is_empty() {
            out.push(Phrase {
                player,
                start_sec,
                end_sec,
                full_text,
                notes: std::mem::take(notes),
            });
        } else {
            notes.clear();
        }
    };

    for raw in content.lines() {
        let line = raw.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        if trimmed == "E" {
            flush_phrase(&mut current_notes, current_player, &mut phrases);
            break;
        }

        if trimmed.eq_ignore_ascii_case("P1") || trimmed.eq_ignore_ascii_case("P 1") {
            flush_phrase(&mut current_notes, current_player, &mut phrases);
            current_player = 1;
            is_duet = true;
            relative_offset = 0.0;
            continue;
        }
        if trimmed.eq_ignore_ascii_case("P2") || trimmed.eq_ignore_ascii_case("P 2") {
            flush_phrase(&mut current_notes, current_player, &mut phrases);
            current_player = 2;
            is_duet = true;
            relative_offset = 0.0;
            continue;
        }

        let first = trimmed.as_bytes()[0];
        if first == b'-' {
            flush_phrase(&mut current_notes, current_player, &mut phrases);
            if relative {
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 2 {
                    let delta = parts[1].parse::<f64>().unwrap_or(0.0);
                    if delta.is_finite() {
                        relative_offset += delta;
                    }
                }
            }
            continue;
        }

        if matches!(first, b':' | b'*' | b'F' | b'R' | b'G') {
            // Formato: TIPO BEAT DUR PITCH TEXTO...
            // Importante: preservar el espacio inicial/final de TEXTO (separa palabras)
            let mut parts = line.splitn(5, ' ');
            let _kind = parts.next();
            let beat_s = parts.next().unwrap_or("");
            let dur_s = parts.next().unwrap_or("");
            let _pitch = parts.next();
            let text = parts.next().unwrap_or("");

            if let (Ok(raw_beat), Ok(raw_dur)) = (beat_s.trim().parse::<f64>(), dur_s.trim().parse::<f64>()) {
                if raw_beat.is_finite() && raw_dur.is_finite() {
                    let beat = raw_beat + if relative { relative_offset } else { 0.0 };
                    let dur = raw_dur.max(0.1);
                    let start_sec = beat_to_sec(beat);
                    let end_sec = beat_to_sec(beat + dur);
                    let clean_text = text.replace('~', "");
                    current_notes.push(Note {
                        beat,
                        duration: dur,
                        text: clean_text,
                        start_sec,
                        end_sec,
                    });
                }
            }
        }
    }

    flush_phrase(&mut current_notes, current_player, &mut phrases);
    phrases.sort_by(|a, b| a.start_sec.total_cmp(&b.start_sec));

    ParsedLyrics { phrases, is_duet }
}
