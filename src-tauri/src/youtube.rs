use std::fs;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use crate::models::YouTubeResult;
use crate::paths;

const CREATE_NO_WINDOW: u32 = 0x08000000;

pub fn is_youtube_url(input: &str) -> bool {
    let lower = input.trim().to_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

pub fn build_query(raw: &str, auto_karaoke: bool) -> String {
    let trimmed = raw.trim();
    if is_youtube_url(trimmed) || !auto_karaoke {
        return trimmed.to_string();
    }
    if trimmed.to_lowercase().contains("karaoke") {
        trimmed.to_string()
    } else {
        format!("{} karaoke", trimmed)
    }
}

pub fn search_youtube(query: &str, auto_karaoke: bool) -> Result<Vec<YouTubeResult>, String> {
    let ytdlp = paths::find_tool("yt-dlp.exe")
        .ok_or_else(|| "No se encontró yt-dlp.exe. Pulsa «Descargar yt-dlp» para instalarlo automáticamente.".to_string())?;

    let target = if is_youtube_url(query) {
        query.trim().to_string()
    } else {
        format!("ytsearch12:{}", build_query(query, auto_karaoke))
    };

    let output = Command::new(&ytdlp)
        .args([
            "--flat-playlist",
            "--dump-json",
            "--no-warnings",
            "--ignore-errors",
            "--encoding",
            "utf-8",
            &target,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Error ejecutando yt-dlp: {}", e))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut results = Vec::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('{') {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };
        let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("").to_string();
        if id.is_empty() || title.is_empty() {
            continue;
        }
        let channel = v
            .get("channel")
            .or_else(|| v.get("uploader"))
            .and_then(|x| x.as_str())
            .unwrap_or("YouTube")
            .to_string();
        let dur_sec = v.get("duration").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let duration_label = if dur_sec > 0.0 {
            let total = dur_sec as u64;
            format!("{}:{:02}", total / 60, total % 60)
        } else {
            String::new()
        };
        let url = v
            .get("webpage_url")
            .or_else(|| v.get("url"))
            .and_then(|x| x.as_str())
            .map(|s| {
                if s.starts_with("http") {
                    s.to_string()
                } else {
                    format!("https://www.youtube.com/watch?v={}", id)
                }
            })
            .unwrap_or_else(|| format!("https://www.youtube.com/watch?v={}", id));

        let thumbnail = format!("https://i.ytimg.com/vi/{}/mqdefault.jpg", id);

        results.push(YouTubeResult {
            id,
            title,
            channel,
            duration_label,
            url,
            thumbnail,
        });
    }

    Ok(results)
}

pub fn download_yt_dlp() -> Result<PathBuf, String> {
    let dest = paths::base_dir().join("yt-dlp.exe");
    let url = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
    let resp = reqwest::blocking::get(url).map_err(|e| format!("Error descargando yt-dlp: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {} al descargar yt-dlp.exe", resp.status()));
    }
    let bytes = resp.bytes().map_err(|e| format!("Error leyendo respuesta: {}", e))?;
    let tmp = dest.with_extension("exe.tmp");
    fs::write(&tmp, &bytes).map_err(|e| format!("Error guardando yt-dlp.exe: {}", e))?;
    fs::rename(&tmp, &dest).map_err(|e| format!("Error instalando yt-dlp.exe: {}", e))?;
    Ok(dest)
}
