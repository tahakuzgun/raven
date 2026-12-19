<p align="center">
  <img src="docs/media/logo.png" width="128" alt="Raven Video Editor logo">
</p>

<h1 align="center">Raven Video Editor</h1>

<p align="center"><b>GPU motion graphics and video editing in Rust, built to be driven by AI.</b></p>

<p align="center">

[![M8ven Score](https://m8ven.ai/badge/mcp/tahakuzgun-raven-video-editor-gk2nev?v=be04e94602e35fe8419cecbbfd32890c)](https://m8ven.ai/mcp/tahakuzgun-raven-video-editor-gk2nev?s=readme)

</p>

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

<details>
<summary><img src="https://flagcdn.com/24x18/tr.png" width="24" height="18" alt=""> <b>Türkçe</b> (açmak için tıkla)</summary>

## Neden Raven Video Editor?

### Raven vs Remotion

| İçerik | Süre | Remotion | Raven | Hız farkı | Tepe RAM (Remotion / Raven) |
|---|---:|---:|---:|---:|---:|
| Aynı görsel, başlık, şekiller, geçiş, efekt ve ses izini kullanan 1080p30 örneği | 30 sn | 96,5 sn | 11,4 sn | 8,5× | 2,37 / 1,78 GiB |

- Aynı 152 karakterlik düzenleme isteğinde önizleme döngüsü Remotion'da ortalama 9,04 sn, Raven'da 2,39 sn sürdü. Raven düzenlemesi 157 karakter, Remotion TSX değişikliği 258 karakterdi. Kaba tahminle yaklaşık 40 ve 65 token eder.
- Raven anahtar kareleri, kamera hareketlerini, WGSL efektlerini, ses karıştırma ve loudness araçlarını, proje denetleyicisini ve MCP'yi kod yazmadan sunar.
- Render için Raven kareleri GPU'da çizer ve FFmpeg'e boruyla verir. Remotion, her kareyi headless Chromium ile görüntüler ve ardından kodlar.

Bu ölçümde token sayısı karakter sayısının dörde bölünmesiyle yaklaşık hesaplandı. Modelin metin üretme süresi dahil değil. Render ortalaması iki başarılı çalıştırmanın ortalamasıdır. FFmpeg sürümleri ve çıktı renk aralıkları farklıdır. [Komutlar, ham ölçümler ve sınırlamalar](docs/benchmarks/remotion-vs-raven.md) dosyasında.

## Özellikler

- Anahtar kareli metin ve katman hareketleri. [Zaman çizelgesini gör](docs/media/editor-timeline.webp).
- Ayarlanabilir WGSL ışık ve parıltı efektleri. [Efekt denetleyicisini gör](docs/media/editor-effects.webp).
- Ses izi, seviye ve fade kontrolleriyle MP4 dışa aktarma. [Ses ve dışa aktarma penceresini gör](docs/media/editor-audio-export.webp).
- Eksik dosya ve görsel sorunlar için proje denetimi. [Sorun denetleyicisini gör](docs/media/editor-issues.webp).
- Render, kare alma ve betikli düzenleme için [CLI](CLI.md). İnceleyebilir proje dosyalarıyla MCP üzerinden yapay zekâ düzenlemesi. [Çalışan düzenleme betiğini gör](examples/ai-edit/agent-edit.txt).

<table>
<tr>
<td width="50%" align="center"><a href="docs/media/editor-timeline.webp"><img src="docs/media/editor-timeline.webp" alt="Anahtar kare işaretleri, katman özellikleri ve ses izini gösteren Raven zaman çizelgesi" width="100%"></a><br><b>Anahtar kareler</b>. Katmanı seç, animasyonlu özellikleri ve sahne zaman çizelgesini gör.</td>
<td width="50%" align="center"><a href="docs/media/editor-effects.webp"><img src="docs/media/editor-effects.webp" alt="Canlı WGSL Glow efektinin ayarlarını gösteren Raven denetleyicisi" width="100%"></a><br><b>WGSL efektleri</b>. Glow gücünü, eşiğini ve yayılmasını önizlemede ayarla.</td>
</tr>
<tr>
<td width="50%" align="center"><a href="docs/media/editor-audio-export.webp"><img src="docs/media/editor-audio-export.webp" alt="Ses izi karıştırma kontrolleri ve MP4 dışa aktarma penceresi" width="100%"></a><br><b>Ses ve dışa aktarma</b>. Dalga biçiminden seviye ve fade'i ayarla; MP4 durumunu gör.</td>
<td width="50%" align="center"><a href="docs/media/editor-issues.webp"><img src="docs/media/editor-issues.webp" alt="Sorun bulunmadı sonucu gösteren Raven proje denetleyicisi" width="100%"></a><br><b>Proje denetimi</b>. Eksik dosyaları ve zaman çizelgesi sorunlarını kontrol et.</td>
</tr>
</table>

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

## Ölçüm ayrıntıları

Karşılaştırma Windows 11 ve AMD Radeon RX 6700 XT üzerinde, aynı görsel ve ses varlıklarıyla yapıldı. [Komutları, sürümleri, ham ölçümleri ve sınırlamaları incele](docs/benchmarks/remotion-vs-raven.md).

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

<details open>
<summary><img src="https://flagcdn.com/24x18/gb.png" width="24" height="18" alt=""> <b>English</b></summary>

<p align="center"><img src="docs/media/editor-ui.webp" width="100%" alt="Raven Video Editor showing its timeline, preview, layers, and inspector"></p>


## Why Raven Video Editor?

### Raven vs Remotion

| Content | Duration | Remotion | Raven | Speedup | Peak RAM (Remotion / Raven) |
|---|---:|---:|---:|---:|---:|
| Same still image, title, shapes, transition, effect, and audio track at 1080p30 | 30 s | 96.5 s | 11.4 s | 8.5× | 2.37 / 1.78 GiB |

- The same 152-character edit request took an average of 9.04 s from edit to preview in Remotion and 2.39 s in Raven. The Raven edit was 157 characters; the Remotion TSX change was 258 characters (roughly 40 vs. 65 tokens by character count).
- Raven includes keyframes, camera moves, a WGSL effects library, audio mixing and loudness tools, a project checker, and MCP without requiring code for each edit.
- Raven draws on the GPU and pipes frames directly to FFmpeg. Remotion captures each frame with headless Chromium, then encodes the video.

Token counts are rough character-count estimates, not model-tokenizer counts. LLM generation time is excluded. Render times average two successful runs. The FFmpeg builds and output color ranges differ. [Commands, raw runs, and limitations](docs/benchmarks/remotion-vs-raven.md) are documented separately.

Raven is a GPU accelerated video editor for editable motion graphics. Build scenes with text, vector shapes, animation, effects, and audio, then render through FFmpeg. A compact command line and MCP interface make focused, reviewable edits easy to automate.

## Features

- Real time GPU preview with editable scenes, layers, keyframes, masks, and camera moves. [See the keyframe timeline](docs/media/editor-timeline.webp).
- Live WGSL glow controls. [See the effect inspector](docs/media/editor-effects.webp).
- Audio waveforms, per-clip volume and fade controls, and MP4 export. [See audio and export](docs/media/editor-audio-export.webp).
- Project checks for missing files and visual issues. [See the checker](docs/media/editor-issues.webp).
- CLI tools for rendering, frame export, and scripted edits. [Read the CLI guide](CLI.md).
- MCP server for AI-assisted editing with reviewable project files. [See a runnable edit script](examples/ai-edit/agent-edit.txt).

<table>
<tr>
<td width="50%" align="center"><a href="docs/media/editor-timeline.webp"><img src="docs/media/editor-timeline.webp" alt="Timeline with keyframe indicators, layer inspector, and audio track" width="100%"></a><br><b>Keyframed timeline.</b> Select a layer to see its animated properties and scene timing.</td>
<td width="50%" align="center"><a href="docs/media/editor-effects.webp"><img src="docs/media/editor-effects.webp" alt="Raven inspector showing live WGSL Glow controls" width="100%"></a><br><b>WGSL effects.</b> Adjust Glow strength, threshold, and spread in the inspector.</td>
</tr>
<tr>
<td width="50%" align="center"><a href="docs/media/editor-audio-export.webp"><img src="docs/media/editor-audio-export.webp" alt="Audio waveform mixer controls and MP4 export dialog" width="100%"></a><br><b>Audio and export.</b> Set clip level and fades; see the MP4 export result.</td>
<td width="50%" align="center"><a href="docs/media/editor-issues.webp"><img src="docs/media/editor-issues.webp" alt="Raven project checker with no issues found" width="100%"></a><br><b>Project checker.</b> Check for missing files and timeline issues.</td>
</tr>
</table>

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

## Benchmark details

The comparison used the same image and audio assets on Windows 11 with an AMD Radeon RX 6700 XT. [Read the commands, versions, raw runs, and limitations](docs/benchmarks/remotion-vs-raven.md).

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

</details>
