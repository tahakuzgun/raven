//! Magenta zemin anahtarlama (Codex çizim akışı): düz #FF00FF zemini saydam yapar,
//! kenardaki magenta sızıntısını temizler (despill), küçük adacıkları atar, sıkı kırpar.
//! `test_veri/kp_kes.py` ve `aek_kes.py` içindeki `anahtarla`/`parcalar` ile aynı sonucu verir.

use raven_dil::t;
use crate::resim;
use anyhow::{Result, bail};
use image::RgbaImage;

/// Float32 RGB düzlemi; Python'daki `a[:, :, 0..2]` karşılığı.
pub struct Duzlem {
    pub w: u32,
    pub h: u32,
    pub r: Vec<f32>,
    pub g: Vec<f32>,
    pub b: Vec<f32>,
    /// min(R, B) - G; anahtarlama ölçüsü (magenta ne kadar güçlü).
    pub mag: Vec<f32>,
}

impl Duzlem {
    pub fn yeni(img: &RgbaImage) -> Self {
        let w = img.width();
        let h = img.height();
        let n = img.as_raw().len() / 4;
        let (mut r, mut g, mut b) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
        for p in img.as_raw().chunks_exact(4) {
            r.push(p[0] as f32);
            g.push(p[1] as f32);
            b.push(p[2] as f32);
        }
        let mag = (0..n).map(|i| r[i].min(b[i]) - g[i]).collect();
        Self { w, h, r, g, b, mag }
    }

    pub fn alan(&self) -> usize {
        (self.w as usize) * (self.h as usize)
    }
}

/// Cross (4 komşu) yapı elemanıyla eritme; dışarısı 0 sayılır.
pub fn erit(mask: &[bool], w: u32, h: u32) -> Vec<bool> {
    let (w, h) = (w as usize, h as usize);
    let mut out = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if !mask[i] {
                continue;
            }
            let sol = x > 0 && mask[i - 1];
            let sag = x + 1 < w && mask[i + 1];
            let ust = y > 0 && mask[i - w];
            let alt = y + 1 < h && mask[i + w];
            out[i] = sol && sag && ust && alt;
        }
    }
    out
}

/// Cross (4 komşu) yapı elemanıyla genişletme.
pub fn sisir(mask: &[bool], w: u32, h: u32) -> Vec<bool> {
    let (w, h) = (w as usize, h as usize);
    let mut out = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if !mask[i] {
                continue;
            }
            out[i] = true;
            if x > 0 {
                out[i - 1] = true;
            }
            if x + 1 < w {
                out[i + 1] = true;
            }
            if y > 0 {
                out[i - w] = true;
            }
            if y + 1 < h {
                out[i + w] = true;
            }
        }
    }
    out
}

fn erit_n(mask: &[bool], w: u32, h: u32, n: u32) -> Vec<bool> {
    let mut m = mask.to_vec();
    for _ in 0..n {
        m = erit(&m, w, h);
    }
    m
}

fn sisir_n(mask: &[bool], w: u32, h: u32, n: u32) -> Vec<bool> {
    let mut m = mask.to_vec();
    for _ in 0..n {
        m = sisir(&m, w, h);
    }
    m
}

/// Cross bağlantılı bileşen etiketleme: dönüş (etiketler, bileşen sayısı). Zemin 0.
pub fn etiketle(mask: &[bool], w: u32, h: u32) -> (Vec<u32>, usize) {
    let (w, h) = (w as usize, h as usize);
    let n = w * h;
    let mut et = vec![0u32; n];
    let mut sayac = 0usize;
    let mut yigin: Vec<usize> = Vec::new();
    for bas in 0..n {
        if !mask[bas] || et[bas] != 0 {
            continue;
        }
        sayac += 1;
        let etiket = sayac as u32;
        et[bas] = etiket;
        yigin.push(bas);
        while let Some(i) = yigin.pop() {
            let x = i % w;
            let y = i / w;
            if x > 0 && mask[i - 1] && et[i - 1] == 0 {
                et[i - 1] = etiket;
                yigin.push(i - 1);
            }
            if x + 1 < w && mask[i + 1] && et[i + 1] == 0 {
                et[i + 1] = etiket;
                yigin.push(i + 1);
            }
            if y > 0 && mask[i - w] && et[i - w] == 0 {
                et[i - w] = etiket;
                yigin.push(i - w);
            }
            if y + 1 < h && mask[i + w] && et[i + w] == 0 {
                et[i + w] = etiket;
                yigin.push(i + w);
            }
        }
    }
    (et, sayac)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parca {
    /// `Parcalar::et` içindeki bileşen numarası.
    pub etiket: u32,
    pub alan: u32,
    pub cx: f32,
    pub cy: f32,
    /// [x0, y0, x1, y1] (x1/y1 hariç).
    pub kutu: [u32; 4],
}

/// `aek_kes.parcalar`: açılıp 3 birim genişletilmiş ön plan bileşenleri (alan >= 300).
pub struct Parcalar {
    /// Genişletilmiş maskenin etiketleri (piksel başına).
    pub et: Vec<u32>,
    /// Açılmış ön plan maskesi.
    pub on: Vec<bool>,
    pub parcalar: Vec<Parca>,
}

/// `aek_kes.parcalar(a)` karşılığı: `mag < 140` maskesini 2 kez aç, 3 kez genişlet,
/// bileşenlere ayır, 300 pikselden küçükleri at.
pub fn parcalari_bul(d: &Duzlem) -> Parcalar {
    let n = d.alan();
    let ham: Vec<bool> = (0..n).map(|i| d.mag[i] < 140.0).collect();
    let on = sisir_n(&erit_n(&ham, d.w, d.h, 2), d.w, d.h, 2);
    let dil = sisir_n(&on, d.w, d.h, 3);
    let (et, bilesen) = etiketle(&dil, d.w, d.h);
    let mut alan = vec![0u64; bilesen + 1];
    let mut minx = vec![u32::MAX; bilesen + 1];
    let mut miny = vec![u32::MAX; bilesen + 1];
    let mut maxx = vec![0u32; bilesen + 1];
    let mut maxy = vec![0u32; bilesen + 1];
    let mut sx = vec![0u64; bilesen + 1];
    let mut sy = vec![0u64; bilesen + 1];
    let w = d.w as usize;
    for i in 0..n {
        if !on[i] || et[i] == 0 {
            continue;
        }
        let e = et[i] as usize;
        let (x, y) = ((i % w) as u32, (i / w) as u32);
        alan[e] += 1;
        sx[e] += x as u64;
        sy[e] += y as u64;
        minx[e] = minx[e].min(x);
        miny[e] = miny[e].min(y);
        maxx[e] = maxx[e].max(x);
        maxy[e] = maxy[e].max(y);
    }
    let mut parcalar = Vec::new();
    for e in 1..=bilesen {
        if alan[e] < 300 {
            continue;
        }
        parcalar.push(Parca {
            etiket: e as u32,
            alan: alan[e] as u32,
            cx: sx[e] as f32 / alan[e] as f32,
            cy: sy[e] as f32 / alan[e] as f32,
            kutu: [minx[e], miny[e], maxx[e] + 1, maxy[e] + 1],
        });
    }
    Parcalar { et, on, parcalar }
}

/// Bir ya da daha çok bileşenin maskesini üretir (`on` içindeki pikseller).
pub fn maske_yap(d: &Duzlem, pj: &Parcalar, etiketler: &[u32]) -> Vec<bool> {
    let n = d.alan();
    let bilesen = pj.et.iter().copied().max().unwrap_or(0) as usize + 1;
    let mut secili = vec![false; bilesen];
    for &e in etiketler {
        if (e as usize) < bilesen {
            secili[e as usize] = true;
        }
    }
    let mut mask = vec![false; n];
    for i in 0..n {
        if pj.on[i] && secili[pj.et[i] as usize] {
            mask[i] = true;
        }
    }
    mask
}

/// `aek_kes.anahtarla(a, maske)` karşılığı: magenta zemin -> saydamlık, despill,
/// güçlü magenta artıkları (kalan) atma, 120 pikselden küçük adacıkları silme.
pub fn anahtarla_d(d: &Duzlem, maske: &[bool]) -> RgbaImage {
    let (w, h) = (d.w, d.h);
    let n = d.alan();
    let mut alfa: Vec<f32> = (0..n).map(|i| ((210.0 - d.mag[i]) / 70.0).clamp(0.0, 1.0)).collect();
    let mut r2 = d.r.clone();
    let mut g2 = d.g.clone();
    let mut b2 = d.b.clone();
    for i in 0..n {
        if alfa[i] < 1.0 {
            r2[i] = r2[i].min(d.g[i] + 40.0);
            b2[i] = b2[i].min(d.g[i] + 40.0);
        }
    }
    let kapsam = sisir_n(maske, w, h, 3);
    for i in 0..n {
        if !kapsam[i] {
            alfa[i] = 0.0;
        }
    }
    let dis: Vec<bool> = (0..n).map(|i| alfa[i] < 0.5).collect();
    let bant = sisir_n(&dis, w, h, 4);
    for i in 0..n {
        if bant[i] && d.mag[i] > 18.0 && !dis[i] {
            alfa[i] = (alfa[i] * (1.0 - d.mag[i] / 240.0)).clamp(0.0, 1.0);
            r2[i] = 27.0;
            g2[i] = 34.0;
            b2[i] = 56.0;
        }
    }
    for i in 0..n {
        if r2[i] > 180.0 && b2[i] > 150.0 && g2[i] < 110.0 {
            alfa[i] = 0.0;
        }
    }
    let canli: Vec<bool> = (0..n).map(|i| alfa[i] > 0.05).collect();
    let (et, bilesen) = etiketle(&canli, w, h);
    if bilesen > 1 {
        let mut alan = vec![0u32; bilesen + 1];
        for i in 0..n {
            if canli[i] {
                alan[et[i] as usize] += 1;
            }
        }
        for i in 0..n {
            if canli[i] && alan[et[i] as usize] < 120 {
                alfa[i] = 0.0;
            }
        }
    }
    let mut cikti = RgbaImage::new(w, h);
    let ham = cikti.as_mut();
    for i in 0..n {
        let a = (alfa[i] * 255.0).clamp(0.0, 255.0) as u8;
        let (r, g, b) = if a == 0 {
            (0, 0, 0)
        } else {
            (
                r2[i].clamp(0.0, 255.0) as u8,
                g2[i].clamp(0.0, 255.0) as u8,
                b2[i].clamp(0.0, 255.0) as u8,
            )
        };
        let p = i * 4;
        ham[p] = r;
        ham[p + 1] = g;
        ham[p + 2] = b;
        ham[p + 3] = a;
    }
    cikti
}

/// Python'daki güçlü magenta kuralı: R > 180, B > 150, G < 110.
pub fn magenta_mi(r: u8, g: u8, b: u8) -> bool {
    r > 180 && b > 150 && g < 110
}

/// Resimde görünür (alfa > 0) güçlü magenta piksel sayısı.
pub fn magenta_say(img: &RgbaImage) -> u64 {
    img.enumerate_pixels()
        .filter(|(_, _, p)| p[3] > 0 && magenta_mi(p[0], p[1], p[2]))
        .count() as u64
}

/// Ham (alfaya bakmadan) güçlü magenta piksel sayısı.
pub fn magenta_say_ham(img: &RgbaImage) -> u64 {
    img.enumerate_pixels()
        .filter(|(_, _, p)| magenta_mi(p[0], p[1], p[2]))
        .count() as u64
}

/// Boyutlandırma sonrası oluşabilecek magenta tonlu görünür pikselleri bastırır
/// (R ve B'yi G+40 sınırına çeker; renk ve saydamlık korunur).
pub fn magenta_sizdir(img: &mut RgbaImage) {
    for p in img.pixels_mut() {
        if p[3] > 0 && magenta_mi(p[0], p[1], p[2]) {
            let g = p[1];
            p[0] = p[0].min(g.saturating_add(40));
            p[2] = p[2].min(g.saturating_add(40));
        }
    }
}

#[derive(Clone, Debug)]
pub struct AnahtarlananDosya {
    pub kaynak: std::path::PathBuf,
    pub cikti: std::path::PathBuf,
    pub once_boyut: [u32; 2],
    pub sonra_boyut: [u32; 2],
    pub magenta_once: u64,
    pub magenta_sonra: u64,
}

/// Dosyayı okuyup anahtarlar, PNG olarak `hedef`e yazar.
pub fn dosya_anahtarla(kaynak: &std::path::Path, hedef: &std::path::Path, kirp: bool) -> Result<AnahtarlananDosya> {
    let img = resim::oku_rgba(kaynak)?;
    let s = resim_anahtarla(&img, kirp)?;
    resim::png_yaz(hedef, &s.resim)?;
    Ok(AnahtarlananDosya {
        kaynak: kaynak.to_path_buf(),
        cikti: hedef.to_path_buf(),
        once_boyut: s.once_boyut,
        sonra_boyut: s.sonra_boyut,
        magenta_once: s.magenta_once,
        magenta_sonra: s.magenta_sonra,
    })
}

#[derive(Clone, Debug)]
pub struct AnahtarSonuc {
    pub resim: RgbaImage,
    pub once_boyut: [u32; 2],
    pub sonra_boyut: [u32; 2],
    pub magenta_once: u64,
    pub magenta_sonra: u64,
    pub kirpilan_kutu: Option<[u32; 4]>,
}

/// Tek çizimi anahtarlar: tüm geçerli ön plan bileşenlerini birleştirir (Python `tek`).
/// `kirp` doğruysa alfa > 30 kutusuna sıkı kırpar.
pub fn resim_anahtarla(img: &RgbaImage, kirp: bool) -> Result<AnahtarSonuc> {
    let d = Duzlem::yeni(img);
    if img.width() == 0 || img.height() == 0 {
        bail!(t!("empty image", "boş resim"));
    }
    let pj = parcalari_bul(&d);
    let etiketler: Vec<u32> = pj.parcalar.iter().map(|p| p.etiket).collect();
    let maske = maske_yap(&d, &pj, &etiketler);
    let tam = anahtarla_d(&d, &maske);
    let once_boyut = [img.width(), img.height()];
    let magenta_once = img
        .enumerate_pixels()
        .filter(|(_, _, p)| magenta_mi(p[0], p[1], p[2]))
        .count() as u64;
    let (resim, kirpilan_kutu) = if kirp {
        match resim::kutu_alpha(&tam, 30) {
            Some(k) => (resim::kirp(&tam, k), Some(k)),
            None => (tam, None),
        }
    } else {
        (tam, None)
    };
    let magenta_sonra = magenta_say(&resim);
    Ok(AnahtarSonuc {
        sonra_boyut: [resim.width(), resim.height()],
        resim,
        once_boyut,
        magenta_once,
        magenta_sonra,
        kirpilan_kutu,
    })
}

#[cfg(test)]
mod testler {
    use super::*;
    use image::Rgba;

    /// Magenta zemin üzerinde koyu konturlu renkli kare.
    fn ornek_cizim(en: u32, boy: u32) -> RgbaImage {
        let mut img = RgbaImage::new(en, boy);
        for y in 0..boy {
            for x in 0..en {
                img.put_pixel(x, y, Rgba([255, 0, 255, 255]));
            }
        }
        let (x0, y0, x1, y1) = (en / 4, boy / 6, en * 3 / 4, boy * 5 / 6);
        for y in y0..y1 {
            for x in x0..x1 {
                let kenar = x == x0 || y == y0 || x + 1 == x1 || y + 1 == y1;
                let renk = if kenar { [20, 20, 20, 255] } else { [220, 120, 60, 255] };
                img.put_pixel(x, y, Rgba(renk));
            }
        }
        img
    }

    #[test]
    fn magenta_zemin_tamamen_gider_ve_sikica_kirpilir() {
        let img = ornek_cizim(120, 80);
        let s = resim_anahtarla(&img, true).unwrap();
        assert!(s.magenta_once > 0, "örnekte magenta olmalı");
        assert_eq!(s.magenta_sonra, 0, "görünür magenta kalmamalı");
        assert_eq!(magenta_say_ham(&s.resim), 0, "gizli magenta da kalmamalı");
        // Şekil [30, 13, 90, 66) -> 60x53.
        assert_eq!(s.sonra_boyut, [60, 53]);
        let p = s.resim.get_pixel(30, 27);
        assert_eq!(p[3], 255);
        assert_eq!((p[0], p[1], p[2]), (220, 120, 60));
        // Kırpılmış kutunun köşesi konturun kendisi (opak koyu), magenta değil.
        let k = s.resim.get_pixel(0, 0);
        assert_eq!(k[3], 255);
        assert_eq!((k[0], k[1], k[2]), (20, 20, 20));
    }

    #[test]
    fn kucuk_adaciklar_ve_kalan_magenta_gider() {
        // Zemin magenta; sol üstte 2x2 ayrı küçük renkli nokta (adacık), asıl kare altta.
        let mut img = ornek_cizim(120, 80);
        img.put_pixel(1, 1, Rgba([255, 40, 255, 255]));
        img.put_pixel(2, 1, Rgba([255, 40, 255, 255]));
        let s = resim_anahtarla(&img, false).unwrap();
        assert_eq!(s.magenta_sonra, 0);
        assert_eq!(s.resim.get_pixel(1, 1)[3], 0, "küçük magenta adacık atılmalı");
        // İçerideki saf magenta olmayan renk korunur.
        assert_eq!(s.resim.get_pixel(60, 40)[3], 255);
    }

    #[test]
    fn parcalar_buyuk_cizimi_bulur() {
        let img = ornek_cizim(120, 80);
        let d = Duzlem::yeni(&img);
        let pj = parcalari_bul(&d);
        assert_eq!(pj.parcalar.len(), 1);
        let p = &pj.parcalar[0];
        assert!(p.kutu[0] >= 28 && p.kutu[2] <= 92, "kutu: {:?}", p.kutu);
    }

    #[test]
    fn renk_yayilimi_magenta_artigini_bastirir() {
        let mut img = RgbaImage::new(8, 8);
        for y in 0..8u32 {
            for x in 0..8u32 {
                let c = if (2..6).contains(&x) && (2..6).contains(&y) { [20, 20, 20, 255] } else { [255, 0, 255, 255] };
                img.put_pixel(x, y, Rgba(c));
            }
        }
        let s = resim_anahtarla(&img, false).unwrap();
        for p in s.resim.pixels() {
            if p[3] > 0 {
                assert!(!magenta_mi(p[0], p[1], p[2]), "görünür magenta: {:?}", p);
            }
        }
    }
}
