<p align="center">
  <img src="docs/media/logo.png" width="128" alt="Raven Video Editor logosu">
</p>

<h1 align="center">Raven Video Editor</h1>

<p align="center"><b>Rust ile yazılmış, ekran kartında çizen ve yapay zekâyla yönetilmek için tasarlanmış hareketli grafik ve video editörü.</b></p>

<p align="center"><a href="README.md"><img src="https://flagcdn.com/20x15/gb.png" width="20" height="15" alt="English"> English</a> · <img src="https://flagcdn.com/20x15/tr.png" width="20" height="15" alt="Türkçe"> Türkçe</p>

<p align="center"><img src="docs/media/editor-ui.webp" width="100%" alt="Raven Video Editor zaman çizelgesi, önizleme, katmanlar ve özellikler paneli"></p>


Raven, düzenlenebilir hareketli grafikler için GPU hızlandırmalı bir video düzenleyicisidir. Metin, vektör şekiller, animasyon, efekt ve sesle sahneler hazırlayıp FFmpeg ile video alın. Komut satırı ve MCP arayüzü, küçük ve gözden geçirilebilir düzenlemeleri otomatikleştirir.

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
