//! Tek resim önizlemesi: seçili işlem o resme arka planda uygulanır, sonuç eskisiyle karşılaştırılır.
//! Boyutlar gerçek dosyadan okunur; görsel kayıp tahmin edilmez, iki resim piksel piksel karşılaştırılıp
//! PSNR olarak ölçülür (desibel: yüksek = fark az).

use raven_dil::{t, tf};
use crate::isler::{self, IsAyar};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

pub struct OnizSonuc {
    pub once: egui::ColorImage,
    pub sonra: egui::ColorImage,
    pub once_boyut: u64,
    pub sonra_boyut: u64,
    pub once_wh: (u32, u32),
    pub sonra_wh: (u32, u32),
    pub once_bicim: String,
    pub sonra_bicim: String,
    /// İki resim aynı boyuttaysa ölçülen PSNR (dB); `f64::INFINITY` birebir aynı demek.
    pub psnr: Option<f64>,
    pub cikti_sayisi: usize,
    pub kesik: bool,
}

pub enum Durum {
    Bekliyor(Receiver<Result<OnizSonuc, String>>),
    Hazir {
        sonuc: OnizSonuc,
        once: egui::TextureHandle,
        sonra: egui::TextureHandle,
    },
    Hata(String),
}

pub struct Onizleme {
    pub yol: PathBuf,
    pub anahtar: String,
    pub durum: Durum,
}

const GOSTER_EN: u32 = 4096;

fn yukle(yol: &Path) -> Option<image::DynamicImage> {
    image::ImageReader::open(yol).ok()?.with_guessed_format().ok()?.decode().ok()
}

fn renkli(img: &image::DynamicImage) -> egui::ColorImage {
    let k = if img.width().max(img.height()) > GOSTER_EN { img.thumbnail(GOSTER_EN, GOSTER_EN) } else { img.clone() };
    let r = k.to_rgba8();
    egui::ColorImage::from_rgba_unmultiplied([r.width() as usize, r.height() as usize], r.as_raw())
}

fn bicim_adi(yol: &Path) -> String {
    yol.extension().and_then(|e| e.to_str()).unwrap_or("?").to_uppercase()
}

/// RGB PSNR (alfa sıfır olan pikseller atlanır). Boyutlar farklıysa `None`.
pub fn psnr(a: &image::RgbaImage, b: &image::RgbaImage) -> Option<f64> {
    if a.dimensions() != b.dimensions() {
        return None;
    }
    let mut toplam = 0.0f64;
    let mut n = 0u64;
    for (p, q) in a.pixels().zip(b.pixels()) {
        if p[3] == 0 && q[3] == 0 {
            continue;
        }
        for k in 0..3 {
            let d = p[k] as f64 - q[k] as f64;
            toplam += d * d;
        }
        n += 3;
    }
    if n == 0 {
        return None;
    }
    let mse = toplam / n as f64;
    Some(if mse <= 1e-12 { f64::INFINITY } else { 10.0 * (255.0 * 255.0 / mse).log10() })
}

/// PSNR'ı gündelik dile çevirir.
pub fn kayip_yazi(psnr: Option<f64>) -> (String, bool) {
    match psnr {
        Some(p) if p.is_infinite() => (t!("No loss: pixel for pixel identical", "Kayıp yok: piksel piksel aynı").into(), true),
        Some(p) if p >= 45.0 => (tf!("Invisible to the eye ({p:.0} dB)", "Göze görünmez ({p:.0} dB)"), true),
        Some(p) if p >= 38.0 => (tf!("Very little, hard to notice even up close ({p:.0} dB)", "Çok az, yakından bakınca zor fark edilir ({p:.0} dB)"), true),
        Some(p) if p >= 32.0 => (tf!("Little, noticeable on close inspection ({p:.0} dB)", "Az, dikkatli bakınca fark edilir ({p:.0} dB)"), false),
        Some(p) => (format!("Belirgin bozulma ({p:.0} dB)"), false),
        None => (t!("Could not measure (size or transparency changed)", "Ölçülemedi (boyut ya da saydamlık değişti)").into(), true),
    }
}

/// Önizlemeyi arka planda başlatır.
pub fn baslat(yol: PathBuf, mut ayar: IsAyar, ctx: egui::Context) -> Receiver<Result<OnizSonuc, String>> {
    let (g, al) = channel();
    std::thread::spawn(move || {
        let sonuc = (|| -> Result<OnizSonuc, String> {
            let gecici = std::env::temp_dir().join("raven_onizleme").join(format!("{:x}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
            std::fs::create_dir_all(&gecici).map_err(|e| e.to_string())?;
            ayar.dosyalar = vec![yol.clone()];
            ayar.cikti_klasor = gecici.clone();
            let an = isler::bitmesini_bekle(&isler::basla(ayar));
            if let Some(h) = an.hata {
                return Err(h);
            }
            let ciktilar: Vec<_> = an.sonuclar.iter().filter(|s| s.cikti.is_some()).collect();
            if let Some(h) = an.sonuclar.iter().find_map(|s| s.hata.clone()) {
                return Err(h);
            }
            let ilk = ciktilar.first().ok_or(t!("the operation produced no output", "işlem çıktı üretmedi"))?;
            let cikti = ilk.cikti.clone().unwrap_or_default();
            let a = yukle(&yol).ok_or(t!("could not open the original image", "asıl resim açılamadı"))?;
            let b = yukle(&cikti).ok_or(t!("could not open the result image", "sonuç resmi açılamadı"))?;
            let p = psnr(&a.to_rgba8(), &b.to_rgba8());
            let s = OnizSonuc {
                once: renkli(&a),
                sonra: renkli(&b),
                once_boyut: std::fs::metadata(&yol).map(|m| m.len()).unwrap_or(0),
                sonra_boyut: std::fs::metadata(&cikti).map(|m| m.len()).unwrap_or(0),
                once_wh: (a.width(), a.height()),
                sonra_wh: (b.width(), b.height()),
                once_bicim: bicim_adi(&yol),
                sonra_bicim: bicim_adi(&cikti),
                psnr: p,
                cikti_sayisi: ciktilar.len(),
                kesik: an.sonuclar.iter().any(|s| s.kesik),
            };
            let _ = std::fs::remove_dir_all(&gecici);
            Ok(s)
        })();
        let _ = g.send(sonuc);
        ctx.request_repaint();
    });
    al
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn psnr_olcer() {
        let a = image::RgbaImage::from_pixel(4, 4, image::Rgba([100, 100, 100, 255]));
        assert!(psnr(&a, &a).unwrap().is_infinite());
        let mut b = a.clone();
        b.put_pixel(0, 0, image::Rgba([110, 100, 100, 255]));
        let p = psnr(&a, &b).unwrap();
        assert!(p > 30.0 && p < 60.0);
        let c = image::RgbaImage::new(2, 2);
        assert!(psnr(&a, &c).is_none());
        assert!(kayip_yazi(Some(f64::INFINITY)).0.contains("No loss"));
        assert!(!kayip_yazi(Some(25.0)).1);
    }
}
