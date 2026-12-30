# UltraStage

**Reproductor de karaoke portable para Windows**, ultrarrápido y liviano (~8,7 MB), compatible con bibliotecas **UltraStar** (`.txt` + vídeo/audio + carátula), pistas separadas **Voice-Off** y **YouTube Karaoke al vuelo**.

Diseñado para abrir tu biblioteca de miles de canciones en fracciones de segundo y cantar en reuniones o fiestas sin instalaciones, sin configurar micrófonos y directo a pantalla completa.

---

## Qué hace

- **Biblioteca instantánea para miles de canciones:** escaneo paralelo en Rust (`rayon`) + caché caliente (`ultrastage-cache.json`) que abre más de 4.000 canciones en **< 300 ms** y sincroniza cambios en segundo plano sin congelar la ventana.
- **Búsqueda y ordenación avanzada:** búsqueda instantánea sin acentos por canción, artista, género o año, índice alfabético `A–Z`, agrupación por artistas, favoritos (`favorites.txt`), registro automático de reproducciones (`play_stats.json`) y **10 modos de ordenación**:
  - Artista (A → Z / Z → A) y Título (A → Z)
  - **Últimas agregadas** (fecha real de incorporación al sistema)
  - **Más cantadas** y **Últimas cantadas**
  - Año (más nuevas / clásicas), Género y Favoritas primero
- **Vista previa en vivo:** vídeo real con audio embebido en el panel izquierdo con control de volumen independiente y silencio rápido.
- **Reproductor karaoke sobre el vídeo completo:**
  - Letras sincronizadas **sílaba a sílaba**, soporte completo de **duetos (`P1` / `P2`)** y `#RELATIVE:YES`.
  - Cuenta regresiva `3 · 2 · 1` antes de entradas largas.
  - **Franja negra translúcida regulable (0–100%)** detrás de las letras para máxima legibilidad sobre cualquier vídeo.
  - Controles en vivo sobre el vídeo: volumen general, tamaño de fuente, sincronización (`±50 ms`), vídeo loop de fondo opcional y **cambio de tono (pitch `±6` semitonos)** en tiempo real.
- **Voice-Off (control independiente de Voz y Música):** si una canción cuenta con pistas separadas, UltraStage sincroniza los 3 procesos de `mpv` (vídeo + voz + instrumental) con precisión de milisegundos y habilita sliders independientes de **Voz** y **Música**, además de un botón rápido **`🎤 Voz OFF`** en pantalla.
- **YouTube Karaoke al vuelo (`Ctrl+Y`):** busca cualquier tema (añadiendo *karaoke* automáticamente si lo deseas) o pega una URL de YouTube y cántalo con cambio de tono en vivo.
- **Cola de reproducción (`Ctrl+Q`):** añade canciones locales o de YouTube, reordena y reproduce la siguiente automáticamente al terminar.
- **100% portable:** guarda `settings.txt`, `favorites.txt`, `play_stats.json` y cachés junto al ejecutable con rutas relativas (`./songs/...`) para llevar tu karaoke en un disco o pendrive USB.

---

## En qué se basa y qué ocupa

| Componente | Función | Peso aprox. | Incluido en el repo |
| :--- | :--- | :---: | :---: |
| **UltraStage** (`Rust + Tauri 2 + React + TypeScript`) | Interfaz GPU (WebView2 nativo de Windows 10/11), parser UltraStar, caché y control de ventanas Win32 | **~8,7 MB** (`.exe` autónomo) | Sí (código fuente + Release) |
| **[mpv](https://github.com/mpv-player/mpv)** *(obligatorio)* | Motor de vídeo, audio, sincronización IPC por Named Pipes y filtro de tono **Rubber Band** | ~110 MB | No (descarga aparte) |
| **[yt-dlp](https://github.com/yt-dlp/yt-dlp)** *(opcional)* | Búsqueda y streaming para **YouTube Karaoke** (descargable en 1 clic desde la app) | ~23 MB | No (descarga aparte) |
| **Biblioteca `songs/`** | Tus propias canciones en formato UltraStar | Según tu colección | No (datos del usuario) |

- **Sistema operativo:** Windows 10 / 11 (x64) con WebView2 (incluido de serie en Windows moderno).
- **Consumo de memoria:** ~40–60 MB en biblioteca (más el proceso `mpv` durante la reproducción).
- No requiere instalar `.NET`, Python ni Node.js para ejecutar la versión compilada.

---

## Cómo usarlo (versión portable)

1. Descarga **`UltraStage.exe`** desde la pestaña **[Releases](../../releases)** (o compílalo tú mismo).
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

> UltraStage también reconoce `audio_normalizado.mp3`, las etiquetas `#VOCALS:` / `#INSTRUMENTAL:` en el `.txt` y pistas `*_voiceoff.wav` / `*_voiceoff.m4a`.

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
