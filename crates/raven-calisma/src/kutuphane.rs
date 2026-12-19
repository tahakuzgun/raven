//! Kütüphane: Kanallar klasöründeki Raven projeleri, geçmişte çıkmış videolar ve hazır başlangıçlar.

use crate::calisma::kok;
use anyhow::{Context, Result, bail};
use raven_model::dizin::{self, Dizin};
use raven_model::{Anim, Hiza, Icerik, Karisim, Katman, Proje, Sahne, UZANTI};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone)]
pub struct ProjeKaydi {
    pub ad: String,
    pub kategori: String,
    pub yol: PathBuf,
    pub genislik: u32,
    pub yukseklik: u32,
    pub sure: f64,
    pub degisme: SystemTime,
    pub etiketler: Vec<String>,
}

#[derive(Clone)]
pub struct VideoKaydi {
    pub ad: String,
    pub yol: PathBuf,
    pub mb: f64,
    pub boyut: Option<(u32, u32)>,
    pub degisme: SystemTime,
    pub sure: Option<f64>,
}

#[derive(Default, Clone)]
pub struct Kutuphane {
    pub projeler: Vec<ProjeKaydi>,
    pub videolar: Vec<VideoKaydi>,
}

/// Projenin varsayılan çıktısı: yanındaki `<ad>.mp4`.
pub fn varsayilan_cikti(yol: &Path) -> PathBuf {
    let ad = yol.file_name().and_then(|a| a.to_str()).unwrap_or("video").trim_end_matches(UZANTI).to_string();
    yol.with_file_name(format!("{ad}.mp4"))
}

pub fn proje_klasoru() -> PathBuf {
    kok().join("Raven Projeler")
}

fn atla(ad: &str) -> bool {
    ad.starts_with('.') || ad.starts_with('_') || matches!(ad, "node_modules" | "target" | "RavenStudio" | "Studyo" | "calisma" | "gecici" | "public" | "src" | "eski" | "anahtarlar")
}

fn gez(dizin: &Path, derinlik: u32, k: &mut Kutuphane) {
    let Ok(girdiler) = std::fs::read_dir(dizin) else { return };
    for g in girdiler.flatten() {
        let Ok(tur) = g.file_type() else { continue };
        if tur.is_symlink() {
            continue; // eski yollara yönlendiren bağlantılar aynı dosyayı iki kez göstermesin
        }
        let yol = g.path();
        let ad = g.file_name().to_string_lossy().into_owned();
        if tur.is_dir() {
            if derinlik < 5 && !atla(&ad) {
                gez(&yol, derinlik + 1, k);
            }
            continue;
        }
        let Ok(bilgi) = g.metadata() else { continue };
        let degisme = bilgi.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        if ad.ends_with(UZANTI) {
            if let Ok(p) = Proje::oku(&yol) {
                let kategori = if p.kategori.is_empty() { "Diğer".to_string() } else { p.kategori.clone() };
                k.projeler.push(ProjeKaydi { ad: p.ad.clone(), kategori, yol, genislik: p.genislik, yukseklik: p.yukseklik, sure: p.sure(), degisme, etiketler: p.etiketler.clone() });
            }
        } else if ad.to_lowercase().ends_with(".mp4") && bilgi.len() > 1_500_000 && !ad.contains(".yarim.") {
            let boyut = dizin::video_boyutu(&yol);
            let sure = dizin::video_suresi(&yol);
            k.videolar.push(VideoKaydi { ad: ad[..ad.len() - 4].to_string(), boyut, sure, yol, mb: bilgi.len() as f64 / 1e6, degisme });
        }
    }
}

pub fn tara() -> Kutuphane {
    let mut k = Kutuphane::default();
    gez(&kok(), 0, &mut k);
    k.projeler.sort_by_key(|p| std::cmp::Reverse(p.degisme));
    k.videolar.sort_by_key(|p| std::cmp::Reverse(p.degisme));
    k
}

/// Kategorisi çözülmüş kütüphane öğesi (proje ya da video).
#[derive(Clone)]
pub struct Kayit {
    pub anahtar: String,
    pub ad: String,
    pub yol: PathBuf,
    pub kategori: String,
    pub gizli: bool,
    pub boyut: Option<(u32, u32)>,
    pub degisme: SystemTime,
    /// Projeyse süresi; videoysa None.
    pub proje: Option<f64>,
    pub mb: f64,
    /// Eski localhost videosunun kimliği ve kapağı.
    pub studyo: Option<String>,
    pub kapak: Option<PathBuf>,
    /// Studyo videosunun izlenebilir MP4'ü var mı.
    pub mp4_var: bool,
    /// Videonun süresi (projede `proje` alanında).
    pub sure: Option<f64>,
    /// İzlenecek dosya: videonun kendisi ya da projenin çıktısı.
    pub izle: Option<PathBuf>,
}

pub fn kayitlar(k: &Kutuphane, d: &Dizin) -> Vec<Kayit> {
    let kok = kok();
    let mut v = Vec::with_capacity(k.projeler.len() + k.videolar.len());
    let elle = |a: &str| d.ogeler.get(a).map(|o| (o.kategori.clone(), o.gizli)).unwrap_or_default();
    for p in &k.projeler {
        let a = dizin::anahtar(&kok, &p.yol);
        let (kat, gizli) = elle(&a);
        let kategori = if !kat.is_empty() { kat } else if p.kategori == "Diğer" || p.kategori.is_empty() { "Yeni".into() } else { p.kategori.clone() };
        v.push(Kayit { anahtar: a, ad: p.ad.clone(), yol: p.yol.clone(), kategori, gizli: gizli.unwrap_or(false), boyut: Some((p.genislik, p.yukseklik)), degisme: p.degisme, proje: Some(p.sure), mb: 0.0, studyo: None, kapak: None, mp4_var: false, sure: None, izle: None });
    }
    let komplar = crate::studyo::tara(&k.videolar);
    let emilen: std::collections::HashSet<&PathBuf> = komplar.iter().flat_map(|c| c.emilen.iter()).collect();
    for x in k.videolar.iter().filter(|x| !emilen.contains(&x.yol)) {
        let a = dizin::anahtar(&kok, &x.yol);
        let (kat, gizli) = elle(&a);
        let (oto, oto_gizli) = dizin::otomatik(&a);
        v.push(Kayit { anahtar: a, ad: x.ad.clone(), yol: x.yol.clone(), kategori: if kat.is_empty() { oto } else { kat }, gizli: gizli.unwrap_or(oto_gizli), boyut: x.boyut, degisme: x.degisme, proje: None, mb: x.mb, studyo: None, kapak: None, mp4_var: true, sure: x.sure, izle: Some(x.yol.clone()) });
    }
    for c in &komplar {
        let a = format!("Studyo/{}", c.id);
        let (kat, gizli) = elle(&a);
        let yol = c.mp4.clone().unwrap_or_else(|| kok.join("Studyo/masa/projeler").join(&c.id));
        let mb = c.mp4.as_ref().and_then(|y| std::fs::metadata(y).ok()).map_or(0.0, |m| m.len() as f64 / 1e6);
        v.push(Kayit { anahtar: a, ad: c.ad.clone(), yol, kategori: if kat.is_empty() { c.kategori.clone() } else { kat }, gizli: gizli.unwrap_or(c.eski), boyut: Some(c.boyut), degisme: c.degisme, proje: None, mb, studyo: Some(c.id.clone()), kapak: c.kapak.clone(), mp4_var: c.mp4.is_some(), sure: Some(c.sure), izle: c.mp4.clone() });
    }
    birlestir(v, k, d)
}

/// Proje ile ondan çıkan video aynı şeydir: tek kartta (İzle + Düzenle) gösterilir.
/// Bağ yalnız kesin kanıtla kurulur: kayıtlı çıktı (MP4 al), "Düzenle" ile açıldığı kaynak, yanındaki <ad>.mp4.
/// Süre ya da kanal benzerliğiyle tahmin YOK: aynı süreli başka bir maç videosu projenin videosu sanılıyordu
/// (11 Aralık, İzle başka video açıyordu; proje düzenlendikçe süresi değişip her seferinde başkası eşleşiyordu).
fn birlestir(mut v: Vec<Kayit>, k: &Kutuphane, d: &Dizin) -> Vec<Kayit> {
    let kok = kok();
    let mut emilen = vec![false; v.len()];
    for i in 0..v.len() {
        if v[i].proje.is_none() {
            continue;
        }
        let Some(p) = k.projeler.iter().find(|p| p.yol == v[i].yol) else { continue };
        let kayitli = d.ciktilar.get(&v[i].anahtar).map(|a| kok.join(a)).filter(|y| y.exists());
        let yanindaki = Some(varsayilan_cikti(&p.yol)).filter(|y| y.exists());
        let kaynak = |x: &Kayit| {
            x.studyo.as_ref().is_some_and(|id| p.etiketler.contains(&format!("studyo:{id}")))
                || x.izle.as_ref().is_some_and(|y| p.etiketler.contains(&format!("kaynak:{}", dizin::anahtar(&kok, y))))
        };
        let mut es: Vec<usize> = (0..v.len()).filter(|&j| v[j].proje.is_none() && !emilen[j] && kaynak(&v[j])).collect();
        // Aynı yere denk gelen dosya iki kez sayılmasın.
        for j in 0..v.len() {
            if v[j].proje.is_none() && v[j].izle.is_some() && (v[j].izle == kayitli || v[j].izle == yanindaki) && !es.contains(&j) {
                es.push(j);
            }
        }
        // Gizlenmiş dosya (yükleme kopyası, eski sürüm) ancak başkası yoksa açılır.
        let en_yeni = es.iter().copied().max_by_key(|&j| (!v[j].gizli, v[j].degisme));
        let izle = kayitli.or(yanindaki).or_else(|| en_yeni.and_then(|j| v[j].izle.clone()));
        for &j in &es {
            emilen[j] = true;
        }
        if let Some(y) = izle {
            let bilgi = std::fs::metadata(&y).ok();
            v[i].mb = bilgi.as_ref().map_or(0.0, |m| m.len() as f64 / 1e6);
            if let Some(t) = bilgi.and_then(|m| m.modified().ok()) {
                v[i].degisme = v[i].degisme.max(t);
            }
            v[i].mp4_var = true;
            v[i].izle = Some(y);
        }
    }
    let mut n = 0;
    v.retain(|_| {
        n += 1;
        !emilen[n - 1]
    });
    v
}

pub fn altinda(kategori: &str, ust: &str) -> bool {
    kategori == ust || kategori.strip_prefix(ust).is_some_and(|r| r.starts_with('/'))
}

/// Otomatik kategoriler de değişebilsin: altındaki öğelere önce elle kategori verilir.
fn sabitle(d: &mut Dizin, liste: &[Kayit], kategori: &str) -> Result<()> {
    for k in liste.iter().filter(|k| altinda(&k.kategori, kategori)) {
        d.tasi(&k.anahtar, &k.kategori)?;
    }
    d.kategori_ekle(kategori)
}

pub fn kategori_ekle(kategori: &str) -> Result<()> {
    let kok = kok();
    let mut d = Dizin::oku(&kok);
    d.kategori_ekle(kategori)?;
    d.yaz(&kok)
}

pub fn kategori_adlandir(eski: &str, yeni: &str) -> Result<()> {
    let kok = kok();
    let mut d = Dizin::oku(&kok);
    let eski = Dizin::duzgun(eski)?;
    let liste = kayitlar(&tara(), &d);
    sabitle(&mut d, &liste, &eski)?;
    d.kategori_adlandir(&eski, yeni)?;
    d.yaz(&kok)
}

/// Kategoriyi kaldırır; içindekiler üst kategoriye (yoksa "Diğer"e) geçer. Dosyalara dokunulmaz.
pub fn kategori_sil(kategori: &str) -> Result<()> {
    let kok = kok();
    let mut d = Dizin::oku(&kok);
    let k = Dizin::duzgun(kategori)?;
    let ust = k.rsplit_once('/').map_or("Diğer", |(u, _)| u).to_string();
    for x in kayitlar(&tara(), &d).iter().filter(|x| altinda(&x.kategori, &k)) {
        d.tasi(&x.anahtar, &ust)?;
    }
    d.kategori_sil(&k)?;
    d.yaz(&kok)
}

pub fn kategori_sirala(kardesler: &[String]) -> Result<()> {
    let kok = kok();
    let mut d = Dizin::oku(&kok);
    d.sirala(kardesler);
    d.yaz(&kok)
}

pub fn tasi(anahtar: &str, kategori: &str) -> Result<()> {
    let kok = kok();
    let mut d = Dizin::oku(&kok);
    d.tasi(anahtar, kategori)?;
    d.yaz(&kok)
}

pub fn gizle(anahtar: &str, gizli: bool) -> Result<()> {
    let kok = kok();
    let mut d = Dizin::oku(&kok);
    d.gizle(anahtar, gizli);
    d.yaz(&kok)
}

/// Dosya adında kullanılamayan karakterleri temizler.
pub fn temiz_ad(ad: &str) -> String {
    let t: String = ad.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { ' ' } else { c }).collect();
    t.trim().trim_end_matches('.').chars().take(80).collect()
}

fn yeni_klasor(ad: &str) -> Result<(PathBuf, String)> {
    let ad = temiz_ad(ad);
    if ad.is_empty() {
        bail!("proje adı boş");
    }
    let kok = proje_klasoru();
    let mut secilen = ad.clone();
    let mut n = 2;
    while kok.join(&secilen).exists() {
        secilen = format!("{ad} {n}");
        n += 1;
    }
    let k = kok.join(&secilen);
    std::fs::create_dir_all(k.join("varliklar"))?;
    Ok((k, secilen))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sablon {
    Yatay,
    Dikey,
    DikeyKisa,
    RustSahne,
}

impl Sablon {
    pub const HEPSI: [(Sablon, &'static str, &'static str); 4] = [
        (Sablon::DikeyKisa, "Dikey kısa", "9:16, kanca + 4 sahne, büyük yazı"),
        (Sablon::Yatay, "Yatay video", "16:9 boş sahne"),
        (Sablon::Dikey, "Boş dikey", "9:16 boş sahne"),
        (Sablon::RustSahne, "2D fikir (Rust)", "kodla çizilen sahne, kaydedince yenilenir"),
    ];
}

pub fn katman(id: &str, ad: &str, icerik: Icerik) -> Katman {
    Katman {
        id: id.into(),
        ad: ad.into(),
        gorunur: true,
        kilitli: false,
        x: Anim::Sabit(0.0),
        y: Anim::Sabit(0.0),
        olcek_x: Anim::Sabit(1.0),
        olcek_y: Anim::Sabit(1.0),
        donme: Anim::Sabit(0.0),
        merkez: [0.0, 0.0],
        opaklik: Anim::Sabit(1.0),
        karisim: Karisim::Normal,
        maske: None,
        ekran: false,
        davranislar: vec![],
        bagli: None,
        koy: None,
        icerik,
    }
}

pub fn sahne(id: &str, ad: &str, bas: f64, sure: f64, katmanlar: Vec<Katman>) -> Sahne {
    Sahne { id: id.into(), ad: ad.into(), bas, sure, gecis: 0.0, kayma: 0.0, kamera: None, parlaklik: Anim::Sabit(1.0), katmanlar }
}

pub fn yazi_katmani(id: &str, metin: &str, boyut: f32, x: f64, y: f64) -> Katman {
    let mut k = katman(id, metin, Icerik::Yazi { metin: metin.into(), font: "kalin".into(), boyut, renk: "#f4f4fb".into(), hiza: Hiza::Orta, golge: false, ek: None });
    k.x = Anim::Sabit(x);
    k.y = Anim::Sabit(y);
    k
}

pub fn yeni(ad: &str, sablon: Sablon) -> Result<PathBuf> {
    let (klasor, ad) = yeni_klasor(ad)?;
    let dikey = matches!(sablon, Sablon::Dikey | Sablon::DikeyKisa);
    let (w, h) = if dikey { (1080, 1920) } else { (1920, 1080) };
    let mut p = Proje::bos(&ad, w, h, 30.0);
    p.kategori = "Yeni".into();
    p.arka = "#10121c".into();
    let zemin = |id: &str, renk: &str| katman(id, "zemin", Icerik::Duz { renk: renk.into(), w: 0.0, h: 0.0 });
    match sablon {
        Sablon::Yatay | Sablon::Dikey => {
            p.sahneler = vec![sahne("s01", "sahne 1", 0.0, 10.0, vec![zemin("zemin", "#161a2a"), yazi_katmani("baslik", &ad, 90.0, w as f64 / 2.0, h as f64 * 0.45)])];
        }
        Sablon::DikeyKisa => {
            let parcalar = [("kanca", "En tuhaf an burada", 3.0, "#2a1e54"), ("1. sahne", "Olay başlıyor", 6.0, "#102f3a"), ("2. sahne", "Dönüm noktası", 8.0, "#1c2140"), ("3. sahne", "Şaka", 7.0, "#33203d"), ("son", "Sence?", 4.0, "#12141f")];
            let mut bas = 0.0;
            for (i, (sahne_adi, metin, sure, renk)) in parcalar.iter().enumerate() {
                let mut yazi = yazi_katmani("yazi", metin, 96.0, 540.0, 1320.0);
                yazi.olcek_x = Anim::Sabit(1.0);
                p.sahneler.push(sahne(&format!("s{:02}", i + 1), sahne_adi, bas, *sure, vec![zemin("zemin", renk), yazi]));
                bas += sure;
            }
        }
        Sablon::RustSahne => {
            std::fs::create_dir_all(klasor.join("betik"))?;
            std::fs::write(klasor.join("betik").join("fikir.rs"), crate::betik::ORNEK_SAHNE)?;
            p.sahneler = vec![sahne("s01", "fikir", 0.0, 12.0, vec![zemin("zemin", "#0d1020"), katman("fikir", "fikir.rs", Icerik::Betik { ad: "fikir".into(), ayar: serde_json::Value::Null })])];
        }
    }
    let yol = klasor.join(format!("{ad}{UZANTI}"));
    p.yaz(&yol)?;
    Ok(yol)
}

/// Geçmiş bir videoyu üzerine katman eklenebilen projeye çevirir (video kopyalanmaz).
pub fn videodan(video: &Path) -> Result<PathBuf> {
    let c = raven_gpu::pencresiz(&mut std::process::Command::new("ffprobe"))
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height:format=duration", "-of", "json"])
        .arg(video)
        .output()?;
    let v: serde_json::Value = serde_json::from_slice(&c.stdout)?;
    let w = v["streams"][0]["width"].as_u64().context("video boyutu okunamadı")? as u32;
    let h = v["streams"][0]["height"].as_u64().context("video boyutu okunamadı")? as u32;
    let sure: f64 = v["format"]["duration"].as_str().and_then(|s| s.parse().ok()).context("video süresi okunamadı")?;
    let govde = video.file_stem().and_then(|a| a.to_str()).unwrap_or("video");
    let (klasor, ad) = yeni_klasor(govde)?;
    let mut p = Proje::bos(&ad, w & !1, h & !1, 30.0);
    p.kategori = "Geçmiş videolar".into();
    let kaynak = video.to_string_lossy().replace('\\', "/");
    p.sahneler = vec![sahne("s01", govde, 0.0, sure, vec![katman("video", "video", Icerik::Video { kaynak: kaynak.clone(), ofset: 0.0, w: 0.0, h: 0.0 })])];
    p.ses = vec![raven_model::SesIzi { ad: "videonun sesi".into(), seviye: 1.0, sessiz: false, klipler: vec![raven_model::SesKlip { kaynak, bas: 0.0, sure, ofset: 0.0, seviye: 1.0, giris: 0.0, cikis: 0.0, dongu: false }] }];
    let yol = klasor.join(format!("{ad}{UZANTI}"));
    p.yaz(&yol)?;
    Ok(yol)
}

/// Görüntünün sert değiştiği anlar (kesimler). Uzun videoda taranmaz.
fn kesimler(video: &Path, sure: f64) -> Vec<f64> {
    if sure > 600.0 {
        return vec![];
    }
    let Ok(c) = raven_gpu::pencresiz(&mut std::process::Command::new("ffmpeg"))
        .args(["-hide_banner", "-nostdin", "-i"])
        .arg(video)
        .args(["-an", "-vf", "scale=160:-2,select='gt(scene,0.32)',showinfo", "-f", "null", "-"])
        .output()
    else {
        return vec![];
    };
    let mut v: Vec<f64> = Vec::new();
    for satir in String::from_utf8_lossy(&c.stderr).lines() {
        if let Some(t) = satir.split("pts_time:").nth(1).and_then(|r| r.split_whitespace().next()).and_then(|t| t.parse::<f64>().ok())
            && t - v.last().copied().unwrap_or(0.0) > 1.0
            && sure - t > 0.8
        {
            v.push(t);
        }
    }
    v
}

/// Eski programın taradığı ses listesinden ayrı ses izleri (şarkı, efektler, anlatım).
fn studyo_sesleri(id: &str) -> Vec<raven_model::SesIzi> {
    let studyo = kok().join("Studyo");
    let Some(v) = std::fs::read_to_string(studyo.join("masa/projeler").join(id).join("katmanlar.json")).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()) else {
        return vec![];
    };
    let fps = v["fps"].as_f64().filter(|f| *f > 0.0).unwrap_or(30.0);
    let mut izler = Vec::new();
    for ses in v["sesler"].as_array().into_iter().flatten() {
        let Some(dosya) = ses["dosya"].as_str() else { continue };
        let yol = studyo.join("public").join(dosya);
        if !yol.exists() {
            continue;
        }
        let kaynak = yol.to_string_lossy().replace('\\', "/");
        let klipler: Vec<raven_model::SesKlip> = ses["klipler"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|k| {
                let (bas, son) = (k["bas"].as_f64()?, k["son"].as_f64()?);
                let uzun = (son - bas + 1.0).max(1.0);
                // Ses seviyesi eğrisinden giriş ve çıkış yumuşaması.
                let egri: Vec<(f64, f64)> = k["hacimler"].as_array().into_iter().flatten().filter_map(|n| Some((n[0].as_f64()?, n[1].as_f64()?))).collect();
                let tepe = egri.iter().map(|n| n.1).fold(0.0, f64::max);
                let giris = egri.iter().find(|n| n.1 >= tepe * 0.95).map_or(0.0, |n| n.0);
                let cikis = egri.iter().rev().find(|n| n.1 >= tepe * 0.95).map_or(0.0, |n| (uzun - 3.0 - n.0).max(0.0));
                Some(raven_model::SesKlip {
                    kaynak: kaynak.clone(),
                    bas: bas / fps,
                    sure: uzun / fps,
                    ofset: k["mBas"].as_f64().unwrap_or(0.0) / fps,
                    seviye: if tepe > 0.0 { tepe as f32 } else { k["hacim"].as_f64().unwrap_or(1.0) as f32 },
                    giris: (giris / fps) as f32,
                    cikis: (cikis / fps) as f32,
                    dongu: false,
                })
            })
            .collect();
        if !klipler.is_empty() {
            let ad = ses["ad"].as_str().unwrap_or(dosya).trim_end_matches(".mp3").trim_end_matches(".wav").to_string();
            izler.push(raven_model::SesIzi { ad, seviye: 1.0, sessiz: false, klipler });
        }
    }
    izler
}

/// Bitmiş videoyu düzenlenebilir projeye çevirir: kesim yerlerinden sahneler, (eski stüdyo videosunda) ayrı
/// ses izleri. Aynı video için daha önce açıldıysa o proje döner. Görüntünün içindeki yazı ve karakterler
/// ayrı katman değildir; üstüne katman eklenir, sahneler kesilip taşınır.
pub fn duzenlemeye_ac(video: &Path, ad: &str, kategori: &str, studyo_id: Option<&str>) -> Result<PathBuf> {
    let etiket = format!("kaynak:{}", dizin::anahtar(&kok(), video));
    if let Some(var) = tara().projeler.iter().find(|p| Proje::oku(&p.yol).is_ok_and(|x| x.etiketler.contains(&etiket))) {
        return Ok(var.yol.clone());
    }
    if video.extension().is_some_and(|u| u.eq_ignore_ascii_case("png") || u.eq_ignore_ascii_case("jpg")) {
        return resimden(video, ad, kategori, etiket, studyo_id);
    }
    let (w, h) = dizin::video_boyutu(video).context("video boyutu okunamadı")?;
    let sure = dizin::video_suresi(video).context("video süresi okunamadı")?;
    let (klasor, ad) = yeni_klasor(ad)?;
    let mut p = Proje::bos(&ad, w & !1, h & !1, 30.0);
    p.kategori = kategori.to_string();
    p.etiketler = vec![etiket];
    p.etiketler.extend(studyo_id.map(|id| format!("studyo:{id}")));
    let kaynak = video.to_string_lossy().replace('\\', "/");
    let mut anlar = vec![0.0];
    anlar.extend(kesimler(video, sure));
    anlar.push(sure);
    for (i, ikili) in anlar.windows(2).enumerate() {
        let (bas, son) = (ikili[0], ikili[1]);
        let goruntu = katman("video", "video", Icerik::Video { kaynak: kaynak.clone(), ofset: bas, w: 0.0, h: 0.0 });
        p.sahneler.push(sahne(&format!("s{:02}", i + 1), &format!("sahne {}", i + 1), bas, son - bas, vec![goruntu]));
    }
    let hazir = raven_model::SesKlip { kaynak, bas: 0.0, sure, ofset: 0.0, seviye: 1.0, giris: 0.0, cikis: 0.0, dongu: false };
    let ayri = studyo_id.map(studyo_sesleri).unwrap_or_default();
    // Ayrı sesler varsa videonun karışık sesi yedek olarak kapalı durur.
    let sessiz = !ayri.is_empty();
    p.ses = ayri;
    p.ses.push(raven_model::SesIzi { ad: "videonun sesi".into(), seviye: 1.0, sessiz, klipler: vec![hazir] });
    let yol = klasor.join(format!("{ad}{UZANTI}"));
    p.yaz(&yol)?;
    Ok(yol)
}

/// Tek karelik iş (logo, kapak): resim tek katman olarak açılır.
fn resimden(resim: &Path, ad: &str, kategori: &str, etiket: String, studyo_id: Option<&str>) -> Result<PathBuf> {
    let (w, h) = image::image_dimensions(resim)?;
    let (klasor, ad) = yeni_klasor(ad)?;
    let kopya = klasor.join("kare.png");
    std::fs::copy(resim, &kopya)?;
    let mut p = Proje::bos(&ad, w & !1, h & !1, 30.0);
    p.kategori = kategori.to_string();
    p.etiketler = vec![etiket];
    p.etiketler.extend(studyo_id.map(|id| format!("studyo:{id}")));
    let gorsel = katman("gorsel", "görsel", Icerik::Resim { kaynak: "kare.png".into(), w: 0.0, h: 0.0 });
    p.sahneler.push(sahne("s01", "sahne 1", 0.0, 5.0, vec![gorsel]));
    let yol = klasor.join(format!("{ad}{UZANTI}"));
    p.yaz(&yol)?;
    Ok(yol)
}

/// Projeyi kopyalar: yeni klasör, aynı kaynaklar (resimler kopyalanmaz, yolları korunur).
pub fn kopyala(yol: &Path, yeni_ad: &str) -> Result<PathBuf> {
    let mut p = Proje::oku(yol)?;
    let eski = yol.parent().context("klasör yok")?;
    let (klasor, ad) = yeni_klasor(yeni_ad)?;
    // Kaynak klasörleri eski projeye göre görelidir: tam yola çevrilir.
    p.klasorler = std::iter::once(".".to_string())
        .chain(p.klasorler.iter().map(String::as_str).map(str::to_string))
        .map(|k| std::path::absolute(eski.join(k)).map(|a| a.to_string_lossy().replace('\\', "/")).unwrap_or_default())
        .collect();
    p.klasorler.insert(0, "varliklar".into());
    if let Ok(betikler) = std::fs::read_dir(eski.join("betik")) {
        std::fs::create_dir_all(klasor.join("betik"))?;
        for b in betikler.flatten() {
            std::fs::copy(b.path(), klasor.join("betik").join(b.file_name()))?;
        }
    }
    p.ad = ad.clone();
    let hedef = klasor.join(format!("{ad}{UZANTI}"));
    p.yaz(&hedef)?;
    Ok(hedef)
}
