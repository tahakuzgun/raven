//! Resim okuma, biçim dönüştürme ve Lanczos yeniden boyutlandırma ortak parçaları.

use raven_dil::{t, tf};
use anyhow::{Context, Result, bail};
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, RgbaImage};
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::str::FromStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    pub fn ad(self) -> &'static str {
        match self {
            Bicim::Png => "PNG",
            Bicim::Jpg => "JPG",
            Bicim::Webp => "WebP",
        }
    }
    pub fn from_yol(yol: &Path) -> Option<Bicim> {
        match yol.extension().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("png") => Some(Bicim::Png),
            Some("jpg" | "jpeg") => Some(Bicim::Jpg),
            Some("webp") => Some(Bicim::Webp),
            _ => None,
        }
    }
}

impl FromStr for Bicim {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "png" => Ok(Bicim::Png),
            "jpg" | "jpeg" => Ok(Bicim::Jpg),
            "webp" => Ok(Bicim::Webp),
            x => bail!(tf!("unknown format: {x} (png, jpg, webp)", "bilinmeyen biçim: {x} (png, jpg, webp)")),
        }
    }
}

/// Yol bir resim dosyası mı (uzantıya bakarak).
pub fn resim_mi(yol: &Path) -> bool {
    Bicim::from_yol(yol).is_some()
}

/// Verilen dosya ve klasörlerden resim yollarını toplar. Klasörün içindekiler sıralıdır.
pub fn yollari_topla(girdiler: &[String]) -> Result<Vec<PathBuf>> {
    if girdiler.is_empty() {
        bail!(t!("give a file or folder", "dosya ya da klasör ver"));
    }
    let mut yollar = Vec::new();
    for g in girdiler {
        let p = PathBuf::from(g);
        if p.is_dir() {
            let mut yerliler: Vec<PathBuf> = std::fs::read_dir(&p)
                .with_context(|| t!("{} folder could not be read", "{} klasörü okunamadı", p.display()))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|y| y.is_file() && resim_mi(y))
                .collect();
            yerliler.sort();
            yollar.extend(yerliler);
        } else if p.is_file() {
            yollar.push(p);
        } else {
            bail!("yol yok: {}", p.display());
        }
    }
    Ok(yollar)
}

pub fn oku_rgba(yol: &Path) -> Result<RgbaImage> {
    let img = image::open(yol).with_context(|| t!("{} could not be opened as an image", "{} resim olarak açılamadı", yol.display()))?;
    Ok(img.to_rgba8())
}

/// En uzun kenar `en_fazla` pikseli geçmeyecek şekilde küçültür; küçük resmi büyütmez.
pub fn en_uzun_kenar(w: u32, h: u32, en_fazla: u32) -> (u32, u32) {
    let en_fazla = en_fazla.max(1);
    let buyuk = w.max(h).max(1);
    if buyuk <= en_fazla {
        return (w.max(1), h.max(1));
    }
    let k = en_fazla as f64 / buyuk as f64;
    (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1))
}

/// En uzun kenar hedefe eşit olacak şekilde ölçekler (büyütür ya da küçültür).
pub fn en_uzun_kenara(w: u32, h: u32, hedef: u32) -> (u32, u32) {
    let hedef = hedef.max(1);
    let buyuk = w.max(h).max(1);
    let k = hedef as f64 / buyuk as f64;
    (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1))
}

/// Yüzdeyle boyut; en az 1 piksel.
pub fn yuzdeyle(w: u32, h: u32, yuzde: f32) -> (u32, u32) {
    let k = yuzde.max(0.0) as f64 / 100.0;
    (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1))
}

/// Lanczos3 ile yeniden boyutlandırır; boyut aynıysa kopya döner.
pub fn boyutlandir(img: &RgbaImage, en: u32, boy: u32) -> RgbaImage {
    let en = en.max(1);
    let boy = boy.max(1);
    if img.width() == en && img.height() == boy {
        return img.clone();
    }
    image::imageops::resize(img, en, boy, FilterType::Lanczos3)
}

/// Saydamlığı beyaz zemine yayar (JPG için).
pub fn beyaza_bas(img: &RgbaImage) -> image::RgbImage {
    let mut cikti = image::RgbImage::new(img.width(), img.height());
    for (x, y, p) in img.enumerate_pixels() {
        let a = p[3] as u32;
        let karis = |c: u8| ((c as u32 * a + 255 * (255 - a)) / 255) as u8;
        cikti.put_pixel(x, y, image::Rgb([karis(p[0]), karis(p[1]), karis(p[2])]));
    }
    cikti
}

/// Resmi verilen biçimde kaydeder. JPG'de saydamlık beyaza basılır.
pub fn kaydet(img: &RgbaImage, yol: &Path, bicim: Bicim, kalite: u8) -> Result<()> {
    if let Some(ust) = yol.parent() {
        if !ust.as_os_str().is_empty() {
            std::fs::create_dir_all(ust).with_context(|| t!("{} folder could not be opened", "{} klasörü açılamadı", ust.display()))?;
        }
    }
    let dosya = File::create(yol).with_context(|| t!("{} could not be written", "{} yazılamadı", yol.display()))?;
    let mut yazici = BufWriter::new(dosya);
    let sonuc: Result<()> = match bicim {
        Bicim::Png => DynamicImage::ImageRgba8(img.clone()).write_to(&mut yazici, ImageFormat::Png).map_err(Into::into),
        Bicim::Jpg => {
            let rgb = beyaza_bas(img);
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut yazici, kalite.clamp(1, 100));
            enc.encode_image(&DynamicImage::ImageRgb8(rgb)).map_err(Into::into)
        }
        Bicim::Webp => {
            let mut enc = image_webp::WebPEncoder::new(&mut yazici);
            let mut params = image_webp::EncoderParams::default();
            params.use_lossy = true;
            params.lossy_quality = kalite.clamp(1, 100);
            enc.set_params(params);
            enc.encode(img.as_raw(), img.width(), img.height(), image_webp::ColorType::Rgba8).map_err(|e| anyhow::anyhow!(e))
        }
    };
    sonuc.with_context(|| format!("{} kaydedilemedi", yol.display()))?;
    Ok(())
}

/// PNG baytlarını dosyaya yazar.
pub fn png_yaz(yol: &Path, img: &RgbaImage) -> Result<()> {
    kaydet(img, yol, Bicim::Png, 100)
}

/// Alfa değeri `esik`ten büyük piksellerin sınır kutusu [x0, y0, x1, y1] (x1/y1 hariç).
/// Boş resimde `None`.
pub fn kutu_alpha(img: &RgbaImage, esik: u8) -> Option<[u32; 4]> {
    let (mut minx, mut miny, mut maxx, mut maxy) = (u32::MAX, u32::MAX, 0u32, 0u32);
    let mut var = false;
    for (x, y, p) in img.enumerate_pixels() {
        if p[3] > esik {
            var = true;
            minx = minx.min(x);
            miny = miny.min(y);
            maxx = maxx.max(x);
            maxy = maxy.max(y);
        }
    }
    if !var {
        return None;
    }
    Some([minx, miny, maxx + 1, maxy + 1])
}

/// Sınır kutusu [x0, y0, x1, y1] (hariç) içindeki bölümü kopyalar.
pub fn kirp(img: &RgbaImage, kutu: [u32; 4]) -> RgbaImage {
    let x0 = kutu[0].min(img.width());
    let y0 = kutu[1].min(img.height());
    let x1 = kutu[2].clamp(x0, img.width());
    let y1 = kutu[3].clamp(y0, img.height());
    let mut cikti = RgbaImage::new(x1.saturating_sub(x0).max(1), y1.saturating_sub(y0).max(1));
    for y in y0..y1 {
        for x in x0..x1 {
            cikti.put_pixel(x - x0, y - y0, *img.get_pixel(x, y));
        }
    }
    cikti
}

/// Bir çıktı yolunu, girdiyle çakışıyorsa `_yeni` ekleyerek ayırır.
pub fn cakismayan_yol(hedef: PathBuf, girdi: &Path) -> PathBuf {
    if hedef == girdi {
        let stem = hedef.file_stem().and_then(|s| s.to_str()).unwrap_or("resim");
        let uz = hedef.extension().and_then(|s| s.to_str()).unwrap_or("png");
        let ad = format!("{stem}_yeni.{uz}");
        hedef.with_file_name(ad)
    } else {
        hedef
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn boyut_hesaplari() {
        assert_eq!(en_uzun_kenar(2000, 1000, 1024), (1024, 512));
        assert_eq!(en_uzun_kenar(500, 400, 1024), (500, 400));
        assert_eq!(en_uzun_kenara(1000, 500, 1024), (1024, 512));
        assert_eq!(yuzdeyle(1000, 500, 50.0), (500, 250));
        assert_eq!(yuzdeyle(3, 3, 10.0), (1, 1));
    }

    #[test]
    fn bicim_ayristirma() {
        assert_eq!("WEBP".parse::<Bicim>().unwrap(), Bicim::Webp);
        assert_eq!("jpeg".parse::<Bicim>().unwrap(), Bicim::Jpg);
        assert!("gif".parse::<Bicim>().is_err());
        assert_eq!(Bicim::from_yol(Path::new("a.JPEG")), Some(Bicim::Jpg));
    }

    #[test]
    fn beyaza_basma() {
        let mut img = RgbaImage::new(2, 1);
        img.put_pixel(0, 0, image::Rgba([0, 0, 0, 0]));
        img.put_pixel(1, 0, image::Rgba([100, 100, 100, 255]));
        let rgb = beyaza_bas(&img);
        assert_eq!(rgb.get_pixel(0, 0).0, [255, 255, 255]);
        assert_eq!(rgb.get_pixel(1, 0).0, [100, 100, 100]);
    }
}
