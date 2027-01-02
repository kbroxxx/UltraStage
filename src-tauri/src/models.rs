use std::collections::HashMap;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SongStats {
    pub plays: u32,
    pub last_played: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Song {
    pub txt_path: String,
    pub rel_key: String,
    pub artist: String,
    pub title: String,
    pub genre: String,
    pub year: String,
    pub language: String,
    pub media: String,
    #[serde(default)]
    pub audio: String,
    pub cover: String,
    pub thumb_path: String,
    pub vocals: String,
    pub instrumental: String,
    pub is_video: bool,
    pub has_voice_off: bool,
    pub bpm: f64,
    pub gap: f64,
    pub video_gap: f64,
    pub start_tag: f64,
    pub end_tag: f64,
    pub preview_start: f64,
    pub search_text: String,
    pub is_youtube: bool,
    pub youtube_url: String,
    pub duration_label: String,
    pub mtime_secs: u64,
    #[serde(default)]
    pub added_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub beat: f64,
    pub duration: f64,
    pub text: String,
    pub start_sec: f64,
    pub end_sec: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Phrase {
    pub player: u8,
    pub start_sec: f64,
    pub end_sec: f64,
    pub full_text: String,
    pub notes: Vec<Note>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ParsedLyrics {
    pub phrases: Vec<Phrase>,
    pub is_duet: bool,
}

fn default_lyric_bg_alpha() -> i32 {
    62
}

fn default_sort_by() -> String {
    "artist_asc".to_string()
}

fn default_look() -> String {
    "cristal".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub volume: i32,
    pub preview_volume: i32,
    pub pitch: i32,
    pub vocals_volume: i32,
    pub instrumental_volume: i32,
    pub karaoke_font_size: f32,
    #[serde(default = "default_lyric_bg_alpha")]
    pub lyric_bg_alpha: i32,
    pub lyric_offset_ms: i32,
    pub card_size: i32,
    pub fullscreen: bool,
    pub youtube_auto_karaoke: bool,
    pub text_color: String,
    pub sung_color: String,
    pub p2_sung_color: String,
    #[serde(default = "default_sort_by")]
    pub sort_by: String,
    #[serde(default = "default_look")]
    pub look: String,
    #[serde(default = "default_look")]
    pub color: String,
    #[serde(default = "default_look")]
    pub background: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            volume: 75,
            preview_volume: 52,
            pitch: 0,
            vocals_volume: 100,
            instrumental_volume: 100,
            karaoke_font_size: 32.0,
            lyric_bg_alpha: 62,
            lyric_offset_ms: 0,
            card_size: 158,
            fullscreen: false,
            youtube_auto_karaoke: true,
            text_color: "#FAFAFF".to_string(),
            sung_color: "#A573FF".to_string(),
            p2_sung_color: "#58D6BE".to_string(),
            sort_by: default_sort_by(),
            look: default_look(),
            color: default_look(),
            background: default_look(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YouTubeResult {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub duration_label: String,
    pub url: String,
    pub thumbnail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPayload {
    pub songs: Vec<Song>,
    pub favorites: Vec<String>,
    pub play_stats: HashMap<String, SongStats>,
    pub songs_root: String,
    pub has_mpv: bool,
    pub has_yt_dlp: bool,
    pub load_ms: u64,
    pub settings: AppSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateCopy {
    pub txt_path: String,
    pub folder: String,
    pub folder_name: String,
    pub txt_name: String,
    pub audio_name: String,
    pub artist: String,
    pub title: String,
    pub year: String,
    pub bpm: f64,
    pub size_bytes: u64,
    pub has_voice_off: bool,
    pub is_video: bool,
    pub mtime_secs: u64,
    pub shared_folder: bool,
    pub recommended: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    pub key: String,
    pub label: String,
    pub reason: String,
    pub copies: Vec<DuplicateCopy>,
    pub reclaimable_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteSongResult {
    pub freed_bytes: u64,
    pub deleted_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackSnapshot {
    pub playing: bool,
    pub paused: bool,
    pub current_time: f64,
    pub duration: f64,
    pub playable_offset: f64,
    pub voice_off_mode: bool,
    pub loop_mode: bool,
    pub has_loop_video: bool,
    pub is_youtube: bool,
    pub song_title: String,
    pub song_artist: String,
    pub finished: bool,
}
