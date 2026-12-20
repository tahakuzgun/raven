//! Panelin dalga biçimi görüntüsünün aynı hesap ve renklerle PNG çıktısı (Opus bakacak).
//! Egui paneli de bu önbellekten ve aynı renklerden çizer; burada pencere olmadan resim üretilir.

use raven_dil::tf;
use crate::dalga::TepeOnbellek;
use crate::tema;
use anyhow::Result;
use image::{Rgba, RgbaImage};
use std::path::Path;

#[derive(Clone, Debug)]
pub struct Gorunum {
    pub bas_sn: f64,
    pub son_sn: f64,
    pub secim: Option<(f64, f64)>,
    pub imlec: Option<f64>,
}

impl Gorunum {
    pub fn tam(onb: &TepeOnbellek) -> Gorunum {
        Gorunum { bas_sn: 0.0, son_sn: onb.sure.max(0.001), secim: None, imlec: None }
    }
}

fn rgba(c: tema::Renk) -> Rgba<u8> {
    Rgba([c.r(), c.g(), c.b(), 255])
}

fn piksel_koy(img: &mut RgbaImage, x: i64, y: i64, c: Rgba<u8>) {
    if x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height() {
        img.put_pixel(x as u32, y as u32, c);
    }
}

fn dikdortgen(img: &mut RgbaImage, x0: i64, y0: i64, x1: i64, y1: i64, c: Rgba<u8>) {
    let (xa, xb) = (x0.min(x1), x0.max(x1));
    let (ya, yb) = (y0.min(y1), y0.max(y1));
    for y in ya..=yb {
        for x in xa..=xb {
            piksel_koy(img, x, y, c);
        }
    }
}

/// Çizgi (Bresenham).
fn cizgi(img: &mut RgbaImage, x0: i64, y0: i64, x1: i64, y1: i64, c: Rgba<u8>) {
    let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
    let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
    let (mut x, mut y, mut hata) = (x0, y0, dx + dy);
    loop {
        piksel_koy(img, x, y, c);
        if x == x1 && y == y1 {
            break;
        }
        let e2 = 2 * hata;
        if e2 >= dy {
            hata += dy;
            x += sx;
        }
        if e2 <= dx {
            hata += dx;
            y += sy;
        }
    }
}

/// Görünen süreye ve genişliğe göre cetvel çentik aralığı (saniye); panel ve PNG aynı aralığı kullanır.
pub fn cetvel_araligi(gorunen: f64, en_px: f64) -> f64 {
    let adimlar = [0.001, 0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0];
    let hedef = gorunen / ((en_px / 70.0).max(2.0));
    adimlar.iter().copied().find(|a| *a >= hedef).unwrap_or(600.0)
}

/// Panel gorunumundeki dalga bicimini PNG olarak uretir.
pub fn dalga_png(onb: &TepeOnbellek, gorunum: &Gorunum, genislik: u32, yukseklik: u32) -> RgbaImage {
    let genislik = genislik.max(64);
    let yukseklik = yukseklik.max(64);
    let mut img = RgbaImage::from_pixel(genislik, yukseklik, rgba(tema::ZEMIN));
    let kenar = 10i64;
    let cetvel_y = 26i64;
    let (x0, x1) = (kenar, genislik as i64 - kenar);
    let (y0, y1) = (cetvel_y, yukseklik as i64 - kenar);
    // Dalga kutusu.
    dikdortgen(&mut img, x0, y0, x1, y1, rgba(tema::KART));
    for x in x0..=x1 {
        piksel_koy(&mut img, x, y0, rgba(tema::CIZGI));
        piksel_koy(&mut img, x, y1, rgba(tema::CIZGI));
    }
    for y in y0..=y1 {
        piksel_koy(&mut img, x0, y, rgba(tema::CIZGI));
        piksel_koy(&mut img, x1, y, rgba(tema::CIZGI));
    }
    let bas = gorunum.bas_sn.clamp(0.0, onb.sure);
    let son = gorunum.son_sn.clamp(0.0, onb.sure);
    let gorunen = (son - bas).max(1e-6);
    let en_ic = (x1 - x0 - 1).max(1) as usize;
    // Seçim arka planı.
    if let Some((sa, sb)) = gorunum.secim {
        let t0 = ((sa - bas) / gorunen).clamp(0.0, 1.0);
        let t1 = ((sb - bas) / gorunen).clamp(0.0, 1.0);
        let px0 = x0 + 1 + (t0 * en_ic as f64) as i64;
        let px1 = x0 + 1 + (t1 * en_ic as f64) as i64;
        let secim_renk = Rgba([
            (tema::KART.r() as f32 + (tema::MOR.r() as f32 - tema::KART.r() as f32) * 0.28) as u8,
            (tema::KART.g() as f32 + (tema::MOR.g() as f32 - tema::KART.g() as f32) * 0.28) as u8,
            (tema::KART.b() as f32 + (tema::MOR.b() as f32 - tema::KART.b() as f32) * 0.28) as u8,
            255,
        ]);
        if px1 > px0 {
            dikdortgen(&mut img, px0, y0 + 1, px1, y1 - 1, secim_renk);
        }
        cizgi(&mut img, px0, y0 + 1, px0, y1 - 1, rgba(tema::MOR));
        cizgi(&mut img, px1, y0 + 1, px1, y1 - 1, rgba(tema::MOR));
    }
    // Orta çizgi.
    let orta = (y0 + y1) / 2;
    for x in x0 + 1..x1 {
        if x % 4 != 0 {
            piksel_koy(&mut img, x, orta, rgba(tema::CIZGI));
        }
    }
    // Dalga sütunları.
    let sutunlar = onb.tepe(bas, son, en_ic);
    let yari = ((y1 - y0 - 8) / 2).max(1) as f32;
    let dalga_rengi = rgba(tema::CAM);
    for (i, (mn, mx)) in sutunlar.iter().enumerate() {
        let x = x0 + 1 + i as i64;
        let ust = orta - (mx.clamp(-1.0, 1.0) * yari).round() as i64;
        let alt = orta - (mn.clamp(-1.0, 1.0) * yari).round() as i64;
        dikdortgen(&mut img, x, ust, x, alt, dalga_rengi);
    }
    // Cetvel çentikleri (metinsiz): görünen süreye göre güzel aralık.
    let adim = cetvel_araligi(gorunen, en_ic as f64);
    let ilk = (bas / adim).ceil() * adim;
    let mut t = ilk;
    while t <= son + 1e-9 {
        let px = x0 + 1 + (((t - bas) / gorunen) * en_ic as f64) as i64;
        cizgi(&mut img, px, y0 - 6, px, y0 - 1, rgba(tema::SONUK));
        t += adim;
    }
    // Oynatma imleci.
    if let Some(im) = gorunum.imlec {
        if im >= bas && im <= son {
            let px = x0 + 1 + (((im - bas) / gorunen) * en_ic as f64) as i64;
            cizgi(&mut img, px, y0, px, y1, rgba(tema::YAZI));
            for d in 0..5i64 {
                piksel_koy(&mut img, px - d, y0 + d, rgba(tema::YAZI));
                piksel_koy(&mut img, px + d, y0 + d, rgba(tema::YAZI));
            }
        }
    }
    img
}

/// PNG dosyasına yazar.
pub fn png_yaz(onb: &TepeOnbellek, gorunum: &Gorunum, genislik: u32, yukseklik: u32, yol: &Path) -> Result<()> {
    if let Some(d) = yol.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(d)?;
    }
    let img = dalga_png(onb, gorunum, genislik, yukseklik);
    img.save(yol).map_err(|e| anyhow::anyhow!(tf!("could not write PNG: {e}", "PNG yazılamadı: {e}")))?;
    Ok(())
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn png_dalga_cizimi_bos_olmayan_gorsel_verir() {
        let tepe = vec![[-0.5f32, 0.5f32]; 1000];
        let onb = TepeOnbellek::hazir(tepe, 1000, 1.0);
        let g = Gorunum { bas_sn: 0.0, son_sn: 1.0, secim: Some((0.2, 0.4)), imlec: Some(0.8) };
        let img = dalga_png(&onb, &g, 800, 240);
        assert_eq!(img.dimensions(), (800, 240));
        // Dalga rengi (CAM) en azından bir yerde olmalı.
        let cam = rgba(tema::CAM);
        assert!(img.pixels().any(|p| *p == cam));
        // Seçim rengi KART'tan farklı bir yerde olmalı: köşe zemini ZEMIN.
        assert_eq!(*img.get_pixel(0, 0), rgba(tema::ZEMIN));
    }
}
