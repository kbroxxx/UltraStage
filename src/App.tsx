import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  AppSettings,
  LibraryPayload,
  Song,
  SongStats,
  SortMode,
  YouTubeResult,
  coverUrl,
  getArtistKey,
  makeYouTubeSong,
  normalizeFavPath,
  normalizeQuery,
} from "./types";

const SORT_OPTIONS: { value: SortMode; label: string }[] = [
  { value: "artist_asc", label: "↕ Artista (A → Z)" },
  { value: "artist_desc", label: "↕ Artista (Z → A)" },
  { value: "title_asc", label: "↕ Título (A → Z)" },
  { value: "added_desc", label: "✨ Últimas agregadas" },
  { value: "most_played", label: "🔥 Más cantadas" },
  { value: "recent_played", label: "🕒 Últimas cantadas" },
  { value: "year_desc", label: "📅 Año (más nuevas)" },
  { value: "year_asc", label: "📅 Año (clásicas)" },
  { value: "genre_asc", label: "🎵 Género (A → Z)" },
  { value: "favorites_first", label: "★ Favoritas primero" },
];

function parseYearNum(y: string): number {
  const m = (y || "").match(/\d{4}/);
  return m ? Number(m[0]) : 0;
}

const LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ".split("");

const DEFAULT_SETTINGS: AppSettings = {
  volume: 75,
  previewVolume: 52,
  pitch: 0,
  vocalsVolume: 100,
  instrumentalVolume: 100,
  karaokeFontSize: 32,
  lyricBgAlpha: 62,
  lyricOffsetMs: 0,
  cardSize: 158,
  fullscreen: false,
  youtubeAutoKaraoke: true,
  textColor: "#FAFAFF",
  sungColor: "#A573FF",
  p2SungColor: "#58D6BE",
  sortBy: "artist_asc",
};

interface GridItem {
  key: string;
  artist: string;
  title: string;
  thumb: string;
  hasVoiceOff: boolean;
  plays?: number;
  isArtistGroup?: boolean;
  isBackItem?: boolean;
  song?: Song;
}

export default function App() {
  const [songs, setSongs] = useState<Song[]>([]);
  const [favorites, setFavorites] = useState<Set<string>>(new Set());
  const [playStats, setPlayStats] = useState<Record<string, SongStats>>({});
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [queue, setQueue] = useState<Song[]>([]);
  const [loading, setLoading] = useState(true);
  const [statusHint, setStatusHint] = useState("Cargando tu biblioteca...");
  const [hasYtDlp, setHasYtDlp] = useState(false);

  // Filtros
  const [query, setQuery] = useState("");
  const [favOnly, setFavOnly] = useState(false);
  const [voiceOffOnly, setVoiceOffOnly] = useState(false);
  const [groupByArtist, setGroupByArtist] = useState(false);
  const [artistFilter, setArtistFilter] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);

  // UI overlays
  const [queueOpen, setQueueOpen] = useState(false);
  const [ytOpen, setYtOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [playerOpen, setPlayerOpen] = useState(false);
  const [toast, setToast] = useState("");
  const [mutedPreview, setMutedPreview] = useState(false);
  const volBeforeMuteRef = useRef(52);

  // YouTube modal
  const [ytQuery, setYtQuery] = useState("");
  const [ytResults, setYtResults] = useState<YouTubeResult[]>([]);
  const [ytBusy, setYtBusy] = useState(false);
  const [ytStatus, setYtStatus] = useState("");
  const [ytSelected, setYtSelected] = useState(0);

  // Virtualización del grid y rectángulo nativo del vídeo de vista previa
  const gridRef = useRef<HTMLDivElement>(null);
  const previewFrameRef = useRef<HTMLDivElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const [gridRect, setGridRect] = useState({ width: 920, height: 600 });
  const [scrollTop, setScrollTop] = useState(0);

  const previewTimerRef = useRef<number | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(""), 2100);
  }, []);

  const loadLibrary = useCallback(async (forceRescan = false) => {
    setLoading(true);
    try {
      const data = await invoke<LibraryPayload>("load_library", { forceRescan });
      setSongs(data.songs);
      setFavorites(new Set(data.favorites));
      setPlayStats(data.playStats || {});
      setSettings(data.settings);
      setHasYtDlp(data.hasYtDlp);
      setStatusHint(
        data.hasMpv
          ? `Biblioteca lista (${data.songs.length} canciones en ${data.loadMs} ms) · Doble clic o Enter para cantar · Ctrl+Y YouTube · F11 pantalla completa`
          : "Falta mpv.exe junto al programa para reproducir."
      );
    } catch (err) {
      setStatusHint(`Error cargando biblioteca: ${String(err)}`);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    loadLibrary(false);
    invoke<Song[]>("get_queue").then(setQueue).catch(() => {});

    const unlistenQ = listen<Song[]>("queue-updated", (e) => setQueue(e.payload));
    const unlistenS = listen<AppSettings>("settings-updated", (e) => setSettings(e.payload));
    const unlistenP = listen<number>("library-progress", (e) =>
      setStatusHint(`Escaneando biblioteca… ${e.payload} archivos revisados`)
    );
    const unlistenU = listen<Song[]>("library-updated", (e) => {
      setSongs(e.payload);
      showToast(`Biblioteca sincronizada (${e.payload.length} canciones)`);
    });
    const unlistenPS = listen("player-started", () => setPlayerOpen(true));
    const unlistenPE = listen("player-stopped", () => setPlayerOpen(false));
    const unlistenST = listen<Record<string, SongStats>>("stats-updated", (e) => setPlayStats(e.payload));
    return () => {
      unlistenQ.then((fn) => fn());
      unlistenS.then((fn) => fn());
      unlistenP.then((fn) => fn());
      unlistenU.then((fn) => fn());
      unlistenPS.then((fn) => fn());
      unlistenPE.then((fn) => fn());
      unlistenST.then((fn) => fn());
    };
  }, [loadLibrary, showToast]);

  // Medir el viewport del grid con ResizeObserver (píxeles enteros, sin bucle de scrollbar)
  useEffect(() => {
    const el = gridRef.current;
    if (!el) return;
    const ro = new ResizeObserver((entries) => {
      const cr = entries[0]?.contentRect;
      if (!cr) return;
      const w = Math.floor(cr.width);
      const h = Math.floor(cr.height);
      if (w < 50 || h < 50) return;
      setGridRect((prev) => (prev.width === w && prev.height === h ? prev : { width: w, height: h }));
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Volver arriba del grid al cambiar la búsqueda o filtros
  useEffect(() => {
    if (gridRef.current) gridRef.current.scrollTop = 0;
    setScrollTop(0);
    setSelectedIndex(0);
  }, [query, favOnly, voiceOffOnly, artistFilter, groupByArtist]);

  const isFav = useCallback(
    (song: Song) => {
      if (song.isYoutube) return false;
      const n1 = normalizeFavPath(song.txtPath);
      const n2 = normalizeFavPath(song.relKey);
      return favorites.has(n1) || favorites.has(n2);
    },
    [favorites]
  );

  const getStats = useCallback(
    (song: Song): SongStats => {
      if (song.isYoutube) return { plays: 0, lastPlayed: 0 };
      const s1 = playStats[normalizeFavPath(song.txtPath)];
      if (s1) return s1;
      const s2 = playStats[normalizeFavPath(song.relKey)];
      if (s2) return s2;
      return { plays: 0, lastPlayed: 0 };
    },
    [playStats]
  );

  const sortBy: SortMode = settings.sortBy || "artist_asc";

  // Filtrado + ordenación instantánea (< 3 ms en 4.132 canciones)
  const visibleSongs = useMemo(() => {
    const q = normalizeQuery(query);
    const af = normalizeQuery(artistFilter);
    const filtered = songs.filter((s) => {
      if (favOnly && !isFav(s)) return false;
      if (voiceOffOnly && !s.hasVoiceOff) return false;
      if (q && !s.searchText.includes(q)) return false;
      if (af && normalizeQuery(getArtistKey(s.artist)) !== af) return false;
      return true;
    });

    const cmpArtist = (a: Song, b: Song) =>
      (a.artist || "").localeCompare(b.artist || "", "es", { sensitivity: "base" }) ||
      (a.title || "").localeCompare(b.title || "", "es", { sensitivity: "base" });

    filtered.sort((a, b) => {
      switch (sortBy) {
        case "artist_desc":
          return -cmpArtist(a, b);
        case "title_asc":
          return (
            (a.title || "").localeCompare(b.title || "", "es", { sensitivity: "base" }) ||
            cmpArtist(a, b)
          );
        case "added_desc": {
          const da = a.addedSecs || a.mtimeSecs || 0;
          const db = b.addedSecs || b.mtimeSecs || 0;
          return db - da || cmpArtist(a, b);
        }
        case "most_played": {
          const sa = getStats(a);
          const sb = getStats(b);
          return sb.plays - sa.plays || sb.lastPlayed - sa.lastPlayed || cmpArtist(a, b);
        }
        case "recent_played": {
          const sa = getStats(a);
          const sb = getStats(b);
          return sb.lastPlayed - sa.lastPlayed || sb.plays - sa.plays || cmpArtist(a, b);
        }
        case "year_desc": {
          const ya = parseYearNum(a.year);
          const yb = parseYearNum(b.year);
          if (ya === 0 && yb === 0) return cmpArtist(a, b);
          if (ya === 0) return 1;
          if (yb === 0) return -1;
          return yb - ya || cmpArtist(a, b);
        }
        case "year_asc": {
          const ya = parseYearNum(a.year);
          const yb = parseYearNum(b.year);
          if (ya === 0 && yb === 0) return cmpArtist(a, b);
          if (ya === 0) return 1;
          if (yb === 0) return -1;
          return ya - yb || cmpArtist(a, b);
        }
        case "genre_asc": {
          const ga = (a.genre || "").trim();
          const gb = (b.genre || "").trim();
          if (!ga && !gb) return cmpArtist(a, b);
          if (!ga) return 1;
          if (!gb) return -1;
          return ga.localeCompare(gb, "es", { sensitivity: "base" }) || cmpArtist(a, b);
        }
        case "favorites_first": {
          const fa = isFav(a) ? 1 : 0;
          const fb = isFav(b) ? 1 : 0;
          return fb - fa || cmpArtist(a, b);
        }
        case "artist_asc":
        default:
          return cmpArtist(a, b);
      }
    });

    return filtered;
  }, [songs, query, favOnly, voiceOffOnly, artistFilter, isFav, sortBy, getStats]);

  const gridItems: GridItem[] = useMemo(() => {
    if (groupByArtist && !artistFilter) {
      const map = new Map<string, Song[]>();
      for (const s of visibleSongs) {
        const key = getArtistKey(s.artist);
        const list = map.get(key);
        if (list) list.push(s);
        else map.set(key, [s]);
      }
      return Array.from(map.entries())
        .map(([artist, list]) => {
          let totalPlays = 0;
          let maxLastPlayed = 0;
          let maxAdded = 0;
          for (const x of list) {
            const st = getStats(x);
            totalPlays += st.plays;
            if (st.lastPlayed > maxLastPlayed) maxLastPlayed = st.lastPlayed;
            const ad = x.addedSecs || x.mtimeSecs || 0;
            if (ad > maxAdded) maxAdded = ad;
          }
          return { artist, list, totalPlays, maxLastPlayed, maxAdded };
        })
        .sort((a, b) => {
          if (sortBy === "most_played") {
            return b.totalPlays - a.totalPlays || b.maxLastPlayed - a.maxLastPlayed || a.artist.localeCompare(b.artist, "es", { sensitivity: "base" });
          }
          if (sortBy === "recent_played") {
            return b.maxLastPlayed - a.maxLastPlayed || b.totalPlays - a.totalPlays || a.artist.localeCompare(b.artist, "es", { sensitivity: "base" });
          }
          if (sortBy === "added_desc") {
            return b.maxAdded - a.maxAdded || a.artist.localeCompare(b.artist, "es", { sensitivity: "base" });
          }
          if (sortBy === "artist_desc") {
            return b.artist.localeCompare(a.artist, "es", { sensitivity: "base" });
          }
          return a.artist.localeCompare(b.artist, "es", { sensitivity: "base" });
        })
        .map(({ artist, list, totalPlays }) => ({
          key: `ARTIST::${artist}`,
          artist,
          title: `${list.length} ${list.length === 1 ? "canción" : "canciones"}`,
          thumb: list[0]?.thumbPath || list[0]?.cover || "",
          hasVoiceOff: list.some((x) => x.hasVoiceOff),
          plays: totalPlays,
          isArtistGroup: true,
        }));
    }

    const items: GridItem[] = [];
    if (groupByArtist && artistFilter) {
      items.push({
        key: "BACK::",
        artist: "← Volver a artistas",
        title: "",
        thumb: "",
        hasVoiceOff: false,
        isBackItem: true,
      });
    }
    for (const s of visibleSongs) {
      items.push({
        key: s.txtPath,
        artist: s.artist || "Sin artista",
        title: s.title,
        thumb: s.thumbPath || s.cover,
        hasVoiceOff: s.hasVoiceOff,
        plays: getStats(s).plays,
        song: s,
      });
    }
    return items;
  }, [visibleSongs, groupByArtist, artistFilter, sortBy, getStats]);

  useEffect(() => {
    setSelectedIndex((prev) => (gridItems.length === 0 ? 0 : Math.min(prev, gridItems.length - 1)));
  }, [gridItems.length]);

  const selectedItem = gridItems[selectedIndex] ?? null;
  const selectedSong = selectedItem?.song ?? null;

  // Sincronizar rectángulo físico del host nativo de vídeo de VISTA PREVIA (zona izquierda)
  const previewVideoAllowed =
    !playerOpen &&
    !queueOpen &&
    !ytOpen &&
    !settingsOpen &&
    !!selectedSong &&
    !selectedSong.isYoutube &&
    selectedSong.isVideo;

  const pushPreviewRect = useCallback(() => {
    const el = previewFrameRef.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    const x = Math.round(r.left * dpr) + 1;
    const y = Math.round(r.top * dpr) + 1;
    const w = Math.max(0, Math.round(r.width * dpr) - 2);
    const h = Math.max(0, Math.round(r.height * dpr) - 2);
    invoke("set_preview_rect", { x, y, w, h, visible: previewVideoAllowed }).catch(() => {});
  }, [previewVideoAllowed]);

  useEffect(() => {
    pushPreviewRect();
    const el = previewFrameRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => pushPreviewRect());
    ro.observe(el);
    window.addEventListener("resize", pushPreviewRect);
    return () => {
      ro.disconnect();
      window.removeEventListener("resize", pushPreviewRect);
    };
  }, [pushPreviewRect]);

  const previewAllowedRef = useRef(false);
  previewAllowedRef.current = previewVideoAllowed;

  // Vista previa con debounce de 650 ms (vídeo real embebido en el recuadro izquierdo + audio)
  useEffect(() => {
    if (previewTimerRef.current) window.clearTimeout(previewTimerRef.current);
    invoke("stop_preview").catch(() => {});
    if (!selectedSong || selectedSong.isYoutube || playerOpen) return;

    const songToPreview = selectedSong;
    previewTimerRef.current = window.setTimeout(() => {
      const el = previewFrameRef.current;
      if (el) {
        const r = el.getBoundingClientRect();
        const dpr = window.devicePixelRatio || 1;
        invoke("set_preview_rect", {
          x: Math.round(r.left * dpr) + 1,
          y: Math.round(r.top * dpr) + 1,
          w: Math.max(0, Math.round(r.width * dpr) - 2),
          h: Math.max(0, Math.round(r.height * dpr) - 2),
          visible: previewAllowedRef.current,
        }).catch(() => {});
      }
      invoke("start_preview", { song: songToPreview }).catch(() => {});
    }, 650);

    return () => {
      if (previewTimerRef.current) window.clearTimeout(previewTimerRef.current);
    };
  }, [selectedSong?.txtPath, playerOpen]);

  // Cálculos de virtualización
  const cardGap = 13;
  const cardW = Math.max(126, settings.cardSize + 18);
  const cardH = Math.round(cardW + 46);
  const cols = Math.max(1, Math.floor((gridRect.width - 14 + cardGap) / (cardW + cardGap)));
  const actualCardW = Math.floor((gridRect.width - 14 - cardGap * (cols - 1)) / cols);
  const actualCardH = Math.round(actualCardW + 46);
  const totalRows = Math.ceil(gridItems.length / cols);
  const totalHeight = Math.max(1, totalRows * (actualCardH + cardGap));

  const startRow = Math.max(0, Math.floor(scrollTop / (actualCardH + cardGap)) - 2);
  const endRow = Math.min(
    totalRows - 1,
    Math.ceil((scrollTop + gridRect.height) / (actualCardH + cardGap)) + 2
  );

  // Letra activa del alfabeto según el scroll actual
  const activeLetter = useMemo(() => {
    const firstIdx = Math.min(gridItems.length - 1, Math.max(0, Math.floor(scrollTop / (actualCardH + cardGap)) * cols));
    for (let i = firstIdx; i < gridItems.length; i++) {
      const item = gridItems[i];
      if (!item || item.isBackItem) continue;
      const norm = normalizeQuery(item.artist);
      if (norm.length > 0) return norm[0].toUpperCase();
    }
    return "";
  }, [gridItems, scrollTop, actualCardH, cardGap, cols]);

  const scrollToIndex = useCallback(
    (idx: number) => {
      setSelectedIndex(idx);
      const el = gridRef.current;
      if (!el) return;
      const row = Math.floor(idx / cols);
      const top = row * (actualCardH + cardGap);
      el.scrollTo({ top, behavior: "smooth" });
    },
    [cols, actualCardH, cardGap]
  );

  const playSongNow = useCallback(
    async (song: Song) => {
      if (previewTimerRef.current) window.clearTimeout(previewTimerRef.current);
      try {
        await invoke("play_song", { song });
      } catch (err) {
        showToast(`Error: ${String(err)}`);
      }
    },
    [showToast]
  );

  const activateItem = useCallback(
    (item: GridItem | null) => {
      if (!item) return;
      if (item.isBackItem) {
        setArtistFilter("");
        return;
      }
      if (item.isArtistGroup) {
        setArtistFilter(item.artist);
        gridRef.current?.scrollTo({ top: 0 });
        return;
      }
      if (item.song) playSongNow(item.song);
    },
    [playSongNow]
  );

  const handleToggleFav = useCallback(
    async (song: Song, e?: React.MouseEvent) => {
      e?.stopPropagation();
      const updated = await invoke<string[]>("toggle_favorite", { txtPath: song.txtPath });
      const nextSet = new Set(updated);
      setFavorites(nextSet);
      const nowFav = nextSet.has(normalizeFavPath(song.txtPath));
      showToast(nowFav ? `★ Favorito: ${song.title}` : `Quitado de favoritos: ${song.title}`);
    },
    [showToast]
  );

  const handleEnqueue = useCallback(
    async (song: Song, e?: React.MouseEvent) => {
      e?.stopPropagation();
      const updated = await invoke<Song[]>("enqueue_song", { song });
      setQueue(updated);
      showToast(`✓ En cola (#${updated.length}): ${song.artist} - ${song.title}`);
    },
    [showToast]
  );

  const updateSettings = useCallback(async (patch: Partial<AppSettings>) => {
    setSettings((prev) => {
      const next = { ...prev, ...patch };
      invoke("save_settings", { settings: next }).catch(() => {});
      return next;
    });
  }, []);

  const handleChooseFolder = useCallback(async () => {
    const selected = await openDialog({ directory: true, title: "Elige tu carpeta de canciones UltraStar" });
    if (typeof selected === "string" && selected.length > 0) {
      setLoading(true);
      const data = await invoke<LibraryPayload>("set_songs_root", { folder: selected });
      setSongs(data.songs);
      setFavorites(new Set(data.favorites));
      setPlayStats(data.playStats || {});
      setArtistFilter("");
      setLoading(false);
      showToast(`Biblioteca cargada: ${data.songs.length} canciones`);
    }
  }, [showToast]);

  const handleRandom = useCallback(() => {
    if (visibleSongs.length === 0) return;
    const picked = visibleSongs[Math.floor(Math.random() * visibleSongs.length)];
    const idx = gridItems.findIndex((x) => x.song?.txtPath === picked.txtPath);
    if (idx >= 0) {
      scrollToIndex(idx);
      showToast(`⇄ Sugerencia: ${picked.artist} - ${picked.title}`);
    } else {
      playSongNow(picked);
    }
  }, [visibleSongs, gridItems, scrollToIndex, showToast, playSongNow]);

  const jumpToLetter = useCallback(
    (letter: string) => {
      const l = letter.toLowerCase();
      const byTitle = sortBy === "title_asc" && !(groupByArtist && !artistFilter);
      const idx = gridItems.findIndex((x) => {
        if (x.isBackItem) return false;
        const field = byTitle ? x.title : x.artist;
        return normalizeQuery(field).startsWith(l);
      });
      if (idx >= 0) scrollToIndex(idx);
    },
    [gridItems, scrollToIndex, sortBy, groupByArtist, artistFilter]
  );

  const handleOpenYouTube = useCallback((initial = "") => {
    invoke("stop_preview").catch(() => {});
    setYtQuery(initial);
    setYtOpen(true);
  }, []);

  const runYouTubeSearch = useCallback(
    async (qText?: string) => {
      const q = (qText ?? ytQuery).trim();
      if (!q) return;
      setYtBusy(true);
      setYtStatus("Buscando en YouTube...");
      try {
        const res = await invoke<YouTubeResult[]>("search_youtube", {
          query: q,
          autoKaraoke: settings.youtubeAutoKaraoke,
        });
        setYtResults(res);
        setYtSelected(0);
        setYtStatus(res.length > 0 ? `${res.length} resultados` : "Sin resultados.");
      } catch (err) {
        setYtStatus(String(err));
      } finally {
        setYtBusy(false);
      }
    },
    [ytQuery, settings.youtubeAutoKaraoke]
  );

  const handleDownloadYtDlp = useCallback(async () => {
    setYtBusy(true);
    setYtStatus("Descargando yt-dlp.exe desde GitHub...");
    try {
      await invoke<string>("download_yt_dlp");
      setHasYtDlp(true);
      setYtStatus("yt-dlp.exe instalado correctamente. Ya puedes buscar.");
    } catch (err) {
      setYtStatus(String(err));
    } finally {
      setYtBusy(false);
    }
  }, []);

  // Atajos de teclado globales en biblioteca
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
        return;
      }
      if (e.ctrlKey && e.key.toLowerCase() === "y") {
        e.preventDefault();
        handleOpenYouTube(query);
        return;
      }
      if (e.ctrlKey && e.key.toLowerCase() === "q") {
        e.preventDefault();
        setQueueOpen((v) => !v);
        return;
      }
      if (e.key === "F11") {
        e.preventDefault();
        invoke("toggle_fullscreen").catch(() => {});
        return;
      }
      if (e.key === "Escape") {
        if (ytOpen) setYtOpen(false);
        else if (settingsOpen) setSettingsOpen(false);
        else if (queueOpen) setQueueOpen(false);
        else if (artistFilter) setArtistFilter("");
        return;
      }

      if (ytOpen || settingsOpen) return;
      const inInput = document.activeElement?.tagName === "INPUT";
      if (inInput && e.key !== "Enter" && e.key !== "ArrowDown" && e.key !== "ArrowUp") return;

      if (e.key === "ArrowRight" && !inInput) {
        e.preventDefault();
        if (gridItems.length > 0) scrollToIndex(Math.min(gridItems.length - 1, selectedIndex + 1));
      } else if (e.key === "ArrowLeft" && !inInput) {
        e.preventDefault();
        if (gridItems.length > 0) scrollToIndex(Math.max(0, selectedIndex - 1));
      } else if (e.key === "ArrowDown") {
        e.preventDefault();
        if (gridItems.length > 0) scrollToIndex(Math.min(gridItems.length - 1, selectedIndex + cols));
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        if (gridItems.length > 0) scrollToIndex(Math.max(0, selectedIndex - cols));
      } else if (e.key === "Enter") {
        e.preventDefault();
        activateItem(selectedItem);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    query,
    ytOpen,
    settingsOpen,
    queueOpen,
    artistFilter,
    gridItems.length,
    selectedIndex,
    cols,
    selectedItem,
    scrollToIndex,
    activateItem,
    handleOpenYouTube,
  ]);

  const countText = groupByArtist && !artistFilter
    ? `${gridItems.length} artistas · ${visibleSongs.length} canciones`
    : artistFilter
    ? `${artistFilter} · ${visibleSongs.length} canciones`
    : `${visibleSongs.length} canciones`;

  const previewCoverSrc = selectedSong
    ? coverUrl(selectedSong.cover || selectedSong.thumbPath)
    : selectedItem?.thumb
    ? coverUrl(selectedItem.thumb)
    : "";

  const selectedPlays = selectedSong ? getStats(selectedSong).plays : selectedItem?.plays ?? 0;
  const previewMeta = selectedSong
    ? [
        selectedSong.year,
        selectedSong.genre,
        selectedSong.hasVoiceOff ? "♪ Voice-Off" : "",
        selectedPlays > 0 ? `🔥 ${selectedPlays === 1 ? "1 vez" : `${selectedPlays} veces`}` : "",
      ]
        .filter(Boolean)
        .join(" · ")
    : selectedItem?.isArtistGroup
    ? selectedPlays > 0
      ? `Pulsa Enter para abrir · 🔥 ${selectedPlays === 1 ? "1 reproducción" : `${selectedPlays} reproducciones`}`
      : "Pulsa Enter para abrir"
    : "";

  // Renderizado virtualizado de solo las tarjetas visibles
  const renderedCards: React.ReactNode[] = [];
  for (let row = startRow; row <= endRow; row++) {
    for (let col = 0; col < cols; col++) {
      const idx = row * cols + col;
      if (idx >= gridItems.length) break;
      const item = gridItems[idx];
      const selected = idx === selectedIndex;
      const fav = item.song ? isFav(item.song) : false;
      const thumbSrc = coverUrl(item.thumb);

      renderedCards.push(
        <div
          key={item.key}
          className={`song-card${selected ? " selected" : ""}`}
          style={{
            left: col * (actualCardW + cardGap),
            top: row * (actualCardH + cardGap),
            width: actualCardW,
            height: actualCardH,
          }}
          onClick={() => setSelectedIndex(idx)}
          onDoubleClick={() => activateItem(item)}
        >
          <div className="card-cover">
            {thumbSrc ? (
              <img src={thumbSrc} alt="" loading="lazy" decoding="async" />
            ) : (
              <span className="card-placeholder">{item.isBackItem ? "←" : "♪"}</span>
            )}
            {item.hasVoiceOff && !item.isBackItem && <span className="card-badge-voice">♪</span>}
            {(item.plays ?? 0) > 0 && !item.isBackItem && (
              <span className="card-badge-plays" title={`Cantada ${item.plays} ${item.plays === 1 ? "vez" : "veces"}`}>
                🔥 {item.plays}
              </span>
            )}
            {item.song && (
              <>
                <button
                  className={`card-fav-btn${fav ? " is-fav" : ""}`}
                  title={fav ? "Quitar de favoritos" : "Marcar favorito"}
                  onClick={(e) => handleToggleFav(item.song!, e)}
                >
                  {fav ? "★" : "☆"}
                </button>
                <button
                  className="card-queue-btn"
                  title="Añadir a la cola"
                  onClick={(e) => handleEnqueue(item.song!, e)}
                >
                  +
                </button>
              </>
            )}
          </div>
          <div className="card-artist">{item.artist}</div>
          <div className="card-title">{item.title}</div>
        </div>
      );
    }
  }

  return (
    <div className="app-shell">
      {/* Fila 1: Buscador Glass + Pill contador (sin título) */}
      <div className="header-row">
        <div className="search-box" onClick={() => searchRef.current?.focus()}>
          <span className="search-icon">🔍</span>
          <input
            ref={searchRef}
            className="search-input"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Buscar canción, artista, género o año… (Ctrl+F)"
          />
          {query.trim().length >= 2 && visibleSongs.length <= 3 && (
            <button
              className="glass-btn youtube"
              style={{ height: 28, fontSize: 11.5 }}
              onClick={() => handleOpenYouTube(query)}
            >
              Buscar en ▶ YouTube
            </button>
          )}
          {query.length > 0 && (
            <button
              className="glass-btn icon-only"
              style={{ width: 26, height: 26, fontSize: 11 }}
              onClick={() => {
                setQuery("");
                searchRef.current?.focus();
              }}
            >
              ✕
            </button>
          )}
        </div>
        <div className="count-pill">{loading ? "Cargando…" : countText}</div>
      </div>

      {/* Fila 2: Botones pill glass */}
      <div className="actions-row">
        {artistFilter && (
          <button className="glass-btn" onClick={() => setArtistFilter("")}>
            ← Volver
          </button>
        )}
        <button className={`glass-btn${favOnly ? " active" : ""}`} onClick={() => setFavOnly((v) => !v)}>
          ★ Favoritos
        </button>
        <button
          className={`glass-btn${groupByArtist ? " active" : ""}`}
          onClick={() => {
            setGroupByArtist((v) => !v);
            setArtistFilter("");
          }}
        >
          Artistas
        </button>
        <button
          className={`glass-btn${voiceOffOnly ? " active" : ""}`}
          onClick={() => setVoiceOffOnly((v) => !v)}
        >
          ♪ Voice-Off
        </button>
        <select
          className="glass-select"
          title="Ordenar biblioteca"
          value={sortBy}
          onChange={(e) => {
            const mode = e.target.value as SortMode;
            updateSettings({ sortBy: mode });
            gridRef.current?.scrollTo({ top: 0 });
            setSelectedIndex(0);
          }}
        >
          {SORT_OPTIONS.map((opt) => (
            <option key={opt.value} value={opt.value}>
              {opt.label}
            </option>
          ))}
        </select>
        <button className="glass-btn" onClick={handleRandom}>
          ⇄ Aleatorio
        </button>
        <button className="glass-btn youtube" onClick={() => handleOpenYouTube(query)}>
          ▶ YouTube
        </button>
        <button
          className={`glass-btn${queueOpen || queue.length > 0 ? " active" : ""}`}
          onClick={() => setQueueOpen((v) => !v)}
        >
          {queue.length > 0 ? `Cola (${queue.length})` : "Cola"}
        </button>
        <button className="glass-btn" onClick={handleChooseFolder}>
          Carpeta
        </button>
        <button
          className="glass-btn icon-only"
          title="Actualizar biblioteca"
          onClick={() => loadLibrary(true)}
        >
          ↻
        </button>
        <button
          className="glass-btn icon-only"
          title="Reducir carátulas"
          onClick={() => updateSettings({ cardSize: Math.max(108, settings.cardSize - 18) })}
        >
          −
        </button>
        <button
          className="glass-btn icon-only"
          title="Aumentar carátulas"
          onClick={() => updateSettings({ cardSize: Math.min(240, settings.cardSize + 18) })}
        >
          +
        </button>
        <button
          className="glass-btn icon-only"
          title="Ajustes"
          onClick={() => setSettingsOpen(true)}
        >
          ⚙
        </button>
      </div>

      {/* Área principal */}
      <div className="workspace">
        {/* Sidebar de vista previa glass con desenfoque ambiental del cover */}
        <aside className="preview-sidebar">
          {previewCoverSrc && (
            <div
              className="preview-ambient"
              style={{ backgroundImage: `url("${previewCoverSrc}")` }}
            />
          )}

          <div className="preview-top">
            <span className="preview-caption">VISTA PREVIA</span>
            <button
              className="mute-btn"
              title="Silenciar / activar vista previa"
              onClick={() => {
                if (mutedPreview || settings.previewVolume === 0) {
                  setMutedPreview(false);
                  const restored = Math.max(15, volBeforeMuteRef.current);
                  updateSettings({ previewVolume: restored });
                  invoke("set_preview_volume", { volume: restored }).catch(() => {});
                } else {
                  volBeforeMuteRef.current = settings.previewVolume;
                  setMutedPreview(true);
                  updateSettings({ previewVolume: 0 });
                  invoke("set_preview_volume", { volume: 0 }).catch(() => {});
                }
              }}
            >
              {mutedPreview || settings.previewVolume === 0 ? "🔇" : "🔊"}
            </button>
            <input
              type="range"
              className="range-slider"
              style={{ width: 112 }}
              min={0}
              max={100}
              value={settings.previewVolume}
              onChange={(e) => {
                const v = Number(e.target.value);
                setMutedPreview(v === 0);
                updateSettings({ previewVolume: v });
                invoke("set_preview_volume", { volume: v }).catch(() => {});
              }}
            />
          </div>

          <div
            ref={previewFrameRef}
            className="preview-cover-frame"
            title="Doble clic para cantar ahora"
            onDoubleClick={() => activateItem(selectedItem)}
          >
            {previewCoverSrc ? (
              <img src={previewCoverSrc} alt="" />
            ) : (
              <span className="preview-cover-placeholder">♪</span>
            )}
          </div>

          <div className="preview-info">
            <div className="preview-artist">
              {selectedItem ? selectedItem.artist : "Tu escenario está listo"}
            </div>
            <div className="preview-title">
              {selectedItem ? selectedItem.title : "Añade canciones o usa ▶ YouTube"}
            </div>
            <div className="preview-meta">{previewMeta}</div>
          </div>

          <div className="preview-actions">
            <button
              className="glass-btn primary"
              disabled={!selectedItem}
              onClick={() => activateItem(selectedItem)}
            >
              ▶ Cantar ahora
            </button>
            <button
              className="glass-btn"
              disabled={!selectedSong}
              onClick={() => selectedSong && handleEnqueue(selectedSong)}
            >
              + A la cola
            </button>
          </div>

          <div className="alphabet-box">
            {LETTERS.map((ch) => (
              <button
                key={ch}
                className={`alpha-btn${activeLetter === ch ? " active" : ""}`}
                onClick={() => jumpToLetter(ch)}
              >
                {ch}
              </button>
            ))}
          </div>
        </aside>

        {/* Grid virtualizado */}
        <main
          ref={gridRef}
          className="grid-viewport"
          onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
        >
          {gridItems.length === 0 && !loading ? (
            <div style={{ display: "flex", height: "100%", alignItems: "center", justifyContent: "center" }}>
              <div className="empty-state">
                <h3>No hay canciones que mostrar</h3>
                <p>Prueba otra búsqueda, quita filtros o pulsa ▶ YouTube para cantar cualquier tema al instante.</p>
              </div>
            </div>
          ) : (
            <div style={{ position: "relative", width: "100%", height: totalHeight }}>
              {renderedCards}
            </div>
          )}
        </main>

        {/* Drawer lateral de cola */}
        {queueOpen && (
          <aside className="queue-drawer">
            <div className="queue-header">
              <span className="queue-title">A CONTINUACIÓN ({queue.length})</span>
              <button className="glass-btn icon-only" style={{ width: 28, height: 28 }} onClick={() => setQueueOpen(false)}>
                ✕
              </button>
            </div>
            <div style={{ display: "flex", gap: 8 }}>
              <button
                className="glass-btn primary"
                style={{ flex: 1, height: 34, fontSize: 12.5 }}
                disabled={queue.length === 0}
                onClick={() => invoke("play_next_in_queue").catch(() => {})}
              >
                ▶ Cantar siguiente
              </button>
              <button
                className="glass-btn"
                disabled={queue.length === 0}
                onClick={() => invoke<Song[]>("clear_queue").then(setQueue)}
              >
                Vaciar
              </button>
            </div>
            <div className="queue-list">
              {queue.length === 0 ? (
                <p style={{ color: "var(--text-sec)", fontSize: 12.5, textAlign: "center", marginTop: 28 }}>
                  La cola está vacía.<br />Pulsa «+» en cualquier tarjeta o busca un tema en ▶ YouTube.
                </p>
              ) : (
                queue.map((item, idx) => (
                  <div
                    key={`${item.txtPath}-${idx}`}
                    className="queue-item"
                    onDoubleClick={async () => {
                      await invoke("remove_queue_at", { index: idx });
                      playSongNow(item);
                    }}
                  >
                    <span className="queue-item-num">{idx + 1}</span>
                    <div className="queue-item-meta">
                      <div className="queue-item-title">{item.title}</div>
                      <div className="queue-item-artist">{item.artist}</div>
                    </div>
                    <div className="queue-item-btns">
                      <button
                        className="queue-mini-btn"
                        disabled={idx === 0}
                        onClick={() => invoke<Song[]>("move_queue_item", { from: idx, to: idx - 1 }).then(setQueue)}
                      >
                        ▲
                      </button>
                      <button
                        className="queue-mini-btn"
                        disabled={idx === queue.length - 1}
                        onClick={() => invoke<Song[]>("move_queue_item", { from: idx, to: idx + 1 }).then(setQueue)}
                      >
                        ▼
                      </button>
                      <button
                        className="queue-mini-btn"
                        onClick={() => invoke<Song[]>("remove_queue_at", { index: idx }).then(setQueue)}
                      >
                        ✕
                      </button>
                    </div>
                  </div>
                ))
              )}
            </div>
          </aside>
        )}
      </div>

      {/* Pie */}
      <footer className="footer-row">
        <span>{statusHint}</span>
        <span className="version-tag">v1.0.0 · ULTRASTAGE</span>
      </footer>

      {toast && <div className="glass-toast">{toast}</div>}

      {/* Modal YouTube Karaoke */}
      {ytOpen && (
        <div className="modal-backdrop" onClick={() => setYtOpen(false)}>
          <div className="modal-card" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <h3 className="modal-title">▶ YouTube Karaoke</h3>
              <button className="glass-btn icon-only" onClick={() => setYtOpen(false)}>✕</button>
            </div>
            <div style={{ display: "flex", gap: 8 }}>
              <div className="search-box" style={{ height: 38 }}>
                <input
                  autoFocus
                  className="search-input"
                  value={ytQuery}
                  onChange={(e) => setYtQuery(e.target.value)}
                  onKeyDown={(e) => e.key === "Enter" && runYouTubeSearch()}
                  placeholder="Busca una canción o pega un enlace de YouTube..."
                />
              </div>
              <button className="glass-btn youtube" style={{ height: 38 }} disabled={ytBusy} onClick={() => runYouTubeSearch()}>
                {ytBusy ? "Buscando..." : "Buscar"}
              </button>
            </div>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", fontSize: 12.5 }}>
              <label style={{ display: "flex", alignItems: "center", gap: 7, color: "var(--text-sec)", cursor: "pointer" }}>
                <input
                  type="checkbox"
                  checked={settings.youtubeAutoKaraoke}
                  onChange={(e) => updateSettings({ youtubeAutoKaraoke: e.target.checked })}
                />
                Añadir automáticamente "karaoke" a la búsqueda
              </label>
              {!hasYtDlp && (
                <button className="glass-btn active" disabled={ytBusy} onClick={handleDownloadYtDlp}>
                  Descargar yt-dlp.exe
                </button>
              )}
            </div>
            <div className="yt-results">
              {ytResults.map((item, idx) => (
                <div
                  key={item.id}
                  className={`yt-item${ytSelected === idx ? " selected" : ""}`}
                  onClick={() => setYtSelected(idx)}
                  onDoubleClick={() => {
                    setYtOpen(false);
                    playSongNow(makeYouTubeSong(item));
                  }}
                >
                  <img className="yt-thumb" src={item.thumbnail} alt="" />
                  <div className="yt-info">
                    <div className="yt-title">{item.title}</div>
                    <div className="yt-channel">
                      {item.channel} {item.durationLabel ? `· ${item.durationLabel}` : ""}
                    </div>
                  </div>
                </div>
              ))}
            </div>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
              <span style={{ fontSize: 12, color: "var(--text-sec)" }}>{ytStatus}</span>
              <div style={{ display: "flex", gap: 8 }}>
                <button
                  className="glass-btn"
                  disabled={!ytResults[ytSelected]}
                  onClick={() => {
                    const item = ytResults[ytSelected];
                    if (item) handleEnqueue(makeYouTubeSong(item));
                  }}
                >
                  + A la cola
                </button>
                <button
                  className="glass-btn primary"
                  style={{ height: 34 }}
                  disabled={!ytResults[ytSelected]}
                  onClick={() => {
                    const item = ytResults[ytSelected];
                    if (item) {
                      setYtOpen(false);
                      playSongNow(makeYouTubeSong(item));
                    }
                  }}
                >
                  ▶ Cantar ahora
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Modal Ajustes */}
      {settingsOpen && (
        <div className="modal-backdrop" onClick={() => setSettingsOpen(false)}>
          <div className="modal-card" style={{ width: 490 }} onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <h3 className="modal-title">⚙ Ajustes</h3>
              <button className="glass-btn icon-only" onClick={() => setSettingsOpen(false)}>✕</button>
            </div>
            <div className="settings-grid">
              <div className="setting-row">
                <span className="setting-label">Volumen general</span>
                <input
                  type="range"
                  className="range-slider"
                  min={0}
                  max={100}
                  value={settings.volume}
                  onChange={(e) => updateSettings({ volume: Number(e.target.value) })}
                />
                <span className="setting-val">{settings.volume}%</span>
              </div>
              <div className="setting-row">
                <span className="setting-label">Tono (semitonos)</span>
                <input
                  type="range"
                  className="range-slider"
                  min={-6}
                  max={6}
                  value={settings.pitch}
                  onChange={(e) => updateSettings({ pitch: Number(e.target.value) })}
                />
                <span className="setting-val">{settings.pitch > 0 ? `+${settings.pitch}` : settings.pitch}</span>
              </div>
              <div className="setting-row">
                <span className="setting-label">Voz (Voice-Off)</span>
                <input
                  type="range"
                  className="range-slider"
                  min={0}
                  max={100}
                  value={settings.vocalsVolume}
                  onChange={(e) => updateSettings({ vocalsVolume: Number(e.target.value) })}
                />
                <span className="setting-val">{settings.vocalsVolume}%</span>
              </div>
              <div className="setting-row">
                <span className="setting-label">Instrumental</span>
                <input
                  type="range"
                  className="range-slider"
                  min={0}
                  max={100}
                  value={settings.instrumentalVolume}
                  onChange={(e) => updateSettings({ instrumentalVolume: Number(e.target.value) })}
                />
                <span className="setting-val">{settings.instrumentalVolume}%</span>
              </div>
              <div className="setting-row">
                <span className="setting-label">Tamaño de letra</span>
                <input
                  type="range"
                  className="range-slider"
                  min={18}
                  max={54}
                  value={settings.karaokeFontSize}
                  onChange={(e) => updateSettings({ karaokeFontSize: Number(e.target.value) })}
                />
                <span className="setting-val">{Math.round(settings.karaokeFontSize)} pt</span>
              </div>
              <div className="setting-row">
                <span className="setting-label">Fondo de letra</span>
                <input
                  type="range"
                  className="range-slider"
                  min={0}
                  max={100}
                  value={settings.lyricBgAlpha ?? 62}
                  onChange={(e) => updateSettings({ lyricBgAlpha: Number(e.target.value) })}
                />
                <span className="setting-val">{settings.lyricBgAlpha ?? 62}%</span>
              </div>
              <div className="setting-row">
                <span className="setting-label">Sincronización</span>
                <input
                  type="range"
                  className="range-slider"
                  min={-2000}
                  max={2000}
                  step={50}
                  value={settings.lyricOffsetMs}
                  onChange={(e) => updateSettings({ lyricOffsetMs: Number(e.target.value) })}
                />
                <span className="setting-val">
                  {settings.lyricOffsetMs > 0 ? `+${settings.lyricOffsetMs}` : settings.lyricOffsetMs} ms
                </span>
              </div>
              <div className="setting-row">
                <span className="setting-label">Color cantado P1</span>
                <input
                  type="color"
                  value={settings.sungColor}
                  onChange={(e) => updateSettings({ sungColor: e.target.value })}
                />
                <span className="setting-val">{settings.sungColor}</span>
              </div>
              <div className="setting-row">
                <span className="setting-label">Color cantado P2</span>
                <input
                  type="color"
                  value={settings.p2SungColor}
                  onChange={(e) => updateSettings({ p2SungColor: e.target.value })}
                />
                <span className="setting-val">{settings.p2SungColor}</span>
              </div>
            </div>
            <div style={{ display: "flex", justifyContent: "flex-end" }}>
              <button className="glass-btn primary" style={{ height: 34, padding: "0 20px" }} onClick={() => setSettingsOpen(false)}>
                Listo
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
