//! Biçim dönüştürme (png/jpg/webp), kalite ve Lanczos ile yeniden boyutlandırma.

use raven_dil::t;
use crate::resim::{self, Bicim};
use anyhow::{Context, Result};
use rayon::prelude::*;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct DonusturAyar {
    pub bicim: Bicim,
    /// 1..100; JPG/WebP için kayıplı kalite (PNG'de yok sayılır).
    pub kalite: u8,
    /// En uzun kenar sınırı; verilirse büyük resim küçültülür, küçük resim büyütülmez.
    pub boyut: Option<u32>,
    /// Yüzdeyle ölçek (ör. 50.0).
    pub yuzde: Option<f32>,
}

impl Default for DonusturAyar {
    fn default() -> Self {
        Self { bicim: Bicim::Webp, kalite: 90, boyut: None, yuzde: None }
    }
}

impl DonusturAyar {
    /// Yeni boyutu hesaplar: önce yüzde, sonra en uzun kenar sınırı.
    pub fn hedef_boyut(&self, w: u32, h: u32) -> (u32, u32) {
        let (mut w, mut h) = match self.yuzde {
            Some(y) => resim::yuzdeyle(w, h, y),
            None => (w.max(1), h.max(1)),
        };
        if let Some(en) = self.boyut {
            (w, h) = resim::en_uzun_kenar(w, h, en);
        }
        (w, h)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DonusturSonuc {
    pub kaynak: PathBuf,
    pub cikti: PathBuf,
    pub bicim: Bicim,
    pub once_boyut: [u32; 2],
    pub sonra_boyut: [u32; 2],
    pub bayt: u64,
}

/// Tek resmi dönüştürüp `hedef`e yazar.
pub fn donustur_dosya(kaynak: &Path, hedef: &Path, ayar: &DonusturAyar) -> Result<DonusturSonuc> {
    let img = resim::oku_rgba(kaynak)?;
    let once_boyut = [img.width(), img.height()];
    let (nw, nh) = ayar.hedef_boyut(img.width(), img.height());
    let yeni = resim::boyutlandir(&img, nw, nh);
    resim::kaydet(&yeni, hedef, ayar.bicim, ayar.kalite)?;
    let bayt = std::fs::metadata(hedef).with_context(|| t!("{} could not be read", "{} okunamadı", hedef.display()))?.len();
    Ok(DonusturSonuc {
        kaynak: kaynak.to_path_buf(),
        cikti: hedef.to_path_buf(),
        bicim: ayar.bicim,
        once_boyut,
        sonra_boyut: [nw, nh],
        bayt,
    })
}

/// Birden çok resmi paralel dönüştürür.
pub fn donustur_toplu(
    dosyalar: &[PathBuf],
    hedef_yolu: &(dyn Fn(&Path) -> PathBuf + Sync),
    ayar: &DonusturAyar,
) -> Vec<Result<DonusturSonuc>> {
    dosyalar.par_iter().map(|yol| donustur_dosya(yol, &hedef_yolu(yol), ayar)).collect()
}

#[cfg(test)]
mod testler {
    use super::*;
    use image::RgbaImage;

    #[test]
    fn hedef_boyut_hesabi() {
        let a = DonusturAyar { boyut: Some(1024), ..Default::default() };
        assert_eq!(a.hedef_boyut(2048, 1024), (1024, 512));
        assert_eq!(a.hedef_boyut(500, 400), (500, 400));
        let b = DonusturAyar { yuzde: Some(50.0), boyut: Some(200), ..Default::default() };
        assert_eq!(b.hedef_boyut(800, 400), (200, 100));
    }

    fn ornek_png() -> (PathBuf, PathBuf, RgbaImage) {
        let d = std::env::temp_dir().join(format!("raven_gorsel_don_test_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut img = RgbaImage::new(200, 100);
        for y in 0..100 {
            for x in 0..200 {
                img.put_pixel(x, y, image::Rgba([(x % 256) as u8, (y % 256) as u8, 120, 255]));
            }
        }
        let girdi = d.join("g.png");
        img.save(&girdi).unwrap();
        (d, girdi, img)
    }

    #[test]
    fn webp_ve_jpg_donusumu() {
        let (d, girdi, _) = ornek_png();
        for bicim in [Bicim::Webp, Bicim::Jpg, Bicim::Png] {
            let hedef = d.join(format!("cikti.{}", bicim.uzanti()));
            let ayar = DonusturAyar { bicim, kalite: 85, boyut: Some(100), yuzde: None };
            let s = donustur_dosya(&girdi, &hedef, &ayar).unwrap();
            assert_eq!(s.sonra_boyut, [100, 50]);
            assert_eq!(s.bicim, bicim);
            assert!(hedef.exists());
            let geri = image::open(&hedef).unwrap();
            assert_eq!((geri.width(), geri.height()), (100, 50));
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
