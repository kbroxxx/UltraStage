<p align="center">
  <img src="docs/icon.png" alt="UltraStage Icon" width="128" height="128" />
</p>

<h1 align="center">UltraStage</h1>

<p align="center">
  <strong>Reproductor de karaoke portable para Windows</strong> · Compatible con bibliotecas <strong>UltraStar</strong>, pistas separadas <strong>Voice-Off</strong> y <strong>YouTube Karaoke</strong> al vuelo.
</p>

<p align="center">
  <img alt="Platform Windows 10/11" src="https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D4?style=flat-square&logo=windows" />
  <img alt="Stack Rust + Tauri 2 + React" src="https://img.shields.io/badge/Rust%20%2B%20Tauri%202-React%20%2B%20TS-8B5CF6?style=flat-square" />
  <img alt="Size ~8.7 MB" src="https://img.shields.io/badge/Ejecutable-~8.7%20MB-38E2C7?style=flat-square" />
  <img alt="License MIT" src="https://img.shields.io/badge/Licencia-MIT-22C55E?style=flat-square" />
</p>

---

## Capturas

### Biblioteca instantánea con vista previa en vivo
Más de 4.000 canciones abiertas en **< 100 ms** desde caché caliente, vídeo real en vivo dentro de `VISTA PREVIA`, búsqueda sin acentos, índice `A–Z`, favoritos y 10 modos de ordenación.

![Biblioteca de UltraStage con vista previa en vivo](docs/screenshots/01-biblioteca.png)

### Reproductor karaoke a pantalla completa
Vídeo completo con HUD flotante superior, botón rápido `🎤 Voz 100% / OFF`, letras sincronizadas sílaba a sílaba, **franja negra translúcida ajustable (0–100%)** y barra de progreso interactiva.

![Reproductor de karaoke UltraStage](docs/screenshots/02-reproductor.png)

---

## Qué hace

- **Biblioteca instantánea para miles de canciones:** escaneo paralelo en Rust (`rayon`) + caché caliente (`ultrastage-cache.json`) que abre bibliotecas de más de 4.000 canciones en fracciones de segundo y sincroniza altas o cambios en segundo plano sin congelar la ventana.
- **Búsqueda y 10 modos de ordenación:** búsqueda sin acentos por canción, artista, género o año, índice alfabético `A–Z`, agrupación por artistas, favoritos (`favorites.txt`) y registro automático de reproducciones (`play_stats.json`):
  - Artista (`A → Z` / `Z → A`) y Título (`A → Z`)
  - **Últimas agregadas** (fecha real de incorporación al sistema)
  - **Más cantadas** y **Últimas cantadas**
  - Año (más nuevas / clásicas), Género y Favoritas primero
- **Vista previa con vídeo real:** al seleccionar cualquier canción se reproduce su vídeo y audio en vivo dentro del panel izquierdo, con control de volumen y silencio rápido.
- **Reproductor karaoke profesional:**
  - Barrido exacto **sílaba a sílaba**, soporte completo de **duetos (`P1` / `P2`)** y `#RELATIVE:YES`.
  - Cuenta regresiva `3 · 2 · 1` antes de pausas largas.
  - **Franja negra en alfa ajustable (0–100%)** detrás de las letras para leer cómodo sobre cualquier vídeo.
  - Controles en vivo (`⚙ Controles`): volumen general, tamaño de fuente, sincronización (`±50 ms`), opacidad de fondo, vídeo loop de fondo opcional y **cambio de tono (`±6` semitonos)** en tiempo real sin alterar la velocidad.
- **Voice-Off (voz y música independientes):** si una canción dispone de pistas separadas (`vocals_voiceoff.*` + `instrumental_voiceoff.*` o `#VOCALS`/`#INSTRUMENTAL`), permite regular el volumen de **Voz** y **Música** por separado o silenciar la voz guía con un clic (`🎤 Voz OFF`).
- **YouTube Karaoke al vuelo (`Ctrl+Y`):** busca cualquier canción (con opción de añadir *karaoke* automáticamente) o pega una URL de YouTube y cántala con cambio de tono en vivo.
- **Cola de reproducción (`Ctrl+Q`):** añade canciones locales o de YouTube, reordena y avanza automáticamente al siguiente tema al terminar.
- **100% portable:** toda la configuración (`settings.txt`, `favorites.txt`, `play_stats.json` y cachés) se guarda junto al ejecutable con rutas relativas (`./songs/...`) para llevarlo en un disco o pendrive USB.

---

## Cómo funciona por dentro

UltraStage combina una interfaz ligera en **Tauri 2 + React** (acelerada por GPU en WebView2) con un backend nativo en **Rust** que gestiona el escaneo paralelo, el parseo de letras, las ventanas Win32 y la comunicación IPC persistente con **`mpv`**:

```text
┌──────────────────────────────────────────────────────────────────────┐
│  Frontend (React + TypeScript en WebView2 GPU)                       │
│  ├── Ventana principal ("main"): Biblioteca virtualizada, filtros,   │
│  │   ordenación, vista previa, cola, YouTube y ajustes               │
│  └── Ventana transparente ("player-overlay", owned por "main"):      │
│      Letras sílaba a sílaba (clip-path GPU), franja alfa y HUD       │
└───────────────────────────────┬──────────────────────────────────────┘
                                │ Comandos Tauri async + eventos
┌───────────────────────────────▼──────────────────────────────────────┐
│  Backend Rust (src-tauri/src/)                                       │
│  ├── library.rs / parser.rs : Escaneo paralelo (rayon) + caché v7    │
│  ├── store.rs / paths.rs    : settings.txt, favorites.txt,           │
│  │                            play_stats.json y rutas portables      │
│  ├── youtube.rs             : Búsqueda y descarga 1-clic de yt-dlp   │
│  ├── lib.rs (Win32)         : Ventanas hijas preview_host_hwnd y     │
│  │                            video_host_hwnd sincronizadas          │
│  └── mpv.rs (IPC Named Pipe): Conexiones persistentes a mpv.exe      │
└───────────────────────────────┬──────────────────────────────────────┘
                                │ Named Pipes persistentes + request_id
┌───────────────────────────────▼──────────────────────────────────────┐
│  Motor multimedia externo (mpv.exe + filtro Rubber Band)             │
│  ├── Vista previa  : 1 proceso mpv embebido en preview_host_hwnd     │
│  ├── Modo Normal   : 1 proceso mpv (--wid + --audio-file opcional)   │
│  ├── Modo Voice-Off: 3 procesos mpv sincronizados                    │
│  │                   (vídeo mudo + vocals + instrumental)            │
│  └── Modo YouTube  : 1 proceso mpv + yt-dlp.exe con pitch en vivo    │
└──────────────────────────────────────────────────────────────────────┘
```

### Detalle del flujo paso a paso

1. **Carga instantánea (*stale-while-revalidate*):**
   - Al abrir UltraStage, si existe `ultrastage-cache.json`, se devuelve la lista completa de canciones en memoria en `< 100 ms` sin bloquear la interfaz.
   - En paralelo, un hilo en segundo plano recorre `songs/` con `walkdir` + `rayon` para detectar canciones nuevas, modificadas o eliminadas y actualiza la vista automáticamente.
   - Las miniaturas de carátulas se sirven desde Rust mediante el protocolo local `cover://` con caché reutilizable en `cover_cache/`.

2. **Reproducción de vídeo sin recortes ni parpadeos:**
   - En biblioteca, `preview_host_hwnd` es una ventana hija Win32 posicionada exactamente sobre el recuadro de `VISTA PREVIA` mediante `ResizeObserver` (y se oculta al instante si abres un modal o empiezas a cantar).
   - Al cantar, `video_host_hwnd` ocupa todo el cliente de la ventana principal para que `mpv --wid=...` dibuje el vídeo acelerado por GPU (`--vo=gpu,direct3d --hwdec=auto-safe`), y encima se acopla la ventana transparente `player-overlay` que renderiza las letras con transparencia real y suavizado GPU.

3. **Sincronización milimétrica en Voice-Off (`mpv.rs`):**
   - En canciones con pistas separadas, UltraStage lanza 3 procesos `mpv` arrancados con `--pause=yes`: vídeo sin audio (`--mute=yes --aid=no`), pista vocal (`--vo=null`) y pista instrumental (`--vo=null`).
   - Cada proceso mantiene un **Named Pipe persistente** (`MpvIpcConn` con `disable_event all` y confirmación por `request_id`), evitando pérdidas de comandos o `ERROR_PIPE_BUSY` en Windows.
   - Tras alinear `time-pos`, aplicar volúmenes y tono (`@karaoke_pitch:rubberband=engine=finer:pitch-scale=...`), los 3 procesos se despausan a la vez y se aplica una corrección suave de *drift* cada 2 s si la desviación supera `0,12 s`.

4. **Motor de letras UltraStar (`parser.rs` + `PlayerOverlay.tsx`):**
   - Convierte cada nota (`beat`, `duration`) a segundos reales usando `#BPM`, `#GAP`, `#RELATIVE:YES` y `#VIDEOGAP`, limpiando el marcador de prolongación `~` y separando duetos `P1`/`P2`.
   - El overlay consulta `time-pos` a 25 Hz y anima el progreso sílaba a sílaba con `clip-path` sobre la franja negra translúcida cuyo alfa controla el usuario en tiempo real.

---

## En qué se basa y qué ocupa

| Componente | Función | Peso aprox. | Incluido en el repo |
| :--- | :--- | :---: | :---: |
| **UltraStage** (`Rust + Tauri 2 + React + TypeScript`) | Interfaz GPU (WebView2 nativo de Windows 10/11), parser UltraStar, caché y control Win32 | **~8,7 MB** (`.exe` autónomo) | Sí (código fuente + Release) |
| **[mpv](https://github.com/mpv-player/mpv)** *(obligatorio)* | Motor de vídeo, audio, IPC por Named Pipes y filtro de tono **Rubber Band** | ~110 MB | No (descarga aparte) |
| **[yt-dlp](https://github.com/yt-dlp/yt-dlp)** *(opcional)* | Búsqueda y streaming para **YouTube Karaoke** (descargable en 1 clic desde la app) | ~23 MB | No (descarga aparte) |
| **Biblioteca `songs/`** | Tus propias canciones en formato UltraStar | Según tu colección | No (datos del usuario) |

- **Requisitos:** Windows 10 / 11 (x64) con WebView2 (incluido de serie en Windows moderno).
- **Memoria RAM:** ~40–60 MB en biblioteca (más el proceso `mpv` durante la reproducción).
- No requiere instalar `.NET`, Python ni Node.js para usar el ejecutable portable.

---

## Cómo usarlo (en 3 pasos)

1. Descarga **`UltraStage.exe`** desde **[Releases](../../releases)**.
2. Coloca **`mpv.exe`** (compilación Windows x64 desde [mpv.io](https://mpv.io/installation/) o [shinchiro/mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake/releases)) en la misma carpeta que `UltraStage.exe`.
   - *(Opcional)* Ejecuta `.\scripts\setup-tools.ps1` o usa el botón dentro de `▶ YouTube` en la app para descargar `yt-dlp.exe`.
3. Coloca tus canciones en una subcarpeta `songs\` junto al ejecutable (o pulsa **`Carpeta`** dentro de la app para elegir otra ruta).

```text
UltraStage/
├── UltraStage.exe
├── mpv.exe
├── yt-dlp.exe            (opcional, para YouTube)
├── loop.mp4              (opcional, vídeo de fondo en bucle)
└── songs/
    └── Artista - Canción/
        ├── Artista - Canción.txt
        ├── Artista - Canción.mp4        (o .avi / .mkv / .webm)
        ├── Artista - Canción.mp3        (si el audio va separado o solo audio)
        ├── Artista - Canción.jpg        (carátula)
        ├── instrumental_voiceoff.mp3    (opcional, activa Voice-Off)
        └── vocals_voiceoff.mp3          (opcional, activa Voice-Off)
```

> UltraStage también detecta `audio_normalizado.mp3`, las etiquetas `#VOCALS:` / `#INSTRUMENTAL:` en el `.txt` y pistas `*_voiceoff.wav` / `*_voiceoff.m4a`.

---

## Ecosistema UltraStage: crea tus propias canciones

Para crear o preparar canciones nuevas en formato UltraStar de manera fácil y rápida, también se desarrolló la aplicación complementaria **`UltraStage_song_creator`** *(evolución de UltraStar Song Creator)*:

- **Repositorio:** `https://github.com/kbroxxx/UltraStage_song_creator` *(próximamente publicado)*
- Pensada para generar carpetas listas para soltar directamente dentro de `songs/` y cantarlas al instante en **UltraStage**.

---

## Atajos de teclado

| Atajo | Acción |
| :--- | :--- |
| `Ctrl + F` | Enfocar el buscador |
| `Ctrl + Y` | Abrir búsqueda de **YouTube Karaoke** |
| `Ctrl + Q` | Abrir / cerrar la **Cola de reproducción** |
| `Enter` / Doble clic | Cantar la canción seleccionada |
| `Espacio` | Pausar / reanudar durante la canción |
| `Esc` | Cerrar controles o volver a la biblioteca |
| `F11` | Alternar pantalla completa |

---

## Compilar desde código fuente

Requisitos en Windows 10/11 (x64):
- [Rust](https://rustup.rs/) (`rustc` + `cargo`)
- Microsoft C++ Build Tools (MSVC `vcvars64.bat`)
- [Bun](https://bun.sh/) o [Node.js](https://nodejs.org/) (v20+)

```powershell
# 1. Instalar dependencias de frontend
bun install

# 2. Compilar ejecutable portable autónomo (sin instalador)
bun run tauri build --no-bundle
```

El ejecutable final se genera en `src-tauri\target\release\ultrastage.exe`.

---

## Licencia y créditos

- El código fuente de **UltraStage** se distribuye bajo licencia **[MIT](LICENSE)**.
- Consulta **[THIRD-PARTY.md](THIRD-PARTY.md)** para las licencias de `mpv`, `yt-dlp`, Tauri, React y Rust.
- Este proyecto es independiente y compatible con el formato abierto de archivos `.txt` de UltraStar. **No incluye canciones ni archivos con derechos de autor.**
