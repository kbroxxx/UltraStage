use std::fs;
use std::path::{Path, PathBuf};

/// Directorio base portable: prioriza la carpeta del ejecutable si contiene `songs/` o `mpv.exe`,
/// y en desarrollo busca hacia arriba en el repo.
pub fn base_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("songs").is_dir() || dir.join("mpv.exe").is_file() {
                return dir.to_path_buf();
            }
            // En desarrollo: ultrastar-tauri/src-tauri/target/debug -> subir hasta la raíz del repo
            let mut cur = dir.to_path_buf();
            for _ in 0..6 {
                if cur.join("songs").is_dir() || cur.join("mpv.exe").is_file() {
                    return cur;
                }
                if !cur.pop() {
                    break;
                }
            }
            return dir.to_path_buf();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn find_tool(name: &str) -> Option<PathBuf> {
    let base = base_dir();
    let candidates = [
        base.join(name),
        base.join("tools").join(name),
        base.join("bin").join(name),
    ];
    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    // Buscar en PATH
    if let Ok(path_var) = std::env::var("PATH") {
        for part in path_var.split(';') {
            let p = PathBuf::from(part.trim()).join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

pub fn find_songs_root() -> PathBuf {
    let base = base_dir();
    let local_songs = base.join("songs");
    if local_songs.is_dir() {
        return local_songs;
    }
    let path_file = base.join("library-path.txt");
    if let Ok(text) = fs::read_to_string(&path_file) {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_dir() {
                return p;
            }
        }
    }
    local_songs
}

pub fn save_songs_root(root: &Path) {
    let base = base_dir();
    let _ = fs::write(base.join("library-path.txt"), root.to_string_lossy().as_bytes());
}

pub fn cover_cache_dir() -> PathBuf {
    let dir = base_dir().join("cover_cache");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn cache_file() -> PathBuf {
    base_dir().join("ultrastage-cache.json")
}

pub fn favorites_file() -> PathBuf {
    base_dir().join("favorites.txt")
}

pub fn settings_file() -> PathBuf {
    base_dir().join("settings.txt")
}

pub fn play_stats_file() -> PathBuf {
    base_dir().join("play_stats.json")
}

pub fn find_loop_video() -> Option<PathBuf> {
    let base = base_dir();
    for name in [
        "loop.mp4",
        "background.mp4",
        "bg.mp4",
        "videos\\loop.mp4",
        "video\\loop.mp4",
    ] {
        let p = base.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Convierte una ruta absoluta dentro de `base_dir()` en formato relativo `./songs/...`
/// compatible con UltraStar v4.
pub fn to_portable_key(abs_path: &Path) -> String {
    let base = base_dir();
    if let Ok(rel) = abs_path.strip_prefix(&base) {
        let s = rel.to_string_lossy().replace('\\', "/");
        return format!("./{}", s.trim_start_matches('/'));
    }
    abs_path.to_string_lossy().to_string()
}

/// Normaliza una clave de favorito para comparar sin distinguir mayúsculas ni separadores.
pub fn normalize_fav_key(key: &str) -> String {
    let base = base_dir();
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    // Si es relativa ./songs/..., resolver contra base_dir
    let cleaned = trimmed.replace('\\', "/");
    if cleaned.starts_with("./") || cleaned.starts_with("../") {
        let candidate = base.join(cleaned.trim_start_matches("./"));
        return candidate.to_string_lossy().replace('\\', "/").to_lowercase();
    }
    // Si apunta a otro disco pero existe copia local en ./songs/...
    if let Some(pos) = cleaned.to_lowercase().find("/songs/") {
        let suffix = &cleaned[pos + 1..];
        let local = base.join(suffix);
        if local.is_file() {
            return local.to_string_lossy().replace('\\', "/").to_lowercase();
        }
    }
    cleaned.to_lowercase()
}
