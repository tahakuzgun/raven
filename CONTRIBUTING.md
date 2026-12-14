# Contributing

Thanks for helping improve Raven Video Editor.

## Before opening a change

- Keep changes focused and explain the user-facing reason.
- Do not add media, fonts, icons or other assets unless their license is documented and compatible with MIT or Apache-2.0 distribution. Prefer original or CC0 assets.
- Do not include private paths, credentials, personal projects, or identifying example data.
- Keep CLI help and documentation in English first. Add Turkish translations in the corresponding Turkish documentation.
- Preserve the command-line render path so frame, contact-sheet and MP4 rendering work without opening a window.

## Build

```powershell
$env:CARGO_BUILD_JOBS = '3'
cargo build --release
```

Please describe the platform, graphics adapter, FFmpeg version, and commands used to verify rendering.
