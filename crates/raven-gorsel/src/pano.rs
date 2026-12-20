//! Denetim panosu: seçilen resimleri gri-yeşil zeminli tek resimde ızgaraya dizer.

use raven_dil::t;
use crate::resim;
use anyhow::{Result, bail};
use image::Rgba;

/// Resimleri `sut` sütunlu ızgarada `hucre` karelik hücrelere sığdırıp `cikti`ya PNG yazar.
/// Dönüş: pano boyutu [en, boy].
pub fn pano_yap(parcalar: &[std::path::PathBuf], cikti: &std::path::Path, sut: usize, hucre: u32, zemin: [u8; 3]) -> Result<[u32; 2]> {
    if parcalar.is_empty() {
        bail!(t!("give an image for the clipboard", "pano için resim ver"));
    }
    let sut = sut.max(1) as u32;
    let hucre = hucre.max(32);
    let bosluk = (hucre / 12).max(4);
    let satir = (parcalar.len() as u32).div_ceil(sut);
    let w = sut * hucre + (sut + 1) * bosluk;
    let h = satir * hucre + (satir + 1) * bosluk;
    let mut tuval = image::RgbaImage::from_pixel(w, h, Rgba([zemin[0], zemin[1], zemin[2], 255]));
    let ic = hucre.saturating_sub(2 * bosluk).max(8);
    for (i, yol) in parcalar.iter().enumerate() {
        let img = resim::oku_rgba(yol)?;
        let (iw, ih) = (img.width().max(1), img.height().max(1));
        let k = (ic as f64 / iw as f64).min(ic as f64 / ih as f64);
        let nw = ((iw as f64 * k).round() as u32).max(1);
        let nh = ((ih as f64 * k).round() as u32).max(1);
        let kucuk = resim::boyutlandir(&img, nw, nh);
        let sx = i as u32 % sut;
        let sy = i as u32 / sut;
        let x0 = bosluk + sx * (hucre + bosluk) + (hucre - nw) / 2;
        let y0 = bosluk + sy * (hucre + bosluk) + (hucre - nh) / 2;
        for (x, y, p) in kucuk.enumerate_pixels() {
            let a = p[3] as u32;
            if a == 0 {
                continue;
            }
            let q = tuval.get_pixel_mut(x0 + x, y0 + y);
            let karis = |c: u8, z: u8| ((c as u32 * a + z as u32 * (255 - a)) / 255) as u8;
            *q = Rgba([karis(p[0], q[0]), karis(p[1], q[1]), karis(p[2], q[2]), 255]);
        }
    }
    resim::png_yaz(cikti, &tuval)?;
    Ok([w, h])
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn pano_boyutu_ve_zemin_rengi() {
        let d = std::env::temp_dir().join(format!("raven_gorsel_pano_test_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let a = d.join("a.png");
        let b = d.join("b.png");
        image::RgbaImage::from_pixel(20, 10, Rgba([255, 0, 0, 255])).save(&a).unwrap();
        image::RgbaImage::from_pixel(10, 20, Rgba([0, 0, 255, 255])).save(&b).unwrap();
        let hedef = d.join("pano.png");
        let boyut = pano_yap(&[a, b], &hedef, 2, 100, [96, 110, 96]).unwrap();
        assert_eq!(boyut, [2 * 100 + 3 * 8, 100 + 2 * 8]);
        let pano = image::open(&hedef).unwrap().to_rgba8();
        assert_eq!(pano.get_pixel(0, 0).0, [96, 110, 96, 255]);
        // İlk hücrenin ortası kırmızı olmalı.
        assert_eq!(pano.get_pixel(8 + 50, 8 + 50).0, [255, 0, 0, 255]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
