//! Resimden yazı okuma. Windows.Media.Ocr kullanılır (Windows'un kendi motoru, ek paket gerekmez).
//! Türkçe (tr-TR) ve İngilizce (en-US) dil paketleri kuruluysa ikisi de denenir, daha çok yazı
//! çıkaran sonuç alınır. Tek dil istenirse yalnız o kullanılır.

use anyhow::{Result, anyhow, bail};
use image::{ImageFormat, RgbaImage};
use std::io::Cursor;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapDecoder, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
use windows::core::HSTRING;

/// Kurulu olması gereken OCR dilleri.
pub const TURKCE: &str = "tr-TR";
pub const INGILIZCE: &str = "en-US";

/// Resmi Windows OCR'ın okuyacağı bitmap'e çevirir (PNG üzerinden, güvenli ve kısa yol).
fn bitmap_yap(img: &RgbaImage) -> Result<SoftwareBitmap> {
    let mut png = Vec::new();
    img.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)?;
    let akis = InMemoryRandomAccessStream::new()?;
    let yazici = DataWriter::CreateDataWriter(&akis)?;
    yazici.WriteBytes(&png)?;
    yazici.StoreAsync()?.join()?;
    yazici.FlushAsync()?.join()?;
    yazici.DetachStream()?;
    akis.Seek(0)?;
    let kod = BitmapDecoder::CreateAsync(&akis)?.join()?;
    let bitmap = kod.GetSoftwareBitmapAsync()?.join()?;
    if bitmap.BitmapPixelFormat()? == BitmapPixelFormat::Bgra8 {
        Ok(bitmap)
    } else {
        Ok(SoftwareBitmap::Convert(&bitmap, BitmapPixelFormat::Bgra8)?)
    }
}

/// Tek bir dille tanıma. Dil kurulu değilse hata.
fn tek_dil(bitmap: &SoftwareBitmap, dil: &str) -> Result<String> {
    let dil_nesnesi = Language::CreateLanguage(&HSTRING::from(dil))?;
    if !OcrEngine::IsLanguageSupported(&dil_nesnesi)? {
        bail!("OCR dil paketi kurulu değil: {dil}");
    }
    let motor = OcrEngine::TryCreateFromLanguage(&dil_nesnesi)?;
    let sonuc = motor.RecognizeAsync(bitmap)?.join()?;
    Ok(sonuc.Text()?.to_string())
}

/// Resimdeki yazı. `dil` `Some("tr-TR")` gibi verilirse yalnız o; `None` ise Türkçe ve İngilizce denenir.
pub fn yazi_oku(img: &RgbaImage, dil: Option<&str>) -> Result<String> {
    let bitmap = bitmap_yap(img)?;
    if let Some(d) = dil {
        return tek_dil(&bitmap, d);
    }
    let tr = tek_dil(&bitmap, TURKCE);
    let en = tek_dil(&bitmap, INGILIZCE);
    match (tr, en) {
        (Ok(a), Ok(b)) => Ok(if b.chars().filter(|c| c.is_alphanumeric()).count()
            > a.chars().filter(|c| c.is_alphanumeric()).count()
        {
            b
        } else {
            a
        }),
        (Ok(a), Err(_)) => Ok(a),
        (Err(_), Ok(b)) => Ok(b),
        (Err(e), Err(_)) => Err(anyhow!("OCR kullanılamadı (Windows dil paketi kurulu mu?): {e:#}")),
    }
}

/// Dosyadan resim okuyup yazıyı çıkarır.
pub fn dosyadan_oku(yol: &std::path::Path, dil: Option<&str>) -> Result<String> {
    let img = image::open(yol)?.to_rgba8();
    yazi_oku(&img, dil)
}
