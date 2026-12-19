//! `raven` komut satırı. Claude uygulamasındaki oturum programı buradan yönetir: nereye bakıldığını okur,
//! kare alır, katman değiştirir, ekranı bir ana götürür. Değişiklik açık pencerede anında görünür.

mod orient;
mod ortam;
mod render;

pub use raven_calisma::{betik, calisma, kutuphane, mac, sahneler, studyo};

use anyhow::{Context, Result, bail};
use raven_model::oturum::{self, Git};
use raven_gpu::pencresiz;
use raven_model::{Proje, UZANTI};
use calisma::{Calisma, Kareci, hedef_boyutu, kok};
use ortam::Makine;
use raven_yardimci::Komut;
use raven_yardimci::mcp::Ortam;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

const YARDIM: &str = "raven <komut>   ([proje] verilmezse pencerede açık olan proje)
  projeler                              kütüphanedeki projeler
  nerede                                pencerede hangi proje, saniye, sahne, katman
  git [proje] <sn> [mesaj] [--aralik a b] [--oynat]   penceredeki ekranı o ana götür / o bölümü döngüde izlet
  serit [proje] <a> <b> [--adet 8]      a-b saniyeleri arasından karelerin tek resimlik şeridi (ucuz bakış)
  ozet [proje] [sn]                     projenin özeti; sn verilirse o andaki katmanlar
  sahne [proje] <sahne-id>              bir sahnenin tam JSON'u
  kare [proje] <sn...> [--genislik N] [--cikti klasor]
  duzenle [proje] <komutlar.json | ->   katman/sahne/ses komutları (hepsi ya da hiçbiri)
  geri-al [proje]
  notlar [proje]                        pencerede bırakılan notlar
  duzeldi [proje] <not-no> <ne yapıldı>
  denetle [proje] [--derin] [--yerlesim]   sorunları bul (--yerlesim: çizim listesinden yerleşim denetimi)
  poz <dosya|klasör>... [--json]        çizimlerin poz kartı: ayak, oran, top, kesik kenar
  aktar [proje] [--bas sn] [--son sn] [--cikti x.mp4] [--kalite 17] [--hevc] [--telefon]   (--telefon: <ad>_telefon.mp4, 30 MB altı)
  ses-olc [proje]                       ses izlerinin ortalama seviyesi (dB); efekt şarkıdan 12-17 dB altında mı
  yeni <ad> [yatay|dikey|kisa|rust]
  olc [proje]                           çizim hızını ve belleği ölç
  aktar-orient                          Orient Express uyku videosunu Studyo'dan aktar
  kutuphane [kategori] [--gizli]        projeler ve videolar, kategorileriyle
  kategori ekle <Kanal/Alt> | sil <k> | adlandir <eski> <yeni> | sirala <k1> <k2> ...
  tasi <dosya> <Kanal/Alt>              öğeyi kategoriye taşı
  gizle <dosya> | goster <dosya>        kütüphanede gizle/göster (dosya silinmez)
  yap [proje] [--goster] [--yardim]     kısa komutlarla düzenle (komutlar standart girişten, satır satır)
  kur <senaryo.json> [--proje <yol>] [--sahne a,b]   anlamsal senaryodan projeyi kur
  kur --kontrol <senaryo.json>          kurmadan senaryoyu doğrula (hataları ve düzeltmeleri yazar)
  mcp                                   araç sunucusu (stdio)
  indir <url> [--mp4 [--cozunurluk en|1080|720|480]] [--mp3 [--kalite 128|192|320]]
        [--m4a] [--wav] [--klasor <yol>] [--sablon <şablon>] [--liste] [--altyazi] [--resim]
                                        yt-dlp + ffmpeg ile video / MP3 / M4A / WAV indir
  indir --bilgi <url>                   başlık, süre, kanal, küçük resim, biçimler, oynatma listesi
  gorsel <islem> ...                    sıkıştır (oxipng), dönüştür, magenta anahtarla, çizim sayfası kes
                                        ayrıntı: raven gorsel --yardim
  disk tara <yol> [--ilk 50]            klasör ağacı, en büyük dosya ve klasörler
  disk onbellek [<yol>] [--uygula]      bilinen önbellekler; --uygula: Geri Dönüşüm Kutusu'na taşı
  disk kopya <yol> [--uygula]           kopya dosya grupları; --uygula: ilkini tut, kalanını taşı
  ses <islem> ...                       ses editörü: bilgi, kes, normallestir, donustur, konusma, dalga
                                        ayrıntı: raven ses --yardim
  yz <claude|codex|deepseek> \"mesaj\" [--klasor <yol>] [--model <ad>] [--devam <gecmis.json>]
                                        yapay zekâ ajanını çalıştır, akışı terminale yaz
  altyazi <dosya> [--model small] [--dil tr] [--ipucu \"...\"] [--srt] [--vtt] [--json] [--cikti klasör]
                                        konuşmadan kelime zamanlı altyazı (faster-whisper); ayrıntı: raven altyazi --yardim

duzenle örneği: [{\"komut\":\"katman_degistir\",\"sahne\":\"s01\",\"katman\":\"k1\",\"alan\":\"opaklik\",\"deger\":0.5}]
komutlar: katman_degistir, katman_ekle, katman_sil, katman_sirala, anahtar_koy, sahne_ekle, sahne_degistir,
sahne_sil, sahne_kopyala, ses_klip_ekle, ses_klip_degistir, ses_klip_sil, proje_degistir";

fn main() {
    if let Err(e) = calis() {
        eprintln!("hata: {e:#}");
        std::process::exit(1);
    }
}

/// `--ad deger` seçeneğini listeden çıkarır.
fn secenek(a: &mut Vec<String>, ad: &str) -> Option<String> {
    let i = a.iter().position(|x| x == ad)?;
    let v = a.get(i + 1).cloned();
    a.drain(i..(i + 2).min(a.len()));
    v
}
fn bayrak(a: &mut Vec<String>, ad: &str) -> bool {
    let n = a.len();
    a.retain(|x| x != ad);
    n != a.len()
}
fn sayi(s: Option<String>) -> Result<Option<f64>> {
    s.map(|v| v.parse::<f64>().with_context(|| format!("sayı değil: {v}"))).transpose()
}

/// Kare ve aktarma öncesi eksik fontları standart hataya tek satır uyarı olarak yazar.
fn eksik_font_uyar(yol: &Path) -> Result<()> {
    let p = Proje::oku(yol)?;
    if let Some(dizin) = yol.parent() {
        for m in raven_yardimci::denetim::font_uyarilari(&p, dizin) {
            eprintln!("uyarı: {m}");
        }
    }
    Ok(())
}

/// İlk argüman proje dosyasıysa o, değilse pencerede açık olan proje.
fn proje_al(a: &mut Vec<String>) -> Result<PathBuf> {
    let yol = if a.first().is_some_and(|s| s.ends_with(UZANTI)) {
        PathBuf::from(a.remove(0))
    } else {
        oturum::durum_oku().proje.context("pencerede açık proje yok: proje dosyasını ver")?
    };
    Ok(std::path::absolute(yol)?)
}

fn calis() -> Result<()> {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    if a.is_empty() {
        println!("{YARDIM}");
        return Ok(());
    }
    let komut = a.remove(0);
    match komut.as_str() {
        "mcp" => raven_yardimci::mcp::sun(&mut Makine::default())?,
        "indir" => indir(&mut a)?,
        "gorsel" => print!("{}", raven_gorsel::komut::komut(&a)?),
        "disk" => disk(&mut a)?,
        "ses" => print!("{}", raven_sesed::komut::komut(&a)?),
        "yz" => raven_yz::komut::calistir(&a)?,
        "altyazi" => print!("{}", raven_altyazi::komut::komut(&a)?),
        // Projenin varlıklarını ortak depoya taşır (aynı dosya tek kez, saydam klipler küçük WebM). `--uygula` olmadan yalnız plan.
        "depola" => {
            let uygula = bayrak(&mut a, "--uygula");
            let proje = proje_al(&mut a)?;
            print!("{}", raven_yardimci::depo::proje_depola(&proje, uygula)?);
        }
        "projeler" => {
            for p in kutuphane::tara().projeler {
                println!("{} | {} | {:.0} sn | {}", p.ad, p.kategori, p.sure, p.yol.display());
            }
        }
        "kutuphane" => {
            let gizli = bayrak(&mut a, "--gizli");
            let k = kutuphane::kayitlar(&kutuphane::tara(), &raven_model::dizin::Dizin::oku(&kok()));
            let mut secilen: Vec<_> = k.iter().filter(|x| x.gizli == gizli && a.first().is_none_or(|u| kutuphane::altinda(&x.kategori, u))).collect();
            secilen.sort_by(|x, y| x.kategori.cmp(&y.kategori).then(x.ad.cmp(&y.ad)));
            for x in &secilen {
                let yon = x.boyut.map_or("?", |(w, h)| if h > w { "dikey" } else { "yatay" });
                let tur = if x.proje.is_some() { "proje" } else if x.studyo.is_none() { "video" } else if x.mp4_var { "stüdyo" } else { "stüdyo (MP4 yok)" };
                // Projede İzle'nin açacağı dosya da yazılır (yoksa "MP4 yok").
                let izle = if x.proje.is_some() { x.izle.as_ref().map_or(" | MP4 yok".to_string(), |y| format!(" | izle: {}", y.display())) } else { String::new() };
                println!("{} | {tur} | {yon} | {}{izle}", x.kategori, x.anahtar);
            }
            println!("{} öğe", secilen.len());
        }
        "kategori" => {
            let al = |i: usize| a.get(i).map(String::as_str).context("eksik argüman");
            match al(0)? {
                "ekle" => kutuphane::kategori_ekle(al(1)?)?,
                "sil" => kutuphane::kategori_sil(al(1)?)?,
                "adlandir" => kutuphane::kategori_adlandir(al(1)?, al(2)?)?,
                "sirala" => kutuphane::kategori_sirala(&a[1..])?,
                x => bail!("bilinmeyen işlem: {x}"),
            }
        }
        "tasi" | "gizle" | "goster" => {
            let dosya = a.first().context("dosya ver")?;
            let kok = kok();
            let tam = if Path::new(dosya).is_absolute() { PathBuf::from(dosya) } else { kok.join(dosya) };
            // Eski videolar dosya değil kimlikle anılır: "Studyo/<ad>".
            let anahtar = if dosya.starts_with("Studyo/") && !tam.exists() {
                dosya.clone()
            } else {
                if !tam.exists() {
                    bail!("dosya yok: {}", tam.display());
                }
                raven_model::dizin::anahtar(&kok, &tam)
            };
            match komut.as_str() {
                "tasi" => kutuphane::tasi(&anahtar, a.get(1).context("kategori ver")?)?,
                x => kutuphane::gizle(&anahtar, x == "gizle")?,
            }
        }
        "kur" => {
            let kontrol = bayrak(&mut a, "--kontrol");
            let sahne = secenek(&mut a, "--sahne");
            let proje = secenek(&mut a, "--proje").map(PathBuf::from);
            let senaryo = a.first().context("senaryo dosyası ver: raven kur <senaryo.json> [--proje <yol>] [--sahne a,b] [--kontrol]")?;
            if kontrol {
                print!("{}", raven_yardimci::kur::kontrol(Path::new(senaryo))?);
                return Ok(());
            }
            let secili: Vec<String> = sahne.map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()).unwrap_or_default();
            print!("{}", raven_yardimci::kur::kur(Path::new(senaryo), proje, &secili)?);
        }
        "yap" => {
            if bayrak(&mut a, "--yardim") {
                println!("{}", raven_yardimci::kisa::YARDIM);
                return Ok(());
            }
            let goster = bayrak(&mut a, "--goster");
            let bakma = bayrak(&mut a, "--bakma");
            let cikti = secenek(&mut a, "--cikti").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("raven_serit.png"));
            let mut komutlar = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut komutlar)?;
            let komutlar = komutlar.trim_start_matches('\u{feff}');
            let proje = if komutlar.trim_start().starts_with("yeni ") { None } else { Some(proje_al(&mut a)?) };
            let (metin, serit) = raven_yardimci::mcp::yap_calistir(&mut Makine::default(), proje, komutlar, !bakma, goster)?;
            print!("{metin}");
            if let Some(png) = serit {
                std::fs::write(&cikti, png)?;
                println!("Şerit: {}", cikti.display());
            }
        }
        // Bitmiş videoyu düzenlenebilir projeye çevirir (karttaki "Düzenle" ile aynı iş).
        "duzenlemeye-ac" => {
            let video = PathBuf::from(a.first().context("video ver")?);
            let ad = video.file_stem().and_then(|x| x.to_str()).unwrap_or("video").to_string();
            let kategori = a.get(1).cloned().unwrap_or_else(|| "Geçmiş videolar".into());
            println!("{}", kutuphane::duzenlemeye_ac(&video, &ad, &kategori, a.get(2).map(String::as_str))?.display());
        }
        "nerede" => {
            let d = oturum::durum_oku();
            let Some(p) = d.proje else {
                println!("pencerede açık proje yok");
                return Ok(());
            };
            let notlar = oturum::notlar_oku(&p).iter().filter(|n| !n.cozuldu).count();
            println!("proje: {}", p.display());
            println!("an: {:.2} sn{}, sahne: {}, katman: {}", d.t, if d.oynuyor { " (oynuyor)" } else { "" }, d.sahne, if d.katman.is_empty() { "-" } else { &d.katman });
            if let Some([x, y]) = d.aralik {
                println!("seçili aralık: {x:.2} - {y:.2} sn");
            }
            println!("açık not: {notlar}");
        }
        "git" => {
            let oynat = bayrak(&mut a, "--oynat");
            let aralik = match a.iter().position(|x| x == "--aralik") {
                Some(i) => {
                    let v: Vec<f64> = a.iter().skip(i + 1).take(2).filter_map(|x| x.parse().ok()).collect();
                    if v.len() != 2 {
                        bail!("--aralik iki saniye ister");
                    }
                    a.drain(i..i + 3);
                    Some([v[0], v[1]])
                }
                None => None,
            };
            let proje = proje_al(&mut a)?;
            let t = sayi(a.first().cloned())?.or(aralik.map(|x| x[0])).context("saniye ver")?;
            oturum::git_iste(&Git { proje, t, mesaj: a.get(1..).map(|m| m.join(" ")).unwrap_or_default(), aralik, oynat })?;
        }
        "serit" => {
            let adet = sayi(secenek(&mut a, "--adet"))?.unwrap_or(8.0).clamp(2.0, 24.0) as usize;
            let genislik = sayi(secenek(&mut a, "--genislik"))?.unwrap_or(1200.0) as u32;
            let cikti = secenek(&mut a, "--cikti").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("raven_serit.png"));
            let yol = proje_al(&mut a)?;
            let bas = sayi(a.first().cloned())?.context("başlangıç saniyesi ver")?;
            let son = sayi(a.get(1).cloned())?.context("bitiş saniyesi ver")?;
            std::fs::write(&cikti, Kareci::yeni()?.serit(&yol, bas, son, adet, genislik)?)?;
            println!("{}", cikti.display());
        }
        "yeni" => {
            let ad = a.first().context("ad gerekli")?;
            let sablon = match a.get(1).map(String::as_str) {
                Some("dikey") => kutuphane::Sablon::Dikey,
                Some("kisa") => kutuphane::Sablon::DikeyKisa,
                Some("rust") => kutuphane::Sablon::RustSahne,
                _ => kutuphane::Sablon::Yatay,
            };
            println!("{}", kutuphane::yeni(ad, sablon)?.display());
        }
        "ozet" => {
            let p = Proje::oku(&proje_al(&mut a)?)?;
            println!("{}", raven_yardimci::ozet(&p, sayi(a.first().cloned())?));
        }
        "sahne" => {
            let p = Proje::oku(&proje_al(&mut a)?)?;
            let id = a.first().context("sahne id ver")?;
            let s = p.sahneler.iter().find(|s| &s.id == id).context("böyle bir sahne yok")?;
            println!("{}", serde_json::to_string_pretty(s)?);
        }
        "duzenle" => {
            let yol = proje_al(&mut a)?;
            let kaynak = a.first().context("komut dosyası ver (ya da - ile stdin)")?;
            let metin = if kaynak == "-" { std::io::read_to_string(std::io::stdin())? } else { std::fs::read_to_string(kaynak)? };
            let komutlar: Vec<Komut> = serde_json::from_str(metin.trim_start_matches('\u{feff}')).context("komut listesi okunamadı")?;
            let mut p = Proje::oku(&yol)?;
            let mut yapilan = Vec::new();
            for (i, k) in komutlar.iter().enumerate() {
                yapilan.push(raven_yardimci::uygula(&mut p, k).with_context(|| format!("{}. komut uygulanamadı, hiçbir şey kaydedilmedi", i + 1))?);
            }
            oturum::yedekle(&yol)?;
            p.yaz(&yol)?;
            println!("{}", yapilan.join("\n"));
        }
        "geri-al" => {
            let var = oturum::geri_al(&proje_al(&mut a)?)?.is_some();
            println!("{}", if var { "geri alındı" } else { "geri alınacak bir şey yok" });
        }
        "notlar" => {
            let notlar = oturum::notlar_oku(&proje_al(&mut a)?);
            if notlar.is_empty() {
                println!("not yok");
            }
            for n in notlar {
                let yer = if n.x >= 0.0 { format!(" @({:.0},{:.0})", n.x, n.y) } else { String::new() };
                println!("{}{} {:.2} sn{yer}: {}{}", if n.cozuldu { "[çözüldü] " } else { "" }, n.id, n.t, n.metin, if n.cevap.is_empty() { String::new() } else { format!(" -> {}", n.cevap) });
            }
        }
        "duzeldi" => {
            let yol = proje_al(&mut a)?;
            let id: u32 = a.first().context("not numarası ver")?.trim_start_matches('n').parse()?;
            let mut l = oturum::notlar_oku(&yol);
            let n = l.iter_mut().find(|n| n.id == id).context("böyle bir not yok")?;
            n.cozuldu = true;
            n.cevap = a.get(1..).map(|m| m.join(" ")).unwrap_or_default();
            oturum::notlar_yaz(&yol, &l)?;
            println!("not {id} kapatıldı");
        }
        "kare" => {
            let genislik = sayi(secenek(&mut a, "--genislik"))?.unwrap_or(960.0) as u32;
            let cikti = secenek(&mut a, "--cikti").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("raven_kare"));
            let yol = proje_al(&mut a)?;
            if a.is_empty() {
                bail!("en az bir saniye ver");
            }
            eksik_font_uyar(&yol)?;
            std::fs::create_dir_all(&cikti)?;
            let mut k = Kareci::yeni()?;
            for s in &a {
                let t: f64 = s.parse().with_context(|| format!("sayı değil: {s}"))?;
                let t0 = Instant::now();
                let png = k.png(&yol, t, genislik)?;
                let hedef = cikti.join(format!("{t:08.2}.png"));
                std::fs::write(&hedef, png)?;
                println!("{} ({} ms)", hedef.display(), t0.elapsed().as_millis());
            }
            for e in &k.cizici.eksikler {
                println!("eksik: {e}");
            }
            for (ad, h) in &k.betikler.hatalar {
                println!("sahne hatası {ad}: {h}");
            }
        }
        "poz" => {
            let json = bayrak(&mut a, "--json");
            print!("{}", raven_yardimci::poz::komut(&a, json)?);
        }
        "denetle" => {
            let derin = bayrak(&mut a, "--derin");
            let yerlesim = bayrak(&mut a, "--yerlesim");
            let yol = proje_al(&mut a)?;
            let p = Proje::oku(&yol)?;
            let dizin = yol.parent().context("klasör yok")?;
            let mut sorunlar = raven_yardimci::denetim::hizli(&p, dizin);
            if derin {
                let mut m = Makine::default();
                sorunlar.extend(raven_yardimci::denetim::kareli(&p, &mut |t| m.kare_kucuk(&yol, t), &mut |_| true));
            }
            if yerlesim {
                let mut betikler = betik::Betikler::yeni(true);
                betikler.proje_ayarla(dizin);
                sorunlar.extend(raven_yardimci::denetim::yerlesim(&p, dizin, &mut betikler));
            }
            sorunlar.sort_by(|a, b| a.onem.cmp(&b.onem).then(a.t.total_cmp(&b.t)));
            for s in &sorunlar {
                let yer = match (s.sahne.as_deref(), s.katman.as_deref()) {
                    (Some(sc), Some(k)) => format!("{sc}/{k}"),
                    (Some(sc), None) => sc.to_string(),
                    (None, Some(k)) => k.to_string(),
                    (None, None) => String::new(),
                };
                println!("{:?} {:>9.2} sn  {}  {} {}", s.onem, s.t, s.tur, yer, s.mesaj);
            }
            println!("{} sorun", sorunlar.len());
        }
        "aktar" => {
            let bas = sayi(secenek(&mut a, "--bas"))?.unwrap_or(0.0);
            let son = sayi(secenek(&mut a, "--son"))?;
            let cikti = secenek(&mut a, "--cikti").map(PathBuf::from);
            let kalite = sayi(secenek(&mut a, "--kalite"))?.unwrap_or(17.0) as u32;
            let hevc = bayrak(&mut a, "--hevc");
            let telefon = bayrak(&mut a, "--telefon");
            let yol = proje_al(&mut a)?;
            eksik_font_uyar(&yol)?;
            let cikti = cikti.unwrap_or_else(|| if telefon { render::telefon_cikti(&yol) } else { render::varsayilan_cikti(&yol) });
            let ayar = render::Ayar { bas, son, cikti, kalite, hevc, telefon };
            let mut son_rapor = Instant::now();
            let t0 = Instant::now();
            let b = render::aktar(&yol, &ayar, &mut |k, n| {
                if son_rapor.elapsed().as_secs() >= 10 {
                    son_rapor = Instant::now();
                    let hiz = k as f64 / t0.elapsed().as_secs_f64();
                    eprintln!("{k}/{n} kare, {hiz:.0} kare/sn, kalan {:.0} sn", (n - k) as f64 / hiz);
                }
                true
            })?;
            println!("{}: {} kare, {:.1} sn, {:.0} kare/sn, {:.1} MB {}", ayar.cikti.display(), b.kare, b.saniye, b.kare as f64 / b.saniye, b.mb, b.ses_uyarisi);
            if telefon && b.mb > 30.0 {
                println!("uyarı: telefon sürümü {:.1} MB, 30 MB altı hedefin üstünde", b.mb);
            }
        }
        "ses-olc" => ses_olc(&proje_al(&mut a)?)?,
        "olc" => olc(&proje_al(&mut a)?)?,
        "aktar-orient" => {
            let yol = orient::aktar(&kok().join("Studyo"), &kutuphane::proje_klasoru().join("Orient Express 1883"))?;
            println!("{}", yol.display());
        }
        _ => println!("{YARDIM}"),
    }
    Ok(())
}

/// `raven indir`: yt-dlp + ffmpeg ile video / ses indirir ya da `--bilgi` ile bilgi verir.
fn indir(a: &mut Vec<String>) -> Result<()> {
    use raven_indirici::ayar::{Cozunurluk, IndirmeAyar, Mp3Kalite, Tur};
    let bilgi = bayrak(a, "--bilgi");
    let mp3 = bayrak(a, "--mp3");
    let mp4 = bayrak(a, "--mp4");
    let m4a = bayrak(a, "--m4a");
    let wav = bayrak(a, "--wav");
    let liste = bayrak(a, "--liste");
    let altyazi = bayrak(a, "--altyazi");
    let resim = bayrak(a, "--resim");
    let kalite = secenek(a, "--kalite");
    let cozunurluk = secenek(a, "--cozunurluk");
    let klasor = secenek(a, "--klasor");
    let sablon = secenek(a, "--sablon");
    let aralik = secenek(a, "--aralik");
    let cerez = secenek(a, "--cerez");
    if bayrak(a, "--guncelle") {
        println!("{}", raven_indirici::indir::ytdlp_guncelle()?);
        return Ok(());
    }
    let url = a.first().cloned().context("bağlantı ver: raven indir <url>")?;
    if bilgi {
        let b = raven_indirici::indir::bilgi_al(&url)?;
        print!("{}", raven_indirici::bilgi::yaz(&b));
        return Ok(());
    }
    let secilen = [mp4, mp3, m4a, wav].iter().filter(|x| **x).count();
    if secilen > 1 {
        bail!("birden çok biçim seçildi: --mp4, --mp3, --m4a, --wav arasından birini seç");
    }
    let tur = if mp3 || (kalite.is_some() && !mp4 && !m4a && !wav) {
        Tur::Mp3
    } else if m4a {
        Tur::M4a
    } else if wav {
        Tur::Wav
    } else {
        Tur::Mp4
    };
    let hedef = klasor.map(PathBuf::from).unwrap_or(std::env::current_dir()?);
    let mut ayar = IndirmeAyar::yeni(url.clone(), tur, hedef);
    if let Some(c) = cozunurluk {
        ayar.cozunurluk = c.parse::<Cozunurluk>()?;
    }
    if let Some(k) = kalite {
        ayar.mp3_kalite = k.parse::<Mp3Kalite>()?;
    }
    if let Some(s) = sablon {
        ayar.dosya_sablonu = s;
    }
    if let Some(r) = aralik {
        // "75-150", "1:15-2:30" ya da "0:01:15-0:02:30".
        let sn = |m: &str| -> Result<f64> {
            let mut t = 0.0;
            for p in m.trim().split(':') {
                t = t * 60.0 + p.trim().replace(',', ".").parse::<f64>().with_context(|| format!("süre okunamadı: {m}"))?;
            }
            Ok(t)
        };
        let (b, e) = r.split_once('-').context("aralık şöyle olmalı: 1:15-2:30")?;
        let (b, e) = (sn(b)?, sn(e)?);
        if e <= b {
            bail!("aralığın sonu başından büyük olmalı: {r}");
        }
        ayar.aralik = Some((b, e));
    }
    ayar.cerez_tarayici = cerez;
    ayar.oynatma_listesi = liste;
    ayar.altyazi = altyazi;
    ayar.kucuk_resim = resim;
    let iptal = std::sync::atomic::AtomicBool::new(false);
    let mut son_yuzde = -1.0f32;
    let mut olay = |o: raven_indirici::indir::Olay| match o {
        raven_indirici::indir::Olay::Baslik(b) => {
            use std::io::Write;
            let _ = write!(std::io::stdout(), "\r\x1b[2K");
            println!("{b}");
            let _ = std::io::stdout().flush();
            son_yuzde = -1.0;
        }
        raven_indirici::indir::Olay::Ilerleme(i) => {
            if i.yuzde - son_yuzde >= 5.0 || i.yuzde >= 100.0 || i.durum == "finished" {
                use std::io::Write;
                son_yuzde = i.yuzde;
                let _ = write!(
                    std::io::stdout(),
                    "\r  %{:.0}  {}  kalan {}   ",
                    i.yuzde,
                    raven_indirici::ilerleme::hiz_yazi(i.hiz),
                    raven_indirici::ilerleme::kalan_yazi(i.kalan)
                );
                let _ = std::io::stdout().flush();
            }
        }
        raven_indirici::indir::Olay::Dosya(_) => {}
    };
    let dosyalar = raven_indirici::indir::indir(&ayar, &iptal, &mut olay)?;
    println!();
    if dosyalar.is_empty() {
        println!("dosya bulunamadı");
    }
    for d in &dosyalar {
        let mb = std::fs::metadata(d).map(|m| m.len() as f64 / (1024.0 * 1024.0)).unwrap_or(0.0);
        println!("{} ({mb:.1} MB)", d.display());
    }
    Ok(())
}

/// `raven disk`: hızlı tarama, bilinen önbellekler ve kopya dosyalar. Silme yalnız
/// `--uygula` ile ve her zaman Geri Dönüşüm Kutusu'na yapılır.
fn disk(a: &mut Vec<String>) -> Result<()> {
    use raven_disk::onbellek::Onbellek;
    use raven_disk::sil::{SilmeKalemi, SilmePlani};
    let alt = a.first().cloned().context("alt komut ver: tara, onbellek, kopya")?;
    a.remove(0);
    let boyut_yazi = raven_disk::tarama::boyut_yazi;
    match alt.as_str() {
        "tara" => {
            let ilk = sayi(secenek(a, "--ilk"))?.unwrap_or(50.0).max(0.0) as usize;
            let yol = a.first().cloned().context("taranacak klasörü ver: raven disk tara <yol>")?;
            let t = raven_disk::tarama::tara(Path::new(&yol), ilk)?;
            println!(
                "{}: {} dosya, {} klasör, {} · {:.2} sn · {} bağlantı atlandı · {} erişim reddi",
                t.kok.display(),
                t.dosya,
                t.klasor,
                boyut_yazi(t.boyut),
                t.sure.as_secs_f64(),
                t.atlanan_baglanti,
                t.erisim_reddi
            );
            println!("\nEn büyük {} klasör:", t.en_buyuk_klasorler.len());
            for k in &t.en_buyuk_klasorler {
                println!("{:>10}  {:>8} dosya  {}", boyut_yazi(k.boyut), k.dosya, k.yol.display());
            }
            println!("\nEn büyük {} dosya:", t.en_buyuk_dosyalar.len());
            for d in &t.en_buyuk_dosyalar {
                println!("{:>10}  {}", boyut_yazi(d.boyut), d.yol.display());
            }
        }
        "onbellek" => {
            let uygula = bayrak(a, "--uygula");
            let liste: Vec<Onbellek> = match a.first() {
                Some(yol) => raven_disk::onbellek::bul(Path::new(yol))?,
                None => raven_disk::onbellek::sistem(),
            };
            if liste.is_empty() {
                println!("bilinen önbellek bulunamadı");
                return Ok(());
            }
            println!("{} bilinen önbellek:", liste.len());
            for o in &liste {
                let durum = if !o.secilebilir {
                    "yalnız listelenir"
                } else if o.varsayilan {
                    "seçili"
                } else {
                    "seçilebilir"
                };
                println!("{:>10}  {} dosya  {}  [{}]", boyut_yazi(o.boyut), o.dosya, o.ad, durum);
                println!("    {}", o.yol.display());
                println!("    {}", o.aciklama);
            }
            let mut plan = SilmePlani::default();
            for o in liste.iter().filter(|o| o.secili_mi()) {
                plan.ekle(SilmeKalemi { ad: o.ad.clone(), yol: o.yol.clone(), boyut: o.boyut, dosya: o.dosya, icerik: o.icerik });
            }
            println!("\nVarsayılan seçili: {} önbellek, {} dosya, {}", plan.kalemler.len(), plan.dosya, boyut_yazi(plan.boyut));
            println!("Plan: {} kalem Geri Dönüşüm Kutusu'na taşınacak.", plan.kalemler.len());
            for k in &plan.kalemler {
                println!("  {:>10}  {} dosya  {}", boyut_yazi(k.boyut), k.dosya, k.yol.display());
            }
            if !uygula {
                println!("--uygula olmadan hiçbir şey taşınmadı.");
                return Ok(());
            }
            let sonuc = raven_disk::sil::uygula_plan(&plan);
            println!(
                "Geri Dönüşüm Kutusu'na taşındı: {} kalem, {} dosya, {}",
                sonuc.tasinan,
                sonuc.tasinan_dosya,
                boyut_yazi(sonuc.tasinan_boyut)
            );
            if !sonuc.hatalar.is_empty() {
                println!("Taşınamayanlar ({}):", sonuc.hatalar.len());
                for (yol, hata) in &sonuc.hatalar {
                    println!("  {}: {hata}", yol.display());
                }
            }
        }
        "kopya" => {
            let uygula = bayrak(a, "--uygula");
            let yol = a.first().cloned().context("klasör ver: raven disk kopya <yol>")?;
            let basla = Instant::now();
            let gruplar = raven_disk::kopya::bul(Path::new(&yol))?;
            if gruplar.is_empty() {
                println!("kopya bulunamadı ({:.2} sn)", basla.elapsed().as_secs_f64());
                return Ok(());
            }
            let toplam_kazanc: u64 = gruplar.iter().map(|g| g.kazanc()).sum();
            for (i, g) in gruplar.iter().enumerate() {
                println!("\n#{}: {} × {} kopya (boşa {}, hash {})", i + 1, boyut_yazi(g.boyut), g.dosyalar.len(), boyut_yazi(g.kazanc()), &g.hash[..12.min(g.hash.len())]);
                for p in &g.dosyalar {
                    println!("  {}", p.display());
                }
            }
            let kopya_sayi: usize = gruplar.iter().map(|g| g.dosyalar.len().saturating_sub(1)).sum();
            println!("\n{} grup, {} kopya dosya boşa gidiyor, toplam {} ({:.2} sn)", gruplar.len(), kopya_sayi, boyut_yazi(toplam_kazanc), basla.elapsed().as_secs_f64());
            let mut plan = SilmePlani::default();
            for g in &gruplar {
                for p in g.dosyalar.iter().skip(1) {
                    let ad = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string());
                    plan.ekle(SilmeKalemi { ad, yol: p.clone(), boyut: g.boyut, dosya: 1, icerik: false });
                }
            }
            println!("Plan: ilk kopyalar dışındaki {} dosya Geri Dönüşüm Kutusu'na taşınacak.", plan.kalemler.len());
            if !uygula {
                println!("--uygula olmadan hiçbir şey taşınmadı.");
                return Ok(());
            }
            let sonuc = raven_disk::sil::uygula_plan(&plan);
            println!(
                "Geri Dönüşüm Kutusu'na taşındı: {} kalem, {} dosya, {}",
                sonuc.tasinan,
                sonuc.tasinan_dosya,
                boyut_yazi(sonuc.tasinan_boyut)
            );
            if !sonuc.hatalar.is_empty() {
                println!("Taşınamayanlar ({}):", sonuc.hatalar.len());
                for (yol, hata) in &sonuc.hatalar {
                    println!("  {}: {hata}", yol.display());
                }
            }
        }
        x => bail!("bilinmeyen disk komutu: {x} (tara, onbellek, kopya)"),
    }
    Ok(())
}

/// Ses izlerinin ortalama seviyesi (ffmpeg volumedetect, dB). Klip ve iz seviyesi dahil: karışımda duyulan.
/// Kural: efekt, şarkıdan 12-17 dB altında olmalı.
fn ses_olc(yol: &Path) -> Result<()> {
    let p = Proje::oku(yol)?;
    let dizin = yol.parent().context("proje klasörü yok")?;
    let mut izler: Vec<(String, f64)> = Vec::new();
    for iz in &p.ses {
        if iz.sessiz {
            println!("{}: sessiz", iz.ad);
            continue;
        }
        // Süre ağırlıklı güç ortalaması: 10 log10(sum(sure * 10^(db/10)) / sum(sure)).
        let (mut guc, mut sure_top, mut adet) = (0.0f64, 0.0f64, 0usize);
        for k in &iz.klipler {
            if k.seviye <= 0.0 || k.sure <= 0.0 {
                continue;
            }
            let Some(dosya) = p.bul(dizin, &k.kaynak) else {
                println!("  eksik dosya: {}", k.kaynak);
                continue;
            };
            let db = match ortalama_db(&dosya, k.ofset, k.sure) {
                Ok(v) => v,
                Err(e) => {
                    println!("  ölçülemedi {}: {e:#}", k.kaynak);
                    continue;
                }
            };
            let karisim = db + 20.0 * f64::from(iz.seviye * k.seviye).log10();
            guc += k.sure * 10f64.powf(karisim / 10.0);
            sure_top += k.sure;
            adet += 1;
        }
        if sure_top <= 0.0 {
            println!("{}: ölçülecek klip yok", iz.ad);
            continue;
        }
        let db = 10.0 * (guc / sure_top).log10();
        println!("{}: {db:.1} dB ({adet} klip, karışımda)", iz.ad);
        izler.push((iz.ad.clone(), db));
    }
    let efekt = izler.iter().find(|(a, _)| sade_ad(a).contains("efekt")).map(|x| x.1);
    let sarki = izler.iter().find(|(a, _)| {
        let s = sade_ad(a);
        s.contains("sarki") || s.contains("muzik")
    });
    match (efekt, sarki) {
        (Some(e), Some((ad, m))) => {
            let fark = m - e;
            let durum = if (12.0..=17.0).contains(&fark) {
                "tamam".to_string()
            } else if fark < 12.0 {
                "UYARI: efekt çok yüksek, şarkıdan 12-17 dB altında olmalı".to_string()
            } else {
                "UYARI: efekt çok düşük, şarkıdan 12-17 dB altında olmalı".to_string()
            };
            println!("efekt, {ad} izinden {fark:.1} dB altında: {durum}");
        }
        _ => println!("efekt ile şarkı/müzik izi birlikte yok: fark ölçülemedi"),
    }
    Ok(())
}

/// Ad karşılaştırması için: küçük harf, Türkçe harfler sade.
fn sade_ad(s: &str) -> String {
    s.to_lowercase().replace('\u{307}', "").replace('ş', "s").replace('ı', "i").replace('ğ', "g").replace('ü', "u").replace('ö', "o").replace('ç', "c")
}

/// Dosyanın `ofset`ten itibaren `sure` saniyesinin ortalama ses seviyesi (dB, mean_volume).
fn ortalama_db(dosya: &Path, ofset: f64, sure: f64) -> Result<f64> {
    let cikti = pencresiz(&mut Command::new("ffmpeg"))
        .args(["-hide_banner", "-nostats", "-ss", &format!("{ofset:.3}"), "-t", &format!("{sure:.3}"), "-i"])
        .arg(dosya)
        .args(["-vn", "-af", "volumedetect", "-f", "null", "-"])
        .output()
        .context("ffmpeg çalıştırılamadı")?;
    let metin = String::from_utf8_lossy(&cikti.stderr);
    metin
        .lines()
        .find_map(|l| l.split("mean_volume:").nth(1))
        .and_then(|s| s.trim().trim_end_matches("dB").trim().parse::<f64>().ok())
        .with_context(|| format!("ortalama seviye okunamadı: {}", dosya.display()))
}

/// Videonun dağınık anlarında 1280 genişlikte arka arkaya kare çizip hızı ölçer.
fn olc(yol: &Path) -> Result<()> {
    let mut k = Kareci::yeni()?;
    k.ac(yol)?;
    let c = Calisma::ac(yol)?;
    let p = &c.proje;
    let (w, h) = hedef_boyutu(p, 1280);
    let hedef = k.cizici.hedef(w, h);
    let sure = p.sure();
    let mut toplam_kare = 0;
    let mut toplam = 0.0;
    for oran in [0.0, 0.07, 0.21, 0.43, 0.66, 0.9] {
        let t0 = sure * oran + 1.0;
        let a = Instant::now();
        c.ciz(&mut k.cizici, &mut k.betikler, t0, &hedef);
        k.cizici.device.poll(raven_gpu::wgpu::PollType::wait_indefinitely())?;
        let ilk = a.elapsed().as_secs_f64() * 1000.0;
        let b = Instant::now();
        const N: u32 = 150;
        for i in 1..=N {
            c.ciz(&mut k.cizici, &mut k.betikler, t0 + i as f64 / p.fps, &hedef);
        }
        k.cizici.device.poll(raven_gpu::wgpu::PollType::wait_indefinitely())?;
        let s = b.elapsed().as_secs_f64();
        toplam += s;
        toplam_kare += N;
        println!("{t0:8.1} sn: ilk kare {ilk:.0} ms, sonra {:.0} kare/sn, doku belleği {} MB", N as f64 / s, k.cizici.bellek() >> 20);
    }
    println!("ortalama {:.0} kare/sn ({w}x{h})", toplam_kare as f64 / toplam);
    Ok(())
}
