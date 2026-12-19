//! `kur` için yerleşik rozet çizici: skor şeridi, etiket, damga, büyük skor, alt geçiş.
//! Biçim eski videoların `kp_rozet.py` çıktısıyla aynı: PaytoneOne, süper örnekleme, yuvarlak köşe,
//! dış çizgi ve gölge. Her maça özel Python betiği yerine Raven içinde çizilir.

use anyhow::{Context, Result, anyhow};
use fontdue::Font;
use std::path::Path;

const S: u32 = 2;
const C: [u8; 3] = [27, 34, 56];
const KREM: [u8; 3] = [244, 233, 216];

/// Kayıt sırası: dosya yolu, genişlik ve yükseklik döner.
pub type Olcu = [u32; 2];

pub fn font_oku(yol: &Path) -> Result<Font> {
    let bytes = std::fs::read(yol).with_context(|| format!("font okunamadı: {}", yol.display()))?;
    Font::from_bytes(bytes, fontdue::FontSettings::default()).map_err(|e| anyhow!("font açılamadı ({}): {e}", yol.display()))
}

pub fn yazi_en(font: &Font, metin: &str, px: f32) -> f32 {
    let mut x = 0.0f32;
    let mut once = None;
    for c in metin.chars() {
        if let Some(o) = once {
            x += font.horizontal_kern(o, c, px).unwrap_or(0.0);
        }
        x += font.metrics(c, px).advance_width;
        once = Some(c);
    }
    x
}

pub fn renk_coz(s: &str) -> [u8; 3] {
    let h = s.trim().trim_start_matches('#');
    let b = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    if h.len() >= 6 { [b(0), b(2), b(4)] } else { [0, 0, 0] }
}

#[derive(Clone)]
struct Tuval {
    w: u32,
    h: u32,
    p: Vec<u8>,
}

impl Tuval {
    fn yeni(w: f64, h: f64) -> Tuval {
        let w = (w * f64::from(S)).max(1.0) as u32;
        let h = (h * f64::from(S)).max(1.0) as u32;
        Tuval { w, h, p: vec![0; (w * h * 4) as usize] }
    }

    fn karistir(&mut self, x: i64, y: i64, kaynak: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            return;
        }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        let sa = f32::from(kaynak[3]) / 255.0;
        if sa <= 0.0 {
            return;
        }
        if sa >= 1.0 && self.p[i + 3] == 0 {
            self.p[i..i + 4].copy_from_slice(&kaynak);
            return;
        }
        let da = f32::from(self.p[i + 3]) / 255.0;
        let oa = sa + da * (1.0 - sa);
        if oa <= 0.0 {
            return;
        }
        for k in 0..3 {
            let v = (f32::from(kaynak[k]) * sa + f32::from(self.p[i + k]) * da * (1.0 - sa)) / oa;
            self.p[i + k] = v.round().clamp(0.0, 255.0) as u8;
        }
        self.p[i + 3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    fn kopya(&mut self, kaynak: &Tuval, x0: i64, y0: i64, icinde: impl Fn(f64, f64) -> bool) {
        for y in 0..kaynak.h as i64 {
            for x in 0..kaynak.w as i64 {
                let lx = (x as f64 + 0.5) / f64::from(S);
                let ly = (y as f64 + 0.5) / f64::from(S);
                if !icinde(lx, ly) {
                    continue;
                }
                let i = ((y as u32 * kaynak.w + x as u32) * 4) as usize;
                self.karistir(x0 * i64::from(S) + x, y0 * i64::from(S) + y, [kaynak.p[i], kaynak.p[i + 1], kaynak.p[i + 2], kaynak.p[i + 3]]);
            }
        }
    }

    fn kaydet(mut self, hedef: &Path) -> Result<Olcu> {
        let tw = (self.w / S).max(1);
        let th = (self.h / S).max(1);
        if tw != self.w || th != self.h {
            let img = image::RgbaImage::from_raw(self.w, self.h, std::mem::take(&mut self.p)).context("tuval boyutu")?;
            let kucuk = image::imageops::resize(&img, tw, th, image::imageops::FilterType::Lanczos3);
            kucuk.save(hedef).with_context(|| format!("{} yazılamadı", hedef.display()))?;
        } else {
            let img = image::RgbaImage::from_raw(self.w, self.h, std::mem::take(&mut self.p)).context("tuval boyutu")?;
            img.save(hedef).with_context(|| format!("{} yazılamadı", hedef.display()))?;
        }
        Ok([tw, th])
    }
}

fn yuvarlak_icinde(x: f64, y: f64, x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> bool {
    if x < x0 || x > x1 || y < y0 || y > y1 {
        return false;
    }
    let r = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
    let cx = x.clamp(x0 + r, x1 - r);
    let cy = y.clamp(y0 + r, y1 - r);
    (x - cx).powi(2) + (y - cy).powi(2) <= r * r + 1e-9
}

fn kutu(t: &mut Tuval, x0: f64, y0: f64, x1: f64, y1: f64, r: f64, dolgu: [u8; 4]) {
    let (ix0, iy0) = ((x0 * f64::from(S)).floor() as i64, (y0 * f64::from(S)).floor() as i64);
    let (ix1, iy1) = ((x1 * f64::from(S)).ceil() as i64, (y1 * f64::from(S)).ceil() as i64);
    for py in iy0..iy1 {
        for px in ix0..ix1 {
            let x = (px as f64 + 0.5) / f64::from(S);
            let y = (py as f64 + 0.5) / f64::from(S);
            if yuvarlak_icinde(x, y, x0, y0, x1, y1, r) {
                t.karistir(px, py, dolgu);
            }
        }
    }
}

fn kutu_kenar(t: &mut Tuval, x0: f64, y0: f64, x1: f64, y1: f64, r: f64, dolgu: [u8; 4], kenar: [u8; 3], kalin: f64) {
    if kalin > 0.0 {
        kutu(t, x0, y0, x1, y1, r, [kenar[0], kenar[1], kenar[2], 255]);
        kutu(t, x0 + kalin, y0 + kalin, x1 - kalin, y1 - kalin, (r - kalin).max(0.0), dolgu);
    } else {
        kutu(t, x0, y0, x1, y1, r, dolgu);
    }
}

fn harf_ciz(t: &mut Tuval, font: &Font, x: f64, taban: f64, c: char, px: f32, renk: [u8; 3], alfa: f32) {
    let (m, b) = font.rasterize(c, px);
    let gx = x + f64::from(m.xmin);
    let gy = taban - m.height as f64 - f64::from(m.ymin);
    for yy in 0..m.height {
        for xx in 0..m.width {
            let a = b[yy * m.width + xx];
            if a == 0 {
                continue;
            }
            // fontdue rasterize zaten px*S ölçeğinde; hedef tuval de S kat büyük.
            t.karistir(gx.round() as i64 + xx as i64, gy.round() as i64 + yy as i64, [renk[0], renk[1], renk[2], ((f32::from(a) / 255.0) * alfa * 255.0).round().clamp(0.0, 255.0) as u8]);
        }
    }
}

fn cizgi_kalin(t: &mut Tuval, font: &Font, x: f64, taban: f64, metin: &str, px: f32, cizgi: [u8; 3], kalin: f32, alfa: f32) {
    if kalin <= 0.0 {
        return;
    }
    let r = kalin * S as f32;
    let mut x_ile = x;
    let mut once = None;
    for c in metin.chars() {
        if let Some(o) = once {
            x_ile += f64::from(font.horizontal_kern(o, c, px * S as f32).unwrap_or(0.0));
        }
        once = Some(c);
        for i in 0..16 {
            let a = std::f32::consts::TAU * i as f32 / 16.0;
            let dx = f64::from(r * a.cos());
            let dy = f64::from(r * a.sin());
            harf_ciz(t, font, x_ile + dx, taban + dy, c, px * S as f32, cizgi, alfa);
        }
        x_ile += f64::from(font.metrics(c, px * S as f32).advance_width);
    }
}

fn yazi(t: &mut Tuval, font: &Font, x: f64, y: f64, metin: &str, px: f32, renk: [u8; 3], cizgi: Option<([u8; 3], f32)>, golge: f64) {
    let lm = font.horizontal_line_metrics(px * S as f32).unwrap_or(fontdue::LineMetrics { ascent: px * 0.8 * S as f32, descent: -px * 0.2 * S as f32, line_gap: 0.0, new_line_size: px * 1.2 * S as f32 });
    let en = f64::from(yazi_en(font, metin, px)) * f64::from(S);
    let mx = x * f64::from(S) - en / 2.0;
    let taban = y * f64::from(S) + f64::from(lm.ascent + lm.descent) / 2.0;
    if golge > 0.0 {
        let (gc, gw) = cizgi.unwrap_or((C, 0.0f32));
        let gt = taban + golge * f64::from(S);
        cizgi_kalin(t, font, mx, gt, metin, px, gc, gw, 1.0);
        let mut xi = mx;
        let mut once = None;
        for c in metin.chars() {
            if let Some(o) = once {
                xi += f64::from(font.horizontal_kern(o, c, px * S as f32).unwrap_or(0.0));
            }
            once = Some(c);
            harf_ciz(t, font, xi, gt, c, px * S as f32, gc, 1.0);
            xi += f64::from(font.metrics(c, px * S as f32).advance_width);
        }
    }
    if let Some((cc, cw)) = cizgi {
        cizgi_kalin(t, font, mx, taban, metin, px, cc, cw, 1.0);
    }
    let mut xi = mx;
    let mut once = None;
    for c in metin.chars() {
        if let Some(o) = once {
            xi += f64::from(font.horizontal_kern(o, c, px * S as f32).unwrap_or(0.0));
        }
        once = Some(c);
        harf_ciz(t, font, xi, taban, c, px * S as f32, renk, 1.0);
        xi += f64::from(font.metrics(c, px * S as f32).advance_width);
    }
}

/// Skor şeridi: ev | skor | dep | dakika. `kp_rozet.serit` ile aynı ölçüler.
pub fn serit(
    font: &Font,
    ev: (&str, [u8; 3], [u8; 3]),
    skor: &str,
    dep: (&str, [u8; 3], [u8; 3]),
    dk: &str,
    hedef: &Path,
) -> Result<Olcu> {
    let px = 58.0f32;
    let ic = 24.0f64;
    let hucreler: [(&str, [u8; 3], [u8; 3], f64); 4] = [(ev.0, ev.1, ev.2, ic), (skor, KREM, C, ic), (dep.0, dep.1, dep.2, ic), (dk, C, KREM, 20.0)];
    let gs: Vec<f64> = hucreler.iter().map(|(m, _, _, p)| f64::from(yazi_en(font, m, px)) + 2.0 * p).collect();
    let w: f64 = gs.iter().sum::<f64>() + 12.0;
    let h: f64 = 58.0 * 1.2 + 12.0 + 12.0;
    let mut t = Tuval::yeni(w, h + 10.0);
    kutu(&mut t, 0.0, 8.0, w, h + 8.0, 22.0, [C[0], C[1], C[2], 255]);
    kutu(&mut t, 0.0, 0.0, w, h, 22.0, [C[0], C[1], C[2], 255]);
    let iw = w - 12.0;
    let ih = h - 12.0;
    let mut ic_t = Tuval::yeni(iw, ih);
    let mut x = 0.0;
    for ((m, zemin, renk, _), g) in hucreler.iter().zip(gs.iter()) {
        kutu(&mut ic_t, x, 0.0, x + g, ih, 0.0, [zemin[0], zemin[1], zemin[2], 255]);
        let golge = if *renk == [255, 255, 255] { 3.0 } else { 0.0 };
        yazi(&mut ic_t, font, x + g / 2.0, ih / 2.0 - 1.0, m, px, *renk, None, f64::from(golge));
        x += g;
    }
    t.kopya(&ic_t, 6, 6, |x, y| yuvarlak_icinde(x, y, 0.0, 0.0, iw, ih, 16.0));
    t.kaydet(hedef)
}

/// Sarı/krem/lacivert etiket çipi (siyah dış çizgi, gölge).
pub fn etiket(font: &Font, metin: &str, zemin: [u8; 3], yazi_renk: [u8; 3], px: f32, hedef: &Path) -> Result<Olcu> {
    let w = f64::from(yazi_en(font, metin, px)) + 32.0 + 10.0;
    let h = f64::from(px) * 1.1 + 8.0 + 10.0;
    let mut t = Tuval::yeni(w, h + 6.0);
    kutu(&mut t, 0.0, 5.0, w, h + 5.0, 16.0, [C[0], C[1], C[2], 255]);
    kutu_kenar(&mut t, 0.0, 0.0, w, h, 16.0, [zemin[0], zemin[1], zemin[2], 255], C, 5.0);
    yazi(&mut t, font, w / 2.0, h / 2.0 - 1.0, metin, px, yazi_renk, None, 0.0);
    t.kaydet(hedef)
}

/// Damga: beyaz kutu, renkli kalın dış çizgi ve büyük renkli yazı.
pub fn damga(font: &Font, metin: &str, renk: [u8; 3], px: f32, hedef: &Path) -> Result<Olcu> {
    let w = f64::from(yazi_en(font, metin, px)) + 80.0 + 28.0;
    let h = f64::from(px) * 1.05 + 14.0 + 28.0;
    let mut t = Tuval::yeni(w, h + 12.0);
    kutu(&mut t, 0.0, 10.0, w, h + 10.0, 30.0, [C[0], C[1], C[2], 255]);
    kutu_kenar(&mut t, 0.0, 0.0, w, h, 30.0, [255, 255, 255, 240], renk, 14.0);
    yazi(&mut t, font, w / 2.0, h / 2.0 - 6.0, metin, px, renk, None, 0.0);
    t.kaydet(hedef)
}

/// Büyük skor: beyaz kalın yazı, koyu dış çizgi ve gölge.
pub fn buyuk(font: &Font, metin: &str, px: f32, hedef: &Path) -> Result<Olcu> {
    let w = f64::from(yazi_en(font, metin, px)) + 40.0;
    let h = f64::from(px) * 1.0 + 50.0;
    let mut t = Tuval::yeni(w, h);
    yazi(&mut t, font, w / 2.0, h / 2.0 - 6.0, metin, px, [255, 255, 255], Some((C, 9.0)), 11.0);
    t.kaydet(hedef)
}

/// Alt geçiş: altyazının altındaki koyu geçiş, 1080x520.
pub fn alt_gecis(hedef: &Path) -> Result<Olcu> {
    let (w, h) = (1080u32, 520u32);
    let mut img = image::RgbaImage::new(w, h);
    for y in 0..h {
        let u = f64::from(y) / f64::from(h - 1);
        let a = (u.powf(1.25) * 205.0).round() as u8;
        for x in 0..w {
            img.put_pixel(x, y, image::Rgba([9, 20, 24, a]));
        }
    }
    img.save(hedef).with_context(|| format!("{} yazılamadı", hedef.display()))?;
    Ok([w, h])
}

/// Depoda filigran yoksa kaba bir yedek: yazı ile kanal adı.
pub fn filigran_yedek(font: &Font, hedef: &Path) -> Result<Olcu> {
    let (w, h) = (430.0f64, 92.0f64);
    let mut t = Tuval::yeni(w, h);
    yazi(&mut t, font, w / 2.0, h / 2.0, "KIRMIZI KARTOON", 36.0, KREM, Some((C, 3.0)), 3.0);
    for p in t.p.chunks_exact_mut(4) {
        p[3] = (u32::from(p[3]) * 153 / 255) as u8;
    }
    t.kaydet(hedef)
}

pub fn hex_renk(metin: &str, varsayilan: [u8; 3]) -> [u8; 3] {
    let h = metin.trim().trim_start_matches('#');
    if h.len() < 6 || !h[..6].chars().all(|c| c.is_ascii_hexdigit()) {
        return varsayilan;
    }
    renk_coz(h)
}

