# Raven motion showcase

A 16-second, 1920×1080, 30 fps motion graphics project built only from Raven vector paths, text, and flat shapes. The scene has eased keyframes, orbiting elements, a moving camera, a glow shader pass, an animated progress rail, and a 0.7 second end card transition. It contains no external or third-party media.

From a clean checkout, build Raven and run:

```powershell
raven check examples/raven-showcase/RavenShowcase.raven.json
raven frame examples/raven-showcase/RavenShowcase.raven.json 0 2 4 6 8 10 12 14 16 --output docs/media/frames
raven strip examples/raven-showcase/RavenShowcase.raven.json 0 16 --count 8 --output docs/media/hero-strip.png
raven render examples/raven-showcase/RavenShowcase.raven.json --output docs/media/raven-showcase.mp4
```

`docs/media/hero-frame.png`, `hero-strip.png`, `raven-showcase.mp4`, and `raven-showcase.gif` are generated from this source project. Render performance and asset sizes are recorded in `RAPOR.md`.
