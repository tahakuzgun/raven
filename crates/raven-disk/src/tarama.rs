//! Hızlı disk taraması: paralel dizin gezme (rayon + std::fs), boyutları alttan yukarı
//! toplama. Bağlantı ve junction'lara girilmez, erişim reddi sessizce sayılır.

use raven_dil::t;
use anyhow::{Result, bail};
use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Tarama sırasında canlı sayılar (panel ilerlemesi için).
pub struct Sayac {
    dosya: AtomicU64,
    klasor: AtomicU64,
    boyut: AtomicU64,
    atlanan: AtomicU64,
    erisim: AtomicU64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SayacAnlik {
    pub dosya: u64,
    pub klasor: u64,
    pub boyut: u64,
    pub atlanan: u64,
    pub erisim: u64,
}

impl Default for Sayac {
    fn default() -> Self {
        Self::yeni()
    }
}

impl Sayac {
    pub fn yeni() -> Self {
        Self {
            dosya: AtomicU64::new(0),
            klasor: AtomicU64::new(0),
            boyut: AtomicU64::new(0),
            atlanan: AtomicU64::new(0),
            erisim: AtomicU64::new(0),
        }
    }

    pub fn sifirla(&self) {
        for a in [&self.dosya, &self.klasor, &self.boyut, &self.atlanan, &self.erisim] {
            a.store(0, Ordering::Relaxed);
        }
    }

    pub fn anlik(&self) -> SayacAnlik {
        SayacAnlik {
            dosya: self.dosya.load(Ordering::Relaxed),
            klasor: self.klasor.load(Ordering::Relaxed),
            boyut: self.boyut.load(Ordering::Relaxed),
            atlanan: self.atlanan.load(Ordering::Relaxed),
            erisim: self.erisim.load(Ordering::Relaxed),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dugum {
    pub ad: String,
    pub yol: PathBuf,
    /// Bu klasörün altındaki bütün dosyaların toplam boyutu.
    pub boyut: u64,
    /// Bu klasörün altındaki bütün dosyaların sayısı.
    pub dosya: u64,
    /// Doğrudan bu klasördeki dosyaların boyutu (alt klasörler hariç).
    pub kendi_boyut: u64,
    pub kendi_dosya: u64,
    /// Boyuta göre büyükten küçüğe sıralı alt klasörler.
    pub cocuklar: Vec<Dugum>,
    /// Doğrudan bu klasördeki dosyalar (ad, boyut), büyükten küçüğe.
    pub dosyalar: Vec<(Box<str>, u64)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dosya {
    pub yol: PathBuf,
    pub boyut: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Klasor {
    pub yol: PathBuf,
    pub boyut: u64,
    pub dosya: u64,
}

#[derive(Clone, Debug)]
pub struct Tarama {
    pub kok: PathBuf,
    pub boyut: u64,
    pub dosya: u64,
    pub klasor: u64,
    pub atlanan_baglanti: u64,
    pub erisim_reddi: u64,
    pub sure: Duration,
    pub agac: Dugum,
    pub en_buyuk_dosyalar: Vec<Dosya>,
    pub en_buyuk_klasorler: Vec<Klasor>,
}

impl Tarama {
    /// Ağaçta çocuk indeksleriyle iner. Geçersiz indeksse köke döner.
    pub fn dugum(&self, indeks: &[usize]) -> &Dugum {
        let mut d = &self.agac;
        for &i in indeks {
            match d.cocuklar.get(i) {
                Some(c) => d = c,
                None => return &self.agac,
            }
        }
        d
    }
}

/// Erişim reddini ya da diğer okuma hatalarını sessizce sayan hızlı sayaç.
struct GezDurum<'a> {
    sayac: &'a Sayac,
    iptal: &'a AtomicBool,
    top: &'a TopDosya,
}

struct TopDosya {
    ilk: usize,
    esik: AtomicU64,
    ic: Mutex<BinaryHeap<Reverse<(u64, PathBuf)>>>,
}

impl TopDosya {
    fn yeni(ilk: usize) -> Self {
        Self {
            ilk,
            esik: AtomicU64::new(0),
            ic: Mutex::new(BinaryHeap::new()),
        }
    }

    fn dene(&self, yol: &Path, boyut: u64) {
        if self.ilk == 0 {
            return;
        }
        if boyut < self.esik.load(Ordering::Relaxed) {
            return;
        }
        let mut g = self.ic.lock().unwrap();
        if g.len() < self.ilk {
            g.push(Reverse((boyut, yol.to_path_buf())));
            if g.len() == self.ilk {
                self.esik.store(g.peek().map_or(0, |x| x.0.0), Ordering::Relaxed);
            }
        } else if g.peek().is_some_and(|x| boyut > x.0.0) {
            g.pop();
            g.push(Reverse((boyut, yol.to_path_buf())));
            self.esik.store(g.peek().map_or(0, |x| x.0.0), Ordering::Relaxed);
        }
    }

    fn al(self) -> Vec<Dosya> {
        let mut v: Vec<Dosya> = self.ic.into_inner().unwrap().into_iter().map(|Reverse((boyut, yol))| Dosya { yol, boyut }).collect();
        v.sort_by(|a, b| b.boyut.cmp(&a.boyut).then(a.yol.cmp(&b.yol)));
        v
    }
}

#[cfg(windows)]
fn reparse_noktasi(md: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    md.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn reparse_noktasi(_md: &fs::Metadata) -> bool {
    false
}

/// Bağlantı, symlink ya da junction mi? İçine girilmez.
pub fn baglanti_mi(md: &fs::Metadata) -> bool {
    md.file_type().is_symlink() || reparse_noktasi(md)
}

fn gez(dir: &Path, durum: &GezDurum) -> Dugum {
    let ad = dir.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| dir.display().to_string());
    if durum.iptal.load(Ordering::Relaxed) {
        return Dugum { ad, yol: dir.to_path_buf(), boyut: 0, dosya: 0, kendi_boyut: 0, kendi_dosya: 0, cocuklar: Vec::new(), dosyalar: Vec::new() };
    }
    durum.sayac.klasor.fetch_add(1, Ordering::Relaxed);
    let oku = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => {
            durum.sayac.erisim.fetch_add(1, Ordering::Relaxed);
            return Dugum { ad, yol: dir.to_path_buf(), boyut: 0, dosya: 0, kendi_boyut: 0, kendi_dosya: 0, cocuklar: Vec::new(), dosyalar: Vec::new() };
        }
    };
    let mut kendi_boyut = 0u64;
    let mut kendi_dosya = 0u64;
    let mut altlar: Vec<PathBuf> = Vec::new();
    let mut dosyalar: Vec<(Box<str>, u64)> = Vec::new();
    for giris in oku {
        if durum.iptal.load(Ordering::Relaxed) {
            break;
        }
        let Ok(giris) = giris else {
            durum.sayac.erisim.fetch_add(1, Ordering::Relaxed);
            continue;
        };
        let Ok(md) = giris.metadata() else {
            durum.sayac.erisim.fetch_add(1, Ordering::Relaxed);
            continue;
        };
        if baglanti_mi(&md) {
            durum.sayac.atlanan.fetch_add(1, Ordering::Relaxed);
            continue;
        }
        if md.is_dir() {
            altlar.push(giris.path());
        } else if md.is_file() {
            let boyut = md.len();
            kendi_boyut += boyut;
            kendi_dosya += 1;
            durum.top.dene(&giris.path(), boyut);
            dosyalar.push((giris.file_name().to_string_lossy().into(), boyut));
        }
    }
    if kendi_dosya > 0 {
        durum.sayac.dosya.fetch_add(kendi_dosya, Ordering::Relaxed);
        durum.sayac.boyut.fetch_add(kendi_boyut, Ordering::Relaxed);
    }
    let mut cocuklar: Vec<Dugum> = altlar.into_par_iter().map(|y| gez(&y, durum)).collect();
    cocuklar.sort_by(|a, b| b.boyut.cmp(&a.boyut).then(a.ad.cmp(&b.ad)));
    let mut boyut = kendi_boyut;
    let mut dosya = kendi_dosya;
    for c in &cocuklar {
        boyut += c.boyut;
        dosya += c.dosya;
    }
    dosyalar.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    Dugum { ad, yol: dir.to_path_buf(), boyut, dosya, kendi_boyut, kendi_dosya, cocuklar, dosyalar }
}

/// Tek bir klasörü (alt ağacıyla) yeniden tarar; bütün sürücüyü baştan taramadan yalnız değişen yeri günceller.
pub fn alt_tara(dir: &Path, sayac: &Sayac, iptal: &AtomicBool) -> Dugum {
    let top = TopDosya::yeni(0);
    let durum = GezDurum { sayac, iptal, top: &top };
    gez(dir, &durum)
}

impl Tarama {
    /// `yol` indeksindeki düğümü yenisiyle değiştirir, aradaki boyut farkını bütün atalara yansıtır.
    pub fn dugum_degistir(&mut self, yol: &[usize], yeni: Dugum) {
        let (eski_b, eski_d) = {
            let d = self.dugum(yol);
            (d.boyut, d.dosya)
        };
        let fark_b = yeni.boyut as i128 - eski_b as i128;
        let fark_d = yeni.dosya as i128 - eski_d as i128;
        let uygula = |x: &mut u64, f: i128| *x = (*x as i128 + f).max(0) as u64;
        if yol.is_empty() {
            self.agac = yeni;
        } else {
            let mut d: &mut Dugum = &mut self.agac;
            uygula(&mut d.boyut, fark_b);
            uygula(&mut d.dosya, fark_d);
            for &i in &yol[..yol.len() - 1] {
                let Some(c) = d.cocuklar.get_mut(i) else { return };
                d = c;
                uygula(&mut d.boyut, fark_b);
                uygula(&mut d.dosya, fark_d);
            }
            if let Some(c) = d.cocuklar.get_mut(yol[yol.len() - 1]) {
                *c = yeni;
            }
        }
        self.boyut = self.agac.boyut;
        self.dosya = self.agac.dosya;
    }

    /// `yol` klasöründeki `ad` dosyasını ağaçtan çıkarır (silindiğinde).
    pub fn dosya_cikar(&mut self, yol: &[usize], ad: &str) {
        let Some(boyut) = self.dugum(yol).dosyalar.iter().find(|(a, _)| &**a == ad).map(|x| x.1) else { return };
        let mut d: &mut Dugum = &mut self.agac;
        let mut dus = |d: &mut Dugum| {
            d.boyut = d.boyut.saturating_sub(boyut);
            d.dosya = d.dosya.saturating_sub(1);
        };
        dus(d);
        for &i in yol {
            let Some(c) = d.cocuklar.get_mut(i) else { return };
            d = c;
            dus(d);
        }
        d.kendi_boyut = d.kendi_boyut.saturating_sub(boyut);
        d.kendi_dosya = d.kendi_dosya.saturating_sub(1);
        d.dosyalar.retain(|(a, _)| &**a != ad);
        let tam = d.yol.join(ad);
        self.en_buyuk_dosyalar.retain(|f| f.yol != tam);
        self.boyut = self.agac.boyut;
        self.dosya = self.agac.dosya;
    }
}

/// Sayaç ve iptal bayrağıyla tarar; `ilk` kadar en büyük dosya/klasör tutar.
pub fn tara_ile(yol: &Path, ilk: usize, sayac: &Sayac, iptal: &AtomicBool) -> Result<Tarama> {
    let basla = Instant::now();
    let kok = std::path::absolute(yol)?;
    let md = fs::symlink_metadata(&kok).map_err(|e| anyhow::anyhow!(t!("could not read path: {} ({e})", "yol okunamadı: {} ({e})", kok.display())))?;
    if !md.is_dir() {
        bail!(t!("not a folder: {}", "klasör değil: {}", kok.display()));
    }
    let top = TopDosya::yeni(ilk);
    let durum = GezDurum { sayac, iptal, top: &top };
    let agac = gez(&kok, &durum);
    if iptal.load(Ordering::Relaxed) {
        bail!(t!("Cancelled", "iptal edildi"));
    }
    let son = sayac.anlik();
    let en_buyuk_klasorler = en_buyuk_klasorler(&agac, ilk);
    Ok(Tarama {
        kok,
        boyut: son.boyut,
        dosya: son.dosya,
        klasor: son.klasor,
        atlanan_baglanti: son.atlanan,
        erisim_reddi: son.erisim,
        sure: basla.elapsed(),
        agac,
        en_buyuk_dosyalar: top.al(),
        en_buyuk_klasorler,
    })
}

pub fn tara(yol: &Path, ilk: usize) -> Result<Tarama> {
    tara_ile(yol, ilk, &Sayac::yeni(), &AtomicBool::new(false))
}

fn en_buyuk_klasorler(kok: &Dugum, ilk: usize) -> Vec<Klasor> {
    if ilk == 0 {
        return Vec::new();
    }
    let mut heap: BinaryHeap<Reverse<(u64, PathBuf, u64)>> = BinaryHeap::new();
    let mut yigin: Vec<&Dugum> = kok.cocuklar.iter().collect();
    while let Some(d) = yigin.pop() {
        if heap.len() < ilk {
            heap.push(Reverse((d.boyut, d.yol.clone(), d.dosya)));
        } else if heap.peek().is_some_and(|x| d.boyut > x.0.0) {
            heap.pop();
            heap.push(Reverse((d.boyut, d.yol.clone(), d.dosya)));
        }
        yigin.extend(d.cocuklar.iter());
    }
    let mut v: Vec<Klasor> = heap.into_iter().map(|Reverse((boyut, yol, dosya))| Klasor { yol, boyut, dosya }).collect();
    v.sort_by(|a, b| b.boyut.cmp(&a.boyut).then(a.yol.cmp(&b.yol)));
    v
}

/// Tek bir klasör ya da dosyanın altındaki toplamı hesaplar (ağaç kurmadan, paralel).
/// Dizin için (toplam bayt, dosya sayısı); dosya için (boyut, 1).
pub fn boyut_topla(yol: &Path, iptal: &AtomicBool) -> (u64, u64) {
    let Ok(md) = fs::symlink_metadata(yol) else { return (0, 0) };
    if baglanti_mi(&md) {
        return (0, 0);
    }
    if md.is_file() {
        return (md.len(), 1);
    }
    if !md.is_dir() {
        return (0, 0);
    }
    if iptal.load(Ordering::Relaxed) {
        return (0, 0);
    }
    let Ok(oku) = fs::read_dir(yol) else { return (0, 0) };
    let mut altlar = Vec::new();
    let mut boyut = 0u64;
    let mut dosya = 0u64;
    for giris in oku {
        if iptal.load(Ordering::Relaxed) {
            break;
        }
        let Ok(giris) = giris else { continue };
        let Ok(m) = giris.metadata() else { continue };
        if baglanti_mi(&m) {
            continue;
        }
        if m.is_dir() {
            altlar.push(giris.path());
        } else if m.is_file() {
            boyut += m.len();
            dosya += 1;
        }
    }
    let toplamlar: Vec<(u64, u64)> = altlar.into_par_iter().map(|y| boyut_topla(&y, iptal)).collect();
    for (b, d) in toplamlar {
        boyut += b;
        dosya += d;
    }
    (boyut, dosya)
}

pub fn boyut_yazi(b: u64) -> String {
    if b < 1024 {
        return format!("{b} B");
    }
    let birimler = ["KB", "MB", "GB", "TB", "PB"];
    let mut v = b as f64;
    let mut i = 0usize;
    while v >= 1024.0 && i < birimler.len() {
        v /= 1024.0;
        i += 1;
    }
    format!("{:.1} {}", v, birimler[i - 1])
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::test_veri::gecici;

    #[test]
    fn boyut_toplama_agac_ve_listeler() {
        let g = gecici("tarama");
        let kok = g.yol();
        fs::create_dir_all(kok.join("a/b")).unwrap();
        fs::create_dir_all(kok.join("c")).unwrap();
        fs::write(kok.join("kucuk.txt"), vec![1u8; 10]).unwrap();
        fs::write(kok.join("a/orta.bin"), vec![2u8; 1000]).unwrap();
        fs::write(kok.join("a/b/buyuk.bin"), vec![3u8; 5000]).unwrap();
        fs::write(kok.join("c/bos.txt"), []).unwrap();

        let t = tara(&kok, 2).unwrap();
        assert_eq!(t.dosya, 4);
        assert_eq!(t.boyut, 6010);
        assert_eq!(t.klasor, 4);
        assert_eq!(t.atlanan_baglanti, 0);
        let a = t.agac.cocuklar.iter().find(|d| d.ad == "a").unwrap();
        assert_eq!(a.boyut, 6000);
        assert_eq!(a.dosya, 2);
        assert_eq!(a.cocuklar[0].ad, "b");
        assert_eq!(t.agac.kendi_boyut, 10);
        assert_eq!(t.en_buyuk_dosyalar.len(), 2);
        assert_eq!(t.en_buyuk_dosyalar[0].boyut, 5000);
        assert_eq!(t.en_buyuk_dosyalar[1].boyut, 1000);
        let ilk_klasor = &t.en_buyuk_klasorler[0];
        assert_eq!(ilk_klasor.boyut, 6000);
        assert!(ilk_klasor.yol.ends_with("a"));
        assert_eq!(t.dugum(&[0]).ad, "a");
    }

    #[cfg(windows)]
    #[test]
    fn junction_dongusu_taranmaz() {
        let g = gecici("junction");
        let kok = g.yol();
        fs::create_dir_all(kok.join("alt")).unwrap();
        fs::write(kok.join("veri.txt"), vec![7u8; 1234]).unwrap();
        let bag = kok.join("alt/geri");
        let durum = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&bag)
            .arg(&kok)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        if !matches!(durum, Ok(s) if s.success()) {
            eprintln!("junction oluşturulamadı, test atlandı");
            return;
        }
        assert!(fs::symlink_metadata(&bag).unwrap().file_type().is_symlink() || bag.exists());
        let t = tara(&kok, 10).unwrap();
        assert_eq!(t.boyut, 1234);
        assert_eq!(t.dosya, 1);
        assert!(t.atlanan_baglanti >= 1, "junction atlanmalı: {}", t.atlanan_baglanti);
        // Ağaçta döngü olmadığı için sınırlı düğüm kalır.
        assert!(t.klasor <= 3, "fazla klasör gezildi: {}", t.klasor);
    }

    #[test]
    fn boyut_yazilari() {
        assert_eq!(boyut_yazi(0), "0 B");
        assert_eq!(boyut_yazi(1536), "1.5 KB");
        assert_eq!(boyut_yazi(1024 * 1024), "1.0 MB");
    }
}
