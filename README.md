<p align="center">
  <img src="assets/app-icon/raven.png" width="128" alt="Raven logo">
</p>

<h1 align="center">Raven · v0.5</h1>

<p align="center"><b>A video editor and a desk of small tools in one Rust program, built to be driven by AI.</b></p>

<p align="center">

[![M8ven Score](https://m8ven.ai/badge/mcp/tahakuzgun-raven-video-editor-gk2nev?v=be04e94602e35fe8419cecbbfd32890c)](https://m8ven.ai/mcp/tahakuzgun-raven-video-editor-gk2nev?s=readme)

</p>

<p align="center">
  <img src="https://img.shields.io/badge/rust-2024-dea584?style=for-the-badge&logo=rust&logoColor=white" alt="Rust 2024">
  <img src="https://img.shields.io/badge/GPU-wgpu-7c5cff?style=for-the-badge" alt="wgpu">
  <img src="https://img.shields.io/badge/AI-MCP%20ready-22c55e?style=for-the-badge" alt="MCP ready">
  <img src="https://img.shields.io/badge/platform-Windows-0078d6?style=for-the-badge&logo=windows&logoColor=white" alt="Windows">
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue?style=for-the-badge" alt="License"></a>
</p>

Raven started as a GPU motion-graphics editor for a cartoon football channel. It is now one window with tabs
for the jobs that used to need five programs: editing video, cutting audio, downloading, shrinking images,
and cleaning the disk. Every tab can also be driven by an AI agent over MCP.

The video editor is built on [FilmCraft](https://github.com/storytold/filmcraft), an open-source non-linear
editor in Rust (MIT OR Apache-2.0). Raven adds its own scene engine on top: a Raven project opens on the
FilmCraft timeline with one clip per scene, so transitions, effects and keyframes go on scene by scene.

## Tabs

| Tab | What it does |
|---|---|
| Library | All projects by channel, with thumbnails, watch and edit buttons. |
| Video | FilmCraft timeline: layers, keyframes and curves, 90+ effects, 30 transitions, color, audio meters. Raven scenes are clips; untouched Raven projects export through Raven's own GPU path. |
| Audio | A waveform editor in the Audacity mould: select, cut, copy, paste, undo, fades, gain, loudness, EQ, filters, noise reduction, compressor, echo, pitch. |
| Downloader | yt-dlp front end: video or audio, quality, a section of a video only, browser cookies for sites that need a login, and a button that sends the file to the audio or video tab. |
| Images | Lossless PNG compression (oxipng), conversion and resizing, keying a magenta or green background, cutting figures out of a drawing sheet. A before/after preview shows the real size change and the measured quality loss. |
| Disk | Drive overview, a size map down to single files, known caches, duplicate files. Deletion only goes to the Recycle Bin. |

The interface is in English, with Turkish as the second language. Raven follows the Windows display language
and the setting can be changed in Settings. More languages will follow.

There is also a small tray program for screenshots (`raven-yakala.exe`: region, full screen, window, MP4 or GIF
recording, color picker, OCR). AI agents reach it through the `raven_yakala` MCP tool.

Tabs start cold. A tab builds its state the first time it opens and drops it when you leave, unless work is
still running there (a download, a scan, an unsaved audio edit).

## Measured

Same 60-second 1080p30 piece of a long video, H.265 at constant quality (QP 23), on a Ryzen 5 9600X with a
Radeon RX 6700 XT:

| Path | Time | Speed | File |
|---|---:|---:|---:|
| Raven scene engine (`raven aktar --hevc`) | 10.1 s | 182 frames/s | 12.9 MB |
| FilmCraft export, Raven preset | 29.0 s | 75 frames/s | 12.9 MB |

Because of this gap, exporting with a Raven preset hands untouched Raven projects to the scene engine. As soon
as a clip gets a transition, an effect or a cut, FilmCraft's own export is used.

The capture tray program sits at 12.5 MB of memory and no measurable CPU when idle (20-second sample). The
editor window uses about 340 MB with the library open and about 480 MB with a project on the timeline; it is
meant to be opened when needed and closed afterwards.

## AI control (MCP)

There are two MCP servers:

- `raven mcp`: 19 tools for scenes, checks, export and the tool tabs (download, images, audio, disk,
  capture). The full list with input schemas is in [`mcp-tools.json`](mcp-tools.json), generated from the
  running server.
- `filmcraft-cli mcp`: drives the open window with the editor's own command set (more than 790 commands:
  timeline, effects, transitions, export). The user has to turn on "Let AI agents use this window" in the
  settings first; an agent never turns it on by itself.

Example setup for Claude Code:

```sh
claude mcp add raven -- "C:\path\to\raven.exe" mcp
```

Tools that touch the machine are careful by default: disk cleanup only reports unless it gets `--uygula`,
deletion goes to the Recycle Bin, and capture runs only when asked.

## Build

Windows 11, Rust stable, FFmpeg and yt-dlp on `PATH`.

```sh
cargo build --release -p filmcraft          # the window (RavenAtolye.exe)
cargo build --release -p raven-cli          # the command line and MCP server (raven.exe)
cargo build --release -p raven-yakala-app   # the capture tray program (raven-yakala.exe)
```

The editor crate is large; a full release build takes a while. The workspace keeps per-package settings
that make rebuilds of the UI crates incremental.

## Status

This is a personal tool that is used every day for real videos, and it changes quickly. Expect rough edges.
Bug reports are welcome.

## License

MIT OR Apache-2.0, the same as FilmCraft. See [LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)
and [NOTICE](NOTICE). Raven is based on FilmCraft by the ArtCraft team. It is not an ArtCraft product and is
not endorsed by them; the ArtCraft brand files are not included in this repository. Third-party material is
listed in [ATTRIBUTION.md](ATTRIBUTION.md) and [UCUNCU-TARAF.md](UCUNCU-TARAF.md).

<details>
<summary><b>Türkçe</b></summary>

Raven, bir çizgi film futbol kanalı için yazılmış GPU hareketli grafik editörü olarak başladı. Şimdi tek
pencerede sekmeler var: video düzenleme, ses kesme, indirme, resim küçültme, disk temizliği ve ekran
yakalama. Her sekmeyi bir yapay zekâ ajanı da MCP üzerinden kullanabiliyor.

Video düzenleyicisi [FilmCraft](https://github.com/storytold/filmcraft) üzerine kurulu (MIT OR Apache-2.0).
Raven projesi FilmCraft zaman çizelgesinde sahne başına bir klip olarak açılıyor. Geçiş, efekt ve keyframe
sahne sahne eklenebiliyor. Düzenlenmemiş Raven projeleri Raven'ın kendi GPU motoruyla dışa aktarılıyor:
aynı 60 saniyelik parça 10 saniyede çıkıyor, FilmCraft yolunda 29 saniye sürüyor. Dosya boyutu ikisinde aynı.

Sekmeler soğuk açılıyor: ilk açılışta kuruluyor, çıkınca bellekten siliniyor. Süren bir iş varsa (indirme,
tarama, kaydedilmemiş ses düzenlemesi) iş bitene kadar duruyor. Ekran yakalama küçük bir arka plan
programı: boşta 12,5 MB bellek kullanıyor.

</details>
