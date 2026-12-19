//! Eski localhost'taki (Studyo / Masa) videolar kütüphanede: kategorisi, kapağı ve bitmiş MP4'üyle.
//! Raven bunların katmanlarını açamaz (React kodu): bitmiş videosu izlenir, yoksa kapağı gösterilir.
//! localhost hiç açılmaz.

use crate::calisma::kok;
use crate::kutuphane::VideoKaydi;
use raven_model::dizin;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub struct Komp {
    pub id: String,
    pub ad: String,
    pub kategori: String,
    pub boyut: (u32, u32),
    pub sure: f64,
    pub kapak: Option<PathBuf>,
    pub mp4: Option<PathBuf>,
    /// Bu kayda katılan (ayrıca listelenmeyen) kanal videoları.
    pub emilen: Vec<PathBuf>,
    pub degisme: SystemTime,
    /// Aynı videonun daha yeni sürümü var (listede gizlenir).
    pub eski: bool,
}

/// Eski programdaki klasör adını kanal/kategori ağacına çevirir.
fn kategori(klasor: &str, id: &str) -> String {
    match klasor {
        "Kırmızı Kartoon" => {
            let alt = if id.starts_with("Duet") {
                "Düetler"
            } else if id.starts_with("Hikaye") {
                "Hikâyeler"
            } else if ["TopuKacirdim", "OsimhenRobot", "KaleciGozu"].contains(&id) || id.starts_with("Olursun") {
                "Klipler"
            } else {
                "Maç videoları"
            };
            format!("Kırmızı Kartoon/{alt}")
        }
        "Satranç 3D (Şah Mat Sinema)" => "Checkmate Cinema/Şah Mat Sinema".into(),
        "Satranç 3D İngilizce (Checkmate Cinema)" => "Checkmate Cinema/İngilizce".into(),
        "Satranç edit" => "Checkmate Cinema/Satranç edit".into(),
        "Satranç kanal görselleri" => "Checkmate Cinema/Kanal görselleri".into(),
        "Uyku Hikayeleri" => "Uykunun Sesi/Eski denemeler".into(),
        "Premium" => "Araçlar ve denemeler/Premium".into(),
        k => k.replace(" / ", "/"),
    }
}

/// Kategorinin kanal klasörü (süreyle eşleştirme yalnız aynı kanalda yapılır).
fn kanal(kategori: &str) -> &str {
    kategori.split('/').next().unwrap_or("")
}

fn mp4_mu(y: &Path) -> bool {
    y.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
}

/// Render'ların durduğu klasörler: `Studyo/out`, `Studyo/mp4/...`, `Studyo/gecici/...` (en çok üç kat derin).
fn render_dosyalari(d: &Path, derinlik: usize, cikti: &mut Vec<PathBuf>) {
    let Ok(okunan) = std::fs::read_dir(d) else { return };
    for e in okunan.flatten() {
        let y = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            let ad = e.file_name().to_string_lossy().to_lowercase();
            if derinlik > 0 && !["node_modules", "public", "masa", "kareler", "src", "motor25", "parcalar"].contains(&ad.as_str()) {
                render_dosyalari(&y, derinlik - 1, cikti);
            }
        } else if mp4_mu(&y) {
            cikti.push(y);
        }
    }
}

/// Eski programın kendi render'ı: son tam sürüm, yoksa render klasörlerindeki (adı kimlikle başlayan).
fn kendi_render(studyo: &Path, id: &str, cikti: &[PathBuf]) -> Option<PathBuf> {
    let dizin = studyo.join("masa/projeler").join(id);
    let surum = std::fs::read_to_string(dizin.join("surumler.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_array().and_then(|l| l.iter().rev().filter(|x| x["tur"] == "tam").filter_map(|x| x["dosya"].as_str()).map(|d| dizin.join(d)).find(|y| y.exists())));
    surum.or_else(|| {
        let ad = |y: &PathBuf| y.file_stem().and_then(|a| a.to_str()).unwrap_or("").to_string();
        let en_yeni = |y: &&PathBuf| std::fs::metadata(y).and_then(|m| m.modified()).ok();
        // Önce tam adı taşıyan; yoksa ekli kopyalar (_yukle, _h265, _telefon).
        cikti
            .iter()
            .filter(|y| ad(y) == id)
            .max_by_key(en_yeni)
            .or_else(|| cikti.iter().filter(|y| ad(y).strip_prefix(id).is_some_and(|r| r.starts_with('_'))).max_by_key(en_yeni))
            .cloned()
    })
}

pub fn tara(videolar: &[VideoKaydi]) -> Vec<Komp> {
    let kok = kok();
    let studyo = kok.join("Studyo");
    let Some(liste) = std::fs::read_to_string(studyo.join("masa/.veri/kompozisyonlar.json")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()) else {
        return vec![];
    };
    let mut cikti = Vec::new();
    render_dosyalari(&studyo, 3, &mut cikti);
    render_dosyalari(&kok.join("calisma/karma"), 0, &mut cikti);
    let mut v: Vec<Komp> = liste["kompler"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|k| {
            let id = k["id"].as_str()?.to_string();
            let kategori = kategori(k["klasor"].as_str().unwrap_or("Klasörsüz"), &id);
            let kapak = studyo.join("masa/projeler").join(&id).join("kapak.jpg");
            let degisme = std::fs::metadata(&kapak).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            Some(Komp {
                ad: id.clone(),
                kategori,
                boyut: (k["w"].as_u64()? as u32, k["h"].as_u64()? as u32),
                sure: k["sure"].as_f64().unwrap_or(0.0),
                kapak: kapak.exists().then_some(kapak),
                mp4: kendi_render(&studyo, &id, &cikti),
                emilen: vec![],
                degisme,
                eski: false,
                id,
            })
        })
        .collect();

    // Sonu sayıyla biten sürümlerden (DuetKapisma, DuetKapisma2 … 5) yalnız en büyüğü kalır.
    let surum = |id: &str| {
        let (govde, yatay) = id.strip_suffix("Yatay").map_or((id, false), |g| (g, true));
        let kok = govde.trim_end_matches(|c: char| c.is_ascii_digit());
        (kok.to_string(), yatay, govde[kok.len()..].parse::<u32>().unwrap_or(1))
    };
    let mut en_yeni: HashMap<(String, bool), u32> = HashMap::new();
    for k in &v {
        let (a, y, n) = surum(&k.id);
        let e = en_yeni.entry((a, y)).or_insert(n);
        *e = (*e).max(n);
    }
    for k in &mut v {
        let (a, y, n) = surum(&k.id);
        k.eski = en_yeni.get(&(a, y)).is_some_and(|m| n < *m);
    }
    // Listede görünmeyenlere (eski sürüm ya da elle gizlenen) bitmiş video eşlenmez.
    let elle = dizin::Dizin::oku(&kok);
    let gorunur: Vec<bool> = v.iter().map(|k| !elle.ogeler.get(&format!("Studyo/{}", k.id)).and_then(|o| o.gizli).unwrap_or(k.eski)).collect();

    // Kanal klasörlerindeki bitmiş videoları kaynak projeleriyle eşleştir: ad, birebir boyut, sonra süre.
    let boylar: HashMap<u64, usize> = v.iter().enumerate().filter_map(|(i, k)| Some((std::fs::metadata(k.mp4.as_ref()?).ok()?.len(), i))).collect();
    for x in videolar {
        let anahtar = dizin::anahtar(&kok, &x.yol);
        let (oto, gizli) = dizin::otomatik(&anahtar);
        if gizli || anahtar.starts_with("Studyo/") {
            continue;
        }
        let ad_ile = v.iter().enumerate().position(|(i, k)| gorunur[i] && (x.ad.eq_ignore_ascii_case(&k.id) || x.ad.to_lowercase().starts_with(&format!("{}_v", k.id.to_lowercase()))));
        let boyla = || std::fs::metadata(&x.yol).ok().and_then(|m| boylar.get(&m.len()).copied()).filter(|&i| gorunur[i]);
        let sureyle = || {
            let sure = dizin::video_suresi(&x.yol)?;
            let (w, h) = x.boyut?;
            let (i, fark) = v
                .iter()
                .enumerate()
                .filter(|(i, k)| gorunur[*i] && (k.boyut.1 > k.boyut.0) == (h > w) && kanal(&k.kategori) == kanal(&oto))
                .map(|(i, k)| (i, (k.sure - sure).abs()))
                .min_by(|a, b| a.1.total_cmp(&b.1))?;
            (fark < 0.09).then_some(i)
        };
        if let Some(i) = ad_ile.or_else(boyla).or_else(sureyle) {
            v[i].emilen.push(x.yol.clone());
        }
    }
    for k in &mut v {
        // Gösterilecek dosya: adı Türkçe başlık olan (proje kimliği olmayan) kopya.
        let secilen = k
            .emilen
            .iter()
            .find(|y| y.file_stem().and_then(|a| a.to_str()).is_some_and(|a| !a.to_lowercase().starts_with(&k.id.to_lowercase())))
            .or_else(|| k.emilen.first())
            .cloned();
        if let Some(y) = secilen {
            let a = y.file_stem().and_then(|a| a.to_str()).unwrap_or(&k.id).to_string();
            if !a.to_lowercase().starts_with(&k.id.to_lowercase()) {
                k.ad = a;
            }
            k.kategori = dizin::otomatik(&dizin::anahtar(&kok, &y)).0;
            k.mp4 = Some(y);
        }
        // Tek karelik işler (logo, kapak): tam boy resmi.
        if k.mp4.is_none() && k.sure < 1.0 {
            k.mp4 = Some(kok.join("Studyo/mp4/toplu").join(format!("{}.png", k.id))).filter(|y| y.exists());
        }
        // Güncelleme tarihi: bitmiş videonunki. Sonradan toplu çizilen kopyalar sayılmaz (kapağın tarihi kalır).
        if let Some(y) = &k.mp4
            && !y.to_string_lossy().replace('\\', "/").contains("/mp4/toplu/")
            && let Ok(t) = std::fs::metadata(y).and_then(|m| m.modified())
        {
            k.degisme = t;
        }
    }
    v
}
