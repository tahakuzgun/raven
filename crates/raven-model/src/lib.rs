//! Raven proje dosyası (`*.raven.json`) ve bir andaki çizim listesini hesaplama.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub use raven_sahne as sahne;
pub use raven_sahne::{Hiza, Karisim, Maske, renk};

pub mod degerlendir;
pub mod dizin;
pub mod oturum;
pub use degerlendir::{BetikCalistir, BetikYok, Kare, Kutu, degerlendir, etkin_sahneler};
pub use oturum::{Durum, Git, Not};

pub const UZANTI: &str = ".raven.json";

fn bir() -> f64 {
    1.0
}
fn anim_bir() -> Anim {
    Anim::Sabit(1.0)
}
fn dogru() -> bool {
    true
}
fn sekiz_f32() -> f32 {
    8.0
}
fn on_iki_f32() -> f32 {
    12.0
}
fn bir_f32() -> f32 {
    1.0
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Proje {
    pub ad: String,
    #[serde(default)]
    pub kategori: String,
    #[serde(default)]
    pub etiketler: Vec<String>,
    pub genislik: u32,
    pub yukseklik: u32,
    pub fps: f64,
    /// Zemin rengi "#rrggbb".
    #[serde(default)]
    pub arka: String,
    /// Resim ve ses aranacak klasörler (proje dosyasına göre ya da tam yol).
    #[serde(default)]
    pub klasorler: Vec<String>,
    /// Görüntü izi, başlangıç sırasına göre.
    pub sahneler: Vec<Sahne>,
    #[serde(default)]
    pub ses: Vec<SesIzi>,
    /// Her şeyin üstündeki karartma (0..1), proje saatiyle.
    #[serde(default)]
    pub perde: Anim,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Sahne {
    pub id: String,
    pub ad: String,
    pub bas: f64,
    pub sure: f64,
    /// Girerken önceki sahnenin üstüne yumuşak geçiş (sn).
    #[serde(default)]
    pub gecis: f64,
    /// Hareket saatine eklenir (aynı sahne arka arkaya gelince kamera kaldığı yerden sürsün).
    #[serde(default)]
    pub kayma: f64,
    #[serde(default)]
    pub kamera: Option<Kamera>,
    #[serde(default = "anim_bir")]
    pub parlaklik: Anim,
    #[serde(default)]
    pub katmanlar: Vec<Katman>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Kamera {
    /// [yakınlık, odak x, odak y] durakları; aralarında kesmesiz dolaşır.
    #[serde(default)]
    pub yol: Vec<[f64; 3]>,
    /// Bir duraktan ötekine süre (sn).
    #[serde(default)]
    pub adim: f64,
    #[serde(default = "bir")]
    pub carpan: f64,
    /// `yol` boşsa: sabit odak noktası ve zamanla değişen yakınlık/kaydırma.
    #[serde(default)]
    pub odak: Option<[f64; 2]>,
    #[serde(default = "anim_bir")]
    pub yakinlik: Anim,
    #[serde(default)]
    pub x: Anim,
    #[serde(default)]
    pub y: Anim,
    #[serde(default)]
    pub davranislar: Vec<Davranis>,
}

impl Default for Kamera {
    fn default() -> Self {
        Kamera { yol: vec![], adim: 80.0, carpan: 1.0, odak: None, yakinlik: Anim::Sabit(1.0), x: Anim::default(), y: Anim::default(), davranislar: vec![] }
    }
}

/// Sabit sayı ya da anahtar kareler.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(untagged)]
pub enum Anim {
    Sabit(f64),
    Anahtarlar(Vec<Anahtar>),
}

impl Default for Anim {
    fn default() -> Self {
        Anim::Sabit(0.0)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Anahtar {
    pub t: f64,
    pub d: f64,
    /// Bu anahtardan sonrakine geçiş biçimi.
    #[serde(default)]
    pub e: Yumusatma,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Yumusatma {
    #[default]
    Dogrusal,
    Yumusak,
    Basamak,
}

impl Anim {
    pub fn deger(&self, t: f64) -> f64 {
        match self {
            Anim::Sabit(v) => *v,
            Anim::Anahtarlar(k) => {
                let Some(ilk) = k.first() else { return 0.0 };
                if t <= ilk.t {
                    return ilk.d;
                }
                for w in k.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    if t < b.t {
                        let u = ((t - a.t) / (b.t - a.t).max(1e-9)).clamp(0.0, 1.0);
                        let u = match a.e {
                            Yumusatma::Dogrusal => u,
                            Yumusatma::Yumusak => u * u * (3.0 - 2.0 * u),
                            Yumusatma::Basamak => 0.0,
                        };
                        return a.d + (b.d - a.d) * u;
                    }
                }
                k.last().map(|a| a.d).unwrap_or(0.0)
            }
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Ozellik {
    X,
    Y,
    Olcek,
    OlcekX,
    OlcekY,
    Donme,
    Opaklik,
}

/// Katmanın üstüne binen hareket. Saat: sahnenin süren saati.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "tur", rename_all = "lowercase")]
pub enum Davranis {
    /// + genlik * sin(hiz * t + faz). Sallanma, nefes. `pencere` = [başla, tam güç, inişe geç, bit] sn.
    Dalga { ozellik: Ozellik, genlik: f64, hiz: f64, #[serde(default)] faz: f64, #[serde(default)] pencere: Option<[f64; 4]> },
    /// + hiz * min(t, en_cok). Sürüklenme. en_cok 0 ise sınırsız.
    Surukle { ozellik: Ozellik, hiz: f64, #[serde(default)] en_cok: f64 },
    /// + genlik * alev titremesi (0..1). Mum, lamba, ocak.
    Alev { ozellik: Ozellik, genlik: f64, #[serde(default = "bir")] hiz: f64, #[serde(default)] i: f64 },
    /// Akıp başa dönen doku: (dx, dy) boyunca kayar, uçlarda görünmez olur. Akan su.
    Akis { dx: f64, dy: f64, donem: f64, #[serde(default)] faz: f64 },
    /// Kesilmiş tren: baktığı yöne akar, çıkar, `bekle` sn sonra öbür yandan girer.
    Tren { sol: f64, sag: f64, hiz: f64, bekle: f64, yon: f64 },
    /// Hazır giriş (belir, yuksel, in, soldan, sagdan, patla, buyu): sahnenin `t`. saniyesinde başlar.
    Gir { ad: String, #[serde(default)] t: f64, #[serde(default)] sure: f64 },
    /// Hazır çıkış (belir, asagi, yukari, sola, saga, kucul). `t` 0 ise sahne sonunda biter.
    Cik { ad: String, #[serde(default)] t: f64, #[serde(default)] sure: f64 },
    /// Sahne boyunca hazır hareket (yaklas, uzaklas, sola, saga, yukari, asagi, nefes, suzul, salla, titre).
    Hareket { ad: String, #[serde(default = "bir")] guc: f64 },
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Katman {
    pub id: String,
    pub ad: String,
    #[serde(default = "dogru")]
    pub gorunur: bool,
    #[serde(default)]
    pub kilitli: bool,
    #[serde(default)]
    pub x: Anim,
    #[serde(default)]
    pub y: Anim,
    #[serde(default = "anim_bir")]
    pub olcek_x: Anim,
    #[serde(default = "anim_bir")]
    pub olcek_y: Anim,
    /// Derece.
    #[serde(default)]
    pub donme: Anim,
    /// Dönme ve ölçek merkezi, katmanın yerel pikseli.
    #[serde(default)]
    pub merkez: [f32; 2],
    #[serde(default = "anim_bir")]
    pub opaklik: Anim,
    #[serde(default)]
    pub karisim: Karisim,
    #[serde(default)]
    pub maske: Option<Maske>,
    /// Kameradan bağımsız (ekran) katmanı.
    #[serde(default)]
    pub ekran: bool,
    #[serde(default)]
    pub davranislar: Vec<Davranis>,
    /// Elde tutulan nesne: konumu aynı sahnedeki hedef katmanı izler (x,y = hedef + dx,dy).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bagli: Option<Bagli>,
    /// `koy` komutuyla anlamla yerleştirilmiş karakter (TASARIM-SAHNE.md). Denetim bu bilgiyle havada duranı, taşanı bulur.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub koy: Option<KoyBilgi>,
    pub icerik: Icerik,
}

/// `koy` ile kurulan karakterin anlamsal yeri.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct KoyBilgi {
    /// Bağlı olduğu arka plan resminin kaynak adı (haritası `<kaynak>.harita.json`).
    #[serde(default)]
    pub zemin: String,
    /// Pozlar sırayla (çizim kaynak adları).
    #[serde(default)]
    pub pozlar: Vec<String>,
    /// Yatay yer, güvenli alanın oranı 0..1.
    #[serde(default)]
    pub yer: f64,
    /// Derinlik 0 (arka) .. 1 (ön).
    #[serde(default)]
    pub derin: f64,
    /// Kurulduğu andaki ayak noktası, sahne pikseli.
    #[serde(default)]
    pub ayak: [f64; 2],
    /// Gölge katmanının kimliği (varsa).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub golge: Option<String>,
    /// Karakter yatay aynalanarak kuruldu (`koy ... ayna`).
    #[serde(default)]
    pub ayna: bool,
}

/// Bağlı katmanın hedefi ve hedefe göre kaydırma (piksel).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Bagli {
    pub hedef: String,
    #[serde(default)]
    pub dx: f64,
    #[serde(default)]
    pub dy: f64,
}

/// Kalın dış çizgi, alta düşen gölge ve `*kelime*` vurgusu (karaoke altyazı).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct YaziEk {
    #[serde(default)]
    pub cizgi: String,
    #[serde(default)]
    pub kalinlik: f32,
    #[serde(default)]
    pub dusus: f32,
    #[serde(default)]
    pub vurgu: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "tur", rename_all = "lowercase")]
pub enum Icerik {
    /// w/h 0 ise sahne boyutu.
    Resim { kaynak: String, #[serde(default)] w: f32, #[serde(default)] h: f32 },
    /// İki çizim arasında gidip gelen poz.
    IkiPoz { a: String, b: String },
    /// Kare dizisi: `kareler` sırayla `fps` hızında oynar (yürüyen/koşan karakter, hazır efekt dizisi).
    /// `kip`: "dongu" (baştan), "gitgel" (ileri geri), "bir" (bir kez, son karede kalır). w/h 0 ise sahne boyutu.
    Dizi { kareler: Vec<String>, #[serde(default = "sekiz_f32")] fps: f32, #[serde(default)] kip: String, #[serde(default)] w: f32, #[serde(default)] h: f32 },
    Duz { renk: String, #[serde(default)] w: f32, #[serde(default)] h: f32 },
    /// Video dosyası. `ofset`: dosyanın kaçıncı saniyesinden. w/h 0 ise sahne boyutu.
    Video { kaynak: String, #[serde(default)] ofset: f64, #[serde(default)] w: f32, #[serde(default)] h: f32 },
    /// SVG yol verisi (M L Q C Z). `kirp` 0..1: çizginin baştan o kadarı çizilir. `kesik` = [dolu, boş].
    Sekil {
        yol: String, #[serde(default)] dolgu: String, #[serde(default)] cizgi: String, #[serde(default)] kalinlik: f32,
        #[serde(default = "anim_bir")] kirp: Anim, #[serde(default)] kesik: Option<[f32; 2]>,
    },
    /// `golge`: resim üstünde okunsun diye koyu kenarlık.
    Yazi { metin: String, #[serde(default)] font: String, boyut: f32, renk: String, #[serde(default)] hiza: Hiza, #[serde(default)] golge: bool, #[serde(default, skip_serializing_if = "Option::is_none")] ek: Option<Box<YaziEk>> },
    /// Yatayda sonsuz dönen manzara (pencere arkası). Karo eni w*olcek; resmin `ufuk_ic` satırı ekranda `ufuk`a gelir.
    Panorama { kaynak: String, w: f32, h: f32, ufuk_ic: f32, ufuk: f32, olcek: f32, hiz: f32, #[serde(default)] x0: f32, #[serde(default)] faz: f32 },
    Su { kaynak: String, x0: f32, x1: f32, y0: f32, y1: f32, genlik: f32, #[serde(default)] tam: bool },
    Yagmur { guc: f32 },
    Toz { x: f32, y: f32, w: f32, h: f32 },
    /// Buhar/duman/sis öbekleri (resimden).
    Buhar {
        kaynak: String, x: f32, y: f32, hx: f32, hy: f32, o0: f32, o1: f32, omur: f32, n: u32, guc: f32,
        #[serde(default = "bir_f32")] yassi: f32, #[serde(default)] tohum: String, #[serde(default)] kayma: f32,
    },
    /// Dört kare kanat çırpan kuş: `kaynak` + 0..3 + ".png". `tek_gecis`: ekrandan çıkınca geri dönmez.
    Kus { kaynak: String, x: f32, y: f32, boy: f32, hiz: f32, faz: f32, #[serde(default)] suzulur: bool, #[serde(default)] tek_gecis: bool },
    /// Konuşan ağız: `kapali` ve `acik` çizimler arasında. `zamanlar` [başla, bitir] aralıkları (sahne saati);
    /// aralık içinde `fps` hızında açılıp kapanır, aralık dışında kapalı durur. w/h 0 ise sahne boyutu.
    Agiz {
        kapali: String, acik: String, #[serde(default)] zamanlar: Vec<[f64; 2]>, #[serde(default = "on_iki_f32")] fps: f32,
        #[serde(default)] w: f32, #[serde(default)] h: f32,
    },
    Grup { katmanlar: Vec<Katman> },
    /// Gölgelendirici efekti: gömülü (parilti, renk, dalga, ates, huzme) ya da `efekt/<ad>.wgsl`.
    Efekt { ad: String, #[serde(default)] deger: Vec<f32>, #[serde(default)] resim: String, #[serde(default)] w: f32, #[serde(default)] h: f32 },
    /// Rust ile yazılmış sahne (gömülü ya da proje klasöründeki `betik/<ad>.rs`).
    Betik { ad: String, #[serde(default)] ayar: serde_json::Value },
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SesIzi {
    pub ad: String,
    #[serde(default = "bir_f32")]
    pub seviye: f32,
    #[serde(default)]
    pub sessiz: bool,
    #[serde(default)]
    pub klipler: Vec<SesKlip>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SesKlip {
    pub kaynak: String,
    /// Proje saatinde başlangıç (sn).
    pub bas: f64,
    pub sure: f64,
    /// Dosyanın kaçıncı saniyesinden.
    #[serde(default)]
    pub ofset: f64,
    #[serde(default = "bir_f32")]
    pub seviye: f32,
    #[serde(default)]
    pub giris: f32,
    #[serde(default)]
    pub cikis: f32,
    #[serde(default)]
    pub dongu: bool,
}

impl Proje {
    pub fn bos(ad: &str, genislik: u32, yukseklik: u32, fps: f64) -> Proje {
        Proje { ad: ad.into(), kategori: String::new(), etiketler: vec![], genislik, yukseklik, fps, arka: "#030308".into(), klasorler: vec!["varliklar".into()], sahneler: vec![], ses: vec![], perde: Anim::default() }
    }

    pub fn oku(yol: &Path) -> Result<Proje> {
        let metin = std::fs::read_to_string(yol).with_context(|| format!("proje okunamadı: {}", yol.display()))?;
        serde_json::from_str(metin.trim_start_matches('\u{feff}')).with_context(|| format!("proje bozuk: {}", yol.display()))
    }

    /// Yarım yazılmış dosya kalmasın diye önce yanına yazılır.
    pub fn yaz(&self, yol: &Path) -> Result<()> {
        let gecici = yol.with_extension("yazilyor");
        std::fs::write(&gecici, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&gecici, yol)?;
        Ok(())
    }

    /// Videonun boyu: son sahnenin ya da son ses klibinin bittiği an.
    pub fn sure(&self) -> f64 {
        let g = self.sahneler.iter().map(|s| s.bas + s.sure).fold(0.0, f64::max);
        let s = self.ses.iter().flat_map(|i| i.klipler.iter()).map(|k| k.bas + k.sure).fold(0.0, f64::max);
        g.max(s.min(g + 5.0)).max(if g == 0.0 { s } else { 0.0 })
    }

    pub fn kare_sayisi(&self) -> u64 {
        (self.sure() * self.fps + 0.5).floor() as u64
    }

    /// Bir kaynak adını dosya yoluna çevirir: tam yol, proje klasörü ya da `klasorler`.
    pub fn bul(&self, proje_dizini: &Path, kaynak: &str) -> Option<PathBuf> {
        let p = Path::new(kaynak);
        if p.is_absolute() {
            return p.exists().then(|| p.to_path_buf());
        }
        std::iter::once(proje_dizini.to_path_buf())
            .chain(self.klasorler.iter().map(|k| proje_dizini.join(k)))
            .map(|d| d.join(p))
            .find(|f| f.exists())
    }
}
