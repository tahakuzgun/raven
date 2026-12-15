# Renderer comparison example

This 30-second, 1920×1080, 30 fps composition is provided to reproduce the Raven Video Editor and Remotion render comparison. Both versions use the same self-authored still image and WAV track, plus a title, motion paths, a fade, and a glow effect. No external media is used.

The Raven project is in [`raven/MotionBenchmark.raven.json`](raven/MotionBenchmark.raven.json). The Remotion composition and its pinned package versions are in [`remotion/`](remotion/).

From the repository root, build Raven and render both versions with H.264, CRF 18, `medium`, and AAC at 256 kb/s:

```powershell
New-Item -ItemType Directory -Force .\bench\outputs | Out-Null
cargo build --release --bin raven
cargo run --release --bin raven -- render examples\render-benchmark\raven\MotionBenchmark.raven.json --start 0 --end 30 --output .\bench\outputs\raven.mp4 --quality 18
npm --prefix examples\render-benchmark\remotion install
node examples\render-benchmark\remotion\node_modules\@remotion\cli\remotion-cli.js render examples\render-benchmark\remotion\src\index.tsx MotionBenchmark .\bench\outputs\remotion.mp4 --codec h264 --crf 18 --pixel-format yuv420p --x264-preset medium --audio-codec aac --audio-bitrate 256k --browser-executable "$env:LOCALAPPDATA\Google\Chrome\Application\chrome.exe"
```

The comparison report documents the measured machine, versions, process-tree CPU/GPU/RAM sampling, output properties, and caveats.
