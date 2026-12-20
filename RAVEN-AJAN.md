# Raven'ı yapay zekâ ile sürmek

Bu dosya, Raven'ı kullanan ajanlar (Claude, DeepSeek, Codex) için. Raven iki parçadan oluşuyor:

- **Pencere** (`RavenStudio.exe`, FilmCraft tabanlı): başlık çubuğunda sekmeler (Library, Video, Audio, Downloader, Images,
  Disk), sağda yapay zekâ paneli. Video sekmesi video editörü (zaman çizelgesi, keyframe, efekt, geçiş, renk). Arayüz İngilizce,
  Türkçe ikinci dil; Windows diline göre seçilir.
- **Komut satırı** (`raven.exe`): maç videosu sahneleri, denetim, indirme, görsel ve ses araçları. Resme bakmadan çalışmak için.

Kural: önce yazılı araçlar, en sonda tek bakış. Kareye bakmak pahalı; denetim çıktısı ucuz.

## Komut satırı (raven)

| İş | Komut |
|---|---|
| Senaryoyu kurmadan doğrula | `raven kur --kontrol senaryo.json` |
| Senaryodan bütün videoyu kur | `raven kur senaryo.json --proje <yol.raven.json> [--sahne k1,c6]` |
| Yerleşim ve kural denetimi | `raven denetle <proje> --derin --yerlesim` |
| Çizimin ayak noktası, kesik kenar | `raven poz <dosya/klasör>` |
| Tek kare / şerit | `raven kare <proje> <sn>`, `raven serit <proje> <a> <b> --adet 8` |
| Ses seviyesi kuralı | `raven ses-olc <proje>` |
| MP4 | `raven aktar <proje>` |
| İndir | `raven indir <url> [--mp4|--mp3]`, `raven indir --bilgi <url>` |
| Görsel | `raven gorsel sikistir|donustur|anahtarla|kes ...` |
| Ses | `raven ses bilgi|kes|normallestir|donustur|konusma|dalga ...` |
| Altyazı | `raven altyazi <dosya> --srt --json [--ipucu "oyuncu adları"]` |
| Disk | `raven disk tara|onbellek|kopya ...` (silme yalnız Geri Dönüşüm Kutusu'na, `--uygula` ile) |
| Başka bir ajanı çalıştır | `raven yz <claude|codex|deepseek> "mesaj" [--klasor <yol>]` |

Senaryo biçimi: `RavenStudio/TASARIM-SENARYO.md`. Sahneler anlamsal yazılır (kim, poz, yer, vurucu, sonuc, yon); piksel yazılmaz.
Denetim satırları düzeltmeyi söyler ("katmanı 40 px sola al", "'ucuyor' pozu yok, var olanlar: ...").

## Pencere (FilmCraft komutları)

- `filmcraft-cli commands` ve `filmcraft-cli describe <komut>`: 790'dan fazla komut (kurgu, efekt, geçiş, dışa aktarma).
- Başsız: `filmcraft-cli --project x.fcproj exec <komut> <json>`, `... export out.mp4 --start 0 --end 3`.
- Açık pencereyi sürmek: `filmcraft-cli mcp` (canlı mod). Kullanıcının Ayarlar > Yapay zekâ entegrasyonları > "Yapay zekâ ajanlarının bu
  pencereyi kullanmasına izin ver" ayarını açması gerekir. Ajan bu ayarı kendisi açmaz.
- Raven maç sahnesini zaman çizelgesine klip olarak koymak: `file.newRavenScene {"path": "<proje>.raven.json"}`, sonra
  `timeline.place`. Klibe efekt: `effects.apply {"clips":[id],"effect":"Gaussian Blur"}`. Proje dosyası değişince klip kendini yeniler.
- Raven sekmeleri: `window.raven.tab.<video|audio|downloader|images|disk|subtitles>`, `window.raven.assistant.toggle`.

## Maç videosu akışı (az token)

`Kanallar/.claude/skills/raven-mac-videosu/SKILL.md` §0. Kısaca: `hazirla.py` (kliplerin indirilmesi, spikerin yazıya dökülmesi,
olaylar.md) -> Opus hikâye ve söz -> senaryo.json (DeepSeek yazabilir) -> `kur --kontrol` -> `kur` -> `denetle` -> tek bakış.
