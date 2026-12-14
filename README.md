# Raven Video Editor

[English](README.md) | [Türkçe](README.tr.md)

![Raven Video Editor showing its timeline, preview, layers, and inspector](docs/media/editor-ui.webp)

Raven is a GPU accelerated video editor for editable motion graphics. Build scenes with text, vector shapes, animation, effects, and audio, then render through FFmpeg. A compact command line and MCP interface make focused, reviewable edits easy to automate.

## Features

- Real time wgpu preview with editable scenes, layers, keyframes, masks, and camera moves.
- WGSL effects that reload when edited.
- Timeline editing, audio mixing, and project checks.
- CLI tools for rendering, frame export, and scripted edits.
- MCP server for AI assisted editing with reviewable project files.

## AI editing example

This `raven do` script hides two existing layers, adds a headline and accent line, then animates the headline. Raven can render selected frames for review without opening the editor.

```text
scene motion 14
motion/headline hide
motion/subtitle hide
text motion/agent-title "Edited with a six-line script" size=48 x=1150 y=700
shape motion/agent-rule "M 1150 820 L 1810 820" stroke=#45e6cf width=4
motion/agent-title x=1150:1150,1.2:1200
```

The runnable example is [`examples/ai-edit/agent-edit.txt`](examples/ai-edit/agent-edit.txt). Its review frames are in [`docs/media/ai-edit-frames.png`](docs/media/ai-edit-frames.png). The editing language is evolving. Run `raven do --help` for supported syntax.

## Measured results

| Measurement | Result |
|---|---:|
| Showcase render time | 5.42 s |
| Render speed | 92 frames/s |
| Real time factor | 2.95× |
| `raven.exe` | 14.50 MB |
| `RavenVideoEditor.exe` | 20.72 MB |

Measured on Windows 11 with an AMD Radeon RX 6700 XT. The showcase is 16 seconds at 1920×1080 and 30 fps. H.264 encoding used FFmpeg `libx264`; results vary by GPU, driver, scene, and encoder. Details are in [RAPOR.md](RAPOR.md).

## Quick start

Requirements: Rust, a working wgpu graphics adapter, and FFmpeg on `PATH`.

```powershell
$env:CARGO_BUILD_JOBS = '3'
cargo build --release
cargo run --release --bin raven -- check examples/raven-showcase/RavenShowcase.raven.json
cargo run --release --bin raven -- render examples/raven-showcase/RavenShowcase.raven.json --output showcase.mp4
```

Launch the desktop editor with `target/release/RavenVideoEditor.exe`. English is the default interface language. Set `RAVEN_LANG=tr` for Turkish labels. Turkish CLI aliases remain available.

## Roadmap

- Complete Turkish localization across all editor panels.
- Add reusable scene and effect examples.
- Expand project interchange and platform coverage.

**Demo video: coming soon.** [Preview render (MP4)](docs/media/raven-showcase.mp4)

## License

Dual licensed under MIT or Apache-2.0. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE). See [TRADEMARKS.md](TRADEMARKS.md) for trademark guidance. Dependency notices are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
