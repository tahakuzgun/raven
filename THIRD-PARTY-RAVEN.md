# Third-party components used by Raven

This file lists the outside code, components and assets that Raven adds on top of FilmCraft. The full package list is in
`Cargo.lock` and in the output of `cargo metadata --format-version 1 --locked`. FilmCraft's own third-party notices are in
`NOTICE` and `ATTRIBUTION.md`.

## FilmCraft

- Source: [storytold/filmcraft](https://github.com/storytold/filmcraft) 0.21.1, base commit `017ad66`.
- License: MIT OR Apache-2.0. `LICENSE-MIT`, `LICENSE-APACHE` and `NOTICE` are kept in the repository.
- Use: the base of the application (engine, timeline, interface, `filmcraft-cli`).

## craft-libs

- Source: [storytold/craft-libs](https://github.com/storytold/craft-libs), rev `a754ce614e68eaa6f767c8ede383085666f89264`.
- License: MIT OR Apache-2.0 (the repository ships its own `NOTICE`).
- Use: the `craft-*` packages FilmCraft depends on (`craft-audio`, `craft-video`, `craft-media`, `craft-timeline`,
  `craft-captions`, `craft-color`, `craft-ui`, `craft-psd`, `craft-raw`, `craft-theme`, `craft-doc` and others). Unchanged.

## storytold forks of egui, winit and cpal

- egui: [storytold/egui](https://github.com/storytold/egui), rev `c4550042e06a4bb43b2c453464b21e247e295dff`, version 0.37,
  MIT OR Apache-2.0. `epaint_default_fonts` also carries OFL-1.1 and the Ubuntu Font Licence 1.0; see `NOTICE`.
- winit: `storytold/winit` rev `3fd7ae64762f82a73b78bd24f453f82c4291067d` (Apache-2.0).
- cpal: `storytold/cpal` rev `46a1628163deed5c3304e042897cf061df6e6ab1` (Apache-2.0). Raven's own audio engine uses the
  separate crates.io `cpal 0.18.2`.

## Raven crates

The `crates/raven-*` packages and `apps/raven-cli` are Raven's own code (MIT OR Apache-2.0), not third-party components.
`crates/raven-scene` (`filmcraft-raven-scene`) joins Raven's scene engine to the FilmCraft crates and adds no new third-party
dependency.

At run time some tools call programs that are not part of this repository and come from the user's system: `ffmpeg`,
`yt-dlp`, the `faster-whisper` Python package (transcription), and the Claude, Codex and DeepSeek command-line tools
(`raven yz`).

## Dependencies added by the Raven crates

These packages were not in FilmCraft's base `Cargo.lock`, or were raised to the version Raven needs. Licenses come from
`cargo metadata`.

| Dependency | Version | License | Source and use |
|---|---|---|---|
| `blake3` | 1.8.9 | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception | [BLAKE3](https://github.com/BLAKE3-team/BLAKE3); duplicate-file hashes in `raven-disk`. Used under Apache-2.0 |
| `oxipng` | 9.1.5 | MIT | [oxipng](https://github.com/shssoichiro/oxipng); PNG compression in `raven-gorsel` |
| `trash` | 5.4.2 | MIT | [trash-rs](https://github.com/Byron/trash-rs); moving files to the Recycle Bin in `raven-disk` |
| `image-webp` | 0.2.5 | MIT OR Apache-2.0 | [image-webp](https://github.com/image-rs/image-webp); raised from 0.2.4, WebP encoding in `raven-gorsel` |
| `fontdue` | 0.9.5 | MIT OR Apache-2.0 OR Zlib | [fontdue](https://github.com/mooman219/fontdue); text drawing in `raven-yardimci`, `raven-gpu`, `raven-cli` |
| `libloading` | 0.9.1 | ISC | [rust_libloading](https://github.com/nagisa/rust_libloading); loading Rust script scenes in `raven-calisma` |
| `lyon_tessellation`, `lyon_path`, `lyon_geom` | 1.0.23 / 1.0.19 / 1.0.20 | MIT OR Apache-2.0 | [lyon](https://github.com/nical/lyon); vector fills in `raven-gpu` |
| `rtrb` | 0.4.1 | MIT OR Apache-2.0 | [rtrb](https://github.com/mgeier/rtrb); audio ring buffer in `raven-ses` |
| `cpal` | 0.18.2 | Apache-2.0 | [cpal](https://github.com/RustAudio/cpal); playback in `raven-ses` |
| `symphonia` family | 0.6.1 | MPL-2.0 | [Symphonia](https://github.com/pdeljanov/Symphonia); audio decoding in `raven-ses`. Already in FilmCraft's graph; file-level copyleft, code unchanged |
| `ttf-parser` | 0.25.1 | MIT OR Apache-2.0 | [ttf-parser](https://github.com/harfbuzz/ttf-parser); through `fontdue` |
| `float_next_after` | 1.0.0 | MIT | through `fontdue` |
| `jiff`, `jiff-core`, `jiff-static` | 1.1.1 | Unlicense OR MIT | [jiff](https://github.com/BurntSushi/jiff); through `trash` |
| `urlencoding` | 2.1.3 | MIT | through `trash` |
| `clap`, `clap_builder`, `clap_lex` | 4.6.10 / 4.6.10 / 1.1.2 | MIT OR Apache-2.0 | [clap](https://github.com/clap-rs/clap); through `oxipng` |
| `anstream`, `anstyle-parse`, `anstyle-query`, `anstyle-wincon`, `colorchoice` | 1.0.1 / 1.0.1 / 1.1.6 / 3.0.12 / 1.0.6 | MIT OR Apache-2.0 | through `clap` and `env_logger` |
| `env_logger`, `env_filter` | 0.11.13 / 2.1.0 | MIT OR Apache-2.0 | through `oxipng` |
| `libdeflater`, `libdeflate-sys` | 1.27.1 | Apache-2.0 | [libdeflater](https://github.com/libdeflater/libdeflater); through `oxipng` |
| `zopfli` | 0.8.4 | Apache-2.0 | [zopfli](https://github.com/zopfli-rs/zopfli); through `oxipng` |
| `bitvec`, `radium`, `funty`, `tap`, `wyz` | 1.1.1 / 0.7.0 / 2.0.0 / 1.0.1 / 0.5.1 | MIT | through `oxipng` |
| `terminal_size` | 0.4.4 | MIT OR Apache-2.0 | through `clap` |
| `is_terminal_polyfill`, `once_cell_polyfill`, `utf8parse` | 1.70.2 / 1.70.2 / 0.2.2 | MIT OR Apache-2.0 | through `clap` |
| `arboard` | 3.7.0 | MIT OR Apache-2.0 | [arboard](https://github.com/1Password/arboard); clipboard in the Downloader panel (already in FilmCraft's lock file) |

Packages that FilmCraft already uses did not get a second copy: `anyhow`, `serde`, `serde_json`, `base64`, `image`, `rayon`,
`wgpu 30`, `naga 30`, `pollster`, `bytemuck`.

## Assets

- `assets/fonts/PaytoneOne.ttf`: Vernon Adams, Google Fonts, OFL-1.1. Used for badges and titles in match videos. It has an
  `.attribution` file next to it and a line in `ATTRIBUTION.md`.
- The test images under `crates/raven-yardimci/tests/veri/` are Raven's own drawings and backgrounds (MIT OR Apache-2.0), each
  with an `.attribution` file and a line in `ATTRIBUTION.md`.

## Trademarks

The program is called Raven. The ArtCraft and FilmCraft names and logos are not used in Raven; see `TRADEMARKS.md`. `NOTICE`
and the FilmCraft license texts stay in the repository to show that the code is derived from FilmCraft.
