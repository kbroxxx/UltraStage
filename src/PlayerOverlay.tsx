import React, { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  AppSettings,
  ParsedLyrics,
  Phrase,
  PlaybackSnapshot,
  Song,
  formatTime,
} from "./types";
import { applyTheme, normalizeAppearance } from "./looks";

interface PlayerStartedPayload {
  song: Song;
  lyrics: ParsedLyrics;
  settings: AppSettings;
  queueCount: number;
  voiceOffMode: boolean;
  hasLoopVideo: boolean;
}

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
  look: "cristal",
  color: "cristal",
  background: "cristal",
};

function computePhraseProgress(phrase: Phrase, seconds: number): number {
  const totalChars = phrase.fullText.length;
  if (totalChars === 0 || phrase.notes.length === 0) return 0;
  let charsBefore = 0;
  for (const n of phrase.notes) {
    const len = n.text.length;
    if (seconds < n.startSec) {
      return charsBefore / totalChars;
    }
    if (seconds <= n.endSec) {
      const frac = n.endSec > n.startSec ? (seconds - n.startSec) / (n.endSec - n.startSec) : 1;
      return Math.min(1, Math.max(0, (charsBefore + len * frac) / totalChars));
    }
    charsBefore += len;
  }
  return 1;
}

export default function PlayerOverlay() {
  const [active, setActive] = useState(false);
  const [song, setSong] = useState<Song | null>(null);
  const [lyrics, setLyrics] = useState<ParsedLyrics>({ phrases: [], isDuet: false });
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [queueCount, setQueueCount] = useState(0);
  const [paused, setPaused] = useState(false);
  const [voiceOffMode, setVoiceOffMode] = useState(false);
  const [hasLoopVideo, setHasLoopVideo] = useState(false);
  const [loopMode, setLoopMode] = useState(false);
  const [controlsOpen, setControlsOpen] = useState(false);
  const [hudVisible, setHudVisible] = useState(true);

  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(0);
  const [playableOffset, setPlayableOffset] = useState(0);
  const [hoverSeekRatio, setHoverSeekRatio] = useState<number | null>(null);

  const hudHideTimerRef = useRef<number | null>(null);
  const finishingRef = useRef(false);
  const lastVocalsVolRef = useRef(100);

  const bumpHud = useCallback(() => {
    setHudVisible(true);
    if (hudHideTimerRef.current) window.clearTimeout(hudHideTimerRef.current);
    hudHideTimerRef.current = window.setTimeout(() => {
      setHudVisible(false);
    }, 3400);
  }, []);

  useEffect(() => {
    const u1 = listen<PlayerStartedPayload>("player-started", (e) => {
      const p = e.payload;
      finishingRef.current = false;
      setSong(p.song);
      setLyrics(p.lyrics);
      setSettings(normalizeAppearance({ ...DEFAULT_SETTINGS, ...p.settings }));
      setQueueCount(p.queueCount);
      setVoiceOffMode(p.voiceOffMode);
      setHasLoopVideo(p.hasLoopVideo);
      setLoopMode(false);
      setPaused(false);
      setControlsOpen(false);
      setCurrentTime(0);
      setDuration(0);
      setPlayableOffset(p.song.isYoutube ? 0 : Math.max(0, p.song.startTag));
      setActive(true);
      bumpHud();
    });

    const u2 = listen("player-stopped", () => {
      setActive(false);
      setControlsOpen(false);
      setSong(null);
    });

    const u3 = listen<Song[]>("queue-updated", (e) => setQueueCount(e.payload.length));
    const u4 = listen<AppSettings>("settings-updated", (e) =>
      setSettings(normalizeAppearance({ ...DEFAULT_SETTINGS, ...e.payload }))
    );

    return () => {
      u1.then((f) => f());
      u2.then((f) => f());
      u3.then((f) => f());
      u4.then((f) => f());
    };
  }, [bumpHud]);

  // Polling ligero a ~25 Hz del reloj real de mpv
  useEffect(() => {
    if (!active) return;
    let alive = true;
    const id = window.setInterval(async () => {
      try {
        const snap = await invoke<PlaybackSnapshot>("poll_playback");
        if (!alive) return;
        setCurrentTime(snap.currentTime);
        if (snap.duration > 0) setDuration(snap.duration);
        setPlayableOffset(snap.playableOffset);
        setPaused(snap.paused);
        setVoiceOffMode(snap.voiceOffMode);
        setLoopMode(snap.loopMode);
        if (snap.finished && !finishingRef.current) {
          finishingRef.current = true;
          invoke("play_next_in_queue").catch(() => {});
        }
      } catch {
        // Ignorar errores transitorios al cerrar
      }
    }, 40);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, [active]);

  // Atajos teclado mientras el overlay tiene foco
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!active) return;
      bumpHud();
      if (e.key === "Escape") {
        e.preventDefault();
        if (controlsOpen) setControlsOpen(false);
        else invoke("stop_song").catch(() => {});
      } else if (e.key === " ") {
        e.preventDefault();
        invoke<boolean>("toggle_pause").then(setPaused).catch(() => {});
      } else if (e.key === "F11") {
        e.preventDefault();
        invoke("toggle_fullscreen").catch(() => {});
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [active, controlsOpen, bumpHud]);

  const patchSettings = useCallback((patch: Partial<AppSettings>) => {
    setSettings((prev) => {
      const next = normalizeAppearance({ ...prev, ...patch });
      invoke("save_settings", { settings: next }).catch(() => {});
      return next;
    });
    bumpHud();
  }, [bumpHud]);

  useEffect(() => {
    applyTheme(settings.color, settings.background);
  }, [settings.color, settings.background]);

  if (!active || !song) return null;

  // Cálculo de frase activa, siguiente, cuenta atrás y bola guía
  const lyricTime = currentTime + settings.lyricOffsetMs / 1000;
  const phrases = lyrics.phrases;
  let activeText = "";
  let nextText = song.artist ? `${song.artist} — ${song.title}` : song.title;
  let activePlayer = 0;
  let nextPlayer = 0;
  let progress = 0;
  let countdown = -1;

  if (!song.isYoutube && phrases.length > 0) {
    let idx = -1;
    for (let i = 0; i < phrases.length; i++) {
      if (lyricTime >= phrases[i].startSec - 0.05 && lyricTime <= phrases[i].endSec + 0.3) {
        idx = i;
        break;
      }
    }

    if (idx >= 0) {
      const ph = phrases[idx];
      activeText = ph.fullText;
      activePlayer = ph.player;
      progress = computePhraseProgress(ph, lyricTime);
      if (idx + 1 < phrases.length) {
        nextText = phrases[idx + 1].fullText;
        nextPlayer = phrases[idx + 1].player;
      } else {
        nextText = "";
      }
    } else {
      let nextIdx = -1;
      for (let i = 0; i < phrases.length; i++) {
        if (phrases[i].startSec > lyricTime) {
          nextIdx = i;
          break;
        }
      }
      if (nextIdx >= 0) {
        const up = phrases[nextIdx];
        activeText = up.fullText;
        activePlayer = up.player;
        progress = 0;
        if (nextIdx + 1 < phrases.length) {
          nextText = phrases[nextIdx + 1].fullText;
          nextPlayer = phrases[nextIdx + 1].player;
        } else {
          nextText = "";
        }
        const gapStart = nextIdx > 0 ? phrases[nextIdx - 1].endSec : 0;
        const gapDur = up.startSec - gapStart;
        const rem = up.startSec - lyricTime;
        if (gapDur >= 1.5 && rem > 0 && rem <= 3.1) {
          countdown = Math.min(3, Math.max(1, Math.ceil(rem)));
        }
      } else {
        activeText = "";
        nextText = "";
      }
    }
  }

  const totalDur = Math.max(1, duration - playableOffset);
  const seekRatio = duration > 0 ? Math.min(1, Math.max(0, (currentTime - playableOffset) / totalDur)) : 0;
  const activeColor = activePlayer === 2 ? settings.p2SungColor : settings.sungColor;
  const showHud = hudVisible || paused || controlsOpen;

  const handleSeekClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (duration <= 0) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    const target = playableOffset + ratio * totalDur;
    setCurrentTime(target);
    invoke("seek_song", { seconds: target }).catch(() => {});
    bumpHud();
  };

  const handleSeekMove = (e: React.MouseEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    setHoverSeekRatio(ratio);
  };

  return (
    <div className="overlay-root" onMouseMove={bumpHud}>
      {/* Arriba SIN barra: solo botones glass flotantes */}
      <div className={`hud-floating-row${showHud ? "" : " hidden"}`}>
        <div className="hud-group">
          <button className="hud-pill-btn" onClick={() => invoke("stop_song").catch(() => {})}>
            ← Biblioteca
          </button>
          <button
            className="hud-pill-btn"
            onClick={() => invoke<boolean>("toggle_pause").then(setPaused).catch(() => {})}
          >
            {paused ? "▶ Seguir" : "❚❚ Pausa"}
          </button>
          {queueCount > 0 && (
            <button
              className="hud-pill-btn active"
              onClick={() => invoke("play_next_in_queue").catch(() => {})}
            >
              ⏭ Siguiente ({queueCount})
            </button>
          )}
        </div>

        <div className="hud-group">
          {voiceOffMode && (
            <button
              className={`hud-pill-btn${settings.vocalsVolume === 0 ? " active" : ""}`}
              title="Activar o silenciar la voz guía"
              onClick={() => {
                if (settings.vocalsVolume > 0) {
                  lastVocalsVolRef.current = settings.vocalsVolume;
                  patchSettings({ vocalsVolume: 0 });
                } else {
                  patchSettings({ vocalsVolume: Math.max(25, lastVocalsVolRef.current) });
                }
              }}
            >
              {settings.vocalsVolume === 0 ? "🎤 Voz OFF" : `🎤 Voz ${settings.vocalsVolume}%`}
            </button>
          )}
          {hasLoopVideo && (
            <button
              className={`hud-pill-btn${loopMode ? " active" : ""}`}
              onClick={() => invoke<boolean>("toggle_loop_video").then(setLoopMode).catch(() => {})}
            >
              🎬 Loop
            </button>
          )}
          <button
            className={`hud-pill-btn${controlsOpen ? " active" : ""}`}
            onClick={() => {
              setControlsOpen((v) => !v);
              bumpHud();
            }}
          >
            ⚙ Controles
          </button>
        </div>
      </div>

      {/* Popup flotante CONTROLES EN VIVO */}
      {controlsOpen && (
        <div className="live-controls-popup">
          <div className="live-controls-header">CONTROLES EN VIVO</div>

          <div className="live-row">
            <span className="live-label">Volumen</span>
            <input
              type="range"
              className="live-slider"
              min={0}
              max={100}
              value={settings.volume}
              onChange={(e) => patchSettings({ volume: Number(e.target.value) })}
            />
            <span className="live-val">{settings.volume}%</span>
          </div>

          <div className="live-row">
            <span className="live-label">Tono</span>
            <input
              type="range"
              className="live-slider"
              min={-6}
              max={6}
              value={settings.pitch}
              onChange={(e) => patchSettings({ pitch: Number(e.target.value) })}
            />
            <span className="live-val">{settings.pitch > 0 ? `+${settings.pitch}` : settings.pitch}</span>
          </div>

          {voiceOffMode ? (
            <>
              <div className="live-row">
                <span className="live-label">Voz</span>
                <input
                  type="range"
                  className="live-slider"
                  min={0}
                  max={100}
                  value={settings.vocalsVolume}
                  onChange={(e) => {
                    const v = Number(e.target.value);
                    if (v > 0) lastVocalsVolRef.current = v;
                    patchSettings({ vocalsVolume: v });
                  }}
                />
                <span className="live-val">{settings.vocalsVolume}%</span>
              </div>
              <div className="live-row">
                <span className="live-label">Música</span>
                <input
                  type="range"
                  className="live-slider"
                  min={0}
                  max={100}
                  value={settings.instrumentalVolume}
                  onChange={(e) => patchSettings({ instrumentalVolume: Number(e.target.value) })}
                />
                <span className="live-val">{settings.instrumentalVolume}%</span>
              </div>
            </>
          ) : (
            !song.isYoutube && (
              <div style={{ fontSize: 11, color: "rgba(182,190,214,0.72)", padding: "2px 0" }}>
                Sin pistas Voice-Off separadas en esta canción
              </div>
            )
          )}

          {!song.isYoutube && (
            <>
              <div className="live-row">
                <span className="live-label">Letra</span>
                <div className="stepper-group">
                  <button
                    className="stepper-btn"
                    onClick={() => patchSettings({ karaokeFontSize: Math.max(18, settings.karaokeFontSize - 2) })}
                  >
                    −
                  </button>
                  <span style={{ fontWeight: 700 }}>{Math.round(settings.karaokeFontSize)} pt</span>
                  <button
                    className="stepper-btn"
                    onClick={() => patchSettings({ karaokeFontSize: Math.min(54, settings.karaokeFontSize + 2) })}
                  >
                    +
                  </button>
                </div>
                <span />
              </div>

              <div className="live-row">
                <span className="live-label">Fondo</span>
                <input
                  type="range"
                  className="live-slider"
                  min={0}
                  max={100}
                  value={settings.lyricBgAlpha ?? 62}
                  onChange={(e) => patchSettings({ lyricBgAlpha: Number(e.target.value) })}
                />
                <span className="live-val">{settings.lyricBgAlpha ?? 62}%</span>
              </div>

              <div className="live-row">
                <span className="live-label">Sync</span>
                <div className="stepper-group">
                  <button
                    className="stepper-btn"
                    onClick={() => patchSettings({ lyricOffsetMs: Math.max(-5000, settings.lyricOffsetMs - 50) })}
                  >
                    −
                  </button>
                  <span style={{ fontWeight: 700 }}>
                    {settings.lyricOffsetMs > 0 ? `+${settings.lyricOffsetMs}` : settings.lyricOffsetMs} ms
                  </span>
                  <button
                    className="stepper-btn"
                    onClick={() => patchSettings({ lyricOffsetMs: Math.min(5000, settings.lyricOffsetMs + 50) })}
                  >
                    +
                  </button>
                </div>
                <span />
              </div>
            </>
          )}
        </div>
      )}

      {/* Abajo: franja negra con alfa ajustable detrás de las letras + seekbar */}
      <div className={`bottom-scrim${song.isYoutube ? " compact" : ""}`}>
        {countdown > 0 && (
          <div className="countdown-stage" aria-live="polite">
            <span key={countdown} className="countdown-number">
              {countdown}
            </span>
          </div>
        )}
        {!song.isYoutube && (
          <div
            className="lyric-band"
            style={{
              backgroundColor:
                (activeText || nextText) && (settings.lyricBgAlpha ?? 62) > 0
                  ? `rgba(0, 0, 0, ${((settings.lyricBgAlpha ?? 62) / 100).toFixed(2)})`
                  : "transparent",
              borderTopColor:
                (activeText || nextText) && (settings.lyricBgAlpha ?? 62) > 0
                  ? `rgba(255, 255, 255, ${(((settings.lyricBgAlpha ?? 62) / 100) * 0.09).toFixed(3)})`
                  : "transparent",
              borderBottomColor:
                (activeText || nextText) && (settings.lyricBgAlpha ?? 62) > 0
                  ? `rgba(255, 255, 255, ${(((settings.lyricBgAlpha ?? 62) / 100) * 0.07).toFixed(3)})`
                  : "transparent",
            }}
          >
            <div className="lyric-active-wrap" style={{ fontSize: `${settings.karaokeFontSize}px` }}>
              {lyrics.isDuet && activePlayer > 0 && (
                <span className="duet-badge" style={{ color: activeColor }}>
                  {activePlayer === 2 ? "P2" : "P1"}
                </span>
              )}
              {activeText && (
                <span className="lyric-text-stack">
                  <span className="lyric-base" style={{ color: settings.textColor }}>
                    {activeText}
                  </span>
                  <span
                    className="lyric-sung"
                    style={{
                      color: activeColor,
                      clipPath: `inset(0 ${(100 - progress * 100).toFixed(2)}% 0 0)`,
                    }}
                  >
                    {activeText}
                  </span>
                </span>
              )}
            </div>

            <div
              className="lyric-next"
              style={{
                fontSize: `${Math.max(14, settings.karaokeFontSize - 9)}px`,
                color: settings.textColor,
              }}
            >
              {lyrics.isDuet && nextPlayer > 0 && nextText
                ? `[${nextPlayer === 2 ? "P2" : "P1"}] ${nextText}`
                : nextText}
            </div>
          </div>
        )}

        {/* SeekBar translúcida */}
        <div className="seek-row">
          <span className="seek-time">{formatTime(currentTime)}</span>
          <div
            className="seek-track"
            onClick={handleSeekClick}
            onMouseMove={handleSeekMove}
            onMouseLeave={() => setHoverSeekRatio(null)}
          >
            {hoverSeekRatio !== null && duration > 0 && (
              <div className="seek-tooltip" style={{ left: `${(hoverSeekRatio * 100).toFixed(1)}%` }}>
                {formatTime(playableOffset + hoverSeekRatio * totalDur)}
              </div>
            )}
            <div className="seek-rail">
              <div className="seek-fill" style={{ width: `${(seekRatio * 100).toFixed(2)}%` }}>
                <div className="seek-thumb" />
              </div>
            </div>
          </div>
          <span className="seek-time right">
            {duration > 0 ? `-${formatTime(Math.max(0, duration - currentTime))}` : "--:--"}
          </span>
        </div>
      </div>
    </div>
  );
}
