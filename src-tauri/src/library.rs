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

fn folder_key(name: &str) -> String {
    let mut s = parser::normalize_search(name);
    s = s.replace("[video]", "").replace("[dup]", "");
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

fn folders_similar(a: &str, b: &str) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    let min_len = a.len().min(b.len());
    min_len >= 10 && (a.contains(b) || b.contains(a))
}

fn dir_size(path: &Path) -> u64 {
    WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

fn file_size(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn txt_count_in_dir(folder: &Path) -> usize {
    fs::read_dir(folder)
        .ok()
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    e.path()
                        .extension()
                        .and_then(|x| x.to_str())
                        .map(|x| x.eq_ignore_ascii_case("txt"))
                        .unwrap_or(false)
                })
                .count()
        })
        .unwrap_or(0)
}

fn header_media_files(txt_path: &Path) -> Vec<PathBuf> {
    let Some(folder) = txt_path.parent() else {
        return Vec::new();
    };
    let Some(content) = parser::read_text_smart(txt_path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for raw in content.lines() {
        let line = raw.trim();
        let Some(rest) = line.strip_prefix('#') else {
            continue;
        };
        let Some((k, v)) = rest.split_once(':') else {
            continue;
        };
        let key = k.trim().to_ascii_uppercase();
        if !matches!(
            key.as_str(),
            "MP3" | "AUDIO" | "VIDEO" | "COVER" | "BACKGROUND" | "VOCALS" | "INSTRUMENTAL"
        ) {
            continue;
        }
        let name = v.trim();
        if name.is_empty() {
            continue;
        }
        let p = folder.join(name);
        if p.is_file() {
            out.push(p);
        }
    }
    out
}

fn copy_size(song: &Song, shared_folder: bool) -> u64 {
    let txt = Path::new(&song.txt_path);
    if !shared_folder {
        if let Some(folder) = txt.parent() {
            return dir_size(folder);
        }
    }
    let mut total = file_size(txt);
    for media in header_media_files(txt) {
        total += file_size(&media);
    }
    total
}

fn recommend_index(copies: &[crate::models::DuplicateCopy]) -> usize {
    copies
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| {
            a.has_voice_off
                .cmp(&b.has_voice_off)
                .then_with(|| a.is_video.cmp(&b.is_video))
                .then_with(|| a.size_bytes.cmp(&b.size_bytes))
                .then_with(|| a.mtime_secs.cmp(&b.mtime_secs))
        })
        .map(|(i, _)| i)
        .unwrap_or(0)
}

pub fn find_duplicates(songs: &[Song]) -> Vec<crate::models::DuplicateGroup> {
    let n = songs.len();
    if n == 0 {
        return Vec::new();
    }

    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    fn unite(parent: &mut [usize], a: usize, b: usize) {
        let pa = find(parent, a);
        let pb = find(parent, b);
        if pa != pb {
            parent[pb] = pa;
        }
    }

    let folders: Vec<String> = songs
        .iter()
        .map(|s| {
            Path::new(&s.txt_path)
                .parent()
                .map(|p| p.to_string_lossy().to_lowercase())
                .unwrap_or_default()
        })
        .collect();
    let folder_names: Vec<String> = songs
        .iter()
        .map(|s| {
            Path::new(&s.txt_path)
                .parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        })
        .collect();
    let folder_keys: Vec<String> = folder_names.iter().map(|n| folder_key(n)).collect();
    let title_keys: Vec<String> = songs
        .iter()
        .map(|s| {
            format!(
                "{}|{}",
                parser::normalize_search(&s.artist),
                parser::normalize_search(&s.title)
            )
        })
        .collect();

    let mut by_folder: HashMap<String, Vec<usize>> = HashMap::new();
    let mut by_folder_key: HashMap<String, Vec<usize>> = HashMap::new();
    let mut by_title: HashMap<String, Vec<usize>> = HashMap::new();
    for i in 0..n {
        if !folders[i].is_empty() {
            by_folder.entry(folders[i].clone()).or_default().push(i);
        }
        if folder_keys[i].len() >= 8 {
            by_folder_key.entry(folder_keys[i].clone()).or_default().push(i);
        }
        let title_len = parser::normalize_search(&songs[i].title).len();
        if title_len >= 4 {
            by_title.entry(title_keys[i].clone()).or_default().push(i);
        }
    }

    for idxs in by_folder.values() {
        for pair in idxs.windows(2) {
            unite(&mut parent, pair[0], pair[1]);
        }
    }
    for idxs in by_folder_key.values() {
        for pair in idxs.windows(2) {
            unite(&mut parent, pair[0], pair[1]);
        }
    }
    for idxs in by_title.values() {
        for i in 0..idxs.len() {
            for j in (i + 1)..idxs.len() {
                let a = idxs[i];
                let b = idxs[j];
                if folders[a] == folders[b] || folders_similar(&folder_keys[a], &folder_keys[b]) {
                    unite(&mut parent, a, b);
                }
            }
        }
    }

    let mut groups_map: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..n {
        let root = find(&mut parent, i);
        groups_map.entry(root).or_default().push(i);
    }

    let mut groups = Vec::new();
    for idxs in groups_map.into_values() {
        if idxs.len() < 2 {
            continue;
        }
        let same_folder = idxs.windows(2).all(|w| folders[w[0]] == folders[w[1]]);
        let same_folder_key = idxs
            .windows(2)
            .all(|w| !folder_keys[w[0]].is_empty() && folder_keys[w[0]] == folder_keys[w[1]]);
        let reason = if same_folder {
            "Varios archivos de canción en la misma carpeta"
        } else if same_folder_key {
            "Carpetas con el mismo nombre"
        } else {
            "Mismo artista y título"
        };

        let mut copies: Vec<crate::models::DuplicateCopy> = idxs
            .iter()
            .map(|&i| {
                let song = &songs[i];
                let folder = Path::new(&song.txt_path)
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_default();
                let shared = txt_count_in_dir(&folder) > 1;
                let audio_src = if !song.audio.is_empty() {
                    song.audio.as_str()
                } else {
                    song.media.as_str()
                };
                crate::models::DuplicateCopy {
                    txt_path: song.txt_path.clone(),
                    folder: folder.to_string_lossy().to_string(),
                    folder_name: folder
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    txt_name: Path::new(&song.txt_path)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    audio_name: Path::new(audio_src)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    artist: song.artist.clone(),
                    title: song.title.clone(),
                    year: song.year.clone(),
                    bpm: song.bpm,
                    size_bytes: copy_size(song, shared),
                    has_voice_off: song.has_voice_off,
                    is_video: song.is_video,
                    mtime_secs: song.mtime_secs,
                    shared_folder: shared,
                    recommended: false,
                }
            })
            .collect();

        copies.sort_by(|a, b| {
            b.recommended
                .cmp(&a.recommended)
                .then_with(|| b.size_bytes.cmp(&a.size_bytes))
        });
        let rec = recommend_index(&copies);
        if let Some(c) = copies.get_mut(rec) {
            c.recommended = true;
        }
        copies.sort_by(|a, b| b.recommended.cmp(&a.recommended).then_with(|| b.size_bytes.cmp(&a.size_bytes)));

        let keep_size = copies.iter().find(|c| c.recommended).map(|c| c.size_bytes).unwrap_or(0);
        let total: u64 = copies.iter().map(|c| c.size_bytes).sum();
        let first = &songs[idxs[0]];
        groups.push(crate::models::DuplicateGroup {
            key: format!("{}|{}", first.artist, first.title),
            label: format!("{} — {}", first.artist, first.title),
            reason: reason.to_string(),
            copies,
            reclaimable_bytes: total.saturating_sub(keep_size),
        });
    }

    groups.sort_by(|a, b| {
        b.reclaimable_bytes
            .cmp(&a.reclaimable_bytes)
            .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
    });
    groups
}

fn unique_retire_slot(name: &str) -> Result<PathBuf, String> {
    let root = paths::base_dir().join("_copias_retiradas");
    fs::create_dir_all(&root).map_err(|e| format!("No se pudo preparar la carpeta de recuperación: {e}"))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let safe: String = name
        .chars()
        .map(|c| if r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .collect();
    let mut dest = root.join(format!("{stamp}_{safe}"));
    let mut n = 1;
    while dest.exists() {
        dest = root.join(format!("{stamp}_{n}_{safe}"));
        n += 1;
    }
    Ok(dest)
}

fn is_inside_root(root: &Path, path: &Path) -> bool {
    let Ok(root) = root.canonicalize() else {
        return false;
    };
    let Ok(path) = path.canonicalize() else {
        return false;
    };
    path.starts_with(&root)
}

pub fn delete_song_copy(songs_root: &Path, txt_path: &str) -> Result<crate::models::DeleteSongResult, String> {
    let txt = PathBuf::from(txt_path);
    if !txt.is_file() {
        return Err("La canción ya no está en disco.".into());
    }
    if !is_inside_root(songs_root, &txt) {
        return Err("La ruta no pertenece a la carpeta de canciones.".into());
    }
    let folder = txt
        .parent()
        .ok_or_else(|| "No se pudo resolver la carpeta de la canción.".to_string())?
        .to_path_buf();
    if !is_inside_root(songs_root, &folder) {
        return Err("La carpeta no pertenece a la biblioteca.".into());
    }

    let root_canon = songs_root.canonicalize().map_err(|e| e.to_string())?;
    let folder_canon = folder.canonicalize().map_err(|e| e.to_string())?;
    let remaining_txt = txt_count_in_dir(&folder).saturating_sub(1);
    let delete_whole_folder = remaining_txt == 0 && folder_canon != root_canon;

    let freed = if delete_whole_folder {
        dir_size(&folder)
    } else {
        let mut size = file_size(&txt);
        let keep: Vec<PathBuf> = fs::read_dir(&folder)
            .ok()
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.extension()
                            .and_then(|x| x.to_str())
                            .map(|x| x.eq_ignore_ascii_case("txt"))
                            .unwrap_or(false)
                            && p != &txt
                    })
                    .flat_map(|p| header_media_files(&p))
                    .collect()
            })
            .unwrap_or_default();
        for media in header_media_files(&txt) {
            if !keep.iter().any(|k| k == &media) {
                size += file_size(&media);
            }
        }
        size
    };

    let slot_name = folder
        .strip_prefix(songs_root)
        .unwrap_or(&folder)
        .to_string_lossy()
        .replace(['\\', '/'], "__");
    let slot = unique_retire_slot(if slot_name.is_empty() { "copia" } else { &slot_name })?;

    if delete_whole_folder {
        fs::rename(&folder, &slot).map_err(|e| format!("No se pudo retirar la carpeta: {e}"))?;
    } else {
        fs::create_dir_all(&slot).map_err(|e| format!("No se pudo crear la carpeta de recuperación: {e}"))?;
        let keep: Vec<PathBuf> = fs::read_dir(&folder)
            .ok()
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.extension()
                            .and_then(|x| x.to_str())
                            .map(|x| x.eq_ignore_ascii_case("txt"))
                            .unwrap_or(false)
                            && p != &txt
                    })
                    .flat_map(|p| header_media_files(&p))
                    .collect()
            })
            .unwrap_or_default();
        for media in header_media_files(&txt) {
            if !keep.iter().any(|k| k == &media) {
                let dest = slot.join(media.file_name().unwrap_or_default());
                fs::rename(&media, &dest).map_err(|e| format!("No se pudo retirar un archivo de la copia: {e}"))?;
            }
        }
        let dest_txt = slot.join(txt.file_name().unwrap_or_default());
        fs::rename(&txt, &dest_txt).map_err(|e| format!("No se pudo retirar el archivo: {e}"))?;
    }

    delete_cache();
    Ok(crate::models::DeleteSongResult {
        freed_bytes: freed,
        deleted_path: if delete_whole_folder {
            folder.to_string_lossy().to_string()
        } else {
            txt.to_string_lossy().to_string()
        },
    })
}

pub fn delete_song_forever(songs_root: &Path, txt_path: &str) -> Result<crate::models::DeleteSongResult, String> {
    let txt = PathBuf::from(txt_path);
    if !txt.is_file() {
        return Err("La canción ya no está en disco.".into());
    }
    if !is_inside_root(songs_root, &txt) {
        return Err("La ruta no pertenece a la carpeta de canciones.".into());
    }
    let folder = txt
        .parent()
        .ok_or_else(|| "No se pudo resolver la carpeta de la canción.".to_string())?
        .to_path_buf();
    if !is_inside_root(songs_root, &folder) {
        return Err("La carpeta no pertenece a la biblioteca.".into());
    }

    let root_canon = songs_root.canonicalize().map_err(|e| e.to_string())?;
    let folder_canon = folder.canonicalize().map_err(|e| e.to_string())?;
    let remaining_txt = txt_count_in_dir(&folder).saturating_sub(1);
    let delete_whole_folder = remaining_txt == 0 && folder_canon != root_canon;

    let freed = if delete_whole_folder {
        dir_size(&folder)
    } else {
        let mut size = file_size(&txt);
        let keep: Vec<PathBuf> = fs::read_dir(&folder)
            .ok()
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.extension()
                            .and_then(|x| x.to_str())
                            .map(|x| x.eq_ignore_ascii_case("txt"))
                            .unwrap_or(false)
                            && p != &txt
                    })
                    .flat_map(|p| header_media_files(&p))
                    .collect()
            })
            .unwrap_or_default();
        for media in header_media_files(&txt) {
            if !keep.iter().any(|k| k == &media) {
                size += file_size(&media);
            }
        }
        size
    };

    if delete_whole_folder {
        fs::remove_dir_all(&folder).map_err(|e| format!("No se pudo eliminar la carpeta: {e}"))?;
    } else {
        let keep: Vec<PathBuf> = fs::read_dir(&folder)
            .ok()
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.extension()
                            .and_then(|x| x.to_str())
                            .map(|x| x.eq_ignore_ascii_case("txt"))
                            .unwrap_or(false)
                            && p != &txt
                    })
                    .flat_map(|p| header_media_files(&p))
                    .collect()
            })
            .unwrap_or_default();
        for media in header_media_files(&txt) {
            if !keep.iter().any(|k| k == &media) && media.is_file() {
                fs::remove_file(&media).map_err(|e| format!("No se pudo eliminar un archivo de la canción: {e}"))?;
            }
        }
        fs::remove_file(&txt).map_err(|e| format!("No se pudo eliminar la canción: {e}"))?;
    }

    delete_cache();
    Ok(crate::models::DeleteSongResult {
        freed_bytes: freed,
        deleted_path: if delete_whole_folder {
            folder.to_string_lossy().to_string()
        } else {
            txt.to_string_lossy().to_string()
        },
    })
}

fn cover_used_by_other_txt(folder: &Path, txt: &Path, cover: &Path) -> bool {
    let Ok(entries) = fs::read_dir(folder) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_txt = path
            .extension()
            .and_then(|x| x.to_str())
            .map(|x| x.eq_ignore_ascii_case("txt"))
            .unwrap_or(false);
        if !is_txt || path == txt {
            continue;
        }
        if header_media_files(&path).iter().any(|media| media == cover) {
            return true;
        }
        if let Some(other) = parser::parse_song_header(&path, 0, 0) {
            if !other.cover.is_empty() && Path::new(&other.cover) == cover {
                return true;
            }
        }
    }
    false
}

fn write_cover_tag(txt_path: &Path, cover_name: &str) -> Result<(), String> {
    let bytes = fs::read(txt_path).map_err(|e| format!("No se pudo leer la canción: {e}"))?;
    let had_bom = bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF;
    let utf8_body = if had_bom { &bytes[3..] } else { &bytes[..] };
    let (text, utf8) = if let Ok(s) = std::str::from_utf8(utf8_body) {
        (s.to_string(), true)
    } else {
        let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(&bytes);
        (cow.into_owned(), false)
    };
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut replaced = false;
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|line| {
            let raw = line.strip_suffix('\r').unwrap_or(line);
            let trimmed = raw.trim_start();
            if let Some(rest) = trimmed.strip_prefix('#') {
                if let Some((key, _)) = rest.split_once(':') {
                    if key.trim().eq_ignore_ascii_case("COVER") {
                        replaced = true;
                        return format!("#COVER:{cover_name}");
                    }
                }
            }
            raw.to_string()
        })
        .collect();
    if text.ends_with('\n') {
        if lines.last().map(|l| l.is_empty()).unwrap_or(false) {
            lines.pop();
        }
    }
    if !replaced {
        let insert_at = lines
            .iter()
            .position(|line| !line.trim_start().starts_with('#') && !line.trim().is_empty())
            .unwrap_or(lines.len());
        lines.insert(insert_at, format!("#COVER:{cover_name}"));
    }
    let mut out = lines.join(newline);
    if text.ends_with('\n') || text.ends_with("\r\n") {
        out.push_str(newline);
    }
    if utf8 {
        let mut data = Vec::new();
        if had_bom {
            data.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        data.extend_from_slice(out.as_bytes());
        fs::write(txt_path, data).map_err(|e| format!("No se pudo guardar la carátula en la canción: {e}"))?;
    } else {
        let (encoded, _, _) = encoding_rs::WINDOWS_1252.encode(&out);
        fs::write(txt_path, encoded.as_ref()).map_err(|e| format!("No se pudo guardar la carátula en la canción: {e}"))?;
    }
    Ok(())
}

pub fn update_song_cover(songs_root: &Path, txt_path: &str, image_path: &str) -> Result<Song, String> {
    let txt = PathBuf::from(txt_path);
    let image = PathBuf::from(image_path);
    if !txt.is_file() {
        return Err("La canción ya no está en disco.".into());
    }
    if !image.is_file() {
        return Err("No se encontró la imagen elegida.".into());
    }
    if !is_inside_root(songs_root, &txt) {
        return Err("La ruta no pertenece a la carpeta de canciones.".into());
    }
    let ext = image
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif" | "jpe") {
        return Err("Elige una imagen JPG, PNG, WEBP, BMP o GIF.".into());
    }

    let folder = txt
        .parent()
        .ok_or_else(|| "No se pudo resolver la carpeta de la canción.".to_string())?
        .to_path_buf();
    let current = parser::parse_song_header(&txt, 0, 0).ok_or_else(|| "No se pudo leer la canción.".to_string())?;
    let current_cover = PathBuf::from(&current.cover);
    let reuse_current = !current.cover.is_empty()
        && current_cover.is_file()
        && current_cover.parent() == Some(folder.as_path())
        && !cover_used_by_other_txt(&folder, &txt, &current_cover);

    let dest_name = if reuse_current {
        current_cover
            .file_stem()
            .map(|s| format!("{}.jpg", s.to_string_lossy()))
            .unwrap_or_else(|| "cover.jpg".into())
    } else {
        let stem = txt
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "cover".into());
        format!("{stem} [CO].jpg")
    };
    let dest = folder.join(&dest_name);

    let img = image::open(&image).map_err(|e| format!("No se pudo abrir la imagen: {e}"))?;
    let rgb = image::DynamicImage::ImageRgb8(img.to_rgb8());
    let tmp = folder.join(format!("{dest_name}.tmp"));
    rgb.save_with_format(&tmp, image::ImageFormat::Jpeg)
        .map_err(|e| format!("No se pudo guardar la carátula: {e}"))?;
    if dest.exists() {
        fs::remove_file(&dest).map_err(|e| format!("No se pudo reemplazar la carátula anterior: {e}"))?;
    }
    fs::rename(&tmp, &dest).map_err(|e| format!("No se pudo dejar la carátula en la carpeta: {e}"))?;

    if reuse_current && current_cover != dest && current_cover.is_file() {
        let _ = fs::remove_file(&current_cover);
        let old_thumb = thumb_cache_path(&current.cover, songs_root);
        let _ = fs::remove_file(old_thumb);
    }

    write_cover_tag(&txt, &dest_name)?;
    let new_cover = dest.to_string_lossy().to_string();
    let thumb = thumb_cache_path(&new_cover, songs_root);
    let _ = fs::remove_file(&thumb);
    let _ = ensure_thumb(&new_cover, songs_root);

    let mtime = store::path_mtime_secs(&txt);
    let added = store::path_added_secs(&txt);
    let mut song = parser::parse_song_header(&txt, mtime, added).ok_or_else(|| "La carátula se guardó, pero no se pudo releer la canción.".to_string())?;
    song.thumb_path = resolve_thumb_or_cover(&song.cover, songs_root);
    delete_cache();
    Ok(song)
}
