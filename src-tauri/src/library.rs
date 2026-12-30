use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::models::Song;
use crate::parser;
use crate::paths;
use crate::store;

#[derive(Debug, Serialize, Deserialize)]
struct LibraryCache {
    version: u32,
    root: String,
    songs: Vec<Song>,
}

/// Calcula el mismo hash SHA-256 (24 hex chars en mayúsculas) de la ruta relativa usado por v4,
/// para reutilizar instantáneamente los thumbnails ya cacheados en `cover_cache/`.
pub fn thumb_cache_path(song_cover: &str, songs_root: &Path) -> PathBuf {
    let cover_path = Path::new(song_cover);
    let key = if let Ok(rel) = cover_path.strip_prefix(songs_root) {
        rel.to_string_lossy().replace('/', "\\").to_lowercase()
    } else {
        song_cover.replace('/', "\\").to_lowercase()
    };
    let mut hasher = Sha256::new();
    hasher.update(key.as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest.iter().take(12).map(|b| format!("{:02X}", b)).collect();
    paths::cover_cache_dir().join(format!("{}.jpg", hex))
}

pub fn resolve_thumb_or_cover(cover: &str, songs_root: &Path) -> String {
    if cover.is_empty() {
        return String::new();
    }
    let cached = thumb_cache_path(cover, songs_root);
    if cached.is_file() {
        return cached.to_string_lossy().to_string();
    }
    cover.to_string()
}

pub fn ensure_thumb(cover: &str, songs_root: &Path) -> Option<PathBuf> {
    if cover.is_empty() {
        return None;
    }
    let cached = thumb_cache_path(cover, songs_root);
    if cached.is_file() {
        return Some(cached);
    }
    let src = Path::new(cover);
    if !src.is_file() {
        return None;
    }
    let img = image::open(src).ok()?;
    let resized = img.thumbnail(300, 300).to_rgb8();
    let _ = resized.save(&cached);
    if cached.is_file() {
        Some(cached)
    } else {
        None
    }
}

pub fn delete_cache() {
    let _ = fs::remove_file(paths::cache_file());
}

/// Lectura instantánea de caché v5 SIN tocar las carpetas de `songs/` en disco (< 80 ms para 4.132 canciones).
pub fn read_warm_cache(songs_root: &Path) -> Option<Vec<Song>> {
    let root_str = songs_root.to_string_lossy().to_string();
    let raw = fs::read_to_string(paths::cache_file()).ok()?;
    let cache = serde_json::from_str::<LibraryCache>(&raw).ok()?;
    if cache.version == 7 && cache.root.eq_ignore_ascii_case(&root_str) && !cache.songs.is_empty() {
        Some(cache.songs)
    } else {
        None
    }
}

/// Escaneo completo/incremental en paralelo con `rayon` (siempre se llama desde un hilo worker, nunca en UI).
pub fn scan_library<F>(songs_root: &Path, force_rescan: bool, on_progress: F) -> Vec<Song>
where
    F: Fn(usize) + Sync + Send,
{
    if !songs_root.is_dir() {
        return Vec::new();
    }

    let root_str = songs_root.to_string_lossy().to_string();
    let mut cached_by_path: HashMap<String, Song> = HashMap::new();

    if !force_rescan {
        if let Some(prev) = read_warm_cache(songs_root) {
            for s in prev {
                cached_by_path.insert(s.txt_path.to_lowercase(), s);
            }
        }
    }

    // Recolectar .txt con profundidad limitada (evita recorrer árboles innecesarios en USB)
    let mut txt_files: Vec<(PathBuf, u64, u64)> = Vec::with_capacity(cached_by_path.len().max(512));
    for entry in WalkDir::new(songs_root)
        .max_depth(3)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let is_txt = entry
            .path()
            .extension()
            .and_then(|x| x.to_str())
            .map(|x| x.eq_ignore_ascii_case("txt"))
            .unwrap_or(false);
        if !is_txt {
            continue;
        }
        let p = entry.into_path();
        let mtime = store::path_mtime_secs(&p);
        let added = store::path_added_secs(&p);
        txt_files.push((p, mtime, added));
        if txt_files.len() % 250 == 0 {
            on_progress(txt_files.len());
        }
    }
    on_progress(txt_files.len());

    // Parseo paralelo con rayon (solo parsea nuevos o modificados)
    let mut songs: Vec<Song> = txt_files
        .par_iter()
        .filter_map(|(path, mtime, added)| {
            let key = path.to_string_lossy().to_lowercase();
            if let Some(existing) = cached_by_path.get(&key) {
                if existing.mtime_secs == *mtime && existing.added_secs > 0 {
                    return Some(existing.clone());
                }
            }
            let mut song = parser::parse_song_header(path, *mtime, *added)?;
            song.thumb_path = resolve_thumb_or_cover(&song.cover, songs_root);
            Some(song)
        })
        .collect();

    songs.sort_by(|a, b| {
        a.artist
            .to_lowercase()
            .cmp(&b.artist.to_lowercase())
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });

    let cache = LibraryCache {
        version: 7,
        root: root_str,
        songs: songs.clone(),
    };
    if let Ok(json) = serde_json::to_string(&cache) {
        let _ = fs::write(paths::cache_file(), json);
    }

    songs
}
