//! Bilinen önbellekler: kural listesi ayrı dosyada (`kurallar.json`) durur, kodla birlikte
//! gömülür. Her önbellek için boyut, dosya sayısı ve "ne işe yarar, silinirse ne olur"
//! açıklaması çıkarılır.

use raven_dil::t;
use crate::tarama::{self, baglanti_mi};
use anyhow::{Context, Result, bail};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const GOMULU_KURALLAR: &str = include_str!("../kurallar.json");

fn dogru() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Kural {
    /// `ad`, `ad_yan`, `yol_alti` ya da `mutlak`.
    pub tur: String,
    pub ad: String,
    #[serde(default)]
    pub desen: String,
    #[serde(default)]
    pub yan: String,
    #[serde(default)]
    pub kok: String,
    #[serde(default)]
    pub yol: String,
    pub aciklama: String,
    #[serde(default = "dogru")]
    pub secilebilir: bool,
    #[serde(default = "dogru")]
    pub varsayilan: bool,
    /// Doğruysa klasörün kendisi değil içeriği Geri Dönüşüm'e taşınır (Temp gibi).
    #[serde(default)]
    pub icerik: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Onbellek {
    pub ad: String,
    pub yol: PathBuf,
    pub boyut: u64,
    pub dosya: u64,
    pub aciklama: String,
    pub secilebilir: bool,
    pub varsayilan: bool,
    pub icerik: bool,
}

impl Onbellek {
    /// Panelde kutu varsayılan olarak işaretli mi?
    pub fn secili_mi(&self) -> bool {
        self.secilebilir && self.varsayilan
    }
}

pub fn kurallari_oku(metin: &str) -> Result<Vec<Kural>> {
    let v: Vec<Kural> = serde_json::from_str(metin).context(t!("could not read cache rules", "önbellek kuralları okunamadı"))?;
    if v.is_empty() {
        bail!(t!("cache rule list is empty", "önbellek kural listesi boş"));
    }
    for k in &v {
        if !matches!(k.tur.as_str(), "ad" | "ad_yan" | "yol_alti" | "mutlak") {
            bail!(t!("unknown rule type: {} ({})", "bilinmeyen kural türü: {} ({})", k.tur, k.ad));
        }
        if k.ad.trim().is_empty() || k.aciklama.trim().is_empty() {
            bail!(t!("rule has no name or description: {}", "kuralda ad ya da açıklama boş: {}", k.tur));
        }
        if matches!(k.tur.as_str(), "ad" | "ad_yan") && k.desen.trim().is_empty() {
            bail!(t!("rule has no pattern: {}", "kuralda desen boş: {}", k.ad));
        }
        if k.tur == "ad_yan" && k.yan.trim().is_empty() {
            bail!(t!("rule has no sidecar file name: {}", "kuralda yan dosya adı boş: {}", k.ad));
        }
        if k.tur == "yol_alti" && k.kok.trim().is_empty() {
            bail!(t!("rule has no root path: {}", "kuralda kök yol boş: {}", k.ad));
        }
        if k.tur == "mutlak" && k.yol.trim().is_empty() {
            bail!(t!("rule has no path: {}", "kuralda yol boş: {}", k.ad));
        }
    }
    Ok(v)
}

pub fn varsayilan_kurallar() -> Vec<Kural> {
    kurallari_oku(GOMULU_KURALLAR).expect("gömülü kurallar.json geçersiz")
}

pub fn kurallari_dosyadan(yol: &Path) -> Result<Vec<Kural>> {
    let metin = fs::read_to_string(yol).with_context(|| t!("could not read rule file: {}", "kural dosyası okunamadı: {}", yol.display()))?;
    kurallari_oku(&metin)
}

/// `%AD%` biçimli ortam değişkenlerini genişletir; eksik değişken varsa `None`.
pub fn genislet(metin: &str) -> Option<String> {
    let karakterler: Vec<char> = metin.chars().collect();
    let mut s = String::new();
    let mut i = 0;
    while i < karakterler.len() {
        if karakterler[i] == '%' {
            if let Some(j) = (i + 1..karakterler.len()).find(|&j| karakterler[j] == '%') {
                let ad: String = karakterler[i + 1..j].iter().collect();
                if ad.is_empty() {
                    s.push('%');
                    i += 1;
                    continue;
                }
                let deger = std::env::var(&ad).ok()?;
                s.push_str(&deger);
                i = j + 1;
                continue;
            }
        }
        s.push(karakterler[i]);
        i += 1;
    }
    Some(s)
}

fn yol_norm(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\");
    if cfg!(windows) { s.to_lowercase() } else { s }
}

fn yol_esit(a: &Path, b: &Path) -> bool {
    yol_norm(a) == yol_norm(b)
}

/// `yol`, `kok` klasörünün kendisi ya da altında mı?
pub fn altinda_mi(yol: &Path, kok: &Path) -> bool {
    let y = yol_norm(yol);
    let mut k = yol_norm(kok);
    while k.len() > 3 && k.ends_with('\\') {
        k.pop();
    }
    if k.ends_with(':') {
        k.push('\\');
    }
    if y == k {
        return true;
    }
    if k.ends_with('\\') {
        y.starts_with(&k)
    } else {
        y.strip_prefix(&k).is_some_and(|r| r.starts_with('\\'))
    }
}

fn ad_esit(a: &str, b: &str) -> bool {
    if cfg!(windows) { a.eq_ignore_ascii_case(b) } else { a == b }
}

fn dosya_adi(yol: &Path) -> &str {
    yol.file_name().and_then(|s| s.to_str()).unwrap_or("")
}

/// Bir kuralın bu klasör yoluna uyup uymadığı. `mutlak` kurallar yolun kendisine bakar.
pub fn kural_esler(k: &Kural, yol: &Path) -> bool {
    match k.tur.as_str() {
        "ad" => ad_esit(dosya_adi(yol), &k.desen),
        "ad_yan" => ad_esit(dosya_adi(yol), &k.desen) && yol.parent().is_some_and(|p| p.join(&k.yan).is_file()),
        "yol_alti" => {
            let Some(kok) = genislet(&k.kok) else { return false };
            if !altinda_mi(yol, Path::new(&kok)) {
                return false;
            }
            k.desen.is_empty() || ad_esit(dosya_adi(yol), &k.desen)
        }
        "mutlak" => genislet(&k.yol).is_some_and(|y| yol_esit(Path::new(&y), yol)),
        _ => false,
    }
}

struct BulDurum<'a> {
    kurallar: &'a [Kural],
    iptal: &'a AtomicBool,
}

fn eslesen_kural<'a>(durum: &'a BulDurum<'a>, yol: &Path) -> Option<&'a Kural> {
    durum.kurallar.iter().find(|k| k.tur != "mutlak" && kural_esler(k, yol))
}

fn bul_gez(yol: &Path, durum: &BulDurum) -> Vec<Onbellek> {
    if durum.iptal.load(Ordering::Relaxed) {
        return Vec::new();
    }
    if let Some(k) = eslesen_kural(durum, yol) {
        let (boyut, dosya) = tarama::boyut_topla(yol, durum.iptal);
        if dosya == 0 {
            return Vec::new();
        }
        return vec![Onbellek {
            ad: k.ad.clone(),
            yol: yol.to_path_buf(),
            boyut,
            dosya,
            aciklama: k.aciklama.clone(),
            secilebilir: k.secilebilir,
            varsayilan: k.varsayilan,
            icerik: k.icerik,
        }];
    }
    let Ok(oku) = fs::read_dir(yol) else { return Vec::new() };
    let mut altlar = Vec::new();
    for giris in oku {
        if durum.iptal.load(Ordering::Relaxed) {
            break;
        }
        let Ok(giris) = giris else { continue };
        let Ok(md) = giris.metadata() else { continue };
        if baglanti_mi(&md) {
            continue;
        }
        if md.is_dir() {
            altlar.push(giris.path());
        }
    }
    let parcalar: Vec<Vec<Onbellek>> = altlar.into_par_iter().map(|y| bul_gez(&y, durum)).collect();
    parcalar.into_iter().flatten().collect()
}

fn yinelenenleri_ayikla(mut v: Vec<Onbellek>) -> Vec<Onbellek> {
    v.sort_by(|a, b| {
        let an = yol_norm(&a.yol);
        let bn = yol_norm(&b.yol);
        an.len().cmp(&bn.len()).then(an.cmp(&bn))
    });
    let mut secilen: Vec<Onbellek> = Vec::new();
    for o in v {
        if secilen.iter().any(|s| altinda_mi(&o.yol, &s.yol)) {
            continue;
        }
        secilen.push(o);
    }
    secilen
}

fn mutlak_bul(kurallar: &[Kural], iptal: &AtomicBool, sinir: Option<&Path>) -> Vec<Onbellek> {
    let mut v = Vec::new();
    for k in kurallar {
        if k.tur != "mutlak" {
            continue;
        }
        let Some(metin) = genislet(&k.yol) else { continue };
        let yol = PathBuf::from(metin);
        if let Some(s) = sinir {
            if !altinda_mi(&yol, s) {
                continue;
            }
        }
        let Ok(md) = fs::symlink_metadata(&yol) else { continue };
        if baglanti_mi(&md) {
            continue;
        }
        let (boyut, dosya) = tarama::boyut_topla(&yol, iptal);
        if dosya == 0 {
            continue;
        }
        v.push(Onbellek {
            ad: k.ad.clone(),
            yol,
            boyut,
            dosya,
            aciklama: k.aciklama.clone(),
            secilebilir: k.secilebilir,
            varsayilan: k.varsayilan,
            icerik: k.icerik,
        });
    }
    v
}

/// Verilen klasörün altındaki önbellekler: ağaç kuralları ve bu klasörün içine düşen
/// mutlak sistem kuralları (Temp, npm, pip ...).
pub fn bul(kok: &Path) -> Result<Vec<Onbellek>> {
    bul_ile(kok, &varsayilan_kurallar(), &AtomicBool::new(false))
}

pub fn bul_ile(kok: &Path, kurallar: &[Kural], iptal: &AtomicBool) -> Result<Vec<Onbellek>> {
    let kok = std::path::absolute(kok)?;
    let md = fs::symlink_metadata(&kok).map_err(|e| anyhow::anyhow!(t!("could not read path: {} ({e})", "yol okunamadı: {} ({e})", kok.display())))?;
    if !md.is_dir() {
        bail!(t!("not a folder: {}", "klasör değil: {}", kok.display()));
    }
    let durum = BulDurum { kurallar, iptal };
    let mut bulunan = bul_gez(&kok, &durum);
    bulunan.extend(mutlak_bul(kurallar, iptal, Some(&kok)));
    let mut v = yinelenenleri_ayikla(bulunan);
    v.sort_by(|a, b| b.boyut.cmp(&a.boyut).then(a.yol.cmp(&b.yol)));
    Ok(v)
}

/// Sistemdeki bilinen önbellekler: mutlak kurallar (Temp, npm, pip, ...) ve kullanıcı
/// klasörü ile `C:\RavenYapi` içindeki ağaç kuralları (target, __pycache__, node_modules).
pub fn sistem() -> Vec<Onbellek> {
    sistem_ile(&AtomicBool::new(false))
}

pub fn sistem_ile(iptal: &AtomicBool) -> Vec<Onbellek> {
    let kurallar = varsayilan_kurallar();
    let durum = BulDurum { kurallar: &kurallar, iptal };
    let mut bulunan: Vec<Onbellek> = mutlak_bul(&kurallar, iptal, None);
    let mut kokler: Vec<PathBuf> = Vec::new();
    if let Ok(k) = std::env::var("USERPROFILE") {
        kokler.push(PathBuf::from(k));
    }
    let raven = PathBuf::from(r"C:\RavenYapi");
    if raven.is_dir() {
        kokler.push(raven);
    }
    let parcalar: Vec<Vec<Onbellek>> = kokler.into_par_iter().map(|k| bul_gez(&k, &durum)).collect();
    for p in parcalar {
        bulunan.extend(p);
    }
    let mut v = yinelenenleri_ayikla(bulunan);
    v.sort_by(|a, b| b.boyut.cmp(&a.boyut).then(a.yol.cmp(&b.yol)));
    v
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::test_veri::gecici;

    #[test]
    fn varsayilan_kurallar_gecerli() {
        let k = varsayilan_kurallar();
        assert!(k.iter().any(|x| x.tur == "ad_yan" && x.desen == "target"));
        assert!(k.iter().any(|x| x.tur == "yol_alti" && x.kok.contains("RavenYapi")));
        assert!(k.iter().any(|x| x.desen == "node_modules" && !x.secilebilir && !x.varsayilan));
        assert!(k.iter().any(|x| x.yol.contains("DeliveryOptimization") && !x.secilebilir));
        assert!(k.iter().all(|x| !x.aciklama.trim().is_empty()));
        assert!(kurallari_oku("[{\"tur\":\"tuhaf\",\"ad\":\"x\",\"aciklama\":\"y\"}]").is_err());
        assert!(kurallari_oku("[]").is_err());
    }

    #[test]
    fn kural_kok_eslemesi() {
        let g = gecici("onbellek_kural");
        let kok = g.yol();
        std::fs::create_dir_all(kok.join("proje/target")).unwrap();
        std::fs::write(kok.join("proje/Cargo.toml"), "[package]\nname=\"x\"\n").unwrap();
        std::fs::create_dir_all(kok.join("bos/target")).unwrap();
        std::fs::create_dir_all(kok.join("projede/__pycache__")).unwrap();
        let kurallar = varsayilan_kurallar();
        let target = kurallar.iter().find(|k| k.desen == "target").unwrap();
        assert!(kural_esler(target, &kok.join("proje/target")));
        assert!(!kural_esler(target, &kok.join("bos/target")));
        let py = kurallar.iter().find(|k| k.desen == "__pycache__").unwrap();
        assert!(kural_esler(py, &kok.join("projede/__pycache__")));
        assert!(!kural_esler(py, &kok.join("projede")));
        // Kendi verdiğimiz kökle yol_alti kuralı.
        let alt = Kural {
            tur: "yol_alti".into(),
            ad: "deneme".into(),
            desen: String::new(),
            yan: String::new(),
            kok: kok.to_string_lossy().into_owned(),
            yol: String::new(),
            aciklama: "deneme".into(),
            secilebilir: true,
            varsayilan: true,
            icerik: false,
        };
        assert!(kural_esler(&alt, kok));
        assert!(kural_esler(&alt, &kok.join("proje")));
        let kardes = PathBuf::from(format!("{}_baska", kok.display()));
        assert!(!altinda_mi(&kardes, kok));
        assert!(!kural_esler(&alt, &kardes));
        // Mutlak kural.
        let mut mutlak = alt.clone();
        mutlak.tur = "mutlak".into();
        mutlak.yol = kok.to_string_lossy().into_owned();
        assert!(kural_esler(&mutlak, kok));
        assert!(!kural_esler(&mutlak, &kok.join("proje")));
        #[cfg(windows)]
        assert!(genislet("%SystemRoot%").is_some());
        assert_eq!(genislet("düz metin"), Some("düz metin".into()));
        assert_eq!(genislet("%OLMAYAN_DEGISKEN_XYZ%"), None);
    }

    #[test]
    fn bul_ve_bayraklar() {
        let g = gecici("onbellek_bul");
        let kok = g.yol();
        std::fs::create_dir_all(kok.join("p/target")).unwrap();
        std::fs::write(kok.join("p/Cargo.toml"), "x").unwrap();
        std::fs::write(kok.join("p/target/a.bin"), vec![0u8; 2048]).unwrap();
        std::fs::create_dir_all(kok.join("p/node_modules/x")).unwrap();
        std::fs::write(kok.join("p/node_modules/x/i.js"), vec![1u8; 100]).unwrap();
        std::fs::create_dir_all(kok.join("p/__pycache__")).unwrap();
        std::fs::write(kok.join("p/__pycache__/a.pyc"), vec![2u8; 50]).unwrap();
        let v = bul(&kok).unwrap();
        let adlar: Vec<&str> = v.iter().map(|o| o.ad.as_str()).collect();
        assert!(adlar.contains(&"Rust target"), "{adlar:?}");
        assert!(adlar.contains(&"node_modules"), "{adlar:?}");
        assert!(adlar.contains(&"__pycache__"), "{adlar:?}");
        let nm = v.iter().find(|o| o.ad == "node_modules").unwrap();
        assert!(!nm.secilebilir && !nm.secili_mi());
        let t = v.iter().find(|o| o.ad == "Rust target").unwrap();
        assert!(t.secili_mi());
        assert_eq!(t.boyut, 2048);
        assert_eq!(t.dosya, 1);
    }
}
