//! Açık proje ve ondan kare çizmek. Pencere, komut satırı, yapay zekâ ve render hep buradan geçer.

use crate::betik::Betikler;
use anyhow::{Context, Result};
use raven_gpu::{Cizici, Cozucu, Hedef};
use raven_model::{Hiza, Karisim, Kare, Proje, degerlendir, renk};
use raven_sahne::{Boya, Cizim, Mat};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// Verilen klasörden yukarı doğru `Raven Projeler` klasörü olan ilk klasörü bulur.
fn kok_bul(basla: &Path) -> Option<PathBuf> {
    basla.ancestors().find(|d| d.join("Raven Projeler").is_dir()).map(Path::to_path_buf)
}

/// Kanallar klasörü (kütüphane burada aranır).
pub fn kok() -> PathBuf {
    if let Some(k) = std::env::var_os("RAVEN_KOK") {
        return PathBuf::from(k);
    }
    if let Ok(d) = std::env::current_dir()
        && let Some(k) = kok_bul(&d)
    {
        return k;
    }
    if let Ok(e) = std::env::current_exe()
        && let Some(d) = e.parent()
        && let Some(k) = kok_bul(d)
    {
        return k;
    }
    // Eski programın kullandığı yer: masaüstündeki `Kanallar` (OneDrive'lı ya da değil).
    if let Some(ev) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from) {
        for alt in ["OneDrive/Masaüstü/Kanallar", "OneDrive/Desktop/Kanallar", "Masaüstü/Kanallar", "Desktop/Kanallar"] {
            let k = ev.join(alt);
            if k.join("Raven Projeler").is_dir() {
                return k;
            }
        }
    }
    // Eski düzen: kaynak .../Kanallar/RavenStudio/crates/raven içinde.
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
}

pub struct Calisma {
    pub proje: Proje,
    pub yol: PathBuf,
    pub dizin: PathBuf,
    pub degisme: Option<SystemTime>,
}

pub fn degisme_zamani(yol: &Path) -> Option<SystemTime> {
    std::fs::metadata(yol).and_then(|m| m.modified()).ok()
}

impl Calisma {
    pub fn ac(yol: &Path) -> Result<Calisma> {
        let yol = std::path::absolute(yol)?;
        let proje = Proje::oku(&yol)?;
        let dizin = yol.parent().context("proje klasörü yok")?.to_path_buf();
        let degisme = degisme_zamani(&yol);
        Ok(Calisma { proje, yol, dizin, degisme })
    }

    pub fn cozucu(&self) -> Cozucu {
        let dizin = self.dizin.clone();
        let mut p = Proje::bos("", 1, 1, 1.0);
        p.klasorler = self.proje.klasorler.clone();
        Arc::new(move |ad| p.bul(&dizin, ad))
    }

    pub fn ses_cozucu(&self) -> raven_ses::Cozucu {
        self.cozucu()
    }

    pub fn boyut(&self) -> [f32; 2] {
        [self.proje.genislik as f32, self.proje.yukseklik as f32]
    }

    /// `t` anını hedefe çizer; tıklama kutularını döndürür.
    pub fn ciz(&self, cizici: &mut Cizici, betikler: &mut Betikler, t: f64, hedef: &Hedef) -> Kare {
        let kare = degerlendir(&self.proje, t, betikler);
        let arka = renk(if self.proje.arka.is_empty() { "#000000" } else { &self.proje.arka });
        cizici.ciz(&kare.cizimler, self.boyut(), hedef, arka);
        kare
    }

    /// Birazdan görünecek resimleri arka planda hazırlatır.
    pub fn onceden(&self, cizici: &mut Cizici, betikler: &mut Betikler, t: f64) {
        let k = degerlendir(&self.proje, t, betikler);
        let mut adlar = Vec::new();
        for c in &k.cizimler {
            c.kaynaklar(&mut adlar);
        }
        cizici.onceden(adlar);
    }
}

/// Verilen genişlikte, projenin oranında, çift sayılı hedef boyutu.
pub fn hedef_boyutu(p: &Proje, genislik: u32) -> (u32, u32) {
    let w = genislik.clamp(16, 7680) & !1;
    let h = ((w as f64 * p.yukseklik as f64 / p.genislik.max(1) as f64).round() as u32).max(2) & !1;
    (w, h)
}

/// Penceresiz kare alma: komut satırı ve yapay zekâ kullanır. Çizici bir kez açılır.
pub struct Kareci {
    pub cizici: Cizici,
    pub betikler: Betikler,
    calisma: Option<Calisma>,
    hedef: Option<Hedef>,
}

impl Kareci {
    pub fn yeni() -> Result<Kareci> {
        Ok(Kareci { cizici: Cizici::basli()?, betikler: Betikler::yeni(true), calisma: None, hedef: None })
    }

    /// Projeyi açar (dosya değiştiyse yeniden okur).
    pub fn ac(&mut self, yol: &Path) -> Result<&Calisma> {
        let yol = std::path::absolute(yol)?;
        let ayni = self.calisma.as_ref().is_some_and(|c| c.yol == yol && c.degisme == degisme_zamani(&yol));
        if !ayni {
            let c = Calisma::ac(&yol)?;
            self.cizici.kaynak_ayarla(c.cozucu());
            self.betikler.proje_ayarla(&c.dizin);
            self.calisma = Some(c);
        }
        self.calisma.as_ref().context("proje yok")
    }

    /// (genişlik, yükseklik, RGBA)
    pub fn rgba(&mut self, yol: &Path, t: f64, genislik: u32) -> Result<(u32, u32, Vec<u8>)> {
        self.ac(yol)?;
        let c = self.calisma.as_ref().context("proje yok")?;
        let (w, h) = hedef_boyutu(&c.proje, genislik);
        if self.hedef.as_ref().is_none_or(|x| x.w != w || x.h != h) {
            self.hedef = Some(self.cizici.hedef(w, h));
        }
        let hedef = self.hedef.as_ref().context("hedef yok")?;
        c.ciz(&mut self.cizici, &mut self.betikler, t, hedef);
        let mut rgba = self.cizici.oku(hedef)?;
        for p in rgba.chunks_exact_mut(4) {
            p[3] = 255;
        }
        Ok((w, h, rgba))
    }

    /// `bas`-`son` arasından `adet` kare, köşelerinde saniyesiyle, tek resimde (dikeyde 6, yatayda 4 sütun).
    pub fn serit(&mut self, yol: &Path, bas: f64, son: f64, adet: usize, genislik: u32) -> Result<Vec<u8>> {
        self.ac(yol)?;
        let c = self.calisma.as_ref().context("proje yok")?;
        let sutun = if c.proje.yukseklik > c.proje.genislik { 6 } else { 4 }.min(adet);
        let (w, h) = hedef_boyutu(&c.proje, genislik / sutun as u32);
        let hedef = self.cizici.hedef(w, h);
        let satir = adet.div_ceil(sutun);
        let mut resim = image::RgbaImage::from_pixel(w * sutun as u32 + 4 * (sutun as u32 - 1), h * satir as u32 + 4 * (satir as u32 - 1), image::Rgba([255, 255, 255, 255]));
        let olcek = c.proje.genislik as f32 / w as f32;
        let arka = renk(if c.proje.arka.is_empty() { "#000000" } else { &c.proje.arka });
        for i in 0..adet {
            let t = (bas + (son - bas) * i as f64 / (adet - 1).max(1) as f64).min((c.proje.sure() - 1.0 / c.proje.fps).max(0.0));
            let mut kare = degerlendir(&c.proje, t, &mut self.betikler);
            // Saniye etiketi karenin üstüne çizilir.
            let boyut = 15.0 * olcek;
            kare.cizimler.push(Cizim::Dortgen { mat: Mat::BIRIM, boyut: [boyut * 4.6, boyut * 1.5], boya: Boya::Renk([0.0, 0.0, 0.0, 0.8]), opaklik: 1.0, karisim: Karisim::Normal, maske: None });
            kare.cizimler.push(Cizim::Yazi { mat: Mat::otele(boyut * 0.3, boyut * 0.35), metin: format!("{t:.1} sn"), font: "kalin".into(), boyut, boya: Boya::Renk([1.0, 0.75, 0.3, 1.0]), hiza: Hiza::Sol, opaklik: 1.0, karisim: Karisim::Normal });
            self.cizici.ciz(&kare.cizimler, c.boyut(), &hedef, arka);
            let mut rgba = self.cizici.oku(&hedef)?;
            rgba.chunks_exact_mut(4).for_each(|p| p[3] = 255);
            let kucuk = image::RgbaImage::from_raw(w, h, rgba).context("kare boyutu")?;
            image::imageops::replace(&mut resim, &kucuk, ((i % sutun) as u32 * (w + 4)) as i64, ((i / sutun) as u32 * (h + 4)) as i64);
        }
        let mut png = std::io::Cursor::new(Vec::new());
        resim.write_to(&mut png, image::ImageFormat::Png)?;
        Ok(png.into_inner())
    }

    pub fn png(&mut self, yol: &Path, t: f64, genislik: u32) -> Result<Vec<u8>> {
        let (w, h, rgba) = self.rgba(yol, t, genislik)?;
        let mut cikti = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_raw(w, h, rgba).context("kare boyutu")?.write_to(&mut cikti, image::ImageFormat::Png)?;
        Ok(cikti.into_inner())
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn kok_bul_en_yakin_kanallari_bulur() {
        let taban = std::env::temp_dir().join(format!("raven_kok_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&taban);
        let dis = taban.join("dis");
        let ic = dis.join("ic");
        let alt = ic.join("proje").join("derin");
        std::fs::create_dir_all(&alt).unwrap();
        std::fs::create_dir_all(dis.join("Raven Projeler")).unwrap();
        std::fs::create_dir_all(ic.join("Raven Projeler")).unwrap();

        assert_eq!(kok_bul(&alt), Some(ic), "en yakın Raven Projeler üst klasörü seçilmeli");
        assert_eq!(kok_bul(&dis.join("Raven Projeler")), Some(dis.clone()), "üst klasörde Raven Projeler varsa orası seçilmeli");
        let bos = taban.join("bos");
        std::fs::create_dir_all(&bos).unwrap();
        let _ = std::fs::remove_dir_all(&taban);
        assert_eq!(kok_bul(&bos), None);
    }
}
