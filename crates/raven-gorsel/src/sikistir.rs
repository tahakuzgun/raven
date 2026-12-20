//! PNG kayıpsız sıkıştırma (oxipng): seviye seçimi ve metadata temizleme.

use raven_dil::t;
use anyhow::{Context, Result};
use rayon::prelude::*;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct SikistirmaAyar {
    /// oxipng preset seviyesi: 0 (en hızlı) .. 6 (en küçük).
    pub seviye: u8,
    /// Renk profili, metin gibi yardımcı parçaları at.
    pub metadata_temizle: bool,
}

impl Default for SikistirmaAyar {
    fn default() -> Self {
        Self { seviye: 2, metadata_temizle: true }
    }
}

impl SikistirmaAyar {
    pub fn seviye(&self) -> u8 {
        self.seviye.min(6)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SikistirmaSonuc {
    pub kaynak: PathBuf,
    pub cikti: PathBuf,
    pub once: u64,
    pub sonra: u64,
    /// Yüzde kazanç; negatif olabilir.
    pub kazanc: f64,
}

/// Oxipng seçeneklerini kurar.
pub fn secenekler(ayar: &SikistirmaAyar) -> oxipng::Options {
    let mut secenek = oxipng::Options::from_preset(ayar.seviye());
    secenek.strip = if ayar.metadata_temizle { oxipng::StripChunks::All } else { oxipng::StripChunks::None };
    secenek
}

/// PNG baytlarını kayıpsız sıkıştırır.
pub fn sikistir_veri(veri: &[u8], ayar: &SikistirmaAyar) -> Result<Vec<u8>> {
    let secenek = secenekler(ayar);
    oxipng::optimize_from_memory(veri, &secenek).context(t!("could not compress PNG", "png sıkıştırılamadı"))
}

/// Tek PNG dosyasını sıkıştırıp `hedef`e yazar. Hedefler aynıysa üzerine yazar.
pub fn sikistir_dosya(kaynak: &Path, hedef: &Path, ayar: &SikistirmaAyar) -> Result<SikistirmaSonuc> {
    let veri = std::fs::read(kaynak).with_context(|| t!("{} could not be read", "{} okunamadı", kaynak.display()))?;
    let once = veri.len() as u64;
    let son = sikistir_veri(&veri, ayar)?;
    if let Some(ust) = hedef.parent() {
        if !ust.as_os_str().is_empty() {
            std::fs::create_dir_all(ust).with_context(|| t!("{} folder could not be opened", "{} klasörü açılamadı", ust.display()))?;
        }
    }
    std::fs::write(hedef, &son).with_context(|| t!("{} could not be written", "{} yazılamadı", hedef.display()))?;
    let sonra = son.len() as u64;
    let kazanc = if once > 0 { (1.0 - sonra as f64 / once as f64) * 100.0 } else { 0.0 };
    Ok(SikistirmaSonuc { kaynak: kaynak.to_path_buf(), cikti: hedef.to_path_buf(), once, sonra, kazanc })
}

/// Birden çok PNG'yi çekirdek sayısınca paralel sıkıştırır. Tek dosya hatası diğerlerini durdurmaz.
pub fn sikistir_toplu(
    dosyalar: &[PathBuf],
    hedef_yolu: &(dyn Fn(&Path) -> PathBuf + Sync),
    ayar: &SikistirmaAyar,
) -> Vec<Result<SikistirmaSonuc>> {
    dosyalar.par_iter().map(|yol| sikistir_dosya(yol, &hedef_yolu(yol), ayar)).collect()
}

#[cfg(test)]
mod testler {
    use super::*;
    use image::RgbaImage;

    #[test]
    fn seviye_sinirlanir() {
        assert_eq!(SikistirmaAyar { seviye: 99, metadata_temizle: true }.seviye(), 6);
        assert_eq!(SikistirmaAyar::default().seviye(), 2);
    }

    #[test]
    fn sikistirma_kayipsiz_ve_dosya_basina_ayni_pikseller() {
        let mut img = RgbaImage::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                let c = if (x / 8 + y / 8) % 2 == 0 { 255 } else { 0 };
                img.put_pixel(x, y, image::Rgba([c, 0, 255 - c, 255]));
            }
        }
        let d = std::env::temp_dir().join(format!("raven_gorsel_sik_test_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let girdi = d.join("a.png");
        let cikti = d.join("b.png");
        img.save(&girdi).unwrap();
        let ayar = SikistirmaAyar { seviye: 1, metadata_temizle: true };
        let sonuc = sikistir_dosya(&girdi, &cikti, &ayar).unwrap();
        assert_eq!(sonuc.once, std::fs::metadata(&girdi).unwrap().len());
        assert_eq!(sonuc.sonra, std::fs::metadata(&cikti).unwrap().len());
        let geri = image::open(&cikti).unwrap().to_rgba8();
        assert_eq!(geri.as_raw(), img.as_raw(), "kayıpsız olmalı");
        let _ = std::fs::remove_dir_all(&d);
    }
}
