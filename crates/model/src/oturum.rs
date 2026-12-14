//! Program ile yapay zekâ arasındaki dosyalar: current project location, nereye götürülsün, kareye notlar, geri alma yedekleri.

use crate::Proje;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Uses the generic local app data folder, falling back to a temporary directory.
pub fn veri_klasoru() -> PathBuf {
    let kok = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let k = kok.join("Raven");
    let _ = std::fs::create_dir_all(&k);
    k
}

/// Programın o anki hali (program yazar, yapay zekâ okur).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Durum {
    pub proje: Option<PathBuf>,
    pub t: f64,
    #[serde(default)]
    pub sahne: String,
    #[serde(default)]
    pub katman: String,
    #[serde(default)]
    pub oynuyor: bool,
    /// Seçili aralık (başlangıç, bitiş).
    #[serde(default)]
    pub aralik: Option<[f64; 2]>,
}

/// "önizlemeyi şuraya götür" isteği (yapay zekâ yazar, program okuyup siler).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Git {
    pub proje: PathBuf,
    pub t: f64,
    #[serde(default)]
    pub mesaj: String,
    /// Seçili aralık yapılır (döngüyle).
    #[serde(default)]
    pub aralik: Option<[f64; 2]>,
    #[serde(default)]
    pub oynat: bool,
}

/// Bir ana bırakılan not. x, y sahne pikseli (yoksa -1).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Not {
    pub id: u32,
    pub t: f64,
    pub metin: String,
    #[serde(default = "eksi")]
    pub x: f32,
    #[serde(default = "eksi")]
    pub y: f32,
    #[serde(default)]
    pub cozuldu: bool,
    #[serde(default)]
    pub cevap: String,
}

fn eksi() -> f32 {
    -1.0
}

fn oku<T: for<'a> Deserialize<'a>>(yol: &Path) -> Option<T> {
    serde_json::from_str(std::fs::read_to_string(yol).ok()?.trim_start_matches('\u{feff}')).ok()
}

fn yaz<T: Serialize>(yol: &Path, v: &T) -> Result<()> {
    let gecici = yol.with_extension("yazilyor");
    std::fs::write(&gecici, serde_json::to_vec_pretty(v)?)?;
    std::fs::rename(&gecici, yol)?;
    Ok(())
}

pub fn durum_oku() -> Durum {
    oku(&veri_klasoru().join("durum.json")).unwrap_or_default()
}
pub fn durum_yaz(d: &Durum) -> Result<()> {
    yaz(&veri_klasoru().join("durum.json"), d)
}

pub fn git_iste(g: &Git) -> Result<()> {
    yaz(&veri_klasoru().join("git.json"), g)
}
/// Bekleyen isteğe silmeden bakar. İki dakikadan eski istek (pencere kapalıyken kalmış) atılır.
pub fn git_bak() -> Option<Git> {
    let yol = veri_klasoru().join("git.json");
    let eski = std::fs::metadata(&yol).and_then(|m| m.modified()).ok()?.elapsed().is_ok_and(|y| y.as_secs() > 120);
    if eski {
        let _ = std::fs::remove_file(yol);
        return None;
    }
    oku(&yol)
}
/// Bekleyen isteği alır ve siler.
pub fn git_al() -> Option<Git> {
    let yol = veri_klasoru().join("git.json");
    let g = oku(&yol)?;
    let _ = std::fs::remove_file(yol);
    Some(g)
}

/// Notlar proje dosyasının yanında: `<ad>.notlar.json`.
pub fn notlar_yolu(proje: &Path) -> PathBuf {
    let ad = proje.file_name().and_then(|a| a.to_str()).unwrap_or("proje");
    proje.with_file_name(format!("{}.notlar.json", ad.trim_end_matches(crate::UZANTI)))
}
pub fn notlar_oku(proje: &Path) -> Vec<Not> {
    oku(&notlar_yolu(proje)).unwrap_or_default()
}
pub fn notlar_yaz(proje: &Path, n: &[Not]) -> Result<()> {
    yaz(&notlar_yolu(proje), &n)
}
pub fn not_ekle(proje: &Path, t: f64, metin: &str, x: f32, y: f32) -> Result<u32> {
    let mut n = notlar_oku(proje);
    let id = n.iter().map(|a| a.id).max().unwrap_or(0) + 1;
    n.push(Not { id, t, metin: metin.into(), x, y, cozuldu: false, cevap: String::new() });
    notlar_yaz(proje, &n)?;
    Ok(id)
}

fn yedek_klasoru(proje: &Path) -> PathBuf {
    // Yol adından kısa, sabit bir klasör adı (FNV-1a).
    let mut h: u64 = 0xcbf29ce484222325;
    for b in proje.to_string_lossy().to_lowercase().bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    veri_klasoru().join("gecmis").join(format!("{h:016x}"))
}

const YEDEK_SINIRI: usize = 40;

/// Projenin diskteki halini geri alma için saklar (en çok 40, eskisi silinir).
pub fn yedekle(proje: &Path) -> Result<()> {
    let Ok(icerik) = std::fs::read(proje) else { return Ok(()) };
    let k = yedek_klasoru(proje);
    std::fs::create_dir_all(&k)?;
    let mut liste = yedekler(proje);
    if liste.last().is_some_and(|s| std::fs::read(s).is_ok_and(|o| o == icerik)) {
        return Ok(());
    }
    let no = liste.last().and_then(|s| s.file_stem()?.to_str()?.parse::<u64>().ok()).unwrap_or(0) + 1;
    std::fs::write(k.join(format!("{no:08}.json")), icerik)?;
    while liste.len() >= YEDEK_SINIRI {
        let _ = std::fs::remove_file(liste.remove(0));
    }
    Ok(())
}

/// Eskiden yeniye yedek dosyaları.
pub fn yedekler(proje: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(yedek_klasoru(proje)).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    v.sort();
    v
}

/// Son yedeği geri yükler (o yedek listeden düşer).
pub fn geri_al(proje: &Path) -> Result<Option<Proje>> {
    let Some(son) = yedekler(proje).pop() else { return Ok(None) };
    let p = Proje::oku(&son)?;
    p.yaz(proje)?;
    let _ = std::fs::remove_file(son);
    Ok(Some(p))
}
