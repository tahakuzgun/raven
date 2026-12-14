//! Command-line tools for editing, checking, previewing, and rendering Raven projects.

use anyhow::{Context, Result, bail};
use raven_model::oturum::{self, Git};
use raven_gpu::pencresiz;
use raven_model::{Proje, UZANTI};
use raven_uygulama::calisma::{Calisma, Kareci, hedef_boyutu, kok};
use raven_uygulama::ortam::Makine;
use raven_uygulama::{kutuphane, render};
use raven_yardimci::Komut;
use raven_yardimci::mcp::Ortam;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

const YARDIM: &str = r#"Raven Video Editor command line

raven <command> [arguments] (uses the project open in the editor when no path is given)
  render <project> [--start S] [--end S] [--output FILE] [--quality N] render MP4 (alias: aktar)
  frame <project> <seconds...> [--width N] [--output DIR] render still frames (alias: kare)
  strip <project> <start> <end> [--count N] [--output FILE] render a contact sheet (alias: serit)
  check <project> [--deep]             check a project (alias: denetle)
  do [project]                          run line-based editing commands (alias: yap)
  projeler                              list projects
  nerede                                show the editor project, timestamp, scene, and layer
  git [project] <seconds> [note]         seek the editor preview to a time
  serit <project> <start> <end> [--adet N] render a contact sheet without a window
  ozet <project> [seconds]               summarize a project or a timestamp
  sahne <project> <scene-id>              print a scene as JSON
  kare <project> <seconds...> [--genislik N] [--cikti DIR] render still frames without a window
  duzenle <project> <commands.json | ->   apply an atomic JSON command batch
  geri-al <project>                       undo the latest edit
  notlar <project>                         list project notes
  duzeldi <project> <note-id> <message>    resolve a note
  denetle <project> [--derin]             check the project; --derin also renders sample frames
  aktar <project> [--bas S] [--son S] [--cikti FILE] [--kalite N] [--hevc] render an MP4 without a window
  ses-olc <project>                       measure audio loudness
  yeni <name> [yatay|dikey|kisa|rust]     create a project from a template
  olc <project>                            measure drawing speed and memory
  kutuphane [category] [--gizli]           browse the project library
  kategori ekle|sil|adlandir|sirala        manage library categories
  tasi <file> <category>                  move a library item
  gizle|goster <file>                     hide or show a library item
  yap [project] [--yardim]                 run line-based project editing commands
  mcp                                     start the stdio MCP server

"#;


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
    for arg in &mut a {
        *arg = match arg.as_str() {
            "--output" => "--cikti", "--start" => "--bas", "--end" => "--son", "--quality" => "--kalite",
            "--width" => "--genislik", "--count" => "--adet", "--deep" => "--derin", "--help" => "--yardim", _ => arg,
        }.to_string();
    }
    let komut = a.remove(0);
    let komut = match komut.as_str() {
        "render" => "aktar", "frame" => "kare", "strip" => "serit", "check" => "denetle", "do" => "yap",
        "new" => "yeni", "projects" => "projeler", "summary" => "ozet", "scene" => "sahne", "edit" => "duzenle", "audio-check" => "ses-olc",
        _ => komut.as_str(),
    };
    match komut {
        "mcp" => raven_yardimci::mcp::sun(&mut Makine::default())?,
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
                let tur = if x.proje.is_some() { "proje" } else { "video" };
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
            // Eski videolar dosya değil kimlikle anılır: "legacy item".
            let anahtar = if false && !tam.exists() {
                dosya.clone()
            } else {
                if !tam.exists() {
                    bail!("dosya yok: {}", tam.display());
                }
                raven_model::dizin::anahtar(&kok, &tam)
            };
            match komut {
                "tasi" => kutuphane::tasi(&anahtar, a.get(1).context("kategori ver")?)?,
                x => kutuphane::gizle(&anahtar, x == "gizle")?,
            }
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
            println!("{}", kutuphane::duzenlemeye_ac(&video, &ad, &kategori)?.display());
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
        "denetle" => {
            let derin = bayrak(&mut a, "--derin");
            let yol = proje_al(&mut a)?;
            let p = Proje::oku(&yol)?;
            let mut sorunlar = raven_yardimci::denetim::hizli(&p, yol.parent().context("klasör yok")?);
            if derin {
                let mut m = Makine::default();
                sorunlar.extend(raven_yardimci::denetim::kareli(&p, &mut |t| m.kare_kucuk(&yol, t), &mut |_| true));
            }
            for s in &sorunlar {
                println!("{:?} {:>9.2} sn  {}  {} {}", s.onem, s.t, s.tur, s.sahne.as_deref().unwrap_or(""), s.mesaj);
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
        _ => println!("{YARDIM}"),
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

