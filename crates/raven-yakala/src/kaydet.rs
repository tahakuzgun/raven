//! Görüntüyü dosyaya (PNG, JPG, WEBP) ve panoya yazar.

use anyhow::{Context, Result, bail};
use std::time::Duration;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat, RgbaImage};
use std::borrow::Cow;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

/// Kaydetme biçimi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bicim {
    Png,
    Jpg,
    Webp,
}

impl Bicim {
    pub fn uzanti(self) -> &'static str {
        match self {
            Bicim::Png => "png",
            Bicim::Jpg => "jpg",
            Bicim::Webp => "webp",
        }
    }

    /// `png`, `jpg`, `jpeg` ya da `webp` metninden.
    pub fn adindan(ad: &str) -> Result<Self> {
        match ad.to_ascii_lowercase().as_str() {
            "png" => Ok(Bicim::Png),
            "jpg" | "jpeg" => Ok(Bicim::Jpg),
            "webp" => Ok(Bicim::Webp),
            _ => bail!("bilinmeyen biçim: {ad} (png, jpg, webp olmalı)"),
        }
    }

    /// Dosya uzantısından biçim. Tanınmazsa PNG.
    pub fn yoldan(yol: &Path) -> Self {
        yol.extension()
            .and_then(|u| u.to_str())
            .and_then(|u| Bicim::adindan(u).ok())
            .unwrap_or(Bicim::Png)
    }
}

/// Görüntüyü verilen biçimde `yol` dosyasına yazar. Üst klasörleri oluşturur.
pub fn dosyaya(img: &RgbaImage, bicim: Bicim, yol: &Path) -> Result<()> {
    if let Some(klasor) = yol.parent() {
        std::fs::create_dir_all(klasor)
            .with_context(|| format!("klasör oluşturulamadı: {}", klasor.display()))?;
    }
    match bicim {
        Bicim::Png => img.save_with_format(yol, ImageFormat::Png)?,
        Bicim::Webp => img.save_with_format(yol, ImageFormat::WebP)?,
        Bicim::Jpg => {
            // JPEG alfa kanalı taşımaz. Saydam piksel olmaz, RGB'ye çevrilir.
            let rgb = DynamicImage::ImageRgba8(img.clone()).to_rgb8();
            let dosya = BufWriter::new(File::create(yol)?);
            JpegEncoder::new_with_quality(dosya, 92).encode_image(&rgb)?;
        }
    }
    Ok(())
}

/// Panoyu birkaç kez dener. Pano başka bir programca kilitliyse (sık olur) kısa beklemeyle yeniden denenir.
fn panoya_dene(mut is: impl FnMut(&mut arboard::Clipboard) -> std::result::Result<(), arboard::Error>) -> Result<()> {
    let mut son = String::new();
    for _ in 0..10 {
        match arboard::Clipboard::new() {
            Ok(mut pano) => match is(&mut pano) {
                Ok(()) => return Ok(()),
                Err(e) => son = e.to_string(),
            },
            Err(e) => son = e.to_string(),
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    bail!("pano yazılamadı: {son}")
}

/// Resmi panoya resim olarak koyar.
pub fn panoya_resim(img: &RgbaImage) -> Result<()> {
    panoya_dene(|pano| {
        pano.set_image(arboard::ImageData {
            width: img.width() as usize,
            height: img.height() as usize,
            bytes: Cow::Borrowed(img.as_raw()),
        })
    })
}

/// Metni panoya koyar.
pub fn panoya_metin(metin: &str) -> Result<()> {
    panoya_dene(|pano| pano.set_text(metin.to_string()))
}

#[cfg(test)]
mod testler {
    use super::*;
    use image::Rgba;

    #[test]
    fn png_yazilir_ve_boyut_korunur() {
        let klasor = crate::gecici_klasor("kaydet");
        let img = RgbaImage::from_pixel(33, 17, Rgba([10, 20, 30, 255]));
        let yol = klasor.join("a.png");
        dosyaya(&img, Bicim::Png, &yol).unwrap();
        let geri = image::open(&yol).unwrap();
        assert_eq!((geri.width(), geri.height()), (33, 17));
    }

    #[test]
    fn jpg_ve_webp_yazilir() {
        let klasor = crate::gecici_klasor("kaydet-bicim");
        let img = RgbaImage::from_pixel(20, 20, Rgba([200, 100, 50, 255]));
        dosyaya(&img, Bicim::Jpg, &klasor.join("a.jpg")).unwrap();
        dosyaya(&img, Bicim::Webp, &klasor.join("a.webp")).unwrap();
        assert!(std::fs::metadata(klasor.join("a.jpg")).unwrap().len() > 0);
        assert!(std::fs::metadata(klasor.join("a.webp")).unwrap().len() > 0);
    }

    #[test]
    fn bicim_uzantidan_bulunur() {
        assert_eq!(Bicim::yoldan(Path::new("x.JPEG")), Bicim::Jpg);
        assert_eq!(Bicim::yoldan(Path::new("x.bin")), Bicim::Png);
        assert!(Bicim::adindan("bmp").is_err());
    }
}
