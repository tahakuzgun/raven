<p align="center">
  <a href="#english"><img src="https://flagcdn.com/20x15/gb.png" width="20" height="15" alt=""> English</a> &nbsp;|&nbsp; <a href="#turkce"><img src="https://flagcdn.com/20x15/tr.png" width="20" height="15" alt=""> Türkçe</a>
</p>

<p align="center">
  <img src="docs/media/logo.png" width="128" alt="Raven Video Editor logo">
</p>

<h1 align="center">Raven Video Editor</h1>

<p align="center"><b>GPU motion graphics and video editing in Rust, built to be driven by AI.</b></p>

<p align="center">
  <a href="https://github.com/tahakuzgun/raven-video-editor/releases"><img src="https://img.shields.io/github/v/release/tahakuzgun/raven-video-editor?style=for-the-badge&color=f5a524&label=release" alt="Release"></a>
  <img src="https://img.shields.io/badge/rust-2024-dea584?style=for-the-badge&logo=rust&logoColor=white" alt="Rust 2024">
  <img src="https://img.shields.io/badge/GPU-wgpu-7c5cff?style=for-the-badge" alt="wgpu">
  <img src="https://img.shields.io/badge/AI-MCP%20ready-22c55e?style=for-the-badge" alt="MCP ready">
  <img src="https://img.shields.io/badge/platform-Windows-0078d6?style=for-the-badge&logo=windows&logoColor=white" alt="Windows">
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue?style=for-the-badge" alt="License"></a>
</p>

<p align="center"> <a href="#features">Features</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="CLI.md">CLI</a>
</p>
<a name="english"></a>

<p align="center"><img src="docs/media/editor-ui.webp" width="100%" alt="Raven Video Editor showing its timeline, preview, layers, and inspector"></p>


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

---

<a name="turkce"></a>

<details>
<summary><img src="https://flagcdn.com/20x15/tr.png" width="20" height="15" alt=""> <b>Türkçe</b></summary>

## Özellikler

- Düzenlenebilir sahne, katman, anahtar kare, maske ve kamera hareketleriyle gerçek zamanlı wgpu önizlemesi.
- Düzenlendiğinde yeniden yüklenen WGSL efektleri.
- Zaman çizelgesi, ses karıştırma ve proje denetimi.
- Video alma, kare çıkarma ve betikli düzenleme için komut satırı araçları.
- Gözden geçirilebilir proje dosyalarıyla yapay zekâ destekli düzenleme için MCP sunucusu.

## Yapay zekâ ile düzenleme örneği

Bu `raven do` betiği iki eski katmanı gizler, başlık ve vurgu çizgisi ekler, ardından başlığı canlandırır. Raven, inceleme için seçili kareleri masaüstü editörünü açmadan çıkarabilir.

```text
scene motion 14
motion/headline hide
motion/subtitle hide
text motion/agent-title "Edited with a six-line script" size=48 x=1150 y=700
shape motion/agent-rule "M 1150 820 L 1810 820" stroke=#45e6cf width=4
motion/agent-title x=1150:1150,1.2:1200
```

Çalıştırılabilir örnek [`examples/ai-edit/agent-edit.txt`](examples/ai-edit/agent-edit.txt) içindedir. Üretilen kareler [`docs/media/ai-edit-frames.png`](docs/media/ai-edit-frames.png) dosyasındadır. Düzenleme dili gelişmeye devam ediyor. Desteklenen sözdizimi için `raven do --help` komutunu çalıştırın.

## Ölçülen sonuçlar

| Ölçüm | Sonuç |
|---|---:|
| Örnek videonun render süresi | 5,42 sn |
| Render hızı | 92 kare/sn |
| Gerçek zaman katsayısı | 2,95× |
| `raven.exe` | 14,50 MB |
| `RavenVideoEditor.exe` | 20,72 MB |

Ölçüm Windows 11 ve AMD Radeon RX 6700 XT ile yapıldı. Örnek 1920×1080 çözünürlükte, 30 kare/sn hızında ve 16 saniye uzunluğunda. H.264 kodlaması FFmpeg `libx264` ile yapıldı. Sonuçlar ekran kartına, sürücüye, sahneye ve kodlayıcıya göre değişir. Ayrıntılar [RAPOR.md](RAPOR.md) dosyasında.

## Hızlı başlangıç

Gereksinimler: Rust, çalışan wgpu grafik bağdaştırıcısı ve `PATH` üzerinde FFmpeg.

```powershell
$env:CARGO_BUILD_JOBS='3'
cargo build --release
cargo run --release --bin raven -- check examples/raven-showcase/RavenShowcase.raven.json
cargo run --release --bin raven -- render examples/raven-showcase/RavenShowcase.raven.json --output showcase.mp4
```

Masaüstü düzenleyicisini `target/release/RavenVideoEditor.exe` ile başlatın. Varsayılan arayüz dili İngilizcedir. Türkçe etiketler için `RAVEN_LANG=tr` ayarlayın. Türkçe komut takma adları kullanılabilir.

## Yol haritası

- Tüm editör panellerinin Türkçe çevirisini tamamlamak.
- Yeniden kullanılabilir sahne ve efekt örnekleri eklemek.
- Proje aktarım biçimlerini ve platform desteğini genişletmek.

**Tanıtım videosu: yakında.** [Örnek videoyu (MP4) izleyin](docs/media/raven-showcase.mp4)

## Lisans

MIT veya Apache-2.0 lisanslarından biriyle kullanılabilir. [LICENSE-MIT](LICENSE-MIT) ve [LICENSE-APACHE](LICENSE-APACHE) dosyalarına bakın. Marka kullanımı için [TRADEMARKS.md](TRADEMARKS.md) dosyasını inceleyin. Bağımlılık bildirimleri [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) içindedir.

</details>
