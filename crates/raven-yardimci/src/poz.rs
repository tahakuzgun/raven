//! Poz kartı: karakter çiziminin kendi bilgisi (ayak noktası, kesik kenar, ayakta boya oranı, top var mı).
//! Tasarım: RavenStudio/TASARIM-SAHNE.md bölüm 1.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

/// Açıkta kalan renkli kenar (kodla kesilmiş çizim belirtisi).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Kesik {
    /// Resim pikseli [x0, y0, x1, y1].
    pub kutu: [u32; 4],
    /// Grubun piksel sayısı.
    pub uzunluk: u32,
    /// İnsan için yer tarifi: "sağ alt, x %70-85, y %80-95".
    pub yer: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PozKarti {
    /// Resim boyutu [en, boy].
    pub boyut: [u32; 2],
    /// Dolu piksellerin kutusu [x0, y0, x1, y1] (alfa >= 128).
    pub kutu: [u32; 4],
    /// Ayak noktası, resim pikseli [x, y].
    pub ayak: [f32; 2],
    /// Poz yüksekliği / ayakta boy. None: bilinmiyor (yan dosya gerekli).
    pub oran: Option<f32>,
    /// Çizimde top var mı.
    pub top: bool,
    pub kesikler: Vec<Kesik>,
    /// Diğer uyarılar (oran bilinmiyor vb.).
    pub uyarilar: Vec<String>,
}

/// Yan dosya `<resim>.poz.json` (isteğe bağlı).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct PozYan {
    #[serde(default)]
    pub oran: Option<f32>,
    #[serde(default)]
    pub top: Option<bool>,
    #[serde(default)]
    pub not: String,
}

const EN_FAZLA_KENAR: u32 = 1024;
const ALFA_DOLU: u8 = 128;
const ALFA_SINIR: u8 = 200;
const ALFA_BOS: u8 = 40;
const KOYU_ESIK: f32 = 0.15;
const EN_AZ_KESIK: f64 = 18.0;
const KESIK_ORAN: f64 = 0.025;
const KENAR_ORAN: f32 = 0.30;
const BILINMEYEN_ORAN_ADLARI: [&str; 10] = ["yatis", "yerde", "kay", "dalis", "atla", "yatay", "uzan", "diz", "cok", "otur"];
const TOP_ADLARI: [&str; 3] = ["_tut", "yakala", "top"];

type Onbellek = HashMap<PathBuf, (SystemTime, u64, PozKarti)>;

fn onbellek() -> &'static Mutex<Onbellek> {
    static C: OnceLock<Mutex<Onbellek>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Süreç içi önbelleği boşaltır (testler ve dosyası yerinde değişen betikler için).
pub fn onbellek_temizle() {
    onbellek().lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Yan dosyanın yolu: `<resim>.poz.json`.
pub fn yan_yol(resim: &Path) -> PathBuf {
    let mut s = resim.as_os_str().to_owned();
    s.push(".poz.json");
    PathBuf::from(s)
}

/// Resmi okuyup poz kartını çıkarır. Sonuç (yol + değiştirilme zamanı + boyut) ile önbelleğe alınır.
pub fn oku(yol: &Path) -> Result<PozKarti> {
    let ust = std::fs::metadata(yol).with_context(|| format!("{} okunamadı", yol.display()))?;
    let zaman = ust.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    let boy = ust.len();
    let anahtar = std::fs::canonicalize(yol).unwrap_or_else(|_| yol.to_path_buf());
    if let Some((z, b, kart)) = onbellek().lock().unwrap_or_else(|e| e.into_inner()).get(&anahtar) {
        if *z == zaman && *b == boy {
            return Ok(kart.clone());
        }
    }
    let kart = hesapla(yol)?;
    let mut c = onbellek().lock().unwrap_or_else(|e| e.into_inner());
    if c.len() >= 512 {
        c.clear();
    }
    c.insert(anahtar, (zaman, boy, kart.clone()));
    Ok(kart)
}

fn hesapla(yol: &Path) -> Result<PozKarti> {
    let resim = image::open(yol).with_context(|| format!("{} resim olarak açılamadı", yol.display()))?;
    let rgba = resim.to_rgba8();
    let (w0, h0) = (rgba.width(), rgba.height());
    let ad = yol.file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    let yan = yan_oku(yol)?;
    let mut uyarilar = Vec::new();

    let en_buyuk = w0.max(h0);
    let kucuk;
    let (w, h, calisma): (u32, u32, &image::RgbaImage) = if en_buyuk > EN_FAZLA_KENAR {
        let k = EN_FAZLA_KENAR as f32 / en_buyuk as f32;
        let nw = ((w0 as f32 * k).round() as u32).max(1);
        let nh = ((h0 as f32 * k).round() as u32).max(1);
        kucuk = image::imageops::resize(&rgba, nw, nh, image::imageops::FilterType::Nearest);
        (nw, nh, &kucuk)
    } else {
        (w0, h0, &rgba)
    };
    let fx = w0 as f32 / w as f32;
    let fy = h0 as f32 / h as f32;

    let (kutu, ayak) = kutu_ayak(calisma, w0, h0, fx, fy, &mut uyarilar);
    let kesikler = kesik_bul(calisma, w0, h0, fx, fy, kutu);

    let ad_bilinmeyen = BILINMEYEN_ORAN_ADLARI.iter().any(|k| ad.contains(k));
    let oran = match yan.as_ref().and_then(|y| y.oran) {
        Some(v) => Some(v),
        None if ad_bilinmeyen => None,
        None => Some(1.0),
    };
    if oran.is_none() {
        uyarilar.push(format!("oran bilinmiyor: {ad}.poz.json içine oran yaz"));
    }
    let top = yan
        .as_ref()
        .and_then(|y| y.top)
        .unwrap_or_else(|| TOP_ADLARI.iter().any(|k| ad.contains(k)));

    Ok(PozKarti { boyut: [w0, h0], kutu, ayak, oran, top, kesikler, uyarilar })
}

fn yan_oku(yol: &Path) -> Result<Option<PozYan>> {
    let y = yan_yol(yol);
    if !y.exists() {
        return Ok(None);
    }
    let metin = std::fs::read_to_string(&y).with_context(|| format!("{} okunamadı", y.display()))?;
    let yan = serde_json::from_str(metin.trim_start_matches('\u{feff}')).with_context(|| format!("{} geçersiz", y.display()))?;
    Ok(Some(yan))
}

fn kutu_ayak(img: &image::RgbaImage, w0: u32, h0: u32, fx: f32, fy: f32, uyarilar: &mut Vec<String>) -> ([u32; 4], [f32; 2]) {
    let (w, h) = (img.width(), img.height());
    let ham = img.as_raw();
    let alt_bas = h.saturating_sub(((h as f32 * 0.04).ceil() as u32).max(1));
    let (mut minx, mut miny, mut maxx, mut maxy) = (u32::MAX, u32::MAX, 0u32, 0u32);
    let (mut en_alt, mut ayak_x_top, mut ayak_adet) = (None::<u32>, 0u64, 0u64);
    for y in 0..h {
        for x in 0..w {
            if ham[((y * w + x) * 4 + 3) as usize] < ALFA_DOLU {
                continue;
            }
            minx = minx.min(x);
            miny = miny.min(y);
            maxx = maxx.max(x);
            maxy = maxy.max(y);
            en_alt = Some(y);
            if y >= alt_bas {
                ayak_x_top += x as u64;
                ayak_adet += 1;
            }
        }
    }
    let bazi = en_alt.unwrap_or(0);
    if en_alt.is_none() {
        uyarilar.push("boş resim: saydam olmayan piksel yok".to_string());
        return ([0, 0, 0, 0], [0.0, 0.0]);
    }
    let kutu = [
        (minx as f32 * fx).floor() as u32,
        (miny as f32 * fy).floor() as u32,
        (((maxx + 1) as f32 * fx).ceil() as u32).min(w0),
        (((maxy + 1) as f32 * fy).ceil() as u32).min(h0),
    ];
    let ax = if ayak_adet > 0 {
        ayak_x_top as f32 / ayak_adet as f32 * fx
    } else {
        (minx as f32 + maxx as f32 + 1.0) / 2.0 * fx
    };
    let ay = (((bazi + 1) as f32 * fy) - 1.0).clamp(0.0, h0.saturating_sub(1) as f32);
    (kutu, [ax, ay])
}

fn kesik_bul(img: &image::RgbaImage, w0: u32, h0: u32, fx: f32, fy: f32, kutu: [u32; 4]) -> Vec<Kesik> {
    let (w, h) = (img.width(), img.height());
    let kenar = kenar_kesikleri(img, w0, h0, fx, fy, kutu);
    let ham = img.as_raw();
    let alfa = |x: u32, y: u32| -> u8 { ham[((y * w + x) * 4 + 3) as usize] };
    let aday_uzunluk = |x: u32, y: u32| -> bool {
        if alfa(x, y) < ALFA_SINIR {
            return false;
        }
        let komsu_bos = (x == 0 || alfa(x - 1, y) < ALFA_BOS)
            || (y == 0 || alfa(x, y - 1) < ALFA_BOS)
            || (x + 1 >= w || alfa(x + 1, y) < ALFA_BOS)
            || (y + 1 >= h || alfa(x, y + 1) < ALFA_BOS);
        if !komsu_bos {
            return false;
        }
        let i = ((y * w + x) * 4) as usize;
        let parlaklik = (0.2126 * ham[i] as f32 + 0.7152 * ham[i + 1] as f32 + 0.0722 * ham[i + 2] as f32) / 255.0;
        parlaklik >= KOYU_ESIK
    };
    let n = (w * h) as usize;
    let mut aday = vec![false; n];
    for y in 0..h {
        for x in 0..w {
            aday[(y * w + x) as usize] = aday_uzunluk(x, y);
        }
    }
    let esik = (h0 as f64 * KESIK_ORAN).max(EN_AZ_KESIK);
    let mut gorulen = vec![false; n];
    let mut yigin: Vec<usize> = Vec::new();
    let mut kesikler = kenar;
    for bas in 0..n {
        if !aday[bas] || gorulen[bas] {
            continue;
        }
        gorulen[bas] = true;
        yigin.push(bas);
        let (mut sayi, mut minx, mut miny, mut maxx, mut maxy) = (0u32, u32::MAX, u32::MAX, 0u32, 0u32);
        while let Some(i) = yigin.pop() {
            let (x, y) = ((i as u32) % w, (i as u32) / w);
            sayi += 1;
            minx = minx.min(x);
            miny = miny.min(y);
            maxx = maxx.max(x);
            maxy = maxy.max(y);
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let ni = (ny as u32 * w + nx as u32) as usize;
                    if aday[ni] && !gorulen[ni] {
                        gorulen[ni] = true;
                        yigin.push(ni);
                    }
                }
            }
        }
        let uzunluk = (sayi as f64 * fy as f64).round() as u32;
        if (sayi as f64 * fy as f64) < esik {
            continue;
        }
        let gx0 = (minx as f32 * fx).floor() as u32;
        let gy0 = (miny as f32 * fy).floor() as u32;
        let gx1 = (((maxx + 1) as f32 * fx).ceil() as u32).min(w0);
        let gy1 = (((maxy + 1) as f32 * fy).ceil() as u32).min(h0);
        let yeni = [gx0, gy0, gx1, gy1];
        if kesikler.iter().any(|k| dikdortgen_ortusuyor(&yeni, &k.kutu)) {
            continue;
        }
        kesikler.push(Kesik { kutu: yeni, uzunluk, yer: yer_tarifi(gx0, gy0, gx1, gy1, w0, h0) });
    }
    kesikler.sort_by(|a, b| b.uzunluk.cmp(&a.uzunluk).then(a.kutu.cmp(&b.kutu)));
    kesikler
}

fn dikdortgen_ortusuyor(a: &[u32; 4], b: &[u32; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

fn kenar_kesikleri(img: &image::RgbaImage, w0: u32, h0: u32, fx: f32, fy: f32, kutu: [u32; 4]) -> Vec<Kesik> {
    let (w, h) = (img.width(), img.height());
    let ham = img.as_raw();
    let alfa = |x: u32, y: u32| -> u8 { ham[((y * w + x) * 4 + 3) as usize] };
    let kutu_en = ((kutu[2].saturating_sub(kutu[0])) as f32 / fx).max(1.0);
    let kutu_boy = ((kutu[3].saturating_sub(kutu[1])) as f32 / fy).max(1.0);
    let yatay_esik = (kutu_en * KENAR_ORAN).ceil() as u32;
    let dikey_esik = (kutu_boy * KENAR_ORAN).ceil() as u32;
    let mut kesikler = Vec::new();

    let mut yatay_kenar = |y: u32, ust: bool| {
        let mut x = 0;
        while x < w {
            if alfa(x, y) < ALFA_DOLU {
                x += 1;
                continue;
            }
            let bas = x;
            while x < w && alfa(x, y) >= ALFA_DOLU {
                x += 1;
            }
            let kosu = x - bas;
            if kosu >= yatay_esik {
                let gx0 = (bas as f32 * fx).floor() as u32;
                let gx1 = ((x as f32 * fx).ceil() as u32).min(w0);
                let uzunluk = (kosu as f32 * fx).round() as u32;
                let (gy0, gy1) = if ust { (0, 1u32.min(h0)) } else { (h0.saturating_sub(1), h0) };
                kesikler.push(Kesik {
                    kutu: [gx0, gy0, gx1, gy1],
                    uzunluk,
                    yer: yer_tarifi(gx0, gy0, gx1, gy1, w0, h0),
                });
            }
        }
    };
    yatay_kenar(0, true);
    if h > 1 {
        yatay_kenar(h - 1, false);
    }

    let mut dikey_kenar = |x: u32, sol: bool| {
        let mut y = 0;
        while y < h {
            if alfa(x, y) < ALFA_DOLU {
                y += 1;
                continue;
            }
            let bas = y;
            while y < h && alfa(x, y) >= ALFA_DOLU {
                y += 1;
            }
            let kosu = y - bas;
            if kosu >= dikey_esik {
                let gy0 = (bas as f32 * fy).floor() as u32;
                let gy1 = ((y as f32 * fy).ceil() as u32).min(h0);
                let uzunluk = (kosu as f32 * fy).round() as u32;
                let (gx0, gx1) = if sol { (0, 1u32.min(w0)) } else { (w0.saturating_sub(1), w0) };
                kesikler.push(Kesik {
                    kutu: [gx0, gy0, gx1, gy1],
                    uzunluk,
                    yer: yer_tarifi(gx0, gy0, gx1, gy1, w0, h0),
                });
            }
        }
    };
    dikey_kenar(0, true);
    if w > 1 {
        dikey_kenar(w - 1, false);
    }
    kesikler
}

#[derive(Serialize)]
struct JsonResim {
    yol: String,
    ad: String,
    #[serde(flatten)]
    kart: PozKarti,
}

#[derive(Serialize)]
struct JsonOzet {
    resim: usize,
    kesik: usize,
    oran_bilinmeyen: usize,
}

#[derive(Serialize)]
struct JsonCikti {
    resimler: Vec<JsonResim>,
    ozet: JsonOzet,
}

fn resim_mi(p: &Path) -> bool {
    matches!(p.extension().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase()).as_deref(), Some("png" | "webp"))
}

fn resim_yollari(girdiler: &[String]) -> Result<Vec<PathBuf>> {
    let mut yollar = Vec::new();
    for g in girdiler {
        let p = PathBuf::from(g);
        if p.is_dir() {
            let mut yerliler: Vec<PathBuf> = std::fs::read_dir(&p)
                .with_context(|| format!("{} klasörü okunamadı", p.display()))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|y| y.is_file() && resim_mi(y))
                .collect();
            yerliler.sort();
            yollar.extend(yerliler);
        } else if p.exists() {
            yollar.push(p);
        } else {
            bail!("yol yok: {}", p.display());
        }
    }
    Ok(yollar)
}

/// `raven poz <dosya|klasör>... [--json]` çıktısını üretir.
pub fn komut(girdiler: &[String], json: bool) -> Result<String> {
    if girdiler.is_empty() {
        bail!("dosya ya da klasör ver");
    }
    let yollar = resim_yollari(girdiler)?;
    let mut kartlar = Vec::new();
    for yol in yollar {
        let kart = oku(&yol).with_context(|| format!("{} okunamadı", yol.display()))?;
        kartlar.push((yol, kart));
    }
    let kesik_sayi: usize = kartlar.iter().map(|(_, k)| k.kesikler.len()).sum();
    let oran_bilinmeyen = kartlar.iter().filter(|(_, k)| k.oran.is_none()).count();
    let ozet = JsonOzet { resim: kartlar.len(), kesik: kesik_sayi, oran_bilinmeyen };
    if json {
        let resimler = kartlar
            .into_iter()
            .map(|(yol, kart)| {
                let ad = yol.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                JsonResim { yol: yol.display().to_string(), ad, kart }
            })
            .collect();
        let cikti = JsonCikti { resimler, ozet };
        return Ok(format!("{}\n", serde_json::to_string(&cikti)?));
    }
    let mut cikti = String::new();
    for (yol, kart) in &kartlar {
        let ad = yol.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let oran = kart.oran.map_or_else(|| "bilinmiyor".to_string(), |o| format!("{o:.2}"));
        let top = if kart.top { "var" } else { "yok" };
        let _ = writeln!(
            cikti,
            "{ad} {}x{} ayak ({:.0},{:.0}) oran {oran} top {top}",
            kart.boyut[0], kart.boyut[1], kart.ayak[0], kart.ayak[1]
        );
        for k in &kart.kesikler {
            let _ = writeln!(cikti, "  KESİK: {} ({} px)", k.yer, k.uzunluk);
        }
        for u in &kart.uyarilar {
            let _ = writeln!(cikti, "  uyarı: {u}");
        }
    }
    let _ = writeln!(cikti, "{} resim, {} kesik uyarısı, {} oranı bilinmeyen", ozet.resim, ozet.kesik, ozet.oran_bilinmeyen);
    Ok(cikti)
}

fn yer_tarifi(x0: u32, y0: u32, x1: u32, y1: u32, w: u32, h: u32) -> String {
    let cx = (x0 as f32 + x1 as f32) / 2.0 / w.max(1) as f32;
    let cy = (y0 as f32 + y1 as f32) / 2.0 / h.max(1) as f32;
    let yatay = if cx < 1.0 / 3.0 { "sol" } else if cx > 2.0 / 3.0 { "sağ" } else { "orta" };
    let dikey = if cy < 1.0 / 3.0 { "üst" } else if cy > 2.0 / 3.0 { "alt" } else { "orta" };
    let px0 = ((x0 as f32 / w.max(1) as f32) * 100.0).round() as u32;
    let px1 = ((x1 as f32 / w.max(1) as f32) * 100.0).round() as u32;
    let py0 = ((y0 as f32 / h.max(1) as f32) * 100.0).round() as u32;
    let py1 = ((y1 as f32 / h.max(1) as f32) * 100.0).round() as u32;
    format!("{yatay} {dikey}, x %{px0}-{px1}, y %{py0}-{py1}")
}
