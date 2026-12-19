//! Zemin haritası: arka plan resminin yanındaki `<resim>.harita.json`. Koordinatlar arka plan resminin pikseli.
//! Tasarım: RavenStudio/TASARIM-SAHNE.md bölüm 2. Biçim sabit; okuma ve dönüşüm yardımcıları Ajan B'de.

use anyhow::{Context, Result};
use raven_model::{Icerik, Katman};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AyakBandi {
    /// Uzak ayak çizgisi (küçük görünür).
    pub y_arka: f64,
    /// Yakın ayak çizgisi.
    pub y_on: f64,
    /// Yatay sınır [x0, x1].
    pub x: [f64; 2],
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BoyKurali {
    /// Ayakta karakterin arka çizgideki boyu (resim pikseli).
    pub arka: f64,
    /// Ön çizgideki boyu.
    pub on: f64,
}

/// Arka planın çerçevesi: katman merkezi (x, y) ve sahne boyunca ölçek [olcek0, olcek1].
/// `zemin` ve `kur` haritada bu alan varsa varsayılan çerçeve olarak kullanır.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Cerceve {
    pub x: f64,
    pub y: f64,
    pub olcek0: f64,
    pub olcek1: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Harita {
    #[serde(default)]
    pub tur: String,
    pub ayak: AyakBandi,
    pub boy: BoyKurali,
    /// Ayak basılamaz dikdörtgenler [x0, y0, x1, y1].
    #[serde(default)]
    pub yasak: Vec<[f64; 4]>,
    /// Varsayılan arka plan çerçevesi (s.py'deki zemin ayarı).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cerceve: Option<Cerceve>,
    /// Arka plandaki belirgin yatay çizgilerin y değerleri (resim pikseli).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cizgiler: Vec<f64>,
    #[serde(default)]
    pub not: String,
}

impl Harita {
    /// Derinliğe (0 arka .. 1 ön) göre ayak y'si ve ayakta boy, resim pikseli.
    pub fn derinlikte(&self, derin: f64) -> (f64, f64) {
        let d = derin.clamp(0.0, 1.0);
        (self.ayak.y_arka + (self.ayak.y_on - self.ayak.y_arka) * d, self.boy.arka + (self.boy.on - self.boy.arka) * d)
    }
}

/// Arka plan katmanının dönüşümü: harita (resim pikseli) -> sahne pikseli.
/// `degerlendir.rs` ile aynı sıra: önce içerik en/boy oranıyla katmanın yereline, sonra merkezli
/// ölçek + dönme, en son x,y kaydırması. `boyut`, `Icerik::Resim` alanındaki w/h'dir (0 ise sahne boyu).
#[derive(Clone, Debug, PartialEq)]
pub struct Donusum {
    pub x: f64,
    pub y: f64,
    pub olcek_x: f64,
    pub olcek_y: f64,
    pub donme: f64,
    pub merkez: [f64; 2],
    /// Katmanın yerel çizim boyu (içerik w/h).
    pub boyut: [f64; 2],
    /// Resmin doğal piksel boyu (haritanın koordinatları buradadır).
    pub gorsel: [f64; 2],
}

impl Donusum {
    /// Katmanın `t` anındaki (Anim değerleri; süren saat) dönüşümü.
    pub fn yeni(k: &Katman, t: f64, gorsel: [f64; 2], sahne: [f32; 2]) -> Donusum {
        let boyut = match &k.icerik {
            Icerik::Resim { w, h, .. } => [if *w > 0.0 { f64::from(*w) } else { f64::from(sahne[0]) }, if *h > 0.0 { f64::from(*h) } else { f64::from(sahne[1]) }],
            _ => [f64::from(sahne[0]), f64::from(sahne[1])],
        };
        Donusum {
            x: k.x.deger(t),
            y: k.y.deger(t),
            olcek_x: k.olcek_x.deger(t),
            olcek_y: k.olcek_y.deger(t),
            donme: k.donme.deger(t),
            merkez: [f64::from(k.merkez[0]), f64::from(k.merkez[1])],
            boyut,
            gorsel: [gorsel[0].max(1e-9), gorsel[1].max(1e-9)],
        }
    }

    /// Resim pikselini sahne pikseline çevirir.
    pub fn nokta(&self, gx: f64, gy: f64) -> [f64; 2] {
        let lx = gx * self.boyut[0] / self.gorsel[0];
        let ly = gy * self.boyut[1] / self.gorsel[1];
        let dx = (lx - self.merkez[0]) * self.olcek_x;
        let dy = (ly - self.merkez[1]) * self.olcek_y;
        let (s, c) = self.donme.to_radians().sin_cos();
        let rx = c * dx - s * dy;
        let ry = s * dx + c * dy;
        [rx + self.merkez[0] + self.x, ry + self.merkez[1] + self.y]
    }

    /// Sahne pikselinin resimdeki karşılığı (ters dönüşüm).
    pub fn gorsel_konum(&self, sx: f64, sy: f64) -> [f64; 2] {
        let u = sx - self.x - self.merkez[0];
        let v = sy - self.y - self.merkez[1];
        let (s, c) = self.donme.to_radians().sin_cos();
        let dx = c * u + s * v;
        let dy = -s * u + c * v;
        let lx = if self.olcek_x.abs() > 1e-12 { dx / self.olcek_x + self.merkez[0] } else { self.merkez[0] };
        let ly = if self.olcek_y.abs() > 1e-12 { dy / self.olcek_y + self.merkez[1] } else { self.merkez[1] };
        [lx * self.gorsel[0] / self.boyut[0], ly * self.gorsel[1] / self.boyut[1]]
    }

    /// Bir resim pikselinin sahnedeki dikey uzunluğu (boy ölçeği).
    pub fn boy_olcegi(&self) -> f64 {
        self.boyut[1] / self.gorsel[1] * self.olcek_y.abs()
    }
}

/// Kısayol: katmanın `t` anındaki dönüşümü.
pub fn katman_donusumu(k: &Katman, t: f64, gorsel: [f64; 2], sahne: [f32; 2]) -> Donusum {
    Donusum::yeni(k, t, gorsel, sahne)
}

/// Resim pikselindeki dikdörtgenin [x0,y0,x1,y1] sahne pikselindeki eksen hizalı karşılığı.
pub fn dortgen_sahnede(d: &Donusum, r: [f64; 4]) -> [f64; 4] {
    let k = [d.nokta(r[0], r[1]), d.nokta(r[2], r[1]), d.nokta(r[2], r[3]), d.nokta(r[0], r[3])];
    let x0 = k.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
    let x1 = k.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
    let y0 = k.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    let y1 = k.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
    [x0, y0, x1, y1]
}

/// Nokta dikdörtgenin içinde mi (kenarlar dahil).
pub fn nokta_iceride(r: &[f64; 4], p: [f64; 2]) -> bool {
    p[0] >= r[0] && p[0] <= r[2] && p[1] >= r[1] && p[1] <= r[3]
}

/// Resim yolunun haritasının yolu.
pub fn yan_yol(resim: &Path) -> PathBuf {
    let mut s = resim.as_os_str().to_owned();
    s.push(".harita.json");
    PathBuf::from(s)
}

/// Haritayı okur; yoksa Ok(None).
pub fn oku(resim: &Path) -> Result<Option<Harita>> {
    let y = yan_yol(resim);
    if !y.exists() {
        return Ok(None);
    }
    let m = std::fs::read_to_string(&y).with_context(|| format!("{} okunamadı", y.display()))?;
    Ok(Some(serde_json::from_str(m.trim_start_matches('\u{feff}')).with_context(|| format!("{} geçersiz", y.display()))?))
}

#[cfg(test)]
mod test {
    use super::*;
    use raven_model::Katman;

    fn katman() -> Katman {
        serde_json::from_value(serde_json::json!({
            "id": "arka", "ad": "arka", "x": 0, "y": -320,
            "olcek_x": [{"t": 0.0, "d": 1.6}, {"t": 2.0, "d": 1.64}],
            "olcek_y": [{"t": 0.0, "d": 1.6}, {"t": 2.0, "d": 1.64}],
            "merkez": [540, 960],
            "icerik": {"tur": "resim", "kaynak": "z.jpg", "w": 1080, "h": 1920}
        })).unwrap()
    }

    #[test]
    fn derinlik_bantta_arada() {
        let h = Harita {
            tur: "kenar".into(),
            ayak: AyakBandi { y_arka: 1180.0, y_on: 1500.0, x: [40.0, 1040.0] },
            boy: BoyKurali { arka: 380.0, on: 620.0 },
            yasak: vec![],
            cerceve: None,
            cizgiler: vec![],
            not: String::new(),
        };
        let (y, b) = h.derinlikte(0.5);
        assert!((y - 1340.0).abs() < 1e-9);
        assert!((b - 500.0).abs() < 1e-9);
        assert_eq!(h.derinlikte(2.0), (1500.0, 620.0));
    }

    #[test]
    fn donusum_degerlendir_sirasiyla_ayni() {
        let k = katman();
        let d = Donusum::yeni(&k, 0.0, [1080.0, 1920.0], [1080.0, 1920.0]);
        // (540,960) merkez + (0,-320) kaydırma = sahne (540, 640).
        let p = d.nokta(540.0, 960.0);
        assert!((p[0] - 540.0).abs() < 1e-6 && (p[1] - 640.0).abs() < 1e-6, "{p:?}");
        // Görünen üst-sol: resim (0,560) -> sahne (-324, 0).
        let q = d.nokta(0.0, 560.0);
        assert!((q[0] + 324.0).abs() < 1e-6 && q[1].abs() < 1e-6, "{q:?}");
        assert!((d.boy_olcegi() - 1.6).abs() < 1e-9);
        let geri = d.gorsel_konum(q[0], q[1]);
        assert!((geri[0] - 0.0).abs() < 1e-4 && (geri[1] - 560.0).abs() < 1e-4, "{geri:?}");
        // t=2'de ölçek 1.64.
        let d2 = Donusum::yeni(&k, 2.0, [1080.0, 1920.0], [1080.0, 1920.0]);
        assert!((d2.boy_olcegi() - 1.64).abs() < 1e-9);
    }

    #[test]
    fn kenar_haritasi_okunur() {
        let yol = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/veri/z_kenar_kp.jpg.harita.json");
        let metin = std::fs::read_to_string(&yol).unwrap();
        let h: Harita = serde_json::from_str(&metin).unwrap();
        assert_eq!(h.tur, "kenar");
        assert!(h.ayak.y_arka < h.ayak.y_on);
        assert_eq!(h.yasak.len(), 1);
        assert!(h.boy.on > 0.0 && h.boy.arka > 0.0);
        let c = h.cerceve.expect("cerceve yok");
        assert!((c.olcek0 - 1.6).abs() < 1e-6 && (c.olcek1 - 1.64).abs() < 1e-6);
        assert!(!h.cizgiler.is_empty());
    }

    #[test]
    fn yakinlasan_katman_ve_icerik_boyu() {
        let mut k = katman();
        k.icerik = Icerik::Resim { kaynak: "z.jpg".into(), w: 2160.0, h: 3840.0 };
        let d = Donusum::yeni(&k, 0.0, [1080.0, 1920.0], [1080.0, 1920.0]);
        // İçerik iki kat gösteriliyor: resim pikseli iki katı yerel piksele denk gelir.
        let q = d.nokta(270.0, 480.0);
        assert!((q[0] - 540.0).abs() < 1e-6 && (q[1] - 640.0).abs() < 1e-6, "{q:?}");
        assert!((d.boy_olcegi() - 3.2).abs() < 1e-9);
    }
}
