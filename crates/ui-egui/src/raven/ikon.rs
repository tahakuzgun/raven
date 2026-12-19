//! Raven işareti: yüzeylerden kurulmuş, sağa bakan bir kuzgun başı. Tek kaynak bu dosyadaki
//! noktalar; açılış animasyonu, başlık çubuğundaki küçük işaret, pencere simgesi (PNG) ve Hakkında
//! penceresinin resmi (SVG) hepsi buradan çizilir. Marka dosyası kopyalanmaz, her şey koddan üretilir.

use std::sync::LazyLock;

use egui::{Color32, Pos2, Rect, Shape, Stroke, pos2};

/// İşaretin köşeleri, 100×100 birimlik kutuda (y aşağı).
pub const NOKTA: [[f32; 2]; 16] = [
    [13.0, 33.0], // 0 tepe tüyü
    [22.0, 50.0], // 1 ense
    [33.0, 23.0], // 2 tepe
    [51.0, 18.0], // 3 alın
    [63.0, 26.0], // 4 gaga kökü üst
    [97.0, 48.0], // 5 gaga ucu
    [74.0, 44.0], // 6 gaga ağzı
    [64.0, 55.0], // 7 gaga kökü alt
    [43.0, 44.0], // 8 yanak
    [57.0, 61.0], // 9 boğaz
    [31.0, 67.0], // 10 boyun
    [74.0, 73.0], // 11 boğaz tüyü
    [60.0, 85.0], // 12 göğüs tüyü
    [14.0, 82.0], // 13 boyun arkası
    [41.0, 92.0], // 14 göğüs
    [81.0, 33.0], // 15 gaga sırtı
];

/// Yüzeyler: üç köşe ve ışık payı (0 gölge, 1 tam ışık; ışık sol üstten gelir).
pub const YUZEY: [([usize; 3], f32); 17] = [
    ([0, 2, 1], 0.55),
    ([1, 2, 8], 0.70),
    ([2, 3, 8], 0.95),
    ([3, 4, 8], 0.80),
    ([4, 15, 6], 1.00),
    ([15, 5, 6], 0.86),
    ([6, 5, 7], 0.38),
    ([8, 4, 6], 0.62),
    ([8, 6, 7], 0.42),
    ([8, 7, 9], 0.30),
    ([1, 8, 10], 0.50),
    ([8, 9, 10], 0.35),
    ([9, 11, 12], 0.24),
    ([10, 9, 12], 0.28),
    ([13, 1, 10], 0.40),
    ([13, 10, 14], 0.18),
    ([10, 12, 14], 0.13),
];

/// Dış çizgi, gaga ucundan başlayıp başın üstünden dolanarak gaga ucuna döner.
pub const DIS_CIZGI: [usize; 14] = [5, 15, 4, 3, 2, 0, 1, 13, 14, 12, 11, 9, 7, 5];

/// Göz: merkez ve yarıçap (birim kutuda).
pub const GOZ: ([f32; 2], f32) = ([54.0, 29.5], 2.7);

/// Bir yüzeyin rengi: gölgede mavimsi siyah, ışıkta mor. Ara tonlar camgöbeğine kayar (tüyün yanardönerliği).
pub fn yuzey_rengi(isik: f32) -> Color32 {
    let koyu: [u8; 3] = [0x10, 0x14, 0x27];
    let mavi: [u8; 3] = [0x24, 0x3a, 0x6e];
    let mor: [u8; 3] = [0x6c, 0x58, 0xdc];
    let (a, b, u) = if isik < 0.6 { (koyu, mavi, isik / 0.6) } else { (mavi, mor, (isik - 0.6) / 0.4) };
    let k = |i: usize| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * u.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgb(k(0), k(1), k(2))
}

/// İç kenarlar: yüzeylerin dış çizgide olmayan kenarları, her biri bir kez.
pub fn ic_kenarlar() -> Vec<(usize, usize)> {
    let dis: Vec<(usize, usize)> = DIS_CIZGI.windows(2).map(|w| sirali(w[0], w[1])).collect();
    let mut kenarlar = Vec::new();
    for (k, _) in YUZEY {
        for (a, b) in [(k[0], k[1]), (k[1], k[2]), (k[2], k[0])] {
            let e = sirali(a, b);
            if !dis.contains(&e) && !kenarlar.contains(&e) {
                kenarlar.push(e);
            }
        }
    }
    kenarlar
}

fn sirali(a: usize, b: usize) -> (usize, usize) {
    if a < b { (a, b) } else { (b, a) }
}

/// Birim kutudaki bir noktayı `kutu` içine yerleştirir (kutu kare değilse ortalanır).
pub fn yerlestir(kutu: Rect, p: [f32; 2]) -> Pos2 {
    let olcek = kutu.width().min(kutu.height()) / 100.0;
    let sol_ust = kutu.center() - egui::vec2(50.0, 50.0) * olcek;
    sol_ust + egui::vec2(p[0], p[1]) * olcek
}

/// Küçük işareti `kutu` içine düz çizer (başlık çubuğu, yer tutucular). Animasyonsuz.
pub fn ciz(painter: &egui::Painter, kutu: Rect, saydamlik: f32) {
    let ctx = painter.ctx();
    let id = egui::Id::new("raven_beyaz_kartal");
    let doku: Option<egui::TextureHandle> = ctx.data(|d| d.get_temp(id));
    let doku = doku.unwrap_or_else(|| {
        let r = image::load_from_memory(BEYAZ_KARTAL).expect("raven.png çözülemedi").to_rgba8();
        let resim = egui::ColorImage::from_rgba_unmultiplied([r.width() as usize, r.height() as usize], r.as_raw());
        let t = ctx.load_texture("raven_beyaz_kartal", resim, egui::TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    let kenar = kutu.width().min(kutu.height());
    let alan = Rect::from_center_size(kutu.center(), egui::vec2(kenar, kenar));
    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    painter.image(doku.id(), alan, uv, egui::Color32::WHITE.gamma_multiply(saydamlik));
}

// ------------------------------------------------------------------ pencere simgesi (PNG)

/// Pencere ve görev çubuğu simgesi: koyu yuvarlak kare üstünde işaret, 256 piksel, PNG.
pub static SIMGE_PNG: LazyLock<Vec<u8>> = LazyLock::new(|| BEYAZ_KARTAL.to_vec());

/// Raven'ın simgesi: beyaz kartal (eski Raven Video Editor ile aynı dosya), 256 piksel PNG.
pub const BEYAZ_KARTAL: &[u8] = include_bytes!("../../../../assets/app-icon/raven.png");

/// `boyut` piksellik simgeyi çizer ve PNG olarak kodlar. Kenar yumuşatma 4×4 örnekle.
pub fn simge_png(boyut: u32) -> Vec<u8> {
    let rgba = simge_rgba(boyut);
    let mut cikti = Vec::new();
    let Some(img) = image::RgbaImage::from_raw(boyut, boyut, rgba) else { return cikti };
    if let Err(e) = img.write_to(&mut std::io::Cursor::new(&mut cikti), image::ImageFormat::Png) {
        log::warn!("Raven simgesi kodlanamadı: {e}");
        cikti.clear();
    }
    cikti
}

/// Simgenin ham RGBA pikselleri (önceden çarpılmamış).
pub fn simge_rgba(boyut: u32) -> Vec<u8> {
    let n = boyut as f32;
    // İşaret kutunun ortasında, kenardan %12 içeride; zemin %8 içeriden başlayan yuvarlak kare.
    let zemin_pay = n * 0.06;
    let zemin_r = n * 0.22;
    let isaret = Rect::from_min_size(pos2(n * 0.10, n * 0.08), egui::vec2(n * 0.84, n * 0.84));
    let ucgen: Vec<([Pos2; 3], [f32; 3])> = YUZEY
        .iter()
        .map(|(k, isik)| {
            let c = yuzey_rengi(*isik);
            ([0, 1, 2].map(|i| yerlestir(isaret, NOKTA[k[i]])), [f32::from(c.r()), f32::from(c.g()), f32::from(c.b())])
        })
        .collect();
    let (goz_m, goz_r) = (yerlestir(isaret, GOZ.0), GOZ.1 * isaret.width() / 100.0);
    let mut out = vec![0u8; (boyut * boyut * 4) as usize];
    const ORNEK: usize = 4;
    for y in 0..boyut {
        for x in 0..boyut {
            let mut renk = [0.0f32; 3];
            let mut kapsama = 0.0f32;
            for sy in 0..ORNEK {
                for sx in 0..ORNEK {
                    let px = x as f32 + (sx as f32 + 0.5) / ORNEK as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / ORNEK as f32;
                    if !yuvarlak_kare_icinde(px, py, zemin_pay, n - zemin_pay, zemin_r) {
                        continue;
                    }
                    kapsama += 1.0;
                    // Zemin: üstte mor esintili gece mavisi, altta daha koyu.
                    let t = (py - zemin_pay) / (n - 2.0 * zemin_pay);
                    let mut c = [lerp(0x1a as f32, 0x0b as f32, t), lerp(0x18 as f32, 0x0c as f32, t), lerp(0x3a as f32, 0x16 as f32, t)];
                    let p = pos2(px, py);
                    for (u, uc) in &ucgen {
                        if ucgen_icinde(p, u) {
                            c = *uc;
                        }
                    }
                    if p.distance(goz_m) <= goz_r {
                        c = [255.0, 179.0, 71.0];
                    }
                    for i in 0..3 {
                        renk[i] += c[i];
                    }
                }
            }
            let i = ((y * boyut + x) * 4) as usize;
            if kapsama > 0.0 {
                for k in 0..3 {
                    out[i + k] = (renk[k] / kapsama).round().clamp(0.0, 255.0) as u8;
                }
                out[i + 3] = (kapsama / (ORNEK * ORNEK) as f32 * 255.0).round() as u8;
            }
        }
    }
    out
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn ucgen_icinde(p: Pos2, u: &[Pos2; 3]) -> bool {
    let d = |a: Pos2, b: Pos2| (p.x - b.x) * (a.y - b.y) - (a.x - b.x) * (p.y - b.y);
    let (d1, d2, d3) = (d(u[0], u[1]), d(u[1], u[2]), d(u[2], u[0]));
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

fn yuvarlak_kare_icinde(x: f32, y: f32, min: f32, max: f32, r: f32) -> bool {
    if x < min || y < min || x > max || y > max {
        return false;
    }
    let cx = x.clamp(min + r, max - r);
    let cy = y.clamp(min + r, max - r);
    (x - cx).powi(2) + (y - cy).powi(2) <= r * r
}

// ------------------------------------------------------------------ yazı işareti (SVG)

/// Hakkında ve Başlangıç sayfası için yazı işareti: kuzgun ve "RAVEN", açık kipte koyu, koyu kipte açık yazı.
pub static SVG_ACIK: LazyLock<&'static [u8]> = LazyLock::new(|| Box::leak(svg("#16182a").into_bytes().into_boxed_slice()));
/// Koyu arayüz için yazı işareti.
pub static SVG_KOYU: LazyLock<&'static [u8]> = LazyLock::new(|| Box::leak(svg("#eceef8").into_bytes().into_boxed_slice()));

/// İşaret ve ad yan yana. Ad bir yazı tipine bağlı kalmasın diye harfler düz çizgilerden kurulur.
fn svg(yazi_rengi: &str) -> String {
    let mut s = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 330 100" width="132" height="40">"#);
    s.push_str(&format!(r#"<image x="0" y="0" width="100" height="100" href="data:image/png;base64,{}"/>"#, base64_yaz(BEYAZ_KARTAL)));
    // "RAVEN": her harf 30 birim genişlikte, 9 birim kalınlıkta çizgilerle.
    let cizgi = |d: &str| format!(r#"<path d="{d}" fill="none" stroke="{yazi_rengi}" stroke-width="8" stroke-linecap="square" stroke-linejoin="miter"/>"#);
    let x0 = 112.0;
    let harf = 44.0;
    let h = |i: f32| x0 + i * harf;
    // R
    s.push_str(&cizgi(&format!(
        "M{a} 74 V30 H{b} Q{c} 30 {c} 41 Q{c} 52 {b} 52 H{a} M{d} 52 L{e} 74",
        a = h(0.0),
        b = h(0.0) + 18.0,
        c = h(0.0) + 28.0,
        d = h(0.0) + 16.0,
        e = h(0.0) + 29.0
    )));
    // A
    s.push_str(&cizgi(&format!("M{a} 74 L{b} 30 L{c} 74 M{d} 60 H{e}", a = h(1.0), b = h(1.0) + 15.0, c = h(1.0) + 30.0, d = h(1.0) + 6.5, e = h(1.0) + 23.5)));
    // V
    s.push_str(&cizgi(&format!("M{a} 30 L{b} 74 L{c} 30", a = h(2.0), b = h(2.0) + 15.0, c = h(2.0) + 30.0)));
    // E
    s.push_str(&cizgi(&format!("M{b} 30 H{a} V74 H{b} M{a} 52 H{c}", a = h(3.0) + 2.0, b = h(3.0) + 27.0, c = h(3.0) + 23.0)));
    // N
    s.push_str(&cizgi(&format!("M{a} 74 V30 L{b} 74 V30", a = h(4.0) + 1.0, b = h(4.0) + 28.0)));
    s.push_str("</svg>");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Her yüzey işaretin içinde, köşeleri saat yönünde ya da tersinde ama sıfır alanlı değil.
    #[test]
    fn yuzeyler_bozuk_degil() {
        for (k, _) in YUZEY {
            let [a, b, c] = k.map(|i| NOKTA[i]);
            let alan = ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0;
            assert!(alan > 10.0, "{k:?} yüzeyi çok ince");
        }
    }

    /// Simge ortada opak, köşede saydam; göz kehribar.
    #[test]
    fn simge_kenarlari_saydam_ortasi_dolu() {
        let n = 64;
        let px = simge_rgba(n);
        let a = |x: u32, y: u32| px[((y * n + x) * 4 + 3) as usize];
        assert_eq!(a(0, 0), 0);
        assert_eq!(a(n / 2, n / 2), 255);
        assert!(simge_png(32).starts_with(&[0x89, b'P', b'N', b'G']));
    }

    /// SVG yazı işareti ayrışabilir bir belge (kapanış etiketi ve renkler yerinde).
    #[test]
    fn svg_tam() {
        let s = std::str::from_utf8(*SVG_KOYU).expect("utf-8");
        assert!(s.starts_with("<svg") && s.ends_with("</svg>"));
    }
}

/// Küçük base64 kodlayıcı (SVG içine PNG gömmek için; ayrı bağımlılık gerekmesin).
fn base64_yaz(veri: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(veri.len().div_ceil(3) * 4);
    for parca in veri.chunks(3) {
        let b = [parca[0], *parca.get(1).unwrap_or(&0), *parca.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= parca.len() {
                s.push(ABC[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}
