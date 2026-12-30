# Componentes de terceros y créditos

UltraStage es código propio bajo licencia **MIT** (ver [LICENSE](LICENSE)), construido sobre las siguientes tecnologías abiertas y herramientas externas:

## Herramientas externas (no incluidas en este repositorio)

- **[mpv](https://github.com/mpv-player/mpv)** *(obligatorio en tiempo de ejecución)*
  Motor de reproducción de vídeo y audio controlado mediante Named Pipes IPC, incluyendo el filtro de cambio de tono **Rubber Band** (`rubberband`).
  Licencia: GPLv2+ / LGPLv2.1+ según la compilación utilizada.
  Si redistribuyes un paquete con `mpv.exe` incluido, acompaña los avisos de licencia y la referencia al código fuente exigidos por tu compilación concreta de `mpv`.

- **[yt-dlp](https://github.com/yt-dlp/yt-dlp)** *(opcional — solo para YouTube Karaoke)*
  Utilizado para buscar y resolver streams de YouTube al vuelo.
  Licencia: The Unlicense (dominio público).

## Stack de la aplicación

- **[Rust](https://www.rust-lang.org/)** — MIT / Apache-2.0
- **[Tauri v2](https://v2.tauri.app/)** — MIT / Apache-2.0
- **[React](https://react.dev/)** & **[Vite](https://vite.dev/)** — MIT
- **[Rayon](https://github.com/rayon-rs/rayon)**, **[WalkDir](https://github.com/BurntSushi/walkdir)**, **[Serde](https://serde.rs/)**, **[image-rs](https://github.com/image-rs/image)**, **[reqwest](https://github.com/seanmonstar/reqwest)**, **[windows-sys](https://github.com/microsoft/windows-rs)** — MIT / Apache-2.0

## Formato de canciones

- Compatible con el formato abierto de archivos `.txt` de la comunidad **UltraStar** (`#TITLE`, `#ARTIST`, `#BPM`, `#GAP`, `#VIDEO`, `#MP3`/`#AUDIO`, `#VIDEOGAP`, `#RELATIVE`, duetos `P1`/`P2`, etc.).
- **Este repositorio no incluye canciones ni material con derechos de autor.** Cada usuario aporta su propia biblioteca local.
