use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::models::{AppSettings, SongStats};
use crate::paths;

pub fn load_favorites() -> Vec<String> {
    let file = paths::favorites_file();
    let Ok(content) = fs::read_to_string(&file) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let norm = paths::normalize_fav_key(trimmed);
        if !norm.is_empty() && seen.insert(norm.clone()) {
            result.push(norm);
        }
    }
    result
}

pub fn save_favorites(normalized_keys: &[String]) {
    let file = paths::favorites_file();
    let base = paths::base_dir();
    let base_l = base.to_string_lossy().replace('\\', "/").to_lowercase();
    let lines: Vec<String> = normalized_keys
        .iter()
        .map(|k| {
            let clean = k.replace('\\', "/");
            if clean.starts_with(&base_l) {
                let rel = clean[base_l.len()..].trim_start_matches('/');
                format!("./{}", rel)
            } else {
                clean
            }
        })
        .collect();
    let _ = fs::write(&file, lines.join("\r\n"));
}

pub fn toggle_favorite(txt_path: &str, favorites: &mut Vec<String>) -> bool {
    let key = paths::normalize_fav_key(txt_path);
    if let Some(pos) = favorites.iter().position(|x| x == &key) {
        favorites.remove(pos);
        save_favorites(favorites);
        false
    } else {
        favorites.push(key);
        save_favorites(favorites);
        true
    }
}

pub fn load_settings() -> AppSettings {
    let mut s = AppSettings::default();
    let file = paths::settings_file();
    let Ok(content) = fs::read_to_string(&file) else {
        return s;
    };
    let mut saw_color = false;
    let mut saw_background = false;
    for line in content.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let val = v.trim();
        match k.trim().to_ascii_lowercase().as_str() {
            "volume" => if let Ok(n) = val.parse::<i32>() { s.volume = n.clamp(0, 100); },
            "previewvolume" => if let Ok(n) = val.parse::<i32>() { s.preview_volume = n.clamp(0, 100); },
            "pitch" => if let Ok(n) = val.parse::<i32>() { s.pitch = n.clamp(-6, 6); },
            "vocalsvolume" => if let Ok(n) = val.parse::<i32>() { s.vocals_volume = n.clamp(0, 100); },
            "instrumentalvolume" => if let Ok(n) = val.parse::<i32>() { s.instrumental_volume = n.clamp(0, 100); },
            "karaokefontsize" => if let Ok(n) = val.parse::<f32>() { s.karaoke_font_size = n.clamp(16.0, 56.0); },
            "lyricbgalpha" => if let Ok(n) = val.parse::<i32>() { s.lyric_bg_alpha = n.clamp(0, 100); },
            "lyricoffsetms" => if let Ok(n) = val.parse::<i32>() { s.lyric_offset_ms = n.clamp(-5000, 5000); },
            "cardsize" => if let Ok(n) = val.parse::<i32>() { s.card_size = n.clamp(100, 260); },
            "fullscreen" => s.fullscreen = val.eq_ignore_ascii_case("true") || val == "1",
            "youtubeautokaraoke" => s.youtube_auto_karaoke = val.eq_ignore_ascii_case("true") || val == "1",
            "textcolor" => if is_hex_color(val) { s.text_color = val.to_string(); },
            "sungcolor" => if is_hex_color(val) { s.sung_color = val.to_string(); },
            "p2sungcolor" => if is_hex_color(val) { s.p2_sung_color = val.to_string(); },
            "sortby" => if !val.is_empty() { s.sort_by = val.to_string(); },
            "look" => if is_look_id(val) { s.look = val.to_ascii_lowercase(); },
            "color" => if is_look_id(val) {
                s.color = val.to_ascii_lowercase();
                saw_color = true;
            },
            "background" => if is_look_id(val) {
                s.background = val.to_ascii_lowercase();
                saw_background = true;
            },
            _ => {}
        }
    }
    if !saw_color {
        s.color = s.look.clone();
    }
    if !saw_background {
        s.background = s.look.clone();
    }
    s.look = s.background.clone();
    // Leer también card_size.txt si existe
    let card_file = paths::base_dir().join("card_size.txt");
    if let Ok(text) = fs::read_to_string(&card_file) {
        if let Ok(n) = text.trim().parse::<i32>() {
            s.card_size = n.clamp(100, 260);
        }
    }
    s
}

pub fn save_settings(s: &AppSettings) {
    let file = paths::settings_file();
    let content = format!(
        "Volume={}\r\nPreviewVolume={}\r\nPitch={}\r\nVocalsVolume={}\r\nInstrumentalVolume={}\r\nKaraokeFontSize={}\r\nLyricBgAlpha={}\r\nLyricOffsetMs={}\r\nCardSize={}\r\nFullscreen={}\r\nYouTubeAutoKaraoke={}\r\nTextColor={}\r\nSungColor={}\r\nP2SungColor={}\r\nSortBy={}\r\nLook={}\r\nColor={}\r\nBackground={}\r\n",
        s.volume,
        s.preview_volume,
        s.pitch,
        s.vocals_volume,
        s.instrumental_volume,
        s.karaoke_font_size,
        s.lyric_bg_alpha,
        s.lyric_offset_ms,
        s.card_size,
        s.fullscreen,
        s.youtube_auto_karaoke,
        s.text_color,
        s.sung_color,
        s.p2_sung_color,
        s.sort_by,
        s.background,
        s.color,
        s.background
    );
    let _ = fs::write(file, content);
    let _ = fs::write(paths::base_dir().join("card_size.txt"), s.card_size.to_string());
}

fn is_hex_color(s: &str) -> bool {
    s.starts_with('#') && (s.len() == 7 || s.len() == 9) && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn is_look_id(s: &str) -> bool {
    matches!(
        s.to_ascii_lowercase().as_str(),
        "cristal" | "aurora" | "atardecer" | "oceano" | "neon" | "escenario"
    )
}

pub fn path_mtime_secs(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Fecha real de creación / incorporación de la canción al sistema (carpeta o archivo `.txt`).
pub fn path_added_secs(txt_path: &Path) -> u64 {
    let dir_created = txt_path
        .parent()
        .and_then(|p| fs::metadata(p).ok())
        .and_then(|m| m.created().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let file_created = fs::metadata(txt_path)
        .and_then(|m| m.created())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let best = dir_created.max(file_created);
    if best > 0 {
        best
    } else {
        path_mtime_secs(txt_path)
    }
}

pub fn load_play_stats() -> HashMap<String, SongStats> {
    let file = paths::play_stats_file();
    let Ok(raw) = fs::read_to_string(&file) else {
        return HashMap::new();
    };
    let Ok(raw_map) = serde_json::from_str::<HashMap<String, SongStats>>(&raw) else {
        return HashMap::new();
    };
    let mut out = HashMap::with_capacity(raw_map.len());
    for (k, v) in raw_map {
        let norm = paths::normalize_fav_key(&k);
        if !norm.is_empty() && v.plays > 0 {
            let entry = out.entry(norm).or_insert_with(SongStats::default);
            entry.plays = entry.plays.saturating_add(v.plays);
            entry.last_played = entry.last_played.max(v.last_played);
        }
    }
    out
}

pub fn save_play_stats(stats: &HashMap<String, SongStats>) {
    let file = paths::play_stats_file();
    let base = paths::base_dir();
    let base_l = base.to_string_lossy().replace('\\', "/").to_lowercase();
    let mut portable: HashMap<String, SongStats> = HashMap::with_capacity(stats.len());
    for (k, v) in stats {
        if v.plays == 0 {
            continue;
        }
        let clean = k.replace('\\', "/");
        let out_key = if clean.starts_with(&base_l) {
            let rel = clean[base_l.len()..].trim_start_matches('/');
            format!("./{}", rel)
        } else {
            clean
        };
        portable.insert(out_key, v.clone());
    }
    if let Ok(json) = serde_json::to_string_pretty(&portable) {
        let _ = fs::write(file, json);
    }
}

pub fn record_song_play(txt_path: &str, stats: &mut HashMap<String, SongStats>) {
    let key = paths::normalize_fav_key(txt_path);
    if key.is_empty() {
        return;
    }
    let now = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let entry = stats.entry(key).or_insert_with(SongStats::default);
    entry.plays = entry.plays.saturating_add(1);
    entry.last_played = now;
    save_play_stats(stats);
}
