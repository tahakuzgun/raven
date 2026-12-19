# Üçüncü taraf bileşenler ve lisans notu

Bu dosya Raven atölyesinde kullanılan dış kaynaklı kodu, bileşenleri ve varlıkları listeler.
Son güncelleme: 19 Aralık 2026 (Ajan A4).

Tam paket listesi `Cargo.lock` ve `cargo metadata --format-version 1 --locked` çıktısındadır.
Aşağıda proje düzeyindeki kaynaklar ve Raven crate'lerinin eklediği bağımlılıklar var.

## FilmCraft

- Kaynak: `storytold/filmcraft` 0.21.1; bu depo taban commit `017ad66` ile oluşturuldu.
- Lisans: MIT OR Apache-2.0. `LICENSE-MIT`, `LICENSE-APACHE` ve `NOTICE` dosyaları depoda duruyor.
- Kullanım: ana uygulamanın tabanı (motor, zaman çizelgesi, arayüz, `filmcraft-cli`, web).
- Bu adımda FilmCraft kaynak dosyalarına dokunulmadı; `Cargo.toml`, `Cargo.lock`,
  `docs/architecture.md` katman tablosu ve bu listeye Raven crate'leri eklendi.

## craft-libs

- Kaynak: <https://github.com/storytold/craft-libs>, rev `a754ce614e68eaa6f767c8ede383085666f89264`.
- Lisans: MIT OR Apache-2.0 (depo kendi `NOTICE` dosyasıyla gelir).
- Kullanım: FilmCraft'ın `Cargo.toml` içinde bağladığı `craft-*` paketleri (ör. `craft-audio`,
  `craft-video`, `craft-media`, `craft-timeline`, `craft-captions`, `craft-color`, `craft-ui`,
  `craft-psd`, `craft-raw`, `craft-theme`, `craft-doc`). Bu paketlerin kodu değiştirilmedi.
- FilmCraft grafiğinde `acadrust` (MPL-2.0) kullanılmıyor; konuyla ilgili ayrıntı `FILMCRAFT-RAPOR.md` §6'da.

## storytold/egui çatalı

- Kaynak: <https://github.com/storytold/egui>, rev `c4550042e06a4bb43b2c453464b21e247e295dff`.
- Lisans: MIT OR Apache-2.0. `epaint_default_fonts` bileşeni ayrıca OFL-1.1 ve Ubuntu Font Licence 1.0
  taşır; bu fontlarla ilgili bilgi `NOTICE` içinde korunuyor.
- FilmCraft bu çatalın 0.37 sürümünü kullanıyor (`egui`, `eframe`, `ecolor`, `emath`, `epaint`,
  `egui-wgpu`, `egui-winit`, `egui_kittest` vb.).
- Raven panelleri 0.38 için yazılmıştı. Onlar şimdilik `panel` Cargo özelliğinin arkasında ve
  varsayılan olarak kapalı; derlemeye girmiyor. Panel özelliği açıldığında panellerin çatalın
  0.37 API'sine uyarlanması sonraki adım.
- Çerçevenin diğer çatal pin'i `storytold/winit` rev `3fd7ae64762f82a73b78bd24f453f82c4291067d`
  (Apache-2.0). FilmCraft'ın `storytold/cpal` çatalı rev `46a1628163deed5c3304e042897cf061df6e6ab1`
  de Apache-2.0; Raven'ın kendi ses motoru crates.io'daki ayrı `cpal 0.18.2` kopyasını kullanır
  (iki kopya kabul edildi).

## Raven crate'leri

- Kaynak: Raven Video Editor deposu (`test_veri/raven/crates` ve güncel hali `test_veri/raven_yeni/crates`);
  `sahne, model, gpu, ses, yardimci, indirici, gorsel, disk, sesed, altyazi, yz` paketleri
  `crates/raven-*` klasörlerine, eski komut satırı ve kitaplık modülleri `apps/raven-cli` içine alındı.
  `App::A6` ile çalışma alanı (`calisma`, `betik`, `mac`, `sahneler`) `crates/raven-calisma` paketine taşındı;
  FilmCraft kaynağı `crates/raven-scene` (`filmcraft-raven-scene`) yalnız bu Raven kodu ile FilmCraft crate'lerini
  birleştirir, yeni üçüncü taraf bağımlılık eklemez.
- Bunlar Raven projesinin kendi kodu; üçüncü taraf bileşen değil.
- Eski pencere uygulaması (`crates/raven`, `arayuz/`, `eframe` penceresi) bu adımda alınmadı.
- Kaynak dosyalarındaki egui panelleri `panel` özelliği arkasında; çekirdek kod egui'siz derleniyor.
- `raven-altyazi` çalışırken isteğe bağlı olarak `faster-whisper` Python paketini alt süreçle çağırır;
  paket bu depoya dahil değil, kullanıcının ortamından gelir. `raven-yz` ise Claude, Codex ve DeepSeek
  komut satırı araçlarını alt süreçle çalıştırır; bunlar da bu depoya dahil değildir.

## Raven crate'lerinin eklediği bağımlılıklar

Aşağıdaki paketler FilmCraft'ın taban `Cargo.lock` dosyasında yoktu veya Raven'ın bağladığı
sürüme yükseltildi. Lisanslar `cargo metadata` çıktısından alındı.

| Bağımlılık | Sürüm | Lisans | Kaynak / kullanım |
|---|---|---|---|
| `blake3` | 1.8.9 | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception | <https://github.com/BLAKE3-team/BLAKE3>; `raven-disk` kopya dosya özeti. Apache-2.0 seçildi |
| `oxipng` | 9.1.5 | MIT | <https://github.com/shssoichiro/oxipng>; `raven-gorsel` PNG sıkıştırma |
| `trash` | 5.4.2 | MIT | <https://github.com/Byron/trash-rs>; `raven-disk` Geri Dönüşüm Kutusu'na taşıma |
| `image-webp` | 0.2.5 | MIT OR Apache-2.0 | <https://github.com/image-rs/image-webp>; 0.2.4'ten yükseltildi, `raven-gorsel` WebP kodlama |
| `fontdue` | 0.9.5 | MIT OR Apache-2.0 OR Zlib | <https://github.com/mooman219/fontdue>; `raven-yardimci`, `raven-gpu`, `raven-cli` yazı çizimi |
| `libloading` | 0.9.1 | ISC | <https://github.com/nagisa/rust_libloading>; `raven-calisma` Rust betik sahnesi yükleme (FilmCraft'ın 0.8.9 kopyası yanında durur) |
| `lyon_tessellation` | 1.0.23 | MIT OR Apache-2.0 | <https://github.com/nical/lyon>; `raven-gpu` vektör doldurma |
| `lyon_path` | 1.0.19 | MIT OR Apache-2.0 | lyon parçası |
| `lyon_geom` | 1.0.20 | MIT OR Apache-2.0 | lyon parçası |
| `rtrb` | 0.4.1 | MIT OR Apache-2.0 | <https://github.com/mgeier/rtrb>; `raven-ses` ses halkası |
| `cpal` | 0.18.2 | Apache-2.0 | <https://github.com/RustAudio/cpal> (crates.io); `raven-ses` çalma. FilmCraft'ın `storytold/cpal` çatalı ayrı kopya |
| `symphonia` ailesi | 0.6.1 | MPL-2.0 | <https://github.com/pdeljanov/Symphonia>; `raven-ses` ses çözme. FilmCraft grafiğinde 0.6.1 zaten vardı (craft-audio); dosya düzeyi copyleft, kod değiştirilmedi |
| `ttf-parser` | 0.25.1 | MIT OR Apache-2.0 | <https://github.com/harfbuzz/ttf-parser>; `fontdue` transitifi |
| `float_next_after` | 1.0.0 | MIT | <https://gitlab.com/bronsonbdevost/next_afterf>; `fontdue` transitifi |
| `jiff`, `jiff-core`, `jiff-static` | 1.1.1 | Unlicense OR MIT | <https://github.com/BurntSushi/jiff>; `trash` transitifi |
| `urlencoding` | 2.1.3 | MIT | <https://github.com/kornelski/rust_urlencoding>; `trash` transitifi |
| `clap`, `clap_builder`, `clap_lex` | 4.6.10 / 4.6.10 / 1.1.2 | MIT OR Apache-2.0 | <https://github.com/clap-rs/clap>; `oxipng` CLI bağımlılığı (kütüphane olarak derleniyor) |
| `anstream`, `anstyle-parse`, `anstyle-query`, `anstyle-wincon`, `colorchoice` | 1.0.1 / 1.0.1 / 1.1.6 / 3.0.12 / 1.0.6 | MIT OR Apache-2.0 | <https://github.com/rust-cli/anstyle>; `clap`/`env_logger` transitifi |
| `env_logger`, `env_filter` | 0.11.13 / 2.1.0 | MIT OR Apache-2.0 | <https://github.com/rust-cli/env_logger>; `oxipng` transitifi |
| `libdeflater`, `libdeflate-sys` | 1.27.1 | Apache-2.0 | <https://github.com/libdeflater/libdeflater>; `oxipng` transitifi |
| `zopfli` | 0.8.4 | Apache-2.0 | <https://github.com/zopfli-rs/zopfli>; `oxipng` transitifi |
| `bitvec`, `radium`, `funty`, `tap`, `wyz` | 1.1.1 / 0.7.0 / 2.0.0 / 1.0.1 / 0.5.1 | MIT | bitvec ailesi; `oxipng`/`bitvec` transitifi |
| `terminal_size` | 0.4.4 | MIT OR Apache-2.0 | <https://github.com/eminence/terminal-size>; `clap` transitifi |
| `is_terminal_polyfill`, `once_cell_polyfill`, `utf8parse` | 1.70.2 / 1.70.2 / 0.2.2 | MIT OR Apache-2.0 / MIT OR Apache-2.0 / Apache-2.0 OR MIT | `clap` transitifi |
| `arboard` | 3.7.0 | MIT OR Apache-2.0 | <https://github.com/1Password/arboard>; yalnız `panel` özelliği açılınca `raven-indirici` panosu (varsayılan kapalı, FilmCraft lock'unda zaten vardı) |

Zaten FilmCraft grafiğinde olup Raven'ın da kullandığı paketler ayrı kopya oluşturmadı:
`anyhow 1.0.104`, `serde`/`serde_json`, `base64 0.22.1`, `image 0.25.10`, `rayon 1.12.0`,
`wgpu 30.0.1`, `naga 30.0.1`, `pollster 0.4.0`, `bytemuck`, `serde` ailesi.
`wgpu` 30 tek sürümde birleşti.

## Varlıklar

- `varliklar/PaytoneOne.ttf`: Vernon Adams, Google Fonts, OFL-1.1. `raven-yardimci` rozet yazısı
  ve `kur` için kullanılıyor. `.attribution` eşlik dosyası ve `ATTRIBUTION.md` satırı eklendi.
- `crates/raven-yardimci/tests/veri/` altındaki 158 test görseli: Raven projesinin kendi çizim ve
  zemin test verileri (MIT OR Apache-2.0 kabul edildi). Her biri için `.attribution` eşlik dosyası
  ve `ATTRIBUTION.md` satırı eklendi.

## Marka notu

Programın adı Raven olacak. ArtCraft ve FilmCraft marka adları, logoları ve `docs/brand/`
altındaki marka görselleri Raven'da kullanılmayacak. Bu adımda yalnız not düşüldü; marka
dosyalarının temizlenmesi ve adlandırma sonraki adımın işi. `NOTICE` ve FilmCraft lisans
metinleri kaynak kodun türevini belirtmek için depoda duruyor.
