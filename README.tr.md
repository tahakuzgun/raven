# Raven Video Editor

<p align="center"><img src="docs/media/logo.png" width="112" alt="Raven Video Editor logosu"></p>

Raven, hareketli grafikler için GPU hızlandırmalı video düzenleyicisidir. Ayrıntılı genel bakış için [ana README'nin Türkçe bölümünü](README.md#turkce) açın.

## Neden Raven Video Editor?

| İçerik | Süre | Remotion | Raven | Hız farkı | Tepe RAM (Remotion / Raven) |
|---|---:|---:|---:|---:|---:|
| Aynı görsel, başlık, şekiller, geçiş, efekt ve ses izini kullanan 1080p30 örneği | 30 sn | 96,5 sn | 11,4 sn | 8,5× | 2,37 / 1,78 GiB |

- Aynı 152 karakterlik istekten önizleme almak ortalama Remotion'da 9,04 sn, Raven'da 2,39 sn sürdü. Raven düzenlemesi 157, Remotion TSX değişikliği 258 karakterdi. Kaba token tahmini 40 ve 65'tir.
- Raven; anahtar kareleri, kamera hareketlerini, WGSL efektlerini, ses karıştırma ve loudness araçlarını, proje denetimini ve MCP'yi kod yazmadan sunar.
- Raven kareleri GPU'da çizip doğrudan FFmpeg'e aktarır. Remotion her kareyi headless Chromium ile görüntüler, sonra videoyu kodlar.

Token sayıları karakter sayısının dörde bölünmesiyle yaklaşık hesaplandı. Modelin metin üretme süresi dahil değil. FFmpeg sürümleri ve çıktı renk aralıkları farklıdır. [Komutları, ham ölçümleri ve sınırlamaları gör](docs/benchmarks/remotion-vs-raven.md).

## Özellikler

- Anahtar kareli zaman çizelgesi ve katman denetimi. [Ekran görüntüsünü aç](docs/media/editor-timeline.webp).
- Canlı WGSL Glow ayarları. [Efekt panelini aç](docs/media/editor-effects.webp).
- Ses dalga biçimi, klip seviyesi ve fade ayarları, MP4 dışa aktarma. [Ses ve dışa aktarma ekranını aç](docs/media/editor-audio-export.webp).
- Eksik dosya ve görsel sorunlar için proje denetimi. [Denetleyici panelini aç](docs/media/editor-issues.webp).

<table>
<tr>
<td width="50%" align="center"><a href="docs/media/editor-timeline.webp"><img src="docs/media/editor-timeline.webp" alt="Anahtar kare işaretleri ve ses izini gösteren Raven zaman çizelgesi" width="100%"></a><br><b>Anahtar kareler.</b> Animasyonlu özellikleri seçili katmanın yanında gör.</td>
<td width="50%" align="center"><a href="docs/media/editor-effects.webp"><img src="docs/media/editor-effects.webp" alt="WGSL Glow efektinin ayarlarını gösteren Raven denetleyicisi" width="100%"></a><br><b>WGSL efektleri.</b> Glow gücünü ve yayılmasını önizlemede ayarla.</td>
</tr>
<tr>
<td width="50%" align="center"><a href="docs/media/editor-audio-export.webp"><img src="docs/media/editor-audio-export.webp" alt="Ses seviyesi, fade ve MP4 dışa aktarma penceresi" width="100%"></a><br><b>Ses ve dışa aktarma.</b> Dalga biçiminde seviye ve fade ayarlarını gör.</td>
<td width="50%" align="center"><a href="docs/media/editor-issues.webp"><img src="docs/media/editor-issues.webp" alt="Sorun bulunmadı sonucunu gösteren Raven proje denetleyicisi" width="100%"></a><br><b>Proje denetimi.</b> Eksik dosyaları ve zaman çizelgesi sorunlarını bul.</td>
</tr>
</table>
