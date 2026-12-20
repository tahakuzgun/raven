# Raven vs Remotion: benchmark results

> This benchmark was run on Raven 0.4 (then called Raven Video Editor). The same scene engine exports untouched
> Raven projects in Raven 0.5. The benchmark sources and the `raven render` command it uses are in the
> [v0.4.0 tag](https://github.com/tahakuzgun/raven/tree/v0.4.0); in 0.5 the export command is `raven aktar`.

Measured 2026-12-15 on this Windows 11 PC. This report records one anonymous, self-authored 30-second composition rendered by both applications. No channel-specific footage, project names, titles, characters, or audio were used.

## System and versions

- OS: Windows 11 Pro, build 26300.
- CPU: AMD Ryzen 5 9600X, 12 logical processors.
- GPU: AMD Radeon RX 6700 XT.
- Raven Video Editor: source version 0.4.0 (public repository commit `ee2ae30`), built into `bench/target`.
- Remotion: 4.0.541.
- Remotion browser: headless Chrome 159.0.8154.59.
- Node.js: v25.9.0.
- Raven FFmpeg: 8.1.1, system build.
- Remotion FFmpeg: 7.1, bundled with Remotion.

## Test composition and encoder settings

The shared scene uses the same generated PNG still, generated WAV audio, title text, geometric paths, eased motion, fade, and glow effect in both compositions. The Raven glow is a WGSL shader; the Remotion counterpart is an SVG blur overlay. The implementations are visually similar, not pixel-identical.

- 30 seconds, 1920×1080, 30 fps, 900 frames.
- H.264 with `libx264`, CRF 18, `medium` preset.
- AAC audio at 256 kb/s.
- Raven renders GPU frames to an FFmpeg pipe. Remotion captures frames through headless Chromium, then encodes them.
- The same output settings were requested. `ffprobe` reports `yuv420p` for Raven and `yuvj420p` for Remotion, so the color range differs. The FFmpeg builds also differ. These results describe this composition and setup.

The matching PNG SHA-256 is `A2C13A36A14AA4D5C72B3727575D9BD0A112AC06BDD0F81A47613F1183848030`. The matching WAV SHA-256 is `E240E439336AA7AF83F81208E59D30D755AA4B297E31664A78BB1FAEFF92F7BC`.

## Render timings

The first row is the first measured process. The second is a back-to-back repeat. OS and driver caches were not cleared. Wall time includes audio mixing, rendering, encoding, and final file writing.

| Engine / run | Wall time | Rendered FPS | Real-time factor | Mean / peak CPU | Peak GPU | Peak working set / private bytes | Output size |
|---|---:|---:|---:|---:|---:|---:|---:|
| Raven / first | 11.393 s | 79.00 | 2.63× | 11.8% / 39.8% | 14.8% (4 samples) | 1823.2 / 2168.8 MiB | 7,072,389 B |
| Raven / repeat | 11.423 s | 78.79 | 2.63× | 7.8% / 29.4% | 12.8% (5 samples) | 1808.6 / 2162.1 MiB | 7,072,389 B |
| Remotion / first | 95.895 s | 9.39 | 0.313× | 4.6% / 15.7% | 5.1% (44 samples) | 2136.1 / 1823.3 MiB | 3,320,298 B |
| Remotion / repeat | 97.136 s | 9.26 | 0.309× | 2.3% / 12.5% | 4.3% (51 samples) | 2423.2 / 2298.0 MiB | 3,320,298 B |

Successful-run averages: Raven 11.408 s, 78.89 fps, 2.63× real time. Remotion 96.516 s, 9.33 fps, 0.311× real time. Raven was 8.46× faster. Peak process-tree working set was 1.78 GiB for Raven and 2.37 GiB for Remotion.

CPU percentages are normalized to the PC's 12 logical processors. RAM values sum the renderer's tracked process tree; Remotion includes Node, Chrome, and FFmpeg. GPU values are peaks from Windows `GPU Engine` performance counters; Raven's shorter runs yielded only four or five samples, so these peaks are coarse.

One intermediate Raven repeat exited with status `-1` after 5.998 seconds and left a 6,999,753-byte partial MP4. It produced no final MP4 and is excluded from the averages. The following complete repeat is recorded above.

### Commands

Run from the public repository root. The benchmark source and assets are in `examples/render-benchmark`.

```powershell
New-Item -ItemType Directory -Force ./bench/outputs | Out-Null
cargo build --release --bin raven
cargo run --release --bin raven -- render examples/render-benchmark/raven/MotionBenchmark.raven.json --start 0 --end 30 --output ./bench/outputs/raven-cold.mp4 --quality 18
npm --prefix examples/render-benchmark/remotion install
node examples/render-benchmark/remotion/node_modules/@remotion/cli/remotion-cli.js render examples/render-benchmark/remotion/src/index.tsx MotionBenchmark ./bench/outputs/remotion-cold.mp4 --codec h264 --crf 18 --pixel-format yuv420p --x264-preset medium --audio-codec aac --audio-bitrate 256k --browser-executable "$env:LOCALAPPDATA/Google/Chrome/Application/chrome.exe"
```

Remotion uses its bundled FFmpeg 7.1. Raven uses the system FFmpeg 8.1.1. Both outputs use H.264 CRF 18, the `medium` preset, and AAC at 256 kb/s. Remotion uses `libfdk_aac`; Raven uses the native AAC encoder.

## AI edit-to-preview loop

The same 152-character request was used for each editor: add a title at `(1200,760)`, fade it in over 0.6 seconds, change the project background to `#102034`, and render a 1920×1080 preview at 5 seconds.

| Editor | Successful loops | Average edit-to-preview wall time | Edit payload | Preview PNG |
|---|---:|---:|---:|---:|
| Raven | 2.887 s, 1.895 s | 2.391 s | 157 chars, about 40 tokens by chars/4 | 284,343 B |
| Remotion | 9.506 s, 8.583 s | 9.045 s | 258 changed TSX chars, about 65 tokens by chars/4 | 316,776 B |

Raven used three `raven do` lines, then `raven frame`. Remotion changed a TSX composition, then ran `remotion still --frame=150`. The Remotion bundle cache was warm from the render benchmark. Timings include the edit operation and preview render, but exclude model inference. Token counts are rough character-count estimates, not tokenizer measurements.

No matching 5–10-minute composition was found for both applications, so no longer render comparison is reported.
