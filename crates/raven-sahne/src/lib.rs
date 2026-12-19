//! Raven'ın ortak dili: bir anın "çizim listesi". Katmanlar da, Rust ile yazılan sahneler de bunu üretir,
//! ekran kartı yalnız bunu çizer. Koordinatlar sahne pikseli, sol üst köşe (0,0).

use serde::{Deserialize, Serialize};

pub mod mat;
pub mod yardim;
pub use serde_json;

/// (ad, görünen ad, [(ayar adı, başlangıç, en az, en çok)])
pub type EfektTanimi = (&'static str, &'static str, &'static [(&'static str, f32, f32, f32)]);

pub const EFEKTLER: [EfektTanimi; 5] = [
    ("parilti", "Parıltı (ışıklar taşsın)", &[("güç", 0.9, 0.0, 3.0), ("eşik", 0.55, 0.0, 0.95), ("yayılma", 40.0, 2.0, 160.0)]),
    ("renk", "Renk düzeltme", &[("pozlama", 0.0, -2.0, 2.0), ("kontrast", 1.1, 0.5, 2.0), ("doygunluk", 1.05, 0.0, 2.0), ("sıcaklık", 0.15, -1.0, 1.0), ("köşe karartma", 0.35, 0.0, 1.0)]),
    ("dalga", "Isı dalgası / su altı", &[("güç", 7.0, 0.0, 60.0), ("sıklık", 9.0, 1.0, 60.0), ("hız", 1.2, 0.0, 8.0)]),
    ("ates", "Ateş", &[("güç", 1.0, 0.0, 2.5), ("sıklık", 3.5, 1.0, 12.0), ("hız", 1.6, 0.0, 6.0)]),
    ("huzme", "Işık huzmeleri", &[("güç", 0.9, 0.0, 3.0), ("kaynak x", 0.5, -0.5, 1.5), ("kaynak y", 0.1, -0.5, 1.5), ("uzunluk", 0.6, 0.05, 1.0), ("eşik", 0.5, 0.0, 0.95)]),
];


pub use mat::Mat;
pub use yardim::{rastgele, ss, titre};

/// Düz (önceden çarpılmamış) RGBA, 0..1.
pub type Renk = [f32; 4];

/// "#rrggbb" ya da "#rrggbbaa". Okunamazsa magenta (gözden kaçmasın).
pub fn renk(s: &str) -> Renk {
    let h = s.trim_start_matches('#');
    let al = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("ff"), 16).map(|v| v as f32 / 255.0);
    match (h.len(), al(0), al(2), al(4)) {
        (6, Ok(r), Ok(g), Ok(b)) => [r, g, b, 1.0],
        (8, Ok(r), Ok(g), Ok(b)) => [r, g, b, al(6).unwrap_or(1.0)],
        _ => [1.0, 0.0, 1.0, 1.0],
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Karisim {
    #[default]
    Normal,
    Ekran,
    Carp,
    Ekle,
}

/// Maske: duraklar [konum 0..1, alfa 0..1], en çok 6.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "tur", rename_all = "lowercase")]
pub enum Maske {
    /// Öğenin kendi koordinatında elips. Uzaklık 1 = elips kenarı.
    Daire { merkez: [f32; 2], yaricap: [f32; 2], duraklar: Vec<[f32; 2]> },
    /// CSS linear-gradient açısı (derece), öğenin tamamı üzerinde.
    Dogru { aci: f32, duraklar: Vec<[f32; 2]> },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Boya {
    Renk(Renk),
    /// Doğrusal geçiş, öğenin yerel koordinatında p0 -> p1.
    Gecis { p0: [f32; 2], p1: [f32; 2], duraklar: Vec<(f32, Renk)> },
    /// Merkezden dışa elips geçişi.
    DaireGecis { merkez: [f32; 2], yaricap: [f32; 2], duraklar: Vec<(f32, Renk)> },
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum YolKomut {
    M(f32, f32),
    L(f32, f32),
    Q(f32, f32, f32, f32),
    C(f32, f32, f32, f32, f32, f32),
    Z,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Hiza {
    #[default]
    Sol,
    Orta,
    Sag,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Cizim {
    /// Resim: yerel (0,0)-(boyut) dikdörtgeni `mat` ile sahneye taşınır. `ikinci` verilirse iki resim karışır (ağırlık).
    Resim { kaynak: String, mat: Mat, boyut: [f32; 2], opaklik: f32, karisim: Karisim, maske: Option<Maske>, ikinci: Option<(String, f32)> },
    Dortgen { mat: Mat, boyut: [f32; 2], boya: Boya, opaklik: f32, karisim: Karisim, maske: Option<Maske> },
    /// Vektör yol: dolgu ve/veya çizgi (boya, kalınlık, yuvarlak uç).
    Yol { mat: Mat, komutlar: Vec<YolKomut>, dolgu: Option<Boya>, cizgi: Option<(Boya, f32, bool)>, opaklik: f32, karisim: Karisim },
    /// `y` satırın taban çizgisi değil, büyük harfin üstüdür.
    Yazi { mat: Mat, metin: String, font: String, boyut: f32, boya: Boya, hiza: Hiza, opaklik: f32, karisim: Karisim },
    /// Resmin bir bölgesini yatay şeritler halinde dalgalandırır. alan = [x0, x1, y0, y1]. `tam`: bölge üstü de çizilir.
    Su { kaynak: String, mat: Mat, alan: [f32; 4], genlik: f32, t: f32, tam: bool },
    /// Bir video dosyasının `t` saniyesindeki karesi.
    Video { kaynak: String, t: f64, mat: Mat, boyut: [f32; 2], opaklik: f32, karisim: Karisim, maske: Option<Maske> },
    /// Gölgelendirici efekti (VFX): altındaki görüntüyü okuyabilir. `deger` en çok 6 ayar, `t` saniye.
    Golge { ad: String, mat: Mat, boyut: [f32; 2], deger: Vec<f32>, t: f32, resim: Option<String>, opaklik: f32, karisim: Karisim },
    /// Yuvarlak uçlu parçalar: [x0, y0, x1, y1, kalınlık, alfa]. `tek_ortu`: üst üste binen yerler koyulaşmaz.
    Cizgiler { mat: Mat, parcalar: Vec<[f32; 6]>, renk: Renk, opaklik: f32, karisim: Karisim, tek_ortu: bool },
    /// Yumuşak daireler: [x, y, yarıçap, r, g, b, a].
    Noktalar { mat: Mat, noktalar: Vec<[f32; 7]>, karisim: Karisim },
    /// İçerik ayrı tuvale çizilir, sonra bütün olarak basılır. `taban` tuvalin başlangıç rengi (yoksa saydam).
    /// `kirp` verilirse yalnız o dikdörtgen basılır. `bulanik` piksel (gauss), `parlaklik` çarpan.
    Grup { icerik: Vec<Cizim>, opaklik: f32, karisim: Karisim, parlaklik: f32, bulanik: f32, taban: Option<Renk>, kirp: Option<(Mat, [f32; 2])> },
}

impl Cizim {
    /// Bütün çizimi dışarıdan bir dönüşümle taşır.
    pub fn donustur(&mut self, m: Mat) {
        match self {
            Cizim::Resim { mat, .. }
            | Cizim::Video { mat, .. }
            | Cizim::Dortgen { mat, .. }
            | Cizim::Yol { mat, .. }
            | Cizim::Yazi { mat, .. }
            | Cizim::Su { mat, .. }
            | Cizim::Golge { mat, .. }
            | Cizim::Cizgiler { mat, .. }
            | Cizim::Noktalar { mat, .. } => *mat = m.carp(*mat),
            Cizim::Grup { icerik, kirp, .. } => {
                for c in icerik {
                    c.donustur(m);
                }
                if let Some((km, _)) = kirp {
                    *km = m.carp(*km);
                }
            }
        }
    }

    /// Kullanılan resim adları (önceden yükleme ve eksik dosya denetimi için).
    pub fn kaynaklar<'a>(&'a self, cikti: &mut Vec<&'a str>) {
        match self {
            Cizim::Resim { kaynak, ikinci, .. } => {
                cikti.push(kaynak);
                if let Some((k, _)) = ikinci {
                    cikti.push(k);
                }
            }
            Cizim::Su { kaynak, .. } => cikti.push(kaynak),
            Cizim::Golge { resim: Some(r), .. } => cikti.push(r),
            Cizim::Grup { icerik, .. } => {
                for c in icerik {
                    c.kaynaklar(cikti);
                }
            }
            _ => {}
        }
    }
}

/// Rust sahnesine verilen girdi.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Girdi {
    /// Sahnenin kendi saati (sn).
    pub t: f64,
    /// Aynı sahnenin süren saati (kamera ve hareket için; arka arkaya sahnelerde kesilmez).
    pub suren: f64,
    pub sure: f64,
    pub genislik: f32,
    pub yukseklik: f32,
    pub ayar: serde_json::Value,
}

pub const ABI: u32 = 1;

/// Rust sahne dosyasının sonuna yazılır: `raven_sahne::sahne!(ciz);` — `fn ciz(g: &Girdi) -> Vec<Cizim>`.
#[macro_export]
macro_rules! sahne {
    ($f:path) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn raven_abi() -> u32 {
            $crate::ABI
        }

        /// # Safety
        /// Raven çağırır: `girdi` `n` baytlık JSON, `cikti_n` yazılabilir.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn raven_ciz(girdi: *const u8, n: usize, cikti_n: *mut usize) -> *mut u8 {
            let sonuc = ::std::panic::catch_unwind(|| {
                let dilim = unsafe { ::std::slice::from_raw_parts(girdi, n) };
                let g: $crate::Girdi = $crate::serde_json::from_slice(dilim).unwrap_or_default();
                $crate::serde_json::to_vec(&$f(&g)).unwrap_or_default()
            });
            let kutu = sonuc.unwrap_or_default().into_boxed_slice();
            unsafe { *cikti_n = kutu.len() };
            ::std::boxed::Box::into_raw(kutu) as *mut u8
        }

        /// # Safety
        /// `raven_ciz`'in döndürdüğü işaretçi ve uzunluk.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn raven_birak(p: *mut u8, n: usize) {
            drop(unsafe { ::std::boxed::Box::from_raw(::std::ptr::slice_from_raw_parts_mut(p, n)) });
        }
    };
}
