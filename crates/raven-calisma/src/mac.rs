//! Maç sahneleri: yayın açısı saha (`mac_saha`), kaleye önden yakın çekim (`mac_kale`), büyük kafa vuruşu
//! (`mac_kafa`). Eski stüdyodaki maç motorunun (Yayin, YakinKale, BuyukKafa) aynı hesaplarla Raven'a taşınmış hali.
//! Tasarım tuvali 1080x1920. Dünya metre: X kale çizgisinden sahaya (kale X=0), Y yan (+ uzak taraf), Z yukarı.
//! Zamanlar sahnenin kendi saati (sn).

use raven_sahne::{Boya, Cizim, Girdi, Hiza, Karisim, Maske, Mat, Renk, YolKomut, renk};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

const G: f32 = 1080.0;
const MX: f32 = 540.0;
const MY: f32 = 960.0;
const LACI: &str = "#1b2238";
const KREM: &str = "#f4e9d8";
const SARI: &str = "#ffe36a";
const ZEMIN_Y: f32 = 1470.0;
/// Saha sahnesinin tuval dışına taşan payı (yatay sürüm için).
const TASMA: f32 = 900.0;

// ───── ayarlar ─────

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
struct KaleOlcu {
    x0: f32,
    x1: f32,
    ust: f32,
    alt: f32,
}

/// Her sahnede ortak: çizim klasörü ve zemin resimleri.
#[derive(Deserialize, Clone, Default)]
#[serde(default)]
struct Ortak {
    /// Oyuncu çizimlerinin klasörü (`<kim>_<poz>.webp|png`, istersen `s_` önekli).
    klasor: String,
    klasorler: Vec<String>,
    top_resim: String,
    tribun: String,
    cim: String,
    /// Tribün resminde tribünün bittiği yükseklik oranı.
    pano: Option<f32>,
    kale_resim: String,
    kale: Option<KaleOlcu>,
    font: String,
    #[serde(rename = "_proje")]
    proje: String,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
struct Oyuncu {
    kim: String,
    /// [t, X, Y, (Z)]
    yol: Vec<Vec<f32>>,
    /// Boy, metre.
    boy: Option<f32>,
    ad: Option<String>,
    renk: Option<String>,
    et: Option<[f32; 2]>,
    /// [t0, t1, poz]. Ad `*` ile bitiyorsa kare dizisi (`poz_1`, `poz_2`, ...).
    poz: Vec<(f32, f32, String)>,
    kos: Option<Vec<String>>,
    dur: Option<String>,
    /// Hiç aynalama (formada yazı varsa): çizim olduğu gibi. Sola giden için sola bakan takım ver.
    aynasiz: bool,
    /// Sola bakan çizim takımının adı (`kim` sağa bakan). Verilirse hiç aynalanmaz: sola giden bu takımla çizilir.
    ters: Option<String>,
    /// Bir tam koşu çevriminde gidilen yol, metre (verilmezse kare sayısına göre).
    cevrim: Option<f32>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SahaAyar {
    sag: bool,
    /// [t, odak] ya da eski biçim [t, 0, odak]. Odak 6400 yakın, 4000 geniş.
    kam: Vec<Vec<f32>>,
    gec: f32,
    kx: Vec<Vec<f32>>,
    kilit: Option<[f32; 3]>,
    /// Kamera kale çizgisine bu metreden fazla yaklaşmaz (2 civarı: direkler üst üste binmez).
    xmin: Option<f32>,
    /// Ekranda görünen yatay aralık (yatay sürümde geniş verilir); isim etiketleri buna göre çıkar.
    pencere: Option<[f32; 2]>,
    #[serde(alias = "byMax")]
    ymax: Option<f32>,
    top: Vec<Vec<f32>>,
    gol: Option<f32>,
    skor: Option<String>,
    ust: Vec<(f32, f32, String)>,
    oyuncular: Vec<Oyuncu>,
    hakem: Option<String>,
    aksam: bool,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Kaleci {
    hazir: String,
    hazir_ayna: bool,
    atla: String,
    /// Dalıştan sonra yerde yatan poz.
    yerde: String,
    yon: f32,
    dalis: f32,
    uzak: Option<f32>,
    x0: Option<f32>,
    ad: Option<String>,
    renk: Option<String>,
    /// `atla` ve `yerde` sola dalışta da aynalanmaz (çizim zaten sola bakıyor).
    aynasiz: bool,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Vurucu {
    poz: String,
    x: f32,
    /// Koşarak gelir: başlangıç x'i. Verilmezse yerinde durur.
    x0: Option<f32>,
    /// Koşu kareleri (verilmezse `<kim>_kosA/C/B/D`).
    kos: Option<Vec<String>>,
    /// Sola koşarken aynalanmasın (formada yazı varsa).
    aynasiz: bool,
    h: Option<f32>,
    ayna: bool,
    ad: Option<String>,
    renk: Option<String>,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
struct Onde {
    poz: String,
    x: f32,
    y: f32,
    h: f32,
    ayna: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Dokun {
    t: f32,
    gx: f32,
    gz: f32,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Sonra {
    t: f32,
    poz: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct KaleAyar {
    /// Topun ayaktan/kafadan çıktığı an ve hedefe vardığı an.
    vur: f32,
    gol: f32,
    /// gx -1 sol direk .. +1 sağ direk, gz 0 yer .. 1 üst direk.
    hedef: [f32; 2],
    cikis: Option<[f32; 3]>,
    kaleci: Option<Kaleci>,
    vurucu: Option<Vurucu>,
    vurucu_sonra: Option<Sonra>,
    onde: Option<Onde>,
    dokun: Option<Dokun>,
    disari: bool,
    direk: bool,
    tut: bool,
    kafa: Option<[f32; 2]>,
    orta: Option<[f32; 2]>,
    tepe: Option<f32>,
    ust: Option<String>,
    alt: Option<String>,
    skor: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct KafaAyar {
    poz: String,
    vur: f32,
    ayna: bool,
    alin: Option<[f32; 2]>,
    gel: Option<[f32; 3]>,
    git: Option<[f32; 3]>,
    tepe: Option<f32>,
    etiket: Option<String>,
    renk: Option<String>,
    yuk: Option<f32>,
    kaleci: Option<String>,
    kx: Option<f32>,
}

// ───── dosyalar ─────

#[derive(Clone, Copy)]
struct Kutu {
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    en: f32,
    boy: f32,
}

type Onbellek = Mutex<HashMap<PathBuf, (SystemTime, Option<Kutu>)>>;
static KUTULAR: LazyLock<Onbellek> = LazyLock::new(Default::default);

/// Saydam resmin dolu kutusu (bir kez ölçülür).
fn kutu(yol: &Path) -> Option<Kutu> {
    let degisme = std::fs::metadata(yol).and_then(|m| m.modified()).ok()?;
    if let Some((d, k)) = KUTULAR.lock().ok()?.get(yol)
        && *d == degisme
    {
        return *k;
    }
    let k = image::open(yol).ok().and_then(|r| {
        let r = r.into_rgba8();
        let (w, h) = r.dimensions();
        let (mut x0, mut x1, mut y0, mut y1) = (w, 0u32, h, 0u32);
        for (x, y, p) in r.enumerate_pixels() {
            if p.0[3] > 24 {
                x0 = x0.min(x);
                x1 = x1.max(x + 1);
                y0 = y0.min(y);
                y1 = y1.max(y + 1);
            }
        }
        (x1 > x0 && y1 > y0).then(|| {
            Kutu { x0: x0 as f32, x1: x1 as f32, y0: y0 as f32, y1: y1 as f32, en: w as f32, boy: h as f32 }
        })
    });
    KUTULAR.lock().ok()?.insert(yol.to_path_buf(), (degisme, k));
    k
}

struct Dosyalar {
    klasorler: Vec<PathBuf>,
    eski: PathBuf,
    font: String,
}

impl Dosyalar {
    fn yeni(o: &Ortak) -> Dosyalar {
        let proje = PathBuf::from(&o.proje);
        let coz = |s: &str| if Path::new(s).is_absolute() { PathBuf::from(s) } else { proje.join(s) };
        let mut klasorler: Vec<PathBuf> = std::iter::once(&o.klasor).chain(&o.klasorler).filter(|s| !s.is_empty()).map(|s| coz(s)).collect();
        klasorler.push(proje.join("varliklar"));
        klasorler.push(proje);
        // Eski maç videolarının yazı tipi.
        let paytone = crate::calisma::kok().join("RavenStudio/varliklar/PaytoneOne.ttf");
        let font = match &o.font {
            f if !f.is_empty() => f.clone(),
            _ if paytone.is_file() => metin(&paytone),
            _ => "kalin".to_string(),
        };
        Dosyalar { klasorler, eski: crate::calisma::kok().join("Studyo/public/kisa/bs"), font }
    }

    /// Dosya adını klasörlerde arar; tam yol verilmişse onu kullanır.
    fn bul(&self, ad: &str) -> Option<PathBuf> {
        let p = Path::new(ad);
        if p.is_absolute() {
            return p.exists().then(|| p.to_path_buf());
        }
        self.klasorler.iter().map(|k| k.join(ad)).find(|y| y.is_file())
    }

    /// Poz çizimi: `s_<ad>` ya da `<ad>`, webp ya da png.
    fn poz(&self, ad: &str) -> Option<PathBuf> {
        if ad.is_empty() {
            return None;
        }
        [format!("s_{ad}.webp"), format!("s_{ad}.png"), format!("{ad}.webp"), format!("{ad}.png")].iter().find_map(|d| self.bul(d))
    }

    /// Verilen resim yoksa eski maç videolarının hazır resmi.
    fn zemin(&self, ad: &str, yedek: &str) -> Option<PathBuf> {
        if !ad.is_empty() {
            return self.bul(ad);
        }
        Some(self.eski.join(yedek)).filter(|y| y.is_file())
    }
}

fn metin(y: &Path) -> String {
    y.to_string_lossy().replace('\\', "/")
}

// ───── çizim parçaları ─────

fn alfa(c: &str, a: f32) -> Renk {
    let c = renk(c);
    [c[0], c[1], c[2], c[3] * a]
}

fn resim(yol: &Path, mat: Mat, w: f32, h: f32, opaklik: f32, maske: Option<Maske>) -> Cizim {
    Cizim::Resim { kaynak: metin(yol), mat, boyut: [w, h], opaklik, karisim: Karisim::Normal, maske, ikinci: None }
}

fn yol(komutlar: Vec<YolKomut>, dolgu: Option<Renk>, cizgi: Option<(Renk, f32)>) -> Cizim {
    Cizim::Yol { mat: Mat::BIRIM, komutlar, dolgu: dolgu.map(Boya::Renk), cizgi: cizgi.map(|(c, w)| (Boya::Renk(c), w, true)), opaklik: 1.0, karisim: Karisim::Normal }
}

fn cokgen(n: &[(f32, f32)], kapali: bool) -> Vec<YolKomut> {
    let mut v: Vec<YolKomut> = n.iter().enumerate().map(|(i, &(x, y))| if i == 0 { YolKomut::M(x, y) } else { YolKomut::L(x, y) }).collect();
    if kapali {
        v.push(YolKomut::Z);
    }
    v
}

fn elips(cx: f32, cy: f32, rx: f32, ry: f32, c: Renk) -> Cizim {
    let (kx, ky) = (rx * 0.5523, ry * 0.5523);
    let v = vec![
        YolKomut::M(cx + rx, cy),
        YolKomut::C(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry),
        YolKomut::C(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy),
        YolKomut::C(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry),
        YolKomut::C(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy),
        YolKomut::Z,
    ];
    yol(v, Some(c), None)
}

fn golge(x: f32, y: f32, w: f32, a: f32) -> Cizim {
    elips(x, y, w / 2.0, w * 0.075, alfa("#070b16", a))
}

fn yuvarlak(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<YolKomut> {
    let k = r * 0.4477;
    vec![
        YolKomut::M(x + r, y),
        YolKomut::L(x + w - r, y),
        YolKomut::C(x + w - k, y, x + w, y + k, x + w, y + r),
        YolKomut::L(x + w, y + h - r),
        YolKomut::C(x + w, y + h - k, x + w - k, y + h, x + w - r, y + h),
        YolKomut::L(x + r, y + h),
        YolKomut::C(x + k, y + h, x, y + h - k, x, y + h - r),
        YolKomut::L(x, y + r),
        YolKomut::C(x, y + k, x + k, y, x + r, y),
        YolKomut::Z,
    ]
}

fn yazi(d: &Dosyalar, m: &str, x: f32, ust: f32, boyut: f32, c: Renk) -> Cizim {
    Cizim::Yazi { mat: Mat::otele(x, ust), metin: m.to_string(), font: d.font.clone(), boyut, boya: Boya::Renk(c), hiza: Hiza::Orta, opaklik: 1.0, karisim: Karisim::Normal }
}

type Yuzler = Mutex<HashMap<String, Option<fontdue::Font>>>;
static YUZLER: LazyLock<Yuzler> = LazyLock::new(Default::default);

/// Yazının gerçek genişliği (piksel).
fn en(d: &Dosyalar, m: &str, boyut: f32) -> f32 {
    let tahmin = m.chars().count() as f32 * boyut * 0.6;
    let Ok(mut yuzler) = YUZLER.lock() else { return tahmin };
    let yuz = yuzler.entry(d.font.clone()).or_insert_with(|| {
        let yol = d.bul(&d.font).unwrap_or_else(|| PathBuf::from("C:/Windows/Fonts/segoeuib.ttf"));
        std::fs::read(yol).ok().and_then(|b| fontdue::Font::from_bytes(b, fontdue::FontSettings::default()).ok())
    });
    yuz.as_ref().map_or(tahmin, |f| m.chars().map(|c| f.metrics(c, boyut).advance_width).sum())
}

/// Kutulu yazı. `etiket`: isim etiketi (y alt kenar), değilse üst başlık (y üst kenar).
#[allow(clippy::too_many_arguments)]
fn kutulu(d: &Dosyalar, m: &str, x: f32, y: f32, boyut: f32, zemin: &str, yazi_rengi: &str, olcek: f32, etiket: bool, cikti: &mut Vec<Cizim>) {
    let (yan, ust_pay, alt_pay, kenar, kose, golge_y) = if etiket { (16.0, 2.0, 6.0, 5.0, 16.0, 5.0) } else { (26.0, 8.0, 11.0, 6.0, 24.0, 7.0) };
    let mut boyut = boyut;
    let mut tw = en(d, m, boyut);
    if tw > 940.0 {
        boyut *= 940.0 / tw;
        tw = 940.0;
    }
    let (w, h) = (tw + 2.0 * (yan + kenar), boyut * 1.1 + ust_pay + alt_pay + 2.0 * kenar);
    let ust = if etiket { y - h } else { y };
    let mut v = vec![
        yol(yuvarlak(x - w / 2.0, ust + golge_y, w, h, kose), Some(renk(LACI)), None),
        yol(yuvarlak(x - w / 2.0, ust, w, h, kose), Some(renk(LACI)), None),
        yol(yuvarlak(x - w / 2.0 + kenar, ust + kenar, w - 2.0 * kenar, h - 2.0 * kenar, kose - kenar), Some(renk(zemin)), None),
        yazi(d, m, x, ust + kenar + ust_pay + boyut * 0.19, boyut, renk(yazi_rengi)),
    ];
    let don = Mat::merkezli(x, if etiket { y } else { ust + h / 2.0 }, Mat::olcekle(olcek, olcek));
    v.iter_mut().for_each(|c| c.donustur(don));
    cikti.append(&mut v);
}

fn sinirla(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}
fn yumusak(q: f32) -> f32 {
    q * q * (3.0 - 2.0 * q)
}
fn geri(q: f32) -> f32 {
    let (c1, c3) = (2.0f32, 3.0f32);
    1.0 + c3 * (q - 1.0).powi(3) + c1 * (q - 1.0).powi(2)
}
fn solma(u: f32, bas: f32, bitis: f32, gir: f32, cik: f32) -> f32 {
    yumusak(sinirla((u - bas) / gir)) * yumusak(sinirla((bitis - u) / cik))
}

fn etiket(d: &Dosyalar, t: f32, bas: f32, bitis: f32, x: f32, y: f32, m: &str, zemin: &str, boyut: f32, cikti: &mut Vec<Cizim>) {
    if t < bas || t > bitis {
        return;
    }
    kutulu(d, m, x, y, boyut, zemin, "#ffffff", geri(sinirla((t - bas) / 0.18)).max(0.01), true, cikti);
}

fn baslik(d: &Dosyalar, t: f32, bas: f32, bitis: f32, y: f32, m: &str, boyut: f32, zemin: &str, yazi_rengi: &str, cikti: &mut Vec<Cizim>) {
    if t < bas || t > bitis {
        return;
    }
    let ilk = cikti.len();
    kutulu(d, m, MX, y, boyut, zemin, yazi_rengi, 1.0 + 0.12 * (-(t - bas) * 10.0).exp(), false, cikti);
    let op = solma(t, bas, bitis, 0.12, 0.12);
    if op < 0.999 {
        let icerik = cikti.split_off(ilk);
        cikti.push(Cizim::Grup { icerik, opaklik: op, karisim: Karisim::Normal, parlaklik: 1.0, bulanik: 0.0, taban: None, kirp: None });
    }
}

fn buyuk_skor(d: &Dosyalar, t: f32, bas: f32, skor: &str, y: f32, cikti: &mut Vec<Cizim>) {
    if t < bas {
        return;
    }
    let boyut = 210.0;
    let mut v = vec![yazi(d, skor, MX, y + 11.0, boyut, renk(LACI))];
    for i in 0..16 {
        let a = i as f32 / 16.0 * std::f32::consts::TAU;
        v.push(yazi(d, skor, MX + 9.0 * a.cos(), y + 9.0 * a.sin(), boyut, renk(LACI)));
    }
    v.push(yazi(d, skor, MX, y, boyut, renk("#ffffff")));
    let s = 1.0 + 0.16 * (-(t - bas) * 8.0).exp();
    let don = Mat::merkezli(MX, y + boyut * 0.4, Mat::olcekle(s, s));
    v.iter_mut().for_each(|c| c.donustur(don));
    cikti.append(&mut v);
}

/// Bir pozun ekrandaki yerleşimi.
struct Kart<'a> {
    ad: &'a str,
    ax: f32,
    ay: f32,
    h: f32,
    ayna: bool,
    sx: f32,
    sy: f32,
}

impl<'a> Kart<'a> {
    fn yeni(ad: &'a str, ax: f32, ay: f32, h: f32) -> Kart<'a> {
        Kart { ad, ax, ay, h, ayna: false, sx: 1.0, sy: 1.0 }
    }
}

/// Boy ölçüsü: oyuncunun duruş pozu (aynı sayfadaki pozlarda kafa büyüyüp küçülmesin).
fn olcu(d: &Dosyalar, ad: &str) -> Option<(PathBuf, Kutu, f32, bool)> {
    let y = d.poz(ad)?;
    let b = kutu(&y)?;
    // Kare dizisi (`..._3`): bütün kareler ilk karenin ölçüsü ve ayak noktasıyla çizilir, titremez.
    if let Some((kok, n)) = ad.rsplit_once('_')
        && n.parse::<u32>().is_ok()
        && let Some(ilk) = d.poz(&format!("{kok}_1")).and_then(|r| kutu(&r))
        && (ilk.en - b.en).abs() < 1.0
        && (ilk.boy - b.boy).abs() < 1.0
    {
        return Some((y, ilk, (ilk.y1 - ilk.y0).max(1.0), true));
    }
    let kim = ad.split('_').next().unwrap_or(ad);
    let dur = d.poz(&format!("{kim}_dur")).and_then(|r| kutu(&r)).filter(|r| (r.en - b.en).abs() < 1.0 && (r.boy - b.boy).abs() < 1.0);
    // Koşu çevrimi karesi (`_k3`): yer ve yatay merkez `dur`dan alınır, karenin tuvaldeki yeri korunur. Kendi
    // kutusuna göre oturtulursa gövde ileri geri titrer ve havadaki kare yere yapışır (koşan topallar).
    let cevrim_karesi = ad.rsplit_once("_k").is_some_and(|(_, n)| n.parse::<u32>().is_ok());
    if cevrim_karesi
        && let Some(r) = d.poz(&format!("{kim}_dur")).and_then(|r| kutu(&r)).filter(|r| (r.en - b.en).abs() < 1.0 && (r.boy - b.boy).abs() < 1.0)
    {
        let boy = (r.y1 - r.y0).max(1.0);
        return Some((y, r, boy, true));
    }
    let boy = dur.map_or(b.y1 - b.y0, |r| r.y1 - r.y0);
    Some((y, b, boy.max(1.0), dur.is_some()))
}

fn kart(d: &Dosyalar, k: Kart, cikti: &mut Vec<Cizim>) {
    let Some((y, b, boy, _)) = olcu(d, k.ad) else { return };
    let o = k.h / boy;
    let sgn = if k.ayna { -1.0 } else { 1.0 };
    let mat = Mat::otele(k.ax, k.ay).carp(Mat::olcekle(sgn * o * k.sx, o * k.sy)).carp(Mat::otele(-(b.x0 + b.x1) / 2.0, -b.y1));
    cikti.push(resim(&y, mat, b.en, b.boy, 1.0, None));
}

/// Pozun kutusundaki bir noktanın (0-1) ekrandaki yeri.
fn kart_nokta(d: &Dosyalar, ad: &str, ax: f32, ay: f32, h: f32, ayna: bool, fx: f32, fy: f32) -> (f32, f32) {
    let Some((_, b, boy, _)) = olcu(d, ad) else { return (ax, ay - h) };
    let o = h / boy;
    let cx = (b.x0 + b.x1) / 2.0 * o;
    let px = (b.x0 + fx * (b.x1 - b.x0)) * o;
    let py = (b.y0 + fy * (b.y1 - b.y0)) * o;
    (if ayna { ax - (px - cx) } else { ax + (px - cx) }, ay - b.y1 * o + py)
}

fn top_ciz(d: &Dosyalar, o: &Ortak, x: f32, y: f32, r: f32, donme: f32, cikti: &mut Vec<Cizim>) {
    match d.zemin(&o.top_resim, "top.webp").and_then(|y| image::image_dimensions(&y).ok().map(|b| (y, b))) {
        Some((yol_, (w, h))) => {
            let (w, h) = (w as f32, h as f32);
            let mat = Mat::otele(x, y).carp(Mat::dondur(donme)).carp(Mat::olcekle(2.0 * r / w, 2.0 * r / h)).carp(Mat::otele(-w / 2.0, -h / 2.0));
            cikti.push(resim(&yol_, mat, w, h, 1.0, None));
        }
        None => cikti.push(elips(x, y, r, r, renk("#ffffff"))),
    }
}

/// Zaman yolu: satırlar [t, değerler...]; aradaki an doğrusal (ya da yumuşak).
fn ara(v: &[Vec<f32>], t: f32, yumusat: bool) -> Vec<f32> {
    let deger = |i: usize| v[i][1..].to_vec();
    if v.is_empty() {
        return vec![0.0; 3];
    }
    if t <= v[0][0] {
        return deger(0);
    }
    for w in v.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if t <= b[0] {
            let q = (t - a[0]) / (b[0] - a[0]).max(1e-6);
            let q = if yumusat { yumusak(q) } else { q };
            return a.iter().enumerate().skip(1).map(|(j, &x)| x + (b.get(j).copied().unwrap_or(x) - x) * q).collect();
        }
    }
    deger(v.len() - 1)
}

fn uc(v: &[f32]) -> (f32, f32, f32) {
    (v.first().copied().unwrap_or(0.0), v.get(1).copied().unwrap_or(0.0), v.get(2).copied().unwrap_or(0.0))
}

// ───── yayın açısı ─────

const CY: f32 = -40.0;
const CZ: f32 = 8.0;
const YK_SY: f32 = 930.0;
const TOP_EKRAN: f32 = 1330.0;

#[derive(Clone, Copy)]
struct Kam {
    cx: f32,
    f: f32,
    sag: bool,
    sy: f32,
}

impl Kam {
    /// Dünya noktasının ekran yeri ve o derinlikteki 1 metrenin piksel karşılığı.
    fn yans(&self, x: f32, y: f32, z: f32) -> (f32, f32, f32) {
        let a = CZ.atan2(-CY);
        let (sa, ca) = a.sin_cos();
        let derin = y - CY;
        let v = z - CZ;
        let zc = derin * ca - v * sa;
        let yc = derin * sa + v * ca;
        let o = self.f / zc;
        (MX + if self.sag { -1.0 } else { 1.0 } * (x - self.cx) * o, self.sy - yc * o, o)
    }
    fn nok(&self, x: f32, y: f32, z: f32) -> (f32, f32) {
        let p = self.yans(x, y, z);
        (p.0, p.1)
    }
}

fn tribun_ciz(d: &Dosyalar, o: &Ortak, k: &Kam, cikti: &mut Vec<Cizim>) {
    let Some(y) = d.zemin(&o.tribun, "z_yayin.jpg") else { return };
    let Ok((iw, ih)) = image::image_dimensions(&y) else { return };
    let p0 = k.yans(-16.0, 40.0, 0.0);
    let p3 = k.yans(-16.0, 40.0, 3.0);
    let mpx = (p0.1 - p3.1) / 3.0;
    let ust = 30.0 * mpx * 0.45 * (5400.0 / k.f).clamp(1.0, 2.0);
    let h = ust / o.pano.unwrap_or(0.661);
    let w = h * iw as f32 / ih as f32;
    for i in -3..=7 {
        let sol = if k.sag { p0.0 - w * (i + 1) as f32 } else { p0.0 + w * i as f32 };
        let ters = (i + 2) % 2 == 1;
        let mat = if ters { Mat::otele(sol + w + 1.0, p0.1 - ust).carp(Mat::olcekle(-1.0, 1.0)) } else { Mat::otele(sol - 1.0, p0.1 - ust) };
        // Tuvalin iki yanında da pay: yatay projede saha 16:9 pencereye oturtulunca tribün boş kalmasın.
        if sol < G + TASMA && sol + w > -TASMA {
            cikti.push(resim(&y, mat, w + 2.0, h, 1.0, None));
        }
    }
}

fn saha_ciz(o: &Ortak, k: &Kam, cikti: &mut Vec<Cizim>) {
    let acik = if o.cim.is_empty() { "#45b21b" } else { &o.cim };
    let yakin = (CY + 3.0).max(-45.0);
    for i in -8i32..22 {
        let a = i as f32 * 5.5;
        let b = a + 5.5;
        let c = if i.rem_euclid(2) == 1 { renk(acik) } else { renk("#379420") };
        cikti.push(yol(cokgen(&[k.nok(a, yakin, 0.0), k.nok(b, yakin, 0.0), k.nok(b, 40.0, 0.0), k.nok(a, 40.0, 0.0)], true), Some(c), None));
    }
    let cizgi = |n: &[(f32, f32)]| {
        let orta = n[n.len() / 2];
        let w = (0.13 * k.yans(orta.0, orta.1, 0.0).2).max(3.0);
        let e: Vec<(f32, f32)> = n.iter().map(|&(x, y)| k.nok(x, y, 0.0)).collect();
        yol(cokgen(&e, false), None, Some((renk("#f4f7f2"), w)))
    };
    let yay = |cx: f32, cy: f32, r: f32, a0: f32, a1: f32, n: usize| -> Vec<(f32, f32)> {
        (0..=n)
            .map(|i| {
                let a = a0 + (a1 - a0) * i as f32 / n as f32;
                (cx + r * a.cos(), cy + r * a.sin())
            })
            .collect()
    };
    use std::f32::consts::{PI, TAU};
    let dd = (5.5f32 / 9.15).acos();
    for n in [
        vec![(0.0, 34.0), (105.0, 34.0)],
        vec![(0.0, -34.0), (105.0, -34.0)],
        vec![(0.0, -34.0), (0.0, 34.0)],
        vec![(0.0, -20.16), (16.5, -20.16), (16.5, 20.16), (0.0, 20.16)],
        vec![(0.0, -9.16), (5.5, -9.16), (5.5, 9.16), (0.0, 9.16)],
        yay(11.0, 0.0, 9.15, -dd, dd, 24),
        yay(11.0, 0.0, 0.11, 0.0, TAU, 10),
        vec![(52.5, -34.0), (52.5, 34.0)],
        yay(52.5, 0.0, 9.15, PI / 2.0, PI * 1.5, 30),
    ] {
        cikti.push(cizgi(&n));
    }
}

fn kale_arka(k: &Kam, esne: f32, cikti: &mut Vec<Cizim>) {
    let bx = -1.8 - esne;
    let q = |x: f32, y: f32, z: f32| k.nok(x, y, z);
    let o = k.yans(0.0, 0.0, 0.0).2;
    let kal = 1.6 * (o / 45.0).max(1.0);
    let beyaz = |a: f32| [1.0, 1.0, 1.0, a];
    cikti.push(yol(cokgen(&[q(bx, -3.66, 0.0), q(bx, -3.66, 2.0), q(bx, 3.66, 2.0), q(bx, 3.66, 0.0)], true), Some(beyaz(0.13)), None));
    cikti.push(yol(cokgen(&[q(0.0, 3.66, 0.0), q(0.0, 3.66, 2.44), q(bx, 3.66, 2.0), q(bx, 3.66, 0.0)], true), Some(beyaz(0.1)), None));
    cikti.push(yol(cokgen(&[q(0.0, -3.66, 2.44), q(0.0, 3.66, 2.44), q(bx, 3.66, 2.0), q(bx, -3.66, 2.0)], true), Some(beyaz(0.1)), None));
    let mut y = -3.66;
    while y <= 3.67 {
        cikti.push(yol(cokgen(&[q(bx, y, 0.0), q(bx, y, 2.0), q(0.0, y, 2.44)], false), None, Some((beyaz(0.55), kal))));
        y += 0.45;
    }
    let mut z = 0.3;
    while z < 2.0 {
        cikti.push(yol(cokgen(&[q(0.0, 3.66, z * 1.22), q(bx, 3.66, z), q(bx, -3.66, z), q(0.0, -3.66, z * 1.22)], false), None, Some((beyaz(0.5), kal))));
        z += 0.35;
    }
    let mut x = -0.35;
    while x > bx {
        let h = 2.44 - 0.44 * x / bx;
        cikti.push(yol(cokgen(&[q(x, 3.66, 0.0), q(x, 3.66, h), q(x, -3.66, h)], false), None, Some((beyaz(0.45), kal * 0.9))));
        x -= 0.35;
    }
    let direk = cokgen(&[q(0.0, 3.66, 0.0), q(0.0, 3.66, 2.44), q(0.0, -3.66, 2.44)], false);
    cikti.push(yol(direk.clone(), None, Some((renk(LACI), 0.2 * o + 5.0))));
    cikti.push(yol(direk, None, Some((renk("#ffffff"), 0.14 * o))));
}

fn kale_on(k: &Kam, cikti: &mut Vec<Cizim>) {
    let o = k.yans(0.0, -3.66, 0.0).2;
    let a = k.nok(0.0, -3.66, 0.0);
    let b = k.nok(0.0, -3.66, 2.44);
    cikti.push(yol(cokgen(&[a, b, k.nok(-1.8, -3.66, 2.0), k.nok(-1.8, -3.66, 0.0)], true), Some([1.0, 1.0, 1.0, 0.1]), None));
    cikti.push(yol(cokgen(&[a, b], false), None, Some((renk(LACI), 0.2 * o + 5.0))));
    cikti.push(yol(cokgen(&[a, b], false), None, Some((renk("#ffffff"), 0.14 * o))));
}

fn yol_boyu(v: &[Vec<f32>], t: f32) -> f32 {
    let Some(ilk) = v.first() else { return 0.0 };
    let t0 = ilk[0];
    if t <= t0 {
        return 0.0;
    }
    let n = ((t - t0) / 0.05).ceil().max(1.0) as usize;
    let mut p = uc(&ara(v, t0, false));
    let mut s = 0.0;
    for i in 1..=n {
        let q = uc(&ara(v, t0 + (t - t0) * i as f32 / n as f32, false));
        s += (q.0 - p.0).hypot(q.1 - p.1);
        p = q;
    }
    s
}

/// `ad*` ise kare dizisinin o anki karesi.
fn dizi_karesi(d: &Dosyalar, ad: &str, t: f32, t0: f32, t1: f32) -> String {
    let Some(kok) = ad.strip_suffix('*') else { return ad.to_string() };
    let n = (1..=64).take_while(|i| d.poz(&format!("{kok}_{i}")).is_some()).count();
    if n == 0 {
        return kok.to_string();
    }
    // Süresi belli poz aralığa yayılır; ucu açık poz saniyede 12 kare ve son karede kalır.
    let i = if t1 < 90.0 { ((t - t0) / (t1 - t0).max(0.01) * n as f32) as usize } else { ((t - t0) * 12.0) as usize };
    format!("{kok}_{}", i.min(n - 1) + 1)
}

const BOY_YATAY: [&str; 5] = ["atla", "tokat", "timsah", "dalis", "kurtar"];

/// `<kim>_k1`, `_k2`... diye sıralı koşu kareleri. 6 ve üstü varsa koşu çevrimi budur (4 kareli `kosA..D` yerine).
fn uzun_kos(d: &Dosyalar, kim: &str) -> Vec<String> {
    (1..=16).map(|i| format!("{kim}_k{i}")).take_while(|a| d.poz(a).is_some()).collect()
}

fn oyuncu_ciz(d: &Dosyalar, k: &Kam, o: &Oyuncu, t: f32, top_x: f32, [sol, sag]: [f32; 2], ust_yazi: &mut Vec<Cizim>) -> Vec<Cizim> {
    let mut v = Vec::new();
    let (x, y, z) = uc(&ara(&o.yol, t, false));
    let (x0, y0, _) = uc(&ara(&o.yol, t - 0.25, false));
    let hiz = (x - x0).hypot(y - y0) / 0.25;
    let poz = o.poz.iter().find(|p| t >= p.0 && t < p.1);
    let ayak = k.yans(x, y, z);
    let zemin = k.yans(x, y, 0.0);
    let ekran_yon = if k.sag { -1.0 } else { 1.0 } * (x - x0);
    let ayna = if (x - x0).abs() > 0.05 { ekran_yon < 0.0 } else { top_x < ayak.0 };
    // `kim` sağa bakan takım, `ters` sola bakan takım: sola giden (ya da topa sola bakan) ters takımla, aynasız çizilir.
    let ters = ayna && o.ters.is_some();
    let kim = if ters { o.ters.as_ref().unwrap_or(&o.kim) } else { &o.kim };
    let varsa = |ad: String, yedek: &str| if d.poz(&ad).is_some() { ad } else { yedek.to_string() };
    let dur_adi = if ters { format!("{kim}_dur") } else { o.dur.clone().unwrap_or_else(|| format!("{kim}_dur")) };
    let uzun = uzun_kos(d, kim);
    let kos: Vec<String> = match &o.kos {
        Some(l) if !l.is_empty() && !ters => l.clone(),
        _ if uzun.len() >= 6 => uzun,
        _ => {
            let a = varsa(format!("{kim}_kosA"), &dur_adi);
            let b = varsa(format!("{kim}_kosB"), &a);
            // Döngü: A (sol diz önde), C (sağ ayak basar), B (sağ diz önde), D (sol ayak basar).
            vec![a.clone(), varsa(format!("{kim}_kosC"), &a), b.clone(), varsa(format!("{kim}_kosD"), &b)]
        }
    };
    let yb = yol_boyu(&o.yol, t);
    let kosuyor = poz.is_none() && hiz > 1.3;
    // 6 ve üstü kareli çevrim gerçek koşu adımıdır (iki adım ~3,4 m); 4 kareli eski döngü 1,8 m'de döner.
    let uzun_cevrim = kos.len() >= 6;
    let adim = o.cevrim.unwrap_or(if uzun_cevrim { 3.4 } else { 1.8 }) / kos.len() as f32;
    let ad = match poz {
        Some(p) => dizi_karesi(d, &p.2, t, p.0, p.1),
        None if kosuyor => kos[(yb / adim) as usize % kos.len()].clone(),
        None => varsa(dur_adi.clone(), &kos[0]),
    };
    let Some((_, b, _, sayfali)) = olcu(d, &ad) else { return v };
    let yatay = BOY_YATAY.iter().any(|s| ad.contains(s));
    let h = if yatay && !sayfali { 2.3 * ayak.2 * (b.y1 - b.y0) / (b.x1 - b.x0) } else { o.boy.unwrap_or(1.85) * ayak.2 };
    // Uzun çevrimde yükselip alçalma çizimin içindedir; ayrıca zıplatılırsa titrer.
    let sek = if kosuyor && !uzun_cevrim { -0.05 * ayak.2 * (std::f32::consts::PI * (yb / adim).fract()).sin() } else { 0.0 };
    let kaleci = ad.contains("hazir") || yatay;
    v.push(golge(zemin.0, zemin.1, if yatay { 1.9 } else { 0.95 } * zemin.2, 0.32));
    let mut kt = Kart::yeni(&ad, ayak.0, ayak.1 + sek, h);
    kt.ayna = !o.aynasiz && o.ters.is_none() && if kaleci { ayna && yatay } else { ayna };
    kart(d, kt, &mut v);
    if let (Some(m), Some(et)) = (&o.ad, o.et)
        && t >= et[0]
        && t < et[1]
        && ayak.1 > 260.0
        && ayak.1 < 1500.0
        && ayak.0 > sol + 40.0
        && ayak.0 < sag - 40.0
    {
        let yarim = 40.0 + m.chars().count() as f32 * 11.0;
        etiket(d, t, et[0], 999.0, ayak.0.clamp(sol + yarim, sag - yarim), ayak.1 - h - 14.0, m, o.renk.as_deref().unwrap_or(LACI), 34.0, ust_yazi);
    }
    v
}

fn saha(g: &Girdi) -> Vec<Cizim> {
    let o: Ortak = serde_json::from_value(g.ayar.clone()).unwrap_or_default();
    let a: SahaAyar = match serde_json::from_value(g.ayar.clone()) {
        Ok(a) => a,
        Err(e) => return hata(&format!("mac_saha ayarı: {e}")),
    };
    let d = Dosyalar::yeni(&o);
    let t = g.t as f32;
    let top: Vec<Vec<f32>> = if a.top.is_empty() { vec![vec![0.0, 20.0, 0.0, 0.0]] } else { a.top.clone() };
    let f = {
        let v = ara(&a.kam, t, true);
        let f = if a.kam.is_empty() { 0.0 } else { *v.last().unwrap_or(&0.0) };
        if f > 100.0 { f } else { 6400.0 }
    };
    // Kameraman topu sıkı izler: 0,1 sn öncesi ile 0,2 sn sonrası arasındaki 9 konumun ortalaması.
    let izler: Vec<Vec<f32>> = (0..9).map(|j| ara(&top, t - 0.1 - a.gec + j as f32 * 0.0375, false)).collect();
    let mut tb = izler.iter().map(|v| uc(v).0).sum::<f32>() / 9.0;
    if !a.kx.is_empty() {
        tb += ara(&a.kx, t, true)[0];
    }
    if let Some([k0, k1, kx]) = a.kilit {
        tb += (kx - tb) * solma(t, k0, k1, 0.45, 0.25);
    }
    let by = a.ymax.unwrap_or(99.0).min(izler.iter().map(|v| uc(v).1).sum::<f32>() / 9.0);
    // Top kaleye 12 m'den yakınken merkez kaleye doğru biraz kayar.
    let w = yumusak(sinirla((12.0 - tb) / 6.0));
    let o1 = Kam { cx: 0.0, f: 1.0, sag: a.sag, sy: YK_SY }.yans(0.0, by.max(-20.0), 0.0).2;
    let yari = 160.0 / (f * o1);
    let bx = (tb + ((tb / 2.0).max(tb - yari) - tb) * w).max(a.xmin.unwrap_or(f32::MIN));
    let k0 = Kam { cx: bx, f, sag: a.sag, sy: YK_SY };
    let sy = YK_SY + (TOP_EKRAN - k0.yans(tb, by, 0.0).1);
    let k = Kam { cx: bx, f, sag: a.sag, sy };

    let tv = uc(&ara(&top, t, false));
    let tp = k.yans(tv.0, tv.1, tv.2);
    let top_z = k.yans(tv.0, tv.1, 0.0);
    let esne = match a.gol {
        Some(gol) if t >= gol => 0.55 * (-(t - gol) * 3.0).exp() * ((t - gol) * 9.0).cos().abs(),
        _ => 0.0,
    };

    let mut oyuncular = a.oyuncular.clone();
    if let Some(kim) = a.hakem.as_ref().filter(|k| d.poz(&format!("{k}_kosA")).is_some()) {
        let yolu = top.iter().step_by(2).map(|r| vec![r[0] + 0.8, (r.get(1).copied().unwrap_or(0.0) + 8.0).max(9.0), (r.get(2).copied().unwrap_or(0.0) + 11.0).min(26.0)]).collect();
        oyuncular.push(Oyuncu { kim: kim.clone(), yol: yolu, boy: Some(1.8), ..Default::default() });
    }

    let mut cikti = vec![Cizim::Dortgen { mat: Mat::otele(-TASMA, 0.0), boyut: [G + 2.0 * TASMA, 1920.0], boya: Boya::Renk(renk("#0e1324")), opaklik: 1.0, karisim: Karisim::Normal, maske: None }];
    tribun_ciz(&d, &o, &k, &mut cikti);
    saha_ciz(&o, &k, &mut cikti);
    kale_arka(&k, esne, &mut cikti);

    let mut yazilar = Vec::new();
    // Uzaktan yakına çizilir (Y büyükten küçüğe).
    let mut ogeler: Vec<(f32, Vec<Cizim>)> = oyuncular.iter().map(|o| (uc(&ara(&o.yol, t, false)).1, oyuncu_ciz(&d, &k, o, t, tp.0, a.pencere.unwrap_or([0.0, G]), &mut yazilar))).collect();
    let elde = oyuncular.iter().any(|o| o.poz.iter().any(|p| t >= p.0 && t < p.1 && (p.2.contains("yakala") || p.2.contains("_tut"))));
    if !elde {
        let mut v = vec![elips(top_z.0, top_z.1, 0.2 * top_z.2, 0.06 * top_z.2, alfa("#070b16", 0.35))];
        for (i, geride) in [0.09, 0.06, 0.03].into_iter().enumerate() {
            let q = uc(&ara(&top, t - geride, false));
            let e = k.yans(q.0, q.1, q.2);
            if (e.0 - tp.0).hypot(e.1 - tp.1) > 6.0 {
                v.push(elips(e.0, e.1, 0.2 * e.2, 0.2 * e.2, [1.0, 1.0, 1.0, 0.12 + i as f32 * 0.07]));
            }
        }
        top_ciz(&d, &o, tp.0, tp.1 - 0.2 * tp.2, (0.21 * tp.2).max(9.0), t * 600.0, &mut v);
        ogeler.push((tv.1 + 0.01, v));
    }
    let mut direk = Vec::new();
    kale_on(&k, &mut direk);
    ogeler.push((-3.66, direk));
    ogeler.sort_by(|a, b| b.0.total_cmp(&a.0));
    ogeler.into_iter().for_each(|(_, mut v)| cikti.append(&mut v));
    if a.aksam {
        cikti.push(Cizim::Dortgen { mat: Mat::otele(-TASMA, 0.0), boyut: [G + 2.0 * TASMA, 1920.0], boya: Boya::Renk(alfa("#0a1030", 0.09)), opaklik: 1.0, karisim: Karisim::Normal, maske: None });
    }
    cikti.append(&mut yazilar);
    for (bas, son, m) in &a.ust {
        if t >= *bas && t < *son {
            baslik(&d, t, *bas, *son, 300.0, m, 60.0, KREM, LACI, &mut cikti);
        }
    }
    if let (Some(gol), Some(skor)) = (a.gol, &a.skor) {
        buyuk_skor(&d, t, gol, skor, 400.0, &mut cikti);
    }
    cikti
}

fn hata(m: &str) -> Vec<Cizim> {
    vec![Cizim::Yazi { mat: Mat::otele(MX, 900.0), metin: m.to_string(), font: "kalin".into(), boyut: 30.0, boya: Boya::Renk(renk("#ff5a5a")), hiza: Hiza::Orta, opaklik: 1.0, karisim: Karisim::Normal }]
}

// ───── kamera, darbe, uçuş ─────

/// Düz sahne kamerası: `z` kat yakınlaşıp (fx, fy) noktasını ortaya alır, kenar boşluğu vermez.
fn dunya(z: f32, fx: f32, fy: f32) -> Mat {
    let sinir = |f: f32, m: f32| {
        let a = m * (1.0 - 1.0 / z);
        f.clamp(m - a, m + a)
    };
    Mat::otele(MX, MY).carp(Mat::olcekle(z, z)).carp(Mat::otele(-sinir(fx, MX), -sinir(fy, MY)))
}

fn darbe(t: f32, bas: f32, x: f32, y: f32, r: f32, cikti: &mut Vec<Cizim>) {
    if t < bas || t > bas + 0.16 {
        return;
    }
    let s = 0.55 + 0.6 * (t - bas) / 0.16;
    let n: Vec<(f32, f32)> = (0..20)
        .map(|i| {
            let a = i as f32 / 20.0 * std::f32::consts::TAU;
            let rr = if i % 2 == 1 { 0.55 } else { 1.0 } * r * s;
            (x + a.cos() * rr, y + a.sin() * rr)
        })
        .collect();
    cikti.push(yol(cokgen(&n, true), Some(renk(SARI)), Some((renk(LACI), 7.0))));
}

#[derive(Clone, Copy)]
struct Nokta {
    x: f32,
    y: f32,
    r: f32,
}

fn ucus(t: f32, t0: f32, t1: f32, a: Nokta, b: Nokta, tepe: f32) -> Nokta {
    let q = sinirla((t - t0) / (t1 - t0).max(0.01));
    Nokta { x: a.x + (b.x - a.x) * q, y: a.y + (b.y - a.y) * q - tepe * 4.0 * q * (1.0 - q), r: a.r + (b.r - a.r) * q }
}

struct KaleYeri {
    x0: f32,
    x1: f32,
    ust: f32,
    alt: f32,
}

impl KaleYeri {
    fn yeni(o: &Ortak) -> KaleYeri {
        match &o.kale {
            Some(k) => KaleYeri { x0: k.x0, x1: k.x1, ust: k.ust, alt: k.alt },
            None => KaleYeri { x0: 45.0, x1: 1016.0, ust: 658.0, alt: 1129.0 },
        }
    }
    fn nok(&self, gx: f32, gz: f32) -> (f32, f32) {
        ((self.x0 + self.x1) / 2.0 + gx * (self.x1 - self.x0) / 2.0, self.alt - gz * (self.alt - self.ust))
    }
    /// Ayakta kalecinin boyu (piksel).
    fn kaleci_boyu(&self) -> f32 {
        0.78 * (self.alt - self.ust)
    }
}

/// Top ağa değince ağ içe doğru esner.
fn ag_esne(zemin: &Path, t: f32, gol: f32, x: f32, y: f32, cikti: &mut Vec<Cizim>) {
    if t < gol {
        return;
    }
    let q = t - gol;
    let g = 0.62 * (-q * 1.8).exp() * (q * 7.0).cos();
    if g.abs() < 0.004 {
        return;
    }
    for i in (1..=7).rev() {
        let r = 170.0 * i as f32 / 8.0;
        let s = 1.0 + g * (1.0 - i as f32 / 8.0);
        let maske = Maske::Daire { merkez: [x, y], yaricap: [r, r], duraklar: vec![[0.0, 1.0], [0.86, 1.0], [1.0, 0.0]] };
        cikti.push(resim(zemin, Mat::merkezli(x, y, Mat::olcekle(s, s)), G, 1920.0, 1.0, Some(maske)));
    }
}

// ───── kaleye önden yakın çekim ─────

fn kale(g: &Girdi) -> Vec<Cizim> {
    let o: Ortak = serde_json::from_value(g.ayar.clone()).unwrap_or_default();
    let a: KaleAyar = match serde_json::from_value(g.ayar.clone()) {
        Ok(a) => a,
        Err(e) => return hata(&format!("mac_kale ayarı: {e}")),
    };
    let d = Dosyalar::yeni(&o);
    let t = g.t as f32;
    let ky = KaleYeri::yeni(&o);
    let vur = a.vur;
    let gol = a.gol.max(vur + 0.05);
    let alin = match (a.kafa, &a.vurucu) {
        (Some([fx, fy]), Some(v)) => Some(kart_nokta(&d, &v.poz, v.x, 1490.0, v.h.unwrap_or(560.0), v.ayna, fx, fy)),
        _ => None,
    };
    let [cx0, cy0, r0] = match alin {
        Some((x, y)) => [x, y, 44.0],
        None => a.cikis.unwrap_or([MX, 1760.0, 95.0]),
    };
    let h = ky.nok(a.hedef[0], a.hedef[1]);
    let dk = a.dokun.as_ref().map(|k| (k.t, ky.nok(k.gx, k.gz)));
    let ilk = dk.map_or(gol, |x| x.0);
    let r_uzak = r0 / 3.6;
    // Top: ayaktan (yakın, büyük) kale düzlemine (uzak, küçük).
    let yer = |tt: f32| -> (Nokta, bool) {
        if alin.is_some() && tt < vur {
            let [ox, oy] = a.orta.unwrap_or([1220.0, cy0 - 300.0]);
            let q = sinirla((tt - (vur - 0.45)) / 0.45);
            return (Nokta { x: ox + (cx0 - ox) * q, y: oy + (cy0 - oy) * q - 90.0 * (std::f32::consts::PI * q).sin(), r: r0 }, q > 0.0);
        }
        if tt < ilk {
            let q = sinirla((tt - vur) / (ilk - vur).max(0.05));
            let hd = dk.map_or(h, |x| x.1);
            let e = 1.0 - (1.0 - q).powf(1.6);
            return (Nokta { x: cx0 + (hd.0 - cx0) * e, y: cy0 + (hd.1 - cy0) * e - a.tepe.unwrap_or(60.0) * 4.0 * e * (1.0 - e), r: r0 / (1.0 + 2.6 * e) }, q > 0.0 && q < 1.0);
        }
        if let Some((_, p)) = dk
            && tt < gol
        {
            let q = yumusak(sinirla((tt - ilk) / (gol - ilk)));
            return (Nokta { x: p.0 + (h.0 - p.0) * q, y: p.1 + (h.1 - p.1) * q - 70.0 * (q * std::f32::consts::TAU).sin().abs() * (1.0 - q), r: r_uzak }, false);
        }
        let q = sinirla((tt - gol) / 0.6);
        if a.direk {
            let qq = sinirla((tt - gol) / 0.75);
            return (Nokta { x: h.0 + 260.0 * qq, y: h.1 + 420.0 * qq - 140.0 * (std::f32::consts::PI * qq).sin(), r: r_uzak * (1.0 + 1.6 * qq) }, qq < 1.0);
        }
        if a.disari {
            return (Nokta { x: h.0 + if a.hedef[0] < 0.0 { -1.0 } else { 1.0 } * 260.0 * q, y: h.1 - 120.0 * q, r: r_uzak * (1.0 - 0.25 * q) }, true);
        }
        (Nokta { x: h.0 + (MX - h.0) * 0.08 * q, y: h.1 + (ky.alt - 14.0 - h.1) * yumusak(q), r: r_uzak * 0.92 }, false)
    };

    let mut dunyada = Vec::new();
    if let Some(z) = d.zemin(&o.kale_resim, "z_kale.jpg") {
        dunyada.push(resim(&z, Mat::BIRIM, G, 1920.0, 1.0, None));
        if !a.disari && !a.direk {
            ag_esne(&z, t, gol, h.0, h.1, &mut dunyada);
        }
    }
    if let Some(k) = &a.kaleci {
        let yon = if k.yon < 0.0 { -1.0 } else { 1.0 };
        let dq = sinirla((t - k.dalis) / 0.28);
        let uzak = k.uzak.unwrap_or(0.62) * dq;
        let x0 = k.x0.unwrap_or(MX);
        let kx = x0 + yon * uzak * (ky.x1 - ky.x0) / 2.0;
        let boy = ky.kaleci_boyu();
        if t < k.dalis {
            let x = x0 + yon * 24.0 * sinirla((t - vur) / 0.3);
            dunyada.push(golge(x, ky.alt + 6.0, 170.0, 0.3));
            let mut kt = Kart::yeni(&k.hazir, x, ky.alt + 6.0, boy);
            kt.ayna = k.hazir_ayna;
            kart(&d, kt, &mut dunyada);
        } else {
            // Sıçrar ve yere iner: kaleci havada asılı kalmaz.
            let uc_ = sinirla((t - k.dalis) / 0.55);
            let havada = (std::f32::consts::PI * uc_).sin();
            let y = ky.alt + 6.0 - 120.0 * havada;
            dunyada.push(golge(kx, ky.alt + 10.0, 300.0 - 80.0 * havada, 0.3 - 0.12 * havada));
            let yerde = !k.yerde.is_empty() && uc_ >= 1.0 && d.poz(&k.yerde).is_some();
            let ad = if yerde { &k.yerde } else { &k.atla };
            let h = if olcu(&d, ad).is_some_and(|x| x.3) { boy } else { 210.0 };
            let mut kt = Kart::yeni(ad, kx, y, h);
            kt.ayna = !k.aynasiz && yon < 0.0;
            kart(&d, kt, &mut dunyada);
        }
    }
    if let Some(on) = &a.onde {
        dunyada.push(golge(on.x, on.y, on.h * 1.4, 0.3));
        let mut kt = Kart::yeni(&on.poz, on.x, on.y, if olcu(&d, &on.poz).is_some_and(|x| x.3) { on.h * 1.7 } else { on.h });
        kt.ayna = on.ayna;
        kart(&d, kt, &mut dunyada);
    }
    let vurucu = a.vurucu.as_ref().map(|v| {
        let mut v = v.clone();
        if let Some(s) = a.vurucu_sonra.as_ref().filter(|s| t >= s.t) {
            v.poz = s.poz.clone();
        }
        v
    });
    if let Some(v) = &vurucu {
        // Vuruştan hemen önceye kadar topa doğru koşar.
        let varis = (vur - 0.1).max(0.01);
        let kosuyor = v.x0.filter(|_| t < varis);
        let (x, ad, ayna, sek) = match kosuyor {
            Some(x0) => {
                let q = sinirla(t / varis);
                let x = x0 + (v.x - x0) * (1.0 - (1.0 - q).powf(1.4));
                let gidilen = (x - x0).abs();
                let govde = v.poz.trim_end_matches('*');
                let govde = govde.strip_prefix("d_").or_else(|| govde.strip_prefix("s_")).unwrap_or(govde);
                let kim = govde.split('_').next().unwrap_or("");
                // `mirettiR` gibi yön harfli dizi adı: sondaki büyük harfler atılır.
                let kim = if d.poz(&format!("{kim}_kosA")).is_some() { kim } else { kim.trim_end_matches(|c: char| c.is_ascii_uppercase()) };
                let uzun = uzun_kos(&d, kim);
                let kos: Vec<String> = v
                    .kos
                    .clone()
                    .unwrap_or_else(|| if uzun.len() >= 6 { uzun } else { ["kosA", "kosC", "kosB", "kosD"].iter().map(|p| format!("{kim}_{p}")).collect() })
                    .into_iter()
                    .filter(|a| d.poz(a).is_some())
                    .collect();
                // Uzun çevrim boyun 1,4 katında döner ve zıplatılmaz; 4 kareli eski döngü 380 pikselde döner.
                let uzun_cevrim = kos.len() >= 6;
                let adim = if uzun_cevrim { 1.4 * v.h.unwrap_or(560.0) } else { 380.0 } / kos.len().max(1) as f32;
                let ad = if kos.is_empty() { dizi_karesi(&d, &v.poz, t, vur - 0.25, vur + 0.35) } else { kos[(gidilen / adim) as usize % kos.len()].clone() };
                let sek = if uzun_cevrim { 0.0 } else { -14.0 * (std::f32::consts::PI * (gidilen / adim).fract()).sin() };
                (x, ad, !v.aynasiz && v.x < x0, sek)
            }
            None => (v.x, dizi_karesi(&d, &v.poz, t, vur - 0.25, vur + 0.35), v.ayna, 0.0),
        };
        dunyada.push(golge(x, 1490.0, 240.0, 0.3));
        let mut kt = Kart::yeni(&ad, x, 1490.0 + sek, v.h.unwrap_or(560.0));
        kt.ayna = ayna;
        kart(&d, kt, &mut dunyada);
    }
    let gorunur = if a.tut { t < gol } else { (!a.disari && !a.direk) || t < gol + 0.75 };
    if gorunur {
        let (p, ucuyor) = yer(t);
        if ucuyor {
            for (i, geride) in [0.09, 0.06, 0.03].into_iter().enumerate() {
                let q = yer(t - geride).0;
                dunyada.push(elips(q.x, q.y, q.r, q.r, [1.0, 1.0, 1.0, 0.12 + i as f32 * 0.08]));
            }
        }
        top_ciz(&d, &o, p.x, p.y, p.r, t * 900.0, &mut dunyada);
        if alin.is_some() {
            darbe(t, vur, cx0, cy0, 80.0, &mut dunyada);
        }
    }
    // Kamera hafifçe hedefe yaklaşır.
    let q = yumusak(sinirla((t - vur) / (gol - vur + 0.6).max(0.5)));
    let don = dunya(1.02 + 0.10 * q, MX + ((MX + h.0) / 2.0 - MX) * q, 980.0 - 20.0 * q);
    dunyada.iter_mut().for_each(|c| c.donustur(don));
    let mut cikti = dunyada;

    if let Some(k) = &a.kaleci
        && let Some(m) = &k.ad
    {
        etiket(&d, t, vur + 0.05, gol + 0.5, MX, 660.0, m, k.renk.as_deref().unwrap_or("#d7141a"), 44.0, &mut cikti);
    }
    if let Some(v) = &vurucu
        && let Some(m) = &v.ad
    {
        etiket(&d, t, vur, 999.0, v.x.clamp(150.0, G - 150.0), 1490.0 - v.h.unwrap_or(560.0) - 12.0, m, v.renk.as_deref().unwrap_or(LACI), 42.0, &mut cikti);
    }
    if let Some(m) = &a.ust
        && (a.skor.is_none() || t < gol)
    {
        baslik(&d, t, vur + 0.05, if a.skor.is_some() { gol } else { 999.0 }, 300.0, m, 56.0, KREM, LACI, &mut cikti);
    }
    if let Some(m) = &a.alt
        && t >= gol
    {
        baslik(&d, t, gol, 999.0, 1240.0, m, 56.0, SARI, LACI, &mut cikti);
    }
    if let Some(s) = &a.skor {
        buyuk_skor(&d, t, gol, s, 400.0, &mut cikti);
    }
    cikti
}

// ───── büyük kafa vuruşu ─────

fn kafa(g: &Girdi) -> Vec<Cizim> {
    let o: Ortak = serde_json::from_value(g.ayar.clone()).unwrap_or_default();
    let a: KafaAyar = match serde_json::from_value(g.ayar.clone()) {
        Ok(a) => a,
        Err(e) => return hata(&format!("mac_kafa ayarı: {e}")),
    };
    let d = Dosyalar::yeni(&o);
    let t = g.t as f32;
    let sure = g.sure as f32;
    const H: f32 = 880.0;
    const AX: f32 = 600.0;
    let yuk = a.yuk.unwrap_or(250.0);
    let q = sinirla(t / a.vur.max(0.05));
    let cik = if t < a.vur { yuk * (1.0 - (1.0 - q) * (1.0 - q)) } else { (yuk - 700.0 * (t - a.vur) * (t - a.vur)).max(0.0) };
    let [fx, fy] = a.alin.unwrap_or([0.9, 0.12]);
    let al = kart_nokta(&d, &a.poz, AX, ZEMIN_Y - yuk, H, a.ayna, fx, fy);
    let nokta = |v: [f32; 3]| Nokta { x: v[0], y: v[1], r: v[2] };
    let gel0 = nokta(a.gel.unwrap_or([if a.ayna { -110.0 } else { 1190.0 }, 300.0, 66.0]));
    let git0 = nokta(a.git.unwrap_or([if a.ayna { 880.0 } else { 200.0 }, 900.0, 34.0]));
    let vn = Nokta { x: al.0 + if a.ayna { -8.0 } else { 8.0 }, y: al.1 - 6.0, r: 58.0 };
    let gel = |tt: f32| ucus(tt, 0.0, a.vur, gel0, vn, a.tepe.unwrap_or(-40.0));
    let git = |tt: f32| ucus(tt, a.vur, sure + 0.05, vn, git0, 0.0);

    let mut dunyada = Vec::new();
    if let Some(z) = d.zemin(&o.kale_resim, "z_kale.jpg") {
        dunyada.push(resim(&z, Mat::BIRIM, G, 1920.0, 1.0, None));
    }
    if let Some(k) = &a.kaleci {
        let ky = KaleYeri::yeni(&o);
        dunyada.push(golge(a.kx.unwrap_or(MX), ky.alt + 6.0, 170.0, 0.3));
        kart(&d, Kart::yeni(k, a.kx.unwrap_or(MX), ky.alt + 6.0, ky.kaleci_boyu()), &mut dunyada);
    }
    let don = dunya(1.08, MX, 900.0);
    dunyada.iter_mut().for_each(|c| c.donustur(don));
    let mut cikti = dunyada;

    cikti.push(golge(AX, ZEMIN_Y, 400.0 - cik / yuk.max(1.0) * 190.0, 0.42 - cik / yuk.max(1.0) * 0.16));
    let iz = |yolu: &dyn Fn(f32) -> Nokta, bas: f32, cikti: &mut Vec<Cizim>| {
        for (i, geride) in [0.08, 0.06, 0.04, 0.02].into_iter().enumerate() {
            let p = yolu((t - geride).max(bas));
            cikti.push(elips(p.x, p.y, p.r, p.r, [1.0, 1.0, 1.0, 0.1 + i as f32 * 0.05]));
        }
    };
    // Vuruştan sonra top oyuncunun arkasından kaleye gider.
    if t >= a.vur {
        iz(&git, a.vur, &mut cikti);
        let p = git(t);
        top_ciz(&d, &o, p.x, p.y, p.r, t * 620.0, &mut cikti);
    }
    // Çarpma anında gövde dikine sıkışır, yaylanarak düzelir.
    let v = if t >= a.vur { 0.16 * (-(t - a.vur) * 8.0).exp() * ((t - a.vur) * 24.0).cos() } else { 0.0 };
    let mut kt = Kart::yeni(&a.poz, AX, ZEMIN_Y - cik, H);
    kt.ayna = a.ayna;
    kt.sx = 1.0 + v * 0.7;
    kt.sy = 1.0 - v;
    kart(&d, kt, &mut cikti);
    if t < a.vur {
        iz(&gel, 0.0, &mut cikti);
        let p = gel(t);
        top_ciz(&d, &o, p.x, p.y, p.r, t * 620.0, &mut cikti);
    }
    darbe(t, a.vur, vn.x, vn.y, 100.0, &mut cikti);
    if let Some(m) = &a.etiket {
        baslik(&d, t, 0.02, 999.0, 320.0, m, 56.0, a.renk.as_deref().unwrap_or(LACI), "#ffffff", &mut cikti);
    }
    cikti
}

// ───── skor şeridi ─────

#[derive(Deserialize, Default)]
#[serde(default)]
struct SeritAyar {
    /// [kısa ad, zemin rengi, yazı rengi]
    ev: Vec<String>,
    dep: Vec<String>,
    skor: String,
    /// Golden önceki skor.
    once: Option<String>,
    gol: Option<f32>,
    dk: String,
    /// [dakika, saniye]: verilirse saat sahne boyunca akar.
    saat: Option<[f32; 2]>,
    y: Option<f32>,
}

fn serit(g: &Girdi) -> Vec<Cizim> {
    let o: Ortak = serde_json::from_value(g.ayar.clone()).unwrap_or_default();
    let a: SeritAyar = match serde_json::from_value(g.ayar.clone()) {
        Ok(a) => a,
        Err(e) => return hata(&format!("mac serit ayarı: {e}")),
    };
    let d = Dosyalar::yeni(&o);
    let t = g.t as f32;
    let takim = |v: &[String], i: usize, yoksa: &str| v.get(i).map_or(yoksa.to_string(), String::clone);
    let gol_oldu = a.gol.is_none_or(|x| t >= x);
    let skor = if gol_oldu { a.skor.clone() } else { a.once.clone().unwrap_or_else(|| a.skor.clone()) };
    let parla = a.gol.map_or(0.0, |x| if t >= x { sinirla(1.0 - (t - x) / 0.9) } else { 0.0 });
    let dk = match a.saat {
        Some([m, s]) => {
            let toplam = (m * 60.0 + s + t).max(0.0) as u32;
            format!("{}:{:02}", toplam / 60, toplam % 60)
        }
        None => a.dk.clone(),
    };
    // (yazı, zemin, yazı rengi, yan boşluk)
    let mut hucreler = vec![
        (takim(&a.ev, 0, "EV"), takim(&a.ev, 1, "#d7141f"), takim(&a.ev, 2, "#ffffff"), 24.0),
        (skor, KREM.to_string(), LACI.to_string(), 24.0),
        (takim(&a.dep, 0, "DEP"), takim(&a.dep, 1, "#1e2a5a"), takim(&a.dep, 2, "#ffffff"), 24.0),
    ];
    if !dk.is_empty() {
        hucreler.push((dk, LACI.to_string(), KREM.to_string(), 20.0));
    }
    const BOYUT: f32 = 58.0;
    const KENAR: f32 = 6.0;
    let h = BOYUT * 1.2 + 12.0;
    let genislikler: Vec<f32> = hucreler.iter().map(|c| en(&d, &c.0, BOYUT) + 2.0 * c.3).collect();
    let w = genislikler.iter().sum::<f32>() + 2.0 * KENAR;
    let (x0, y0) = (MX - w / 2.0, a.y.unwrap_or(112.0));
    let mut v = vec![
        yol(yuvarlak(x0, y0 + 8.0, w, h + 2.0 * KENAR, 22.0), Some(renk(LACI)), None),
        yol(yuvarlak(x0, y0, w, h + 2.0 * KENAR, 22.0), Some(renk(LACI)), None),
    ];
    let mut x = x0 + KENAR;
    let son = hucreler.len() - 1;
    for (i, (c, cw)) in hucreler.iter().zip(&genislikler).enumerate() {
        let zemin = renk(&c.1);
        // Uçtaki hücreler köşeli kutunun içine yuvarlanır.
        if i == 0 || i == son {
            v.push(yol(yuvarlak(x, y0 + KENAR, *cw, h, 16.0), Some(zemin), None));
            let dx = if i == 0 { cw - 20.0 } else { 0.0 };
            v.push(yol(cokgen(&[(x + dx, y0 + KENAR), (x + dx + 20.0, y0 + KENAR), (x + dx + 20.0, y0 + KENAR + h), (x + dx, y0 + KENAR + h)], true), Some(zemin), None));
        } else {
            v.push(yol(cokgen(&[(x, y0 + KENAR), (x + cw, y0 + KENAR), (x + cw, y0 + KENAR + h), (x, y0 + KENAR + h)], true), Some(zemin), None));
        }
        if i == 1 && parla > 0.0 {
            v.push(yol(cokgen(&[(x, y0 + KENAR), (x + cw, y0 + KENAR), (x + cw, y0 + KENAR + h), (x, y0 + KENAR + h)], true), Some(alfa(SARI, parla)), None));
        }
        let ust = y0 + KENAR + 6.0 + BOYUT * 0.24;
        if c.2.eq_ignore_ascii_case("#ffffff") {
            v.push(yazi(&d, &c.0, x + cw / 2.0, ust + 3.0, BOYUT, renk(LACI)));
        }
        v.push(yazi(&d, &c.0, x + cw / 2.0, ust, BOYUT, renk(&c.2)));
        x += cw;
    }
    let s = 1.0 + 0.12 * parla;
    let don = Mat::merkezli(MX, y0 + h / 2.0, Mat::olcekle(s, s));
    v.iter_mut().for_each(|c| c.donustur(don));
    v
}

/// Gömülü maç sahnesi; proje boyutu farklıysa tuval ona ölçeklenir.
pub fn ciz(ad: &str, g: &Girdi) -> Vec<Cizim> {
    let mut v = match ad {
        "mac_saha" => saha(g),
        "mac_kale" => kale(g),
        "mac_serit" => serit(g),
        _ => kafa(g),
    };
    let (sx, sy) = (g.genislik / G, g.yukseklik / 1920.0);
    if (sx - 1.0).abs() > 0.001 || (sy - 1.0).abs() > 0.001 {
        v.iter_mut().for_each(|c| c.donustur(Mat::olcekle(sx, sy)));
    }
    v
}
