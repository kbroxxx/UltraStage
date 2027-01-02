export interface SongStats {
  plays: number;
  lastPlayed: number;
}

export type SortMode =
  | "artist_asc"
  | "artist_desc"
  | "title_asc"
  | "added_desc"
  | "most_played"
  | "recent_played"
  | "year_desc"
  | "year_asc"
  | "genre_asc"
  | "favorites_first";

export interface Song {
  txtPath: string;
  relKey: string;
  artist: string;
  title: string;
  genre: string;
  year: string;
  language: string;
  media: string;
  audio: string;
  cover: string;
  thumbPath: string;
  vocals: string;
  instrumental: string;
  isVideo: boolean;
  hasVoiceOff: boolean;
  bpm: number;
  gap: number;
  videoGap: number;
  startTag: number;
  endTag: number;
  previewStart: number;
  searchText: string;
  isYoutube: boolean;
  youtubeUrl: string;
  durationLabel: string;
  mtimeSecs: number;
  addedSecs: number;
}

export interface Note {
  beat: number;
  duration: number;
  text: string;
  startSec: number;
  endSec: number;
}

export interface Phrase {
  player: number;
  startSec: number;
  endSec: number;
  fullText: string;
  notes: Note[];
}

export interface ParsedLyrics {
  phrases: Phrase[];
  isDuet: boolean;
}

export interface AppSettings {
  volume: number;
  previewVolume: number;
  pitch: number;
  vocalsVolume: number;
  instrumentalVolume: number;
  karaokeFontSize: number;
  lyricBgAlpha: number;
  lyricOffsetMs: number;
  cardSize: number;
  fullscreen: boolean;
  youtubeAutoKaraoke: boolean;
  textColor: string;
  sungColor: string;
  p2SungColor: string;
  sortBy: SortMode;
  look: string;
  color: string;
  background: string;
}

export interface YouTubeResult {
  id: string;
  title: string;
  channel: string;
  durationLabel: string;
  url: string;
  thumbnail: string;
}

export interface DuplicateCopy {
  txtPath: string;
  folder: string;
  folderName: string;
  txtName: string;
  audioName: string;
  artist: string;
  title: string;
  year: string;
  bpm: number;
  sizeBytes: number;
  hasVoiceOff: boolean;
  isVideo: boolean;
  mtimeSecs: number;
  sharedFolder: boolean;
  recommended: boolean;
}

export interface DuplicateGroup {
  key: string;
  label: string;
  reason: string;
  copies: DuplicateCopy[];
  reclaimableBytes: number;
}

export interface DeleteSongResult {
  freedBytes: number;
  deletedPath: string;
}

export interface LibraryPayload {
  songs: Song[];
  favorites: string[];
  playStats: Record<string, SongStats>;
  songsRoot: string;
  hasMpv: boolean;
  hasYtDlp: boolean;
  loadMs: number;
  settings: AppSettings;
}

export interface PlaybackSnapshot {
  playing: boolean;
  paused: boolean;
  currentTime: number;
  duration: number;
  playableOffset: number;
  voiceOffMode: boolean;
  loopMode: boolean;
  hasLoopVideo: boolean;
  isYoutube: boolean;
  songTitle: string;
  songArtist: string;
  finished: boolean;
}

export function coverUrl(filePath: string, rev?: string | number): string {
  if (!filePath) return "";
  if (filePath.startsWith("http://") || filePath.startsWith("https://")) return filePath;
  const base = `http://cover.localhost/${encodeURIComponent(filePath)}`;
  return rev ? `${base}?v=${encodeURIComponent(String(rev))}` : base;
}

export function formatTime(sec: number): string {
  if (!Number.isFinite(sec) || sec < 0) return "00:00";
  const total = Math.floor(sec);
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

export function normalizeQuery(text: string): string {
  return text
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .trim();
}

export function normalizeFavPath(path: string): string {
  return path.replace(/\\/g, "/").toLowerCase();
}

export function getArtistKey(artist: string): string {
  const clean = (artist || "Desconocido").trim();
  return clean.length > 0 ? clean : "Desconocido";
}

export function makeYouTubeSong(item: YouTubeResult): Song {
  return {
    txtPath: `YT::${item.id}`,
    relKey: `YT::${item.id}`,
    artist: item.channel || "YouTube",
    title: item.title,
    genre: "YouTube Karaoke",
    year: "",
    language: "",
    media: item.url,
    audio: "",
    cover: item.thumbnail,
    thumbPath: item.thumbnail,
    vocals: "",
    instrumental: "",
    isVideo: true,
    hasVoiceOff: false,
    bpm: 0,
    gap: 0,
    videoGap: 0,
    startTag: 0,
    endTag: 0,
    previewStart: 0,
    searchText: normalizeQuery(`${item.channel} ${item.title}`),
    isYoutube: true,
    youtubeUrl: item.url,
    durationLabel: item.durationLabel,
    mtimeSecs: 0,
    addedSecs: 0,
  };
}
