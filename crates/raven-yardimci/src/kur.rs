//! `raven kur <senaryo.json>`: anlamsal senaryodan projeyi baştan kurar (TASARIM-SENARYO.md).
//! Sahne türleri (`kenar`, `pankart`, `tribun`, `kart`, `kale`, `saha`, `son_kart`), kendiliğinden
//! eklenen katmanlar (skor şeridi, filigran, alt geçiş, etiket, damga, altyazı) ve ses izleri.

mod rozet;

use crate::depo;
use crate::kisa::{self, Dis};
use anyhow::{Context, Result, bail};
use raven_model::Proje;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const GENISLIK: u32 = 1080;
const YUKSEKLIK: u32 = 1920;

#[derive(Deserialize, Clone)]
struct TabloSatir {
    dosya: String,
    #[serde(default = "varsayilan_seviye")]
    seviye: f32,
}
fn varsayilan_seviye() -> f32 {
    0.16
}

#[derive(Clone)]
struct Olay {
    ad: String,
    t: f64,
    seviye: Option<f32>,
}

struct SahneGirdi {
    deger: Value,
    id: String,
    tur: String,
    sure: f64,
    bas: f64,
    skor: String,
    dk: String,
}

struct Kurulum {
    senaryo: Value,
    senaryo_dizin: PathBuf,
    kok: PathBuf,
    kutuphane: Vec<PathBuf>,
    takimlar: Value,
    proje_dizini: PathBuf,
    depo: PathBuf,
    font_yol: PathBuf,
    font_ad: String,
    font: fontdue::Font,
    filigran: String,
    alt_gecis: String,
    son_kart: HashMap<String, String>,
    golge: Option<String>,
    ses_tablosu: HashMap<String, TabloSatir>,
    notlar: Vec<String>,
}

fn yol_yaz(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

fn abs_yol(p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().map(|d| d.join(p)).unwrap_or_else(|_| p.to_path_buf())
    }
}

fn tirnakli(p: &Path) -> String {
    format!("\"{}\"", yol_yaz(p).replace('"', "'"))
}

fn sayi_temiz(x: f64) -> String {
    let s = format!("{x:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s.is_empty() || s == "-0" { "0".into() } else { s }
}

fn op_metin(t0: f64, t1: Option<f64>, sure: f64) -> String {
    let t1 = t1.unwrap_or(sure);
    if t0 <= 0.0 && t1 >= sure - 1e-6 {
        return "0:1".into();
    }
    let mut k = vec![format!("0:{}", if t0 <= 0.0 { 1 } else { 0 })];
    if t0 > 0.0 {
        k.push(format!("{:.3}:0", (t0 - 0.001).max(0.0)));
        k.push(format!("{:.3}:1", t0));
    }
    if t1 < sure - 1e-6 {
        k.push(format!("{:.3}:1", (t1 - 0.001).max(0.0)));
        k.push(format!("{:.3}:0", t1));
    }
    k.join(",")
}

fn fnv(metin: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in metin.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}").chars().take(12).collect()
}

fn kutuphane_coz(senaryo: &Value, senaryo_dizin: &Path, kok: &Path) -> Result<Vec<PathBuf>> {
    let liste = match senaryo.get("kutuphane") {
        None | Some(Value::Null) => {
            bail!("kütüphane klasörü bulunamadı: senaryoda 'kutuphane' yok. \"kutuphane\": [\"Studyo/public/kisa/kp2\"] ekle.");
        }
        Some(Value::Array(a)) => a,
        Some(_) => bail!("'kutuphane' bir liste olmalı (ör. [\"Studyo/public/kisa/kp2\", \"Studyo/public/kisa/kp\"])"),
    };
    let adaylar: Vec<PathBuf> = liste
        .iter()
        .filter_map(Value::as_str)
        .map(|s| {
            let p = Path::new(s);
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                let a = senaryo_dizin.join(p);
                if a.is_dir() { a } else { kok.join(p) }
            }
        })
        .collect();
    let mevcut: Vec<PathBuf> = adaylar.iter().filter(|p| p.is_dir()).cloned().collect();
    if mevcut.is_empty() {
        let denenen = if adaylar.is_empty() {
            "yok".to_string()
        } else {
            adaylar.iter().map(|p| yol_yaz(p)).collect::<Vec<_>>().join(", ")
        };
        bail!("kütüphane klasörü bulunamadı: denenenler: {denenen}. \"kutuphane\" listesindeki yolu düzelt (senaryo klasörüne ya da Kanallar köküne göre).");
    }
    Ok(mevcut)
}

fn poz_dosya_bul(kutuphane: &[PathBuf], kim: &str, poz: &str) -> Result<PathBuf> {
    for d in kutuphane {
        for ad in [format!("s_{kim}_{poz}.webp"), format!("s_{kim}_{poz}.png")] {
            let y = d.join(&ad);
            if y.is_file() {
                return Ok(y);
            }
        }
        if (poz.contains('/') || poz.contains('\\') || poz.contains('.')) && d.join(poz).is_file() {
            return Ok(d.join(poz));
        }
    }
    let onek = format!("s_{kim}_");
    let mut var: Vec<String> = Vec::new();
    for d in kutuphane {
        let Ok(rd) = std::fs::read_dir(d) else { continue };
        for e in rd.flatten() {
            let ad = e.file_name().to_string_lossy().to_string();
            let alt = ad.to_lowercase();
            if alt.starts_with(&onek) && (alt.ends_with(".webp") || alt.ends_with(".png")) {
                let govde = &ad[onek.len()..];
                let govde = govde.rsplit_once('.').map_or(govde, |x| x.0);
                if !var.iter().any(|v| v == govde) {
                    var.push(govde.to_string());
                }
            }
        }
    }
    var.sort();
    let mut liste: Vec<String> = Vec::new();
    let mut kos = Vec::new();
    for v in &var {
        if let Some(h) = v.strip_prefix("kos") {
            if h.len() == 1 && "ABCD".contains(h) {
                if !kos.iter().any(|x: &String| x == "kos") {
                    kos.push("kos".to_string());
                    liste.push("kos A/B/C/D".to_string());
                }
                continue;
            }
        }
        liste.push(v.clone());
    }
    bail!("{kim} için '{poz}' pozu yok. Var olanlar: {}", liste.join(", "))
}

fn coz_klasor_bul(kutuphane: &[PathBuf], senaryo_dizin: &Path, kok: &Path, deger: &str) -> PathBuf {
    let p = Path::new(deger);
    if p.is_absolute() && p.exists() {
        return p.to_path_buf();
    }
    for d in [senaryo_dizin.join(deger), kok.join(deger)] {
        if d.exists() {
            return d;
        }
    }
    if let Some(ad) = p.file_name() {
        for d in kutuphane {
            if d.file_name() == Some(ad) {
                return d.clone();
            }
        }
    }
    p.to_path_buf()
}

fn kok_bul(basla: &Path) -> PathBuf {
    for d in basla.ancestors() {
        if d.join("Studyo").is_dir() || d.join("Raven Projeler").is_dir() || d.join("Kırmızı Kartoon").is_dir() {
            return d.to_path_buf();
        }
    }
    basla.to_path_buf()
}

fn sade_ad(s: &str) -> String {
    s.to_lowercase().replace('\u{307}', "").replace('ş', "s").replace('ı', "i").replace('ğ', "g").replace('ü', "u").replace('ö', "o").replace('ç', "c").replace(' ', "_")
}

fn dosya_slug(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    let t = t.trim_matches('_').to_string();
    if t.is_empty() { "proje".into() } else { t }
}

fn birlestir(eski: Value, ust: Value) -> Value {
    match (eski, ust) {
        (Value::Object(mut a), Value::Object(b)) => {
            for (k, v) in b {
                let yeni = match a.remove(&k) {
                    Some(x) => birlestir(x, v),
                    None => v,
                };
                a.insert(k, yeni);
            }
            Value::Object(a)
        }
        (_, yeni) => yeni,
    }
}

impl Kurulum {
    fn yeni(senaryo: Value, senaryo_dizin: PathBuf, kok: PathBuf, proje_dizini: PathBuf) -> Result<Kurulum> {
        let kutuphane = kutuphane_coz(&senaryo, &senaryo_dizin, &kok)?;
        std::fs::create_dir_all(proje_dizini.join("varliklar"))?;
        let depo = depo::depo_dizini(&proje_dizini);
        let mut k = Kurulum {
            takimlar: senaryo.get("takimlar").cloned().unwrap_or(Value::Null),
            senaryo,
            senaryo_dizin,
            kok,
            kutuphane,
            proje_dizini,
            depo,
            font_yol: PathBuf::new(),
            font_ad: String::new(),
            font: rozet::font_oku(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/PaytoneOne.ttf").as_path()).or_else(|_| rozet::font_oku(Path::new("C:/Windows/Fonts/segoeuib.ttf")))?,
            filigran: String::new(),
            alt_gecis: String::new(),
            son_kart: HashMap::new(),
            golge: None,
            ses_tablosu: HashMap::new(),
            notlar: Vec::new(),
        };
        k.font_bul()?;
        k.varliklari_bul()?;
        k.ses_tablosu_oku()?;
        Ok(k)
    }

    fn font_bul(&mut self) -> Result<()> {
        let mut adaylar: Vec<(PathBuf, String)> = Vec::new();
        if let Some(ad) = self.depo_bul("PaytoneOne", ".ttf") {
            let yol = self.depo.join(&ad);
            adaylar.push((yol, ad));
        }
        adaylar.push((self.senaryo_dizin.join("PaytoneOne.ttf"), "PaytoneOne.ttf".into()));
        adaylar.push((self.kok.join("RavenStudio/varliklar/PaytoneOne.ttf"), "PaytoneOne.ttf".into()));
        adaylar.push((self.kok.join("assets/fonts/PaytoneOne.ttf"), "PaytoneOne.ttf".into()));
        adaylar.push((Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/PaytoneOne.ttf"), "PaytoneOne.ttf".into()));
        for d in &self.kutuphane {
            adaylar.push((d.join("PaytoneOne.ttf"), "PaytoneOne.ttf".into()));
        }
        for (yol, ad) in adaylar {
            if yol.is_file() {
                if let Ok(f) = rozet::font_oku(&yol) {
                    self.font_yol = yol;
                    self.font = f;
                    self.font_ad = if self.depo.join(&ad).is_file() { ad } else { yol_yaz(&self.font_yol) };
                    return Ok(());
                }
            }
        }
        self.notlar.push("PaytoneOne.ttf bulunamadı; rozetlerde varsayılan font kullanılıyor.".into());
        Ok(())
    }

    fn varliklari_bul(&mut self) -> Result<()> {
        self.filigran = match self.depo_bul("filigran", ".png") {
            Some(ad) => ad,
            None => {
                let hedef = self.proje_dizini.join("varliklar").join("kur_filigran.png");
                rozet::filigran_yedek(&self.font, &hedef)?;
                "varliklar/kur_filigran.png".into()
            }
        };
        self.alt_gecis = match self.depo_bul("alt_gecis", ".png") {
            Some(ad) => ad,
            None => {
                let hedef = self.proje_dizini.join("varliklar").join("kur_alt_gecis.png");
                rozet::alt_gecis(&hedef)?;
                "varliklar/kur_alt_gecis.png".into()
            }
        };
        for ad in ["baslik", "pano", "satir_ig_ikon", "satir_tt_ikon", "satir_yt_ikon"] {
            if let Some(d) = self.depo_bul(&format!("{ad}_"), ".png") {
                self.son_kart.insert(ad.to_string(), d);
            } else {
                let harici = self.kok.join("Kırmızı Kartoon/Görseller/son_kart").join(format!("{ad}.png"));
                if harici.is_file() {
                    self.son_kart.insert(ad.to_string(), yol_yaz(&harici));
                }
            }
        }
        self.golge = self.depo_bul("golge", ".png");
        Ok(())
    }

    fn ses_tablosu_oku(&mut self) -> Result<()> {
        let varsayilan: HashMap<String, TabloSatir> = serde_json::from_str(include_str!("ses_tablosu.json")).context("gömülü ses_tablosu.json bozuk")?;
        self.ses_tablosu = varsayilan;
        for yol in [self.senaryo_dizin.join("ses_tablosu.json"), self.depo.join("ses_tablosu.json")] {
            if yol.is_file() {
                let metin = std::fs::read_to_string(&yol).with_context(|| format!("{} okunamadı", yol.display()))?;
                let harita: HashMap<String, TabloSatir> = serde_json::from_str(metin.trim_start_matches('\u{feff}')).with_context(|| format!("{} geçersiz", yol.display()))?;
                self.ses_tablosu.extend(harita);
            }
        }
        Ok(())
    }

    fn depo_bul(&self, onek: &str, uzanti: &str) -> Option<String> {
        let rd = std::fs::read_dir(&self.depo).ok()?;
        let uz = uzanti.to_lowercase();
        let mut aday: Vec<String> = rd
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.starts_with(onek) && n.to_lowercase().ends_with(&uz) && !n.ends_with(".yazilyor"))
            .collect();
        aday.sort_by_key(|n| (n.len(), n.clone()));
        aday.into_iter().next()
    }

    fn coz_klasor(&self, deger: &str) -> PathBuf {
        coz_klasor_bul(&self.kutuphane, &self.senaryo_dizin, &self.kok, deger)
    }

    fn dosya_bul(&self, ad: &str) -> Result<PathBuf> {
        let p = Path::new(ad);
        if p.is_absolute() {
            if p.exists() {
                return Ok(p.to_path_buf());
            }
            bail!("dosya yok: {ad}");
        }
        let adaylar = [
            self.senaryo_dizin.join(p),
            self.kok.join(p),
            self.depo.join(p),
            self.kok.join("Raven Projeler/_depo").join(p),
        ];
        for a in &adaylar {
            if a.exists() {
                return Ok(a.clone());
            }
        }
        for d in &self.kutuphane {
            let a = d.join(p);
            if a.exists() {
                return Ok(a);
            }
        }
        bail!("dosya yok: {ad} (senaryo klasörü, Kanallar kökü ya da _depo içinde ara)")
    }

    fn zemin_bul(&self, tur: &str) -> Result<PathBuf> {
        let ad = self
            .senaryo
            .get("zeminler")
            .and_then(|z| z.get(tur))
            .and_then(Value::as_str)
            .with_context(|| format!("zeminler.{tur} tanımlı değil"))?;
        let p = Path::new(ad);
        if p.is_absolute() {
            if p.is_file() {
                return Ok(p.to_path_buf());
            }
            bail!("zemin yok: {ad}");
        }
        for d in self.kutuphane.iter().cloned().chain([self.senaryo_dizin.clone(), self.kok.clone()]) {
            let a = d.join(p);
            if a.is_file() {
                return Ok(a);
            }
        }
        bail!("zemin yok: {ad} (kutuphane klasörlerinde arandı)")
    }

    fn zemin_satiri(&self, sid: &str, tur: &str) -> Result<String> {
        let yol = self.zemin_bul(tur)?;
        Ok(format!("zemin {sid} {}", tirnakli(&yol)))
    }

    fn zemin_satiri_sec(&self, sid: &str, turler: &[&str]) -> Result<String> {
        for t in turler {
            if self.senaryo.get("zeminler").and_then(|z| z.get(*t)).is_some() {
                return self.zemin_satiri(sid, t);
            }
        }
        bail!("zeminler içinde {} tanımlı değil", turler.join(" ya da "))
    }

    fn poz_dosya(&self, kim: &str, poz: &str) -> Result<PathBuf> {
        for d in &self.kutuphane {
            for ad in [format!("s_{kim}_{poz}.webp"), format!("s_{kim}_{poz}.png")] {
                let y = d.join(&ad);
                if y.is_file() {
                    return Ok(y);
                }
            }
            if (poz.contains('/') || poz.contains('\\') || poz.contains('.')) && d.join(poz).is_file() {
                return Ok(d.join(poz));
            }
        }
        let onek = format!("s_{kim}_");
        let mut var: Vec<String> = Vec::new();
        for d in &self.kutuphane {
            let Ok(rd) = std::fs::read_dir(d) else { continue };
            for e in rd.flatten() {
                let ad = e.file_name().to_string_lossy().to_string();
                let alt = ad.to_lowercase();
                if alt.starts_with(&onek) && (alt.ends_with(".webp") || alt.ends_with(".png")) {
                    let govde = &ad[onek.len()..];
                    let govde = govde.rsplit_once('.').map_or(govde, |x| x.0);
                    if !var.iter().any(|v| v == govde) {
                        var.push(govde.to_string());
                    }
                }
            }
        }
        var.sort();
        let mut liste: Vec<String> = Vec::new();
        let mut kos = Vec::new();
        for v in &var {
            if let Some(h) = v.strip_prefix("kos") {
                if h.len() == 1 && "ABCD".contains(h) {
                    if !kos.iter().any(|x: &String| x == "kos") {
                        kos.push("kos".to_string());
                        liste.push("kos A/B/C/D".to_string());
                    }
                    continue;
                }
            }
            liste.push(v.clone());
        }
        bail!("{kim} için '{poz}' pozu yok. Var olanlar: {}", liste.join(", "));
    }

    fn poz_duragan(&self, kim: &str, poz: &str) -> bool {
        let ad = poz.to_lowercase();
        if ["diz", "yatis", "yerde", "otur"].iter().any(|k| ad.contains(k)) {
            return true;
        }
        if let Ok(yol) = self.poz_dosya(kim, poz)
            && let Ok(kart) = crate::poz::oku(&yol)
            && let Some(oran) = kart.oran
        {
            return oran < 1.0;
        }
        false
    }

    fn kisileri_ekle(&mut self, c: &mut Vec<String>, sc: &Value, sid: &str, pankart: bool, sure: f64) -> Result<()> {
        let Some(kisiler) = sc.get("kisiler").and_then(Value::as_array) else { return Ok(()) };
        let mut kullanilan: HashSet<String> = HashSet::new();
        for (idx, kisi) in kisiler.iter().enumerate() {
            let kim = kisi.get("kim").and_then(Value::as_str).context("kisi içinde 'kim' yok")?;
            let pozlar: Vec<&str> = kisi
                .get("pozlar")
                .and_then(Value::as_array)
                .context("kisi içinde 'pozlar' listesi yok")?
                .iter()
                .filter_map(Value::as_str)
                .collect();
            if pozlar.is_empty() {
                bail!("{sid}: '{kim}' için poz verilmedi");
            }
            let mut adlar: Vec<&str> = pozlar.clone();
            let sinir = if pozlar.iter().all(|p| self.poz_duragan(kim, p)) { 2.5 } else { 1.0 };
            let parca = sure / adlar.len() as f64;
            if parca > sinir + 1e-6 {
                let gerek = (sure / sinir).ceil() as usize;
                let temel = adlar.clone();
                while adlar.len() < gerek {
                    let i = adlar.len() % temel.len();
                    adlar.push(temel[i]);
                }
            }
            let mut yollar = Vec::new();
            for p in &adlar {
                yollar.push(self.poz_dosya(kim, p)?);
            }
            let mut kid = kisi.get("id").and_then(Value::as_str).map(String::from).unwrap_or_else(|| kim.to_string());
            if !kullanilan.insert(kid.clone()) {
                kid = format!("{kid}{}", idx + 1);
                kullanilan.insert(kid.clone());
            }
            let mut s = format!("koy {sid}/{kid} \"{}\"", yollar.iter().map(|p| yol_yaz(p)).collect::<Vec<_>>().join(","));
            if let Some(y) = kisi.get("yer") {
                let ys = match y {
                    Value::String(x) => x.clone(),
                    Value::Number(n) => sayi_temiz(n.as_f64().unwrap_or(0.5)),
                    _ => bail!("{sid}/{kid}: yer metin ya da sayı olmalı"),
                };
                s += &format!(" yer={ys}");
            }
            let buyuk = kisi.get("buyuk").and_then(Value::as_bool).unwrap_or(false);
            let derin = kisi.get("derin").and_then(Value::as_f64).or(if pankart && buyuk { Some(1.0) } else { None });
            if let Some(d) = derin {
                s += &format!(" derin={d:.2}");
            }
            if let Some(b) = kisi.get("boy").and_then(Value::as_f64) {
                s += &format!(" boy={}", sayi_temiz(b));
            }
            if kisi.get("ayna").and_then(Value::as_bool).unwrap_or(false) {
                s += " ayna";
            }
            if kisi.get("golge").and_then(Value::as_bool) == Some(false) {
                s += " golge=yok";
            }
            c.push(s);
        }
        Ok(())
    }

    /// `kale_sablon::kale_verisi` çağrısına takımlarla birlikte senaryonun çözülmüş kütüphane klasörlerini verir.
    fn kale_takimlari(&self) -> Value {
        let kutuphane = Value::Array(self.kutuphane.iter().map(|p| Value::String(yol_yaz(p))).collect());
        match &self.takimlar {
            Value::Object(o) => {
                let mut o = o.clone();
                o.insert("kutuphane".into(), kutuphane);
                Value::Object(o)
            }
            _ => serde_json::json!({ "kutuphane": kutuphane }),
        }
    }

    fn takim(&self, taraf: &str, varsayilan_kisa: &str, varsayilan_renk: &str, varsayilan_yazi: &str) -> Result<(String, [u8; 3], [u8; 3])> {
        let t = self.takimlar.get(taraf).unwrap_or(&Value::Null);
        let kisa = t.get("kisa").and_then(Value::as_str).unwrap_or(varsayilan_kisa).to_string();
        let renk = t.get("renk").and_then(Value::as_str).map(|s| rozet::hex_renk(s, [22, 36, 92])).unwrap_or_else(|| rozet::renk_coz(varsayilan_renk));
        let yazi = t.get("yazi").and_then(Value::as_str).map(|s| rozet::hex_renk(s, [255, 255, 255])).unwrap_or_else(|| rozet::renk_coz(varsayilan_yazi));
        Ok((kisa, renk, yazi))
    }

    fn skor_komutlari(&mut self, c: &mut Vec<String>, sid: &str, skor: &str, dk: &str, sc: &Value) -> Result<()> {
        if sc.get("serit") == Some(&Value::Bool(false)) || sc.get("serit").and_then(Value::as_str).is_some_and(|s| matches!(s, "yok" | "hayir" | "kapali")) {
            return Ok(());
        }
        let (ev_k, ev_r, ev_y) = self.takim("ev", "KAS", "#16245c", "#ffffff")?;
        let (dep_k, dep_r, dep_y) = self.takim("dep", "FB", "#ffd600", "#16245c")?;
        let dk_goster = if !dk.is_empty() && dk.chars().all(|c| c.is_ascii_digit()) { format!("{dk}'") } else { dk.to_string() };
        let anahtar = format!("{ev_k}|{skor}|{dep_k}|{dk_goster}|{ev_r:?}|{ev_y:?}|{dep_r:?}|{dep_y:?}");
        let hash = fnv(&anahtar);
        let dosya = format!("kur_skor_{hash}.png");
        let hedef = self.proje_dizini.join("varliklar").join(&dosya);
        if !hedef.exists() {
            rozet::serit(&self.font, (&ev_k, ev_r, ev_y), skor, (&dep_k, dep_r, dep_y), &dk_goster, &hedef)?;
        }
        let rel = format!("varliklar/{dosya}");
        c.push(format!("resim {sid}/skor \"{rel}\""));
        c.push(format!("{sid}/skor x=540 y=167"));
        Ok(())
    }

    fn gecis_logo_skor(&mut self, c: &mut Vec<String>, sid: &str, sc: &Value, skor: &str, dk: &str) -> Result<()> {
        let gecis = self.alt_gecis.clone();
        c.push(format!("resim {sid}/gecis \"{gecis}\" en=1080 boy=520"));
        c.push(format!("{sid}/gecis x=540 y=1660"));
        self.skor_komutlari(c, sid, skor, dk, sc)?;
        let logo = self.filigran.clone();
        c.push(format!("resim {sid}/logo \"{logo}\""));
        c.push(format!("{sid}/logo x=835 y=300"));
        Ok(())
    }

    fn etiket_stili(ad: &str) -> ([u8; 3], [u8; 3], f32) {
        match ad {
            "krem" => (rozet::renk_coz("#f4e9d8"), rozet::renk_coz("#1b2238"), 56.0),
            "lacivert" => (rozet::renk_coz("#16245c"), rozet::renk_coz("#ffffff"), 50.0),
            "turuncu" => (rozet::renk_coz("#ec6a0c"), rozet::renk_coz("#ffffff"), 46.0),
            "yesil" => (rozet::renk_coz("#78c83c"), rozet::renk_coz("#1b2238"), 46.0),
            "koyu" => (rozet::renk_coz("#1e1e1e"), rozet::renk_coz("#ffffff"), 46.0),
            "kirmizi" => (rozet::renk_coz("#c81e28"), rozet::renk_coz("#ffffff"), 96.0),
            _ => (rozet::renk_coz("#ffd600"), rozet::renk_coz("#16245c"), 52.0),
        }
    }

    fn damga_stili(ad: &str) -> ([u8; 3], f32) {
        match ad {
            "koyu" => (rozet::renk_coz("#1e1e1e"), 140.0),
            "yesil" => (rozet::renk_coz("#3c9628"), 140.0),
            "lacivert" => (rozet::renk_coz("#16245c"), 140.0),
            "kirmizi" => (rozet::renk_coz("#e0202e"), 150.0),
            _ => (rozet::renk_coz("#ec6a0c"), 130.0),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn rozet_ekle(
        &mut self,
        c: &mut Vec<String>,
        sid: &str,
        sure: f64,
        oge: &Value,
        varsayilan_kind: &str,
        onek: &str,
        sira: usize,
        varsayilan_y: f64,
        varsayilan_t0: f64,
        varsayilan_gir: bool,
        varsayilan_px: Option<f32>,
    ) -> Result<()> {
        let obj = oge.as_object();
        let metin = match oge {
            Value::String(s) => s.clone(),
            Value::Object(o) => o.get("metin").or_else(|| o.get("yazi")).and_then(Value::as_str).context("rozet nesnesinde 'metin' yok")?.to_string(),
            _ => bail!("etiket/damga metin ya da nesne olmalı"),
        };
        let stil = obj.and_then(|o| o.get("stil")).and_then(Value::as_str).map(|s| sade_ad(s));
        let mut kind = obj.and_then(|o| o.get("tur")).and_then(Value::as_str).map(|s| sade_ad(s)).unwrap_or_else(|| varsayilan_kind.to_string());
        if stil.as_deref() == Some("buyuk") {
            kind = "buyuk".into();
        }
        let px = obj.and_then(|o| o.get("px").or_else(|| o.get("boyut"))).and_then(Value::as_f64).map(|x| x as f32).or(varsayilan_px);
        let x = obj.and_then(|o| o.get("x")).and_then(Value::as_f64).unwrap_or(540.0);
        let y = obj.and_then(|o| o.get("y")).and_then(Value::as_f64).unwrap_or(varsayilan_y);
        let t0 = obj.and_then(|o| o.get("t0").or_else(|| o.get("t"))).and_then(Value::as_f64).unwrap_or(varsayilan_t0);
        let t1 = obj.and_then(|o| o.get("t1").or_else(|| o.get("bitis"))).and_then(Value::as_f64);
        let giris = obj.and_then(|o| o.get("gir")).or_else(|| obj.and_then(|o| o.get("giris")));
        let (gir, gir_sure) = match giris {
            Some(Value::Bool(false)) => (None, 0.18),
            Some(Value::Bool(true)) => (Some("patla".to_string()), 0.18),
            Some(Value::String(s)) if matches!(sade_ad(s).as_str(), "yok" | "hayir" | "kapali") => (None, 0.18),
            Some(Value::String(s)) => (Some(s.clone()), 0.18),
            _ if varsayilan_gir => (Some("patla".to_string()), 0.18),
            _ => (None, 0.18),
        };
        let gir_sure = obj.and_then(|o| o.get("gir_sure")).and_then(Value::as_f64).unwrap_or(gir_sure);
        let cikis = obj.and_then(|o| o.get("cik")).or_else(|| obj.and_then(|o| o.get("cikis")));
        let (cik, cik_sure) = match cikis {
            Some(Value::Bool(false)) | None => (None, 0.1),
            Some(Value::Bool(true)) => (Some("belir".to_string()), 0.1),
            Some(Value::String(s)) if matches!(sade_ad(s).as_str(), "yok" | "hayir" | "kapali") => (None, 0.1),
            Some(Value::String(s)) => (Some(s.clone()), 0.1),
            _ => (None, 0.1),
        };
        let cik_sure = obj.and_then(|o| o.get("cik_sure")).and_then(Value::as_f64).unwrap_or(cik_sure);
        let gir_t = obj.and_then(|o| o.get("gir_t").or_else(|| o.get("gir_bas"))).and_then(Value::as_f64).unwrap_or(t0);
        let cik_t = obj.and_then(|o| o.get("cik_t").or_else(|| o.get("cik_bas"))).and_then(Value::as_f64).unwrap_or_else(|| t1.unwrap_or(sure));

        let renk_anahtar = format!("{:?}|{:?}|{:?}", obj.and_then(|o| o.get("zemin")), obj.and_then(|o| o.get("yazi")), obj.and_then(|o| o.get("renk")));
        let hash = fnv(&format!("{kind}|{metin}|{px:?}|{stil:?}|{renk_anahtar}"));
        let dosya = format!("kur_{onek}_{hash}.png");
        let hedef = self.proje_dizini.join("varliklar").join(&dosya);
        let en_boy: [u32; 2] = if hedef.exists() {
            let img = image::image_dimensions(&hedef)?;
            [img.0, img.1]
        } else {
            match kind.as_str() {
                "damga" => {
                    let (def_renk, def_px) = Self::damga_stili(stil.as_deref().unwrap_or("turuncu"));
                    let renk = obj.and_then(|o| o.get("renk")).and_then(Value::as_str).map(|s| rozet::hex_renk(s, def_renk)).unwrap_or(def_renk);
                    let p = px.unwrap_or(def_px);
                    rozet::damga(&self.font, &metin, renk, p, &hedef)?
                }
                "buyuk" => {
                    let p = px.unwrap_or(210.0);
                    rozet::buyuk(&self.font, &metin, p, &hedef)?
                }
                _ => {
                    let (def_z, def_y, def_px) = Self::etiket_stili(stil.as_deref().unwrap_or("sari"));
                    let zemin = obj.and_then(|o| o.get("zemin")).and_then(Value::as_str).map(|s| rozet::hex_renk(s, def_z)).unwrap_or(def_z);
                    let yazi = obj.and_then(|o| o.get("yazi")).and_then(Value::as_str).map(|s| rozet::hex_renk(s, def_y)).unwrap_or(def_y);
                    let p = px.unwrap_or(def_px);
                    rozet::etiket(&self.font, &metin, zemin, yazi, p, &hedef)?
                }
            }
        };
        let rel = format!("varliklar/{dosya}");
        let kid = format!("{onek}{sira}");
        c.push(format!("resim {sid}/{kid} \"{rel}\" en={} boy={}", en_boy[0], en_boy[1]));
        let mut ikinci = format!("{sid}/{kid} x={} y={} opaklik={}", sayi_temiz(x), sayi_temiz(y), op_metin(t0, t1, sure));
        if let Some(g) = gir {
            ikinci += &format!(" gir={g}@{}:{}", sayi_temiz(gir_t), sayi_temiz(gir_sure));
        }
        if let Some(ck) = cik {
            ikinci += &format!(" cik={ck}@{}:{}", sayi_temiz(cik_t), sayi_temiz(cik_sure));
        }
        c.push(ikinci);
        Ok(())
    }

    fn etiketler(&mut self, c: &mut Vec<String>, sc: &Value, sid: &str, sure: f64) -> Result<()> {
        let pankart = sc.get("tur").and_then(Value::as_str) == Some("pankart");
        if let Some(etiket) = sc.get("etiket") {
            let liste: Vec<Value> = match etiket {
                Value::Array(a) => a.clone(),
                _ => vec![etiket.clone()],
            };
            for (i, item) in liste.iter().enumerate() {
                let vars_y = if pankart { 560.0 } else { 445.0 } + 115.0 * i as f64;
                let stil = if i == 0 { "sari" } else if i == 1 { "krem" } else { "lacivert" };
                let (_, _, px) = Self::etiket_stili(stil);
                let px = match item.get("stil").and_then(Value::as_str).map(sade_ad).as_deref() {
                    Some(s) => Some(Self::etiket_stili(&s).2),
                    None => Some(px),
                };
                self.rozet_ekle(c, sid, sure, item, "etiket", "et", i + 1, vars_y, 0.0, false, px)?;
            }
        }
        if let Some(damga) = sc.get("damga") {
            let liste: Vec<Value> = match damga {
                Value::Array(a) => a.clone(),
                _ => vec![damga.clone()],
            };
            for (i, item) in liste.iter().enumerate() {
                let t0 = item.get("t").and_then(Value::as_f64).or_else(|| item.get("t0").and_then(Value::as_f64)).unwrap_or(0.0);
                self.rozet_ekle(c, sid, sure, item, "damga", "dm", i + 1, 640.0, t0, true, None)?;
            }
        }
        if let Some(satirlar) = sc.get("satirlar").and_then(Value::as_array) {
            for (i, item) in satirlar.iter().enumerate() {
                let stil = ["sari", "krem", "kirmizi"][i % 3];
                let (_, _, px) = Self::etiket_stili(stil);
                let vars_px = if stil == "kirmizi" { 96.0 } else if stil == "krem" { 80.0 } else { 80.0 };
                let _ = px;
                let vars_y = match i {
                    0 => 470.0,
                    1 => 590.0,
                    2 => 730.0,
                    _ => 470.0 + 120.0 * i as f64,
                };
                let vars_t0 = 1.05 * i as f64;
                self.rozet_ekle(c, sid, sure, item, "etiket", "st", i + 1, vars_y, vars_t0, true, Some(vars_px))?;
            }
        }
        Ok(())
    }

    fn mac_hazir(&self, mut veri: Value, _sc: &Value) -> Result<Value> {
        let Some(obj) = veri.as_object_mut() else { return Ok(veri) };
        if let Some(k) = obj.get("klasor").and_then(Value::as_str).map(String::from) {
            let p = self.coz_klasor(&k);
            obj.insert("klasor".into(), Value::String(yol_yaz(&p)));
        } else if let Some(d) = self.kutuphane.first() {
            obj.insert("klasor".into(), Value::String(yol_yaz(d)));
        }
        if let Some(ks) = obj.get("klasorler").and_then(Value::as_array).cloned() {
            let yeni: Vec<Value> = ks
                .iter()
                .filter_map(Value::as_str)
                .map(|s| Value::String(yol_yaz(&self.coz_klasor(s))))
                .collect();
            obj.insert("klasorler".into(), Value::Array(yeni));
        }
        Ok(veri)
    }

    fn son_kart_kur(&mut self, c: &mut Vec<String>, sc: &Value, sid: &str, sure: f64, skor: &str, dk: &str) -> Result<Vec<Olay>> {
        c.push(self.zemin_satiri(sid, "kenar")?);
        if let Some(kisiler) = sc.get("kisiler").and_then(Value::as_array) {
            for (ki, kisi) in kisiler.iter().enumerate() {
                let kim = kisi.get("kim").and_then(Value::as_str).context("son_kart kişisinde 'kim' yok")?;
                let pozlar: Vec<&str> = kisi.get("pozlar").and_then(Value::as_array).context("son_kart kişisinde 'pozlar' yok")?.iter().filter_map(Value::as_str).collect();
                if pozlar.is_empty() {
                    bail!("{sid}: '{kim}' için poz verilmedi");
                }
                let mut adlar = pozlar.clone();
                let sinir = if pozlar.iter().all(|p| self.poz_duragan(kim, p)) { 2.5 } else { 1.0 };
                if sure / adlar.len() as f64 > sinir + 1e-6 {
                    let gerek = (sure / sinir).ceil() as usize;
                    let temel = adlar.clone();
                    while adlar.len() < gerek {
                        let i = adlar.len() % temel.len();
                        adlar.push(temel[i]);
                    }
                }
                let x = kisi.get("x").and_then(Value::as_f64).unwrap_or(if ki == 0 { 225.0 } else { 860.0 });
                let ayak = kisi.get("ayak").and_then(Value::as_f64).unwrap_or(1895.0);
                let h = kisi.get("h").and_then(Value::as_f64).unwrap_or(430.0);
                let n = adlar.len();
                let dilim = sure / n as f64;
                let golge_var = kisi.get("golge").and_then(Value::as_bool).unwrap_or(true) && self.golge.is_some();
                for (i, poz) in adlar.iter().enumerate() {
                    let yol = self.poz_dosya(kim, poz)?;
                    let (w0, h0) = image::image_dimensions(&yol).with_context(|| format!("boyut okunamadı: {}", yol.display()))?;
                    let en = (f64::from(w0) * h / f64::from(h0.max(1))).round() as u32;
                    let boy = h.round() as u32;
                    let t0 = dilim * i as f64;
                    let t1 = if i + 1 == n { sure } else { dilim * (i + 1) as f64 };
                    let op = op_metin(t0, Some(t1), sure);
                    let kid = format!("{kim}{i}");
                    if golge_var && let Some(g) = &self.golge {
                        let sw = (f64::from(en) * 0.7).round() as u32;
                        let sh = (f64::from(en) * 0.11).round() as u32;
                        c.push(format!("resim {sid}/{kid}_g \"{g}\" en={sw} boy={sh}"));
                        c.push(format!("{sid}/{kid}_g x={} y={} opaklik={op}", sayi_temiz(x), sayi_temiz(ayak - 4.0)));
                    }
                    c.push(format!("resim {sid}/{kid} {} en={en} boy={boy}", tirnakli(&yol)));
                    c.push(format!("{sid}/{kid} x={} y={} opaklik={op} hareket=nefes", sayi_temiz(x), sayi_temiz(ayak - h / 2.0)));
                }
            }
        }
        let son_kart = self.son_kart.clone(); let al = |ad: &str| -> Result<String> { son_kart.get(ad).cloned().with_context(|| format!("son_kart resmi yok: {ad}")) };
        let bas = al("baslik")?;
        c.push(format!("resim {sid}/bas \"{bas}\""));
        c.push(format!("{sid}/bas x=540 y=470 gir=patla@0.0:0.25"));
        let pano = al("pano")?;
        c.push(format!("resim {sid}/pano \"{pano}\""));
        c.push(format!("{sid}/pano x=540 y=985 gir=patla@0.12:0.22"));
        for (i, (ad, layer)) in [("satir_ig_ikon", "sig"), ("satir_tt_ikon", "stt"), ("satir_yt_ikon", "syt")].iter().enumerate() {
            let t = 0.3 + 0.22 * i as f64;
            let yol = al(ad)?;
            let y = 835.0 + 150.0 * i as f64;
            c.push(format!("resim {sid}/{layer} \"{yol}\""));
            c.push(format!(
                "{sid}/{layer} x=540 y={} opaklik=0:0,{:.2}:0,{:.2}:1 gir=patla@{:.2}:0.2",
                sayi_temiz(y),
                t - 0.01,
                t,
                t
            ));
            if i == 1 {
                self.skor_komutlari(c, sid, skor, dk, sc)?;
            }
        }
        Ok(Vec::new())
    }

    fn saha_otomatik(veri: &Value, olaylar: &mut Vec<Olay>) {
        if let Some(gol) = veri.get("gol").and_then(Value::as_f64) {
            olaylar.push(Olay { ad: "ag".into(), t: gol, seviye: None });
        }
        let mut eldiven_var = false;
        if let Some(oyuncular) = veri.get("oyuncular").and_then(Value::as_array) {
            for oy in oyuncular {
                if let Some(pozlar) = oy.get("poz").and_then(Value::as_array) {
                    for p in pozlar {
                        let Some(ad) = p.as_array().and_then(|a| a.get(2)).and_then(Value::as_str) else { continue };
                        let ad = ad.to_lowercase();
                        if !eldiven_var && (ad.contains("tut") || ad.contains("kay")) {
                            if let Some(t) = p.as_array().and_then(|a| a.get(0)).and_then(Value::as_f64) {
                                olaylar.push(Olay { ad: "eldiven".into(), t, seviye: None });
                                eldiven_var = true;
                            }
                        }
                    }
                }
            }
        }
    }

    fn kale_otomatik(veri: &Value, sc: &Value, olaylar: &mut Vec<Olay>) {
        let vur = veri.get("vur").and_then(Value::as_f64);
        if let Some(t) = vur {
            olaylar.push(Olay { ad: "vurus".into(), t, seviye: None });
        }
        let dokun = veri.get("dokun").and_then(|d| d.get("t")).and_then(Value::as_f64);
        let sonuc = sc.get("sonuc").and_then(Value::as_str).unwrap_or("");
        if let Some(t) = dokun {
            olaylar.push(Olay { ad: "eldiven".into(), t, seviye: None });
        } else if sonuc == "kurtaris" {
            let t = veri.get("gol").and_then(Value::as_f64).or_else(|| vur.map(|v| v + 0.4)).unwrap_or(0.5);
            olaylar.push(Olay { ad: "eldiven".into(), t, seviye: None });
        }
        let disari = veri.get("disari").and_then(Value::as_bool).unwrap_or(false);
        if !disari && !matches!(sonuc, "kurtaris" | "disari" | "ustten" | "ofsayt")
            && let Some(gol) = veri.get("gol").and_then(Value::as_f64)
        {
            olaylar.push(Olay { ad: "ag".into(), t: gol, seviye: None });
        }
    }

    fn efekt_olaylari(&mut self, sc: &Value, tur: &str, veri: Option<&Value>) -> Result<Vec<Olay>> {
        if let Some(explicit) = sc.get("efekt") {
            let liste: Vec<Value> = match explicit {
                Value::Array(a) => a.clone(),
                _ => vec![explicit.clone()],
            };
            let mut v = Vec::new();
            for item in liste {
                if let Some(a) = item.as_array() {
                    let ad = a.first().and_then(Value::as_str).context("efekt listesinde ad yok")?.to_string();
                    let t = a.get(1).and_then(Value::as_f64).context("efekt listesinde zaman yok")?;
                    let seviye = a.get(2).and_then(Value::as_f64).map(|x| x as f32);
                    v.push(Olay { ad, t, seviye });
                } else if let Some(o) = item.as_object() {
                    let ad = o.get("ad").or_else(|| o.get("tur")).and_then(Value::as_str).context("efekt nesnesinde 'ad' yok")?.to_string();
                    let t = o.get("t").and_then(Value::as_f64).context("efekt nesnesinde 't' yok")?;
                    let seviye = o.get("seviye").and_then(Value::as_f64).map(|x| x as f32);
                    v.push(Olay { ad, t, seviye });
                } else {
                    bail!("efekt öğesi [ad, t, seviye?] ya da nesne olmalı");
                }
            }
            return Ok(v);
        }
        let mut olaylar = Vec::new();
        match tur {
            "kale" => {
                if let Some(v) = veri {
                    Self::kale_otomatik(v, sc, &mut olaylar);
                }
            }
            "saha" => {
                if let Some(v) = veri {
                    Self::saha_otomatik(v, &mut olaylar);
                }
            }
            _ => {
                if let Some(damga) = sc.get("damga") {
                    let liste: Vec<&Value> = match damga {
                        Value::Array(a) => a.iter().collect(),
                        _ => vec![damga],
                    };
                    for item in liste {
                        let t = item.get("t").and_then(Value::as_f64).or_else(|| item.get("t0").and_then(Value::as_f64)).unwrap_or(0.0);
                        olaylar.push(Olay { ad: "vurus".into(), t, seviye: None });
                    }
                }
            }
        }
        let ofsayt = sc.get("ofsayt").and_then(Value::as_bool).unwrap_or(false) || sc.get("sonuc").and_then(Value::as_str) == Some("ofsayt");
        if ofsayt {
            let t = sc.get("ofsayt_t").and_then(Value::as_f64).unwrap_or(0.05);
            olaylar.push(Olay { ad: "duduk".into(), t, seviye: None });
        }
        Ok(olaylar)
    }

    fn sahne_kur(&mut self, girdi: &SahneGirdi) -> Result<(Vec<String>, Vec<Olay>)> {
        let sc = &girdi.deger;
        let sid = &girdi.id;
        let sure = girdi.sure;
        let tur = girdi.tur.as_str();
        let ad = sc.get("ad").and_then(Value::as_str).unwrap_or(sid).replace('"', "'");
        let mut c = vec![format!("sahne {sid} {} gecis=0 ad=\"{ad}\"", sayi_temiz(sure))];
        let mut veri_icin: Option<Value> = None;
        match tur {
            "kenar" => {
                if sc.get("kisiler").and_then(Value::as_array).is_none_or(|a| a.is_empty()) {
                    bail!("{sid}: kenar sahnesinde kişi yok; 'kisiler' ekle");
                }
                c.push(self.zemin_satiri(sid, "kenar")?);
                self.kisileri_ekle(&mut c, sc, sid, false, sure)?;
            }
            "pankart" => {
                c.push(self.zemin_satiri(sid, "pankart")?);
                self.kisileri_ekle(&mut c, sc, sid, true, sure)?;
            }
            "tribun" => {
                c.push(self.zemin_satiri_sec(sid, &["tribun", "pankart", "kenar"])?);
                self.kisileri_ekle(&mut c, sc, sid, false, sure)?;
            }
            "kart" => {
                let zemin_tur = sc.get("zemin").and_then(Value::as_str).unwrap_or("kenar");
                match self.zemin_satiri(sid, zemin_tur) {
                    Ok(satir) => c.push(satir),
                    Err(_) => {
                        let renk = sc.get("yazi_zemin").and_then(Value::as_str).unwrap_or("#10161f");
                        c.push(format!("renk {sid}/arka {renk} en=1080 boy=1920"));
                        c.push(format!("{sid}/arka sira=alt"));
                    }
                }
                self.kisileri_ekle(&mut c, sc, sid, false, sure)?;
            }
            "saha" => {
                let mac = sc.get("mac").cloned().context("saha sahnesi 'mac' verisi ister (MAC.md)")?;
                let veri = self.mac_hazir(mac, sc)?;
                c.push(format!("mac {sid}/saha saha {}", serde_json::to_string(&veri)?));
                veri_icin = Some(veri);
            }
            "kale" => {
                let takimlar = self.kale_takimlari();
                let anlamsal = crate::kale_sablon::kale_verisi(sc, &takimlar)?;
                let veri = match sc.get("mac") {
                    Some(ham) => birlestir(anlamsal, ham.clone()),
                    None => anlamsal,
                };
                if !veri.is_object() || veri.as_object().is_some_and(|o| o.is_empty()) {
                    bail!("{sid}: kale sahnesi için maç verisi yok; 'mac' ya da anlamsal alanlar (vurucu, kaleci, vurus, sonuc, yon, mesafe) ver");
                }
                let veri = self.mac_hazir(veri, sc)?;
                c.push(format!("mac {sid}/kale kale {}", serde_json::to_string(&veri)?));
                veri_icin = Some(veri);
            }
            "son_kart" => {
                let olaylar = self.son_kart_kur(&mut c, sc, sid, sure, &girdi.skor, &girdi.dk)?;
                return Ok((c, olaylar));
            }
            x => bail!("{sid}: bilinmeyen sahne türü '{x}' (kenar, pankart, tribun, kart, kale, saha, son_kart)"),
        }
        self.gecis_logo_skor(&mut c, sid, sc, &girdi.skor, &girdi.dk)?;
        self.etiketler(&mut c, sc, sid, sure)?;
        let olaylar = self.efekt_olaylari(sc, tur, veri_icin.as_ref())?;
        Ok((c, olaylar))
    }

    fn efekt_dosyasi(&self, onek: &str) -> Result<PathBuf> {
        for uz in [".mp3", ".wav"] {
            if let Some(ad) = self.depo_bul(onek, uz) {
                return Ok(self.depo.join(ad));
            }
        }
        bail!("efekt sesi yok: {onek} (_depo içinde arandı)")
    }

    fn altyazi_komutu(&self) -> Result<Option<String>> {
        let Some(sozler) = self.senaryo.get("ses").and_then(|s| s.get("sozler")).and_then(Value::as_str) else { return Ok(None) };
        let yol = self.dosya_bul(sozler)?;
        let font = if self.font_ad.ends_with(".ttf") { self.font_ad.clone() } else { "kalin".to_string() };
        Ok(Some(format!("altyazi {} font={} y=1530", tirnakli(&yol), if font.contains('/') || font.contains(':') { tirnakli(Path::new(&font)) } else { font })))
    }

    fn ses_komutlari(&self, olaylar: &[(f64, Olay)]) -> Result<Vec<String>> {
        let mut satirlar = Vec::new();
        if let Some(ses) = self.senaryo.get("ses") {
            if let Some(m) = ses.get("muzik").and_then(Value::as_str) {
                let yol = self.dosya_bul(m)?;
                let sev = ses.get("seviye").and_then(Value::as_f64).unwrap_or(1.0);
                satirlar.push(format!("ses muzik {} bas=0 seviye={}", tirnakli(&yol), sayi_temiz(sev)));
            }
            if let Some(sp) = ses.get("spiker").and_then(Value::as_array) {
                for s in sp {
                    let dosya = s.get("dosya").and_then(Value::as_str).context("spiker için 'dosya' yok")?;
                    let yol = self.dosya_bul(dosya)?;
                    let bas = s.get("bas").and_then(Value::as_f64).unwrap_or(0.0);
                    let sev = s.get("seviye").and_then(Value::as_f64).unwrap_or(1.0);
                    satirlar.push(format!("ses spiker {} bas={} seviye={}", tirnakli(&yol), sayi_temiz(bas), sayi_temiz(sev)));
                }
            }
        }
        for (t, o) in olaylar {
            let satir = self.ses_tablosu.get(&o.ad).with_context(|| format!("efekt tablosunda '{}' yok (ses_tablosu.json)", o.ad))?;
            let sev = f64::from(o.seviye.unwrap_or(satir.seviye));
            let dosya = self.efekt_dosyasi(&satir.dosya)?;
            satirlar.push(format!("ses efekt {} bas={} seviye={}", tirnakli(&dosya), sayi_temiz(*t), sayi_temiz(sev)));
        }
        Ok(satirlar)
    }
}

fn senaryo_sahneleri(senaryo: &Value) -> Result<Vec<SahneGirdi>> {
    let sahneler = senaryo.get("sahneler").and_then(Value::as_array).context("senaryoda 'sahneler' listesi yok")?;
    let mut t = 0.0f64;
    let mut skor = "0-0".to_string();
    let mut dk = String::new();
    let mut v = Vec::new();
    for sc in sahneler {
        let id = sc.get("id").and_then(Value::as_str).context("sahnede 'id' yok")?.to_string();
        let tur = sc.get("tur").and_then(Value::as_str).context("sahnede 'tur' yok")?.to_string();
        let sure = sc.get("sure").and_then(Value::as_f64).with_context(|| format!("{id}: 'sure' yok"))?;
        if sure <= 0.0 {
            bail!("{id}: sure 0'dan büyük olmalı");
        }
        if let Some(s) = sc.get("skor").and_then(Value::as_str)
            && s != "yok"
        {
            skor = s.to_string();
        }
        if let Some(d) = sc.get("dakika").and_then(Value::as_str)
            && !d.is_empty()
        {
            dk = d.to_string();
        }
        let dk_etkin = if tur == "son_kart" { "MS".to_string() } else { dk.clone() };
        v.push(SahneGirdi { deger: sc.clone(), id, tur, sure, bas: t, skor: skor.clone(), dk: dk_etkin });
        t += sure;
    }
    Ok(v)
}

/// `raven kur <senaryo.json> [--proje <yol>] [--sahne a,b]`.
pub fn kur(senaryo_yolu: &Path, proje: Option<PathBuf>, secili: &[String]) -> Result<String> {
    let senaryo_yolu = abs_yol(senaryo_yolu);
    let metin = std::fs::read_to_string(&senaryo_yolu).with_context(|| format!("senaryo okunamadı: {}", senaryo_yolu.display()))?;
    let senaryo: Value = serde_json::from_str(metin.trim_start_matches('\u{feff}')).with_context(|| format!("senaryo bozuk: {}", senaryo_yolu.display()))?;
    let senaryo_dizin = senaryo_yolu.parent().unwrap_or(Path::new(".")).to_path_buf();
    let kok = kok_bul(&senaryo_dizin);
    let ad = senaryo.get("ad").and_then(Value::as_str).unwrap_or("video").to_string();
    let proje_yolu = match proje {
        Some(p) => abs_yol(&p),
        None => kok.join("Raven Projeler").join(dosya_slug(&ad)).join(format!("{}.raven.json", dosya_slug(&ad))),
    };
    let proje_dizini = proje_yolu.parent().context("proje klasörü yok")?.to_path_buf();
    let var = proje_yolu.exists();
    if let Some(par) = proje_dizini.parent() {
        std::fs::create_dir_all(par).ok();
    }
    std::fs::create_dir_all(&proje_dizini).with_context(|| format!("{} açılamadı", proje_dizini.display()))?;
    let mut k = Kurulum::yeni(senaryo, senaryo_dizin, kok, proje_dizini)?;
    let girdiler = senaryo_sahneleri(&k.senaryo)?;
    let filtre: HashSet<String> = secili.iter().filter(|s| !s.is_empty()).cloned().collect();
    let dizin = k.proje_dizini.clone();
    let dis = Dis { dizin: &dizin, proje_bul: &|_| None };

    if var && !filtre.is_empty() {
        let mut p = Proje::oku(&proje_yolu)?;
        let mut yapilan = Vec::new();
        for g in &girdiler {
            if !filtre.contains(&g.id) {
                continue;
            }
            let si = p.sahneler.iter().position(|x| x.id == g.id).with_context(|| format!("'{}' sahnesi projede yok; --sahne yalnız var olan sahneleri yeniler", g.id))?;
            p.sahneler[si].katmanlar.clear();
            p.sahneler[si].bas = g.bas;
            p.sahneler[si].sure = g.sure;
            let (satirlar, _) = k.sahne_kur(g)?;
            let sonuc = kisa::calistir(&mut p, &dis, &satirlar.join("\n")).with_context(|| format!("{} sahnesi kurulamadı", g.id))?;
            for n in sonuc.notlar {
                if !k.notlar.contains(&n) {
                    k.notlar.push(n);
                }
            }
            if let Some(y) = p.sahneler.iter_mut().find(|x| x.id == g.id) {
                y.bas = g.bas;
            }
            yapilan.push(g.id.clone());
        }
        if let Some(cmd) = k.altyazi_komutu()? {
            kisa::calistir(&mut p, &dis, &cmd)?;
        }
        p.sahneler.sort_by(|a, b| a.bas.total_cmp(&b.bas));
        p.yaz(&proje_yolu)?;
        return Ok(format!("{} sahne yeniden kuruldu: {}. Video {:.1} sn, {} sahne.\n", yapilan.len(), yapilan.join(", "), p.sure(), p.sahneler.len()));
    }

    let mut p = Proje::bos(&ad, GENISLIK, YUKSEKLIK, 30.0);
    p.arka = "#10121c".into();
    depo::depoyu_bagla(&mut p);
    let mut tum_olaylar: Vec<(f64, Olay)> = Vec::new();
    let mut kurulan = 0usize;
    for g in &girdiler {
        let (satirlar, olaylar) = k.sahne_kur(g)?;
        let sonuc = kisa::calistir(&mut p, &dis, &satirlar.join("\n")).with_context(|| format!("{} sahnesi kurulamadı", g.id))?;
        for n in sonuc.notlar {
            if !k.notlar.contains(&n) {
                k.notlar.push(n);
            }
        }
        for o in olaylar {
            tum_olaylar.push((g.bas + o.t, o));
        }
        kurulan += 1;
    }
    if let Some(cmd) = k.altyazi_komutu()? {
        kisa::calistir(&mut p, &dis, &cmd)?;
    }
    let ses = k.ses_komutlari(&tum_olaylar)?;
    if !ses.is_empty() {
        kisa::calistir(&mut p, &dis, &ses.join("\n"))?;
    }
    p.sahneler.sort_by(|a, b| a.bas.total_cmp(&b.bas));
    p.yaz(&proje_yolu)?;
    let mut cikti = format!("{} sahne kuruldu. Video {:.1} sn, {} katman, ses {} klip.\n", kurulan, p.sure(), p.sahneler.iter().map(|s| s.katmanlar.len()).sum::<usize>(), p.ses.iter().map(|i| i.klipler.len()).sum::<usize>());
    for n in &k.notlar {
        cikti.push_str(&format!("not: {n}\n"));
    }
    Ok(cikti)
}

const KOK_ALAN: &[&str] = &["ad", "baslik", "takimlar", "kutuphane", "zeminler", "ses", "sahneler"];
const SAHNE_TURLERI: &[&str] = &["kenar", "pankart", "tribun", "kart", "kale", "saha", "son_kart"];
const TEMEL_SAHNE: &[&str] = &["id", "tur", "sure", "ad", "dakika", "skor", "serit", "etiket", "damga", "satirlar", "efekt", "ofsayt", "ofsayt_t"];
const KALE_ALAN: &[&str] = &["vurucu", "kaleci", "vurus", "sonuc", "yon", "yukseklik", "mesafe", "vur", "sonra", "kale_resim", "top_resim", "kale", "savunan", "takim", "taraf", "saldiran", "hucum", "savunma", "kale_takim", "rakip_kaleci"];
const KISI_ALAN: &[&str] = &["kim", "id", "pozlar", "yer", "derin", "boy", "buyuk", "ayna", "golge", "x", "ayak", "h"];
const ROZET_ALAN: &[&str] = &["metin", "yazi", "stil", "tur", "px", "boyut", "x", "y", "t0", "t1", "t", "bitis", "gir", "giris", "gir_sure", "cik", "cikis", "cik_sure", "gir_t", "gir_bas", "cik_t", "cik_bas", "zemin", "renk"];
const MAC_ALAN: &[&str] = &["klasor", "klasorler", "top_resim", "tribun", "pano", "cim", "kale_resim", "kale", "font", "_proje", "sag", "aksam", "hakem", "kam", "gec", "kx", "kilit", "ymax", "byMax", "xmin", "pencere", "top", "gol", "skor", "ust", "oyuncular", "vur", "hedef", "cikis", "kaleci", "vurucu", "vurucu_sonra", "onde", "dokun", "disari", "direk", "tut", "kafa", "orta", "tepe"];
const OYUNCU_ALAN: &[&str] = &["kim", "yol", "boy", "ad", "renk", "et", "poz", "kos", "dur", "aynasiz", "ters", "cevrim"];
const KALECI_ALAN: &[&str] = &["hazir", "hazir_ayna", "atla", "yerde", "yon", "dalis", "uzak", "x0", "ad", "renk", "aynasiz"];
const VURUCU_ALAN: &[&str] = &["poz", "x", "x0", "kos", "aynasiz", "h", "ayna", "ad", "renk"];

fn levenshtein(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut onceki: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut simdi = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            let degis = onceki[j] + usize::from(ca != cb);
            simdi[j + 1] = degis.min(onceki[j + 1] + 1).min(simdi[j] + 1);
        }
        onceki = simdi;
    }
    onceki[b.len()]
}

fn yakin_oneri(ad: &str, izin: &[&str]) -> String {
    let en = izin
        .iter()
        .filter_map(|k| {
            let d = levenshtein(&ad.to_lowercase(), &k.to_lowercase());
            (d <= 3 && d < ad.chars().count().max(2)).then_some((d, *k))
        })
        .min_by_key(|x| x.0);
    match en {
        Some((_, k)) => format!(" Belki '{k}'?"),
        None => String::new(),
    }
}

fn alan_denetle(h: &mut Vec<String>, yer: &str, obj: &serde_json::Map<String, Value>, izin: &[&str]) {
    for k in obj.keys() {
        if !izin.contains(&k.as_str()) {
            h.push(format!("{yer}: bilinmeyen alan '{k}'.{} Geçerli alanlar: {}. Bu alanı düzelt ya da kaldır.", yakin_oneri(k, izin), izin.join(", ")));
        }
    }
}

fn sahne_izinleri(tur: &str) -> Vec<&'static str> {
    let mut v = TEMEL_SAHNE.to_vec();
    match tur {
        "kenar" | "pankart" | "tribun" => v.extend(["kisiler"]),
        "kart" => v.extend(["kisiler", "zemin", "yazi_zemin"]),
        "saha" => v.extend(["mac"]),
        "kale" => v.extend(["mac"]),
        "son_kart" => {
            v = vec!["id", "tur", "sure", "ad", "dakika", "skor", "serit", "kisiler"];
        }
        _ => {}
    }
    if tur == "kale" {
        v.extend(KALE_ALAN);
    }
    v
}

fn zemin_var_mi(kutuphane: &[PathBuf], senaryo_dizin: &Path, kok: &Path, ad: &str) -> bool {
    let p = Path::new(ad);
    if p.is_absolute() {
        return p.is_file();
    }
    kutuphane.iter().cloned().chain([senaryo_dizin.to_path_buf(), kok.to_path_buf()]).any(|d| d.join(p).is_file())
}

fn kim_var(kutuphane: &[PathBuf], kim: &str) -> bool {
    let on_s = format!("s_{}_", kim.to_lowercase());
    let on_d = format!("{}_", kim.to_lowercase());
    for d in kutuphane {
        let Ok(rd) = std::fs::read_dir(d) else { continue };
        for e in rd.flatten() {
            let ad = e.file_name().to_string_lossy().to_lowercase();
            if (ad.starts_with(&on_s) || ad.starts_with(&on_d)) && (ad.ends_with(".webp") || ad.ends_with(".png")) {
                return true;
            }
        }
    }
    false
}

fn rozet_oge_denetle(h: &mut Vec<String>, yer: &str, oge: &Value) {
    match oge {
        Value::String(s) => {
            if s.trim().is_empty() {
                h.push(format!("{yer}: metin boş; görünecek yazıyı yaz (ör. \"GOL!\")."));
            }
        }
        Value::Object(o) => {
            alan_denetle(h, yer, o, ROZET_ALAN);
            let metin_var = o.get("metin").is_some() || o.get("yazi").is_some();
            if !metin_var {
                h.push(format!("{yer}: 'metin' eksik; görünecek yazıyı yaz (ör. {{\"metin\": \"GOL!\"}})."));
            }
            for k in ["metin", "stil", "tur", "zemin", "renk", "yazi", "giris", "cikis"] {
                if let Some(v) = o.get(k)
                    && !v.is_string()
                {
                    h.push(format!("{yer}: '{k}' metin olmalı (ör. \"GOL!\")."));
                }
            }
            for k in ["px", "boyut", "x", "y", "t0", "t1", "t", "bitis", "gir_sure", "cik_sure", "gir_t", "gir_bas", "cik_t", "cik_bas"] {
                if let Some(v) = o.get(k)
                    && v.as_f64().is_none()
                {
                    h.push(format!("{yer}: '{k}' sayı olmalı (ör. 0.5)."));
                }
            }
            for k in ["gir", "cik"] {
                if let Some(v) = o.get(k)
                    && !(v.is_string() || v.is_boolean())
                {
                    h.push(format!("{yer}: '{k}' metin ya da true/false olmalı (ör. \"patla\" ya da false)."));
                }
            }
        }
        _ => h.push(format!("{yer}: metin ya da nesne olmalı (ör. \"GOL!\" ya da {{\"metin\": \"GOL!\"}}).")),
    }
}

fn rozet_alan_denetle(h: &mut Vec<String>, sid: &str, ad: &str, v: Option<&Value>, dizi_zorunlu: bool) {
    let Some(v) = v else { return };
    match v {
        Value::Array(a) => {
            if dizi_zorunlu && a.is_empty() {
                h.push(format!("{sid}: '{ad}' boş; en az bir satır yaz."));
            }
            for (i, x) in a.iter().enumerate() {
                rozet_oge_denetle(h, &format!("{sid}: {ad}[{i}]"), x);
            }
        }
        _ if dizi_zorunlu => h.push(format!("{sid}: '{ad}' bir liste olmalı (ör. [\"21 ŞUT\", \"3 İSABET\"]).")),
        _ => rozet_oge_denetle(h, &format!("{sid}: {ad}"), v),
    }
}

fn efekt_adlari(senaryo_dizin: &Path, depo: &Path) -> HashSet<String> {
    let mut set: HashSet<String> = serde_json::from_str::<HashMap<String, Value>>(include_str!("ses_tablosu.json"))
        .map(|m| m.into_keys().collect())
        .unwrap_or_default();
    for yol in [senaryo_dizin.join("ses_tablosu.json"), depo.join("ses_tablosu.json")] {
        if let Ok(metin) = std::fs::read_to_string(&yol)
            && let Ok(m) = serde_json::from_str::<HashMap<String, Value>>(metin.trim_start_matches('\u{feff}'))
        {
            set.extend(m.into_keys());
        }
    }
    set
}

fn efekt_denetle(h: &mut Vec<String>, sid: &str, v: &Value, adlar: &HashSet<String>) {
    let liste: Vec<&Value> = match v {
        Value::Array(a) => a.iter().collect(),
        _ => vec![v],
    };
    for (i, item) in liste.iter().enumerate() {
        let yer = format!("{sid}: efekt[{i}]");
        let ad = if let Some(a) = item.as_array() {
            if a.len() < 2 {
                h.push(format!("{yer}: [ad, t, seviye?] biçiminde en az ad ve zaman olmalı (ör. [\"vurus\", 0.5])."));
            }
            let ad = match a.first().and_then(Value::as_str) {
                Some(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
                _ => {
                    h.push(format!("{yer}: ilk öğe efekt adı metin olmalı (ör. \"vurus\")."));
                    None
                }
            };
            if a.len() >= 2 && a.get(1).and_then(Value::as_f64).is_none() {
                h.push(format!("{yer}: ikinci öğe zaman (sayı) olmalı (ör. 0.5)."));
            }
            if let Some(sv) = a.get(2)
                && sv.as_f64().is_none()
            {
                h.push(format!("{yer}: üçüncü öğe seviye (sayı) olmalı (ör. 0.2)."));
            }
            if a.len() > 3 {
                h.push(format!("{yer}: en fazla 3 öğe olmalı: [ad, t, seviye?]."));
            }
            ad
        } else if let Some(o) = item.as_object() {
            alan_denetle(h, &yer, o, &["ad", "tur", "t", "seviye"]);
            let ad = o.get("ad").or_else(|| o.get("tur")).and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            if ad.is_none() {
                h.push(format!("{yer}: 'ad' (ya da 'tur') eksik; efekt adını yaz (ör. \"vurus\")."));
            }
            if o.get("t").and_then(Value::as_f64).is_none() {
                h.push(format!("{yer}: 't' eksik ya da sayı değil; efektin başlayacağı saniyeyi yaz (ör. 0.5)."));
            }
            if let Some(sv) = o.get("seviye")
                && sv.as_f64().is_none()
            {
                h.push(format!("{yer}: 'seviye' sayı olmalı."));
            }
            ad
        } else {
            h.push(format!("{yer}: [ad, t, seviye?] dizisi ya da {{\"ad\": ..., \"t\": ...}} nesnesi olmalı."));
            None
        };
        if let Some(ad) = ad
            && !adlar.contains(&ad)
        {
            let mut sirali: Vec<String> = adlar.iter().cloned().collect();
            sirali.sort();
            h.push(format!("{yer}: bilinmeyen efekt '{ad}'. Geçerli efektler: {}. Adı düzelt ya da ses_tablosu.json'a ekle.", sirali.join(", ")));
        }
    }
}

fn dakika_denetle(h: &mut Vec<String>, sid: &str, v: &Value) {
    let Some(s) = v.as_str() else {
        h.push(format!("{sid}: 'dakika' metin olmalı (ör. \"90+1\", \"83\" ya da \"MS\"); sayı yazma."));
        return;
    };
    let s = s.trim();
    if s.is_empty() || s == "MS" {
        return;
    }
    let gecerli = if let Some((dk, ek)) = s.split_once('+') {
        !ek.contains('+') && !dk.is_empty() && dk.chars().all(|c| c.is_ascii_digit()) && ek.chars().all(|c| c.is_ascii_digit()) && dk.parse::<u32>().is_ok_and(|x| (1..=130).contains(&x)) && ek.parse::<u32>().is_ok_and(|x| (1..=15).contains(&x))
    } else {
        s.chars().all(|c| c.is_ascii_digit()) && s.parse::<u32>().is_ok_and(|x| (1..=130).contains(&x))
    };
    if !gecerli {
        h.push(format!("{sid}: dakika '{s}' geçersiz; sırasıyla 'dk' ya da 'dk+ek' biçiminde yaz (ör. \"83\", \"90+1\") ya da \"MS\". Ek 1..15, dakika 1..130 olmalı."));
    }
}

fn kisi_denetle(h: &mut Vec<String>, sid: &str, i: usize, kisi: &Value, kutuphane: &[PathBuf]) {
    let yer = format!("{sid}: kisiler[{i}]");
    let Some(o) = kisi.as_object() else {
        h.push(format!("{yer}: bir nesne olmalı (ör. {{\"kim\": \"emre\", \"pozlar\": [\"dur\"]}})."));
        return;
    };
    alan_denetle(h, &yer, o, KISI_ALAN);
    let kim = match o.get("kim") {
        Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Some(_) => {
            h.push(format!("{yer}: 'kim' boş olmayan metin olmalı (ör. \"emre\")."));
            None
        }
        None => {
            h.push(format!("{yer}: 'kim' eksik; oyuncunun kütüphanedeki adını yaz (ör. \"emre\")."));
            None
        }
    };
    for k in ["yer"] {
        if let Some(v) = o.get(k)
            && !(v.is_string() || v.as_f64().is_some())
        {
            h.push(format!("{yer}: '{k}' metin (sol/orta/sag) ya da 0..1 sayı olmalı."));
        }
    }
    for k in ["derin", "boy", "x", "ayak", "h"] {
        if let Some(v) = o.get(k)
            && v.as_f64().is_none()
        {
            h.push(format!("{yer}: '{k}' sayı olmalı (ör. 0.97)."));
        }
    }
    for k in ["buyuk", "ayna", "golge"] {
        if let Some(v) = o.get(k)
            && !v.is_boolean()
        {
            h.push(format!("{yer}: '{k}' true ya da false olmalı."));
        }
    }
    if let Some(v) = o.get("id")
        && !v.is_string()
    {
        h.push(format!("{yer}: 'id' metin olmalı (ör. \"emre1\")."));
    }
    let pozlar: Option<Vec<String>> = match o.get("pozlar") {
        Some(Value::Array(a)) => {
            if a.is_empty() {
                h.push(format!("{yer}: 'pozlar' boş; en az bir poz yaz (ör. [\"dur\"])."));
            }
            let mut v = Vec::new();
            for (j, p) in a.iter().enumerate() {
                match p.as_str() {
                    Some(s) if !s.trim().is_empty() => v.push(s.trim().to_string()),
                    _ => h.push(format!("{yer}: pozlar[{j}] metin olmalı (ör. \"dur\").")),
                }
            }
            Some(v)
        }
        Some(_) => {
            h.push(format!("{yer}: 'pozlar' bir liste olmalı (ör. [\"dur\", \"sevinc\"])."));
            None
        }
        None => {
            h.push(format!("{yer}: 'pozlar' eksik; oyuncunun pozlarını listele (ör. [\"dur\"])."));
            None
        }
    };
    if let (Some(kim), Some(pozlar)) = (kim, pozlar)
        && !kutuphane.is_empty()
    {
        if !kim_var(kutuphane, &kim) {
            h.push(format!("{sid}: bilinmeyen kim '{kim}': kütüphanede s_{kim}_*.webp/png yok. 'kim' alanını oyuncunun dosya adındaki adıyla düzelt."));
        } else {
            for p in &pozlar {
                if let Err(e) = poz_dosya_bul(kutuphane, &kim, p) {
                    h.push(format!("{sid}: {e}"));
                }
            }
        }
    }
}

fn mac_klasorleri_coz(mac: &serde_json::Map<String, Value>, kutuphane: &[PathBuf], senaryo_dizin: &Path, kok: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    if let Some(k) = mac.get("klasor").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        v.push(coz_klasor_bul(kutuphane, senaryo_dizin, kok, k));
    } else {
        v.extend(kutuphane.iter().cloned());
    }
    if let Some(a) = mac.get("klasorler").and_then(Value::as_array) {
        for s in a.iter().filter_map(Value::as_str).filter(|s| !s.is_empty()) {
            v.push(coz_klasor_bul(kutuphane, senaryo_dizin, kok, s));
        }
    }
    if v.is_empty() {
        v.extend(kutuphane.iter().cloned());
    }
    v
}

fn mac_resim_var(klasorler: &[PathBuf], ad: &str) -> bool {
    let p = Path::new(ad);
    if p.is_absolute() {
        return p.is_file();
    }
    klasorler.iter().any(|d| d.join(p).is_file())
}

fn mac_poz_var(klasorler: &[PathBuf], ad: &str) -> bool {
    if ad.is_empty() {
        return true;
    }
    let p = Path::new(ad);
    if p.is_absolute() {
        return p.is_file();
    }
    let adaylar: Vec<String> = if let Some(govde) = ad.strip_suffix('*') {
        ["_1.webp", "_1.png", ".webp", ".png"].iter().flat_map(|u| [format!("s_{govde}{u}"), format!("{govde}{u}")]).collect()
    } else {
        vec![format!("s_{ad}.webp"), format!("s_{ad}.png"), format!("{ad}.webp"), format!("{ad}.png")]
    };
    adaylar.iter().any(|x| klasorler.iter().any(|d| d.join(x).is_file()))
}

fn klasorde_kim_var(klasorler: &[PathBuf], kim: &str) -> bool {
    let on_s = format!("s_{}_", kim.to_lowercase());
    let on_k = format!("{}_", kim.to_lowercase());
    for d in klasorler {
        let Ok(rd) = std::fs::read_dir(d) else { continue };
        for e in rd.flatten() {
            let ad = e.file_name().to_string_lossy().to_lowercase();
            if (ad.starts_with(&on_s) || ad.starts_with(&on_k)) && (ad.ends_with(".webp") || ad.ends_with(".png")) {
                return true;
            }
        }
    }
    false
}

fn mac_alan_denetle(h: &mut Vec<String>, sid: &str, mac: &Value, tur: &str) {
    let Some(o) = mac.as_object() else {
        h.push(format!("{sid}: 'mac' bir nesne olmalı (MAC.md {} verisi).", if tur == "saha" { "saha" } else { "kale" }));
        return;
    };
    alan_denetle(h, &format!("{sid}: mac"), o, MAC_ALAN);
    if let Some(l) = o.get("klasorler")
        && !l.as_array().is_some_and(|a| a.iter().all(Value::is_string))
    {
        h.push(format!("{sid}: mac.klasorler metin listesi olmalı (ör. [\"Studyo/public/kisa/kp\"])."));
    }
    if let Some(l) = o.get("klasor")
        && !l.is_string()
    {
        h.push(format!("{sid}: mac.klasor metin olmalı (ör. \"Studyo/public/kisa/kp2\")."));
    }
    match tur {
        "saha" => {
            match o.get("oyuncular") {
                Some(Value::Array(a)) => {
                    if a.is_empty() {
                        h.push(format!("{sid}: mac.oyuncular boş; en az bir oyuncu ekle (kim, yol)."));
                    }
                    for (i, ov) in a.iter().enumerate() {
                        let yer = format!("{sid}: mac.oyuncular[{i}]");
                        let Some(oy) = ov.as_object() else {
                            h.push(format!("{yer}: bir nesne olmalı (ör. {{\"kim\": \"kante\", \"yol\": [[0, 10, 2]]}})."));
                            continue;
                        };
                        alan_denetle(h, &yer, oy, OYUNCU_ALAN);
                        match oy.get("kim") {
                            Some(Value::String(s)) if !s.trim().is_empty() => {}
                            Some(_) => h.push(format!("{yer}: 'kim' boş olmayan metin olmalı.")),
                            None => h.push(format!("{yer}: 'kim' eksik; oyuncunun kütüphanedeki adını yaz (ör. \"kante\").")),
                        }
                        match oy.get("yol") {
                            Some(Value::Array(y)) if !y.is_empty() => {
                                for (j, n) in y.iter().enumerate() {
                                    if !n.as_array().is_some_and(|a| a.len() >= 3 && a.iter().all(|x| x.as_f64().is_some())) {
                                        h.push(format!("{yer}: yol[{j}] [t, X, Y] sayı dizisi olmalı (ör. [0, 10, 2])."));
                                    }
                                }
                            }
                            Some(_) => h.push(format!("{yer}: 'yol' boş olmayan bir liste olmalı (ör. [[0, 10, 2], [1, 12, 3]]).")),
                            None => h.push(format!("{yer}: 'yol' eksik; oyuncunun [t, X, Y] noktalarını yaz.")),
                        }
                        match oy.get("poz") {
                            Some(Value::Array(p)) => {
                                for (j, x) in p.iter().enumerate() {
                                    if !x.as_array().is_some_and(|a| a.len() >= 3 && a.get(0).and_then(Value::as_f64).is_some() && a.get(1).and_then(Value::as_f64).is_some() && a.get(2).and_then(Value::as_str).is_some()) {
                                        h.push(format!("{yer}: poz[{j}] [t0, t1, \"poz\"] biçiminde olmalı (ör. [1.2, 1.8, \"kante_sut\"])."));
                                    }
                                }
                            }
                            Some(_) => h.push(format!("{yer}: 'poz' bir liste olmalı (ör. [[1.2, 1.8, \"kante_sut\"]]).")),
                            None => {}
                        }
                        for k in ["kos"] {
                            if let Some(v) = oy.get(k)
                                && !v.as_array().is_some_and(|a| a.iter().all(Value::is_string))
                            {
                                h.push(format!("{yer}: '{k}' metin listesi olmalı (ör. [\"kante_kosA\"])."));
                            }
                        }
                    }
                }
                Some(_) => h.push(format!("{sid}: mac.oyuncular bir liste olmalı.")),
                None => h.push(format!("{sid}: mac.oyuncular eksik; saha sahnesi oyuncu listesi ister.")),
            }
        }
        _ => {
            for (ad, izin) in [("kaleci", KALECI_ALAN), ("vurucu", VURUCU_ALAN)] {
                if let Some(v) = o.get(ad) {
                    if let Some(obj) = v.as_object() {
                        alan_denetle(h, &format!("{sid}: mac.{ad}"), obj, izin);
                    } else {
                        h.push(format!("{sid}: mac.{ad} bir nesne olmalı (MAC.md {} verisi).", ad));
                    }
                }
            }
            for ad in ["vurucu_sonra", "onde", "dokun", "kale"] {
                if let Some(v) = o.get(ad)
                    && !v.is_object()
                {
                    h.push(format!("{sid}: mac.{ad} bir nesne olmalı."));
                }
            }
        }
    }
}

fn mac_poz_kontrol(h: &mut Vec<String>, sid: &str, alan: &str, ad: &str, klasorler: &[PathBuf]) {
    if !mac_poz_var(klasorler, ad) {
        h.push(format!("{sid}: {alan} '{ad}' pozu bulunamadı (s_{ad}.webp/png ya da {ad}.webp/png arandı). Dosya adını düzelt ya da klasöre ekle."));
    }
}

fn mac_denetle(h: &mut Vec<String>, sid: &str, mac: &Value, kutuphane: &[PathBuf], senaryo_dizin: &Path, kok: &Path) {
    let Some(o) = mac.as_object() else { return };
    let klasorler = mac_klasorleri_coz(o, kutuphane, senaryo_dizin, kok);
    for ad in ["kale_resim", "tribun", "top_resim"] {
        if let Some(s) = o.get(ad).and_then(Value::as_str).filter(|s| !s.is_empty())
            && !mac_resim_var(&klasorler, s)
        {
            h.push(format!("{sid}: mac.{ad} '{s}' bulunamadı (klasor/klasorler ve kütüphane klasörlerinde arandı). Dosya adını düzelt ya da resmi oraya koy."));
        }
    }
    if let Some(v) = o.get("vurucu").and_then(Value::as_object) {
        if let Some(p) = v.get("poz").and_then(Value::as_str) {
            mac_poz_kontrol(h, sid, "vurucu.poz", p, &klasorler);
        }
        if let Some(a) = v.get("kos").and_then(Value::as_array) {
            for (i, x) in a.iter().enumerate() {
                if let Some(s) = x.as_str() {
                    mac_poz_kontrol(h, sid, &format!("vurucu.kos[{i}]"), s, &klasorler);
                } else {
                    h.push(format!("{sid}: mac.vurucu.kos[{i}] metin olmalı (ör. \"lukaku_kosA\")."));
                }
            }
        }
    }
    if let Some(k) = o.get("kaleci").and_then(Value::as_object) {
        for ad in ["hazir", "atla", "yerde"] {
            if let Some(s) = k.get(ad).and_then(Value::as_str).filter(|s| !s.is_empty()) {
                mac_poz_kontrol(h, sid, &format!("kaleci.{ad}"), s, &klasorler);
            }
        }
    }
    if let Some(vs) = o.get("vurucu_sonra").and_then(Value::as_object)
        && let Some(p) = vs.get("poz").and_then(Value::as_str)
    {
        mac_poz_kontrol(h, sid, "vurucu_sonra.poz", p, &klasorler);
    }
    if let Some(on) = o.get("onde").and_then(Value::as_object)
        && let Some(p) = on.get("poz").and_then(Value::as_str)
    {
        mac_poz_kontrol(h, sid, "onde.poz", p, &klasorler);
    }
    if let Some(liste) = o.get("oyuncular").and_then(Value::as_array) {
        for (i, ov) in liste.iter().enumerate() {
            let Some(oy) = ov.as_object() else { continue };
            let Some(kim) = oy.get("kim").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else { continue };
            if !klasorde_kim_var(&klasorler, kim) {
                h.push(format!("{sid}: mac.oyuncular[{i}] bilinmeyen kim '{kim}': klasörde s_{kim}_*.webp/png ya da {kim}_dur yok. 'kim' alanını dosya adındaki adla düzelt."));
                continue;
            }
            if let Some(d) = oy.get("dur").and_then(Value::as_str) {
                mac_poz_kontrol(h, sid, &format!("oyuncular[{i}].dur"), d, &klasorler);
            }
            if let Some(a) = oy.get("kos").and_then(Value::as_array) {
                for (j, x) in a.iter().enumerate() {
                    if let Some(s) = x.as_str() {
                        mac_poz_kontrol(h, sid, &format!("oyuncular[{i}].kos[{j}]"), s, &klasorler);
                    }
                }
            }
            if let Some(a) = oy.get("poz").and_then(Value::as_array) {
                for (j, x) in a.iter().enumerate() {
                    if let Some(ad) = x.as_array().and_then(|l| l.get(2)).and_then(Value::as_str) {
                        mac_poz_kontrol(h, sid, &format!("oyuncular[{i}].poz[{j}]"), ad, &klasorler);
                    }
                }
            }
        }
    }
}

fn dosya_bul_kontrol(kutuphane: &[PathBuf], senaryo_dizin: &Path, kok: &Path, depo: &Path, ad: &str) -> Option<PathBuf> {
    let p = Path::new(ad);
    if p.is_absolute() {
        return p.exists().then(|| p.to_path_buf());
    }
    let adaylar = [senaryo_dizin.join(p), kok.join(p), depo.join(p), kok.join("Raven Projeler/_depo").join(p)];
    for a in &adaylar {
        if a.exists() {
            return Some(a.clone());
        }
    }
    for d in kutuphane {
        let a = d.join(p);
        if a.exists() {
            return Some(a);
        }
    }
    None
}

/// `raven kur --kontrol <senaryo.json>`: kurmadan senaryoyu doğrular; her satır neyin yanlış olduğunu ve düzeltmeyi söyler.
pub fn kontrol(senaryo_yolu: &Path) -> Result<String> {
    let senaryo_yolu = abs_yol(senaryo_yolu);
    let metin = std::fs::read_to_string(&senaryo_yolu).with_context(|| format!("senaryo okunamadı: {}", senaryo_yolu.display()))?;
    let senaryo: Value = serde_json::from_str(metin.trim_start_matches('\u{feff}')).with_context(|| format!("senaryo bozuk JSON: {}", senaryo_yolu.display()))?;
    let senaryo_dizin = senaryo_yolu.parent().unwrap_or(Path::new(".")).to_path_buf();
    let kok = kok_bul(&senaryo_dizin);
    let ad = senaryo.get("ad").and_then(Value::as_str).unwrap_or("video");
    let proje_dizini = kok.join("Raven Projeler").join(dosya_slug(ad));
    let depo = depo::depo_dizini(&proje_dizini);
    let mut h: Vec<String> = Vec::new();
    let Some(kok_obj) = senaryo.as_object() else {
        bail!("senaryo bir JSON nesnesi olmalı (ör. {{\"ad\": ..., \"sahneler\": [...]}}).");
    };
    alan_denetle(&mut h, "senaryo", kok_obj, KOK_ALAN);
    if let Some(b) = kok_obj.get("baslik")
        && !b.is_string()
    {
        h.push("senaryo: 'baslik' metin olmalı.".into());
    }

    // Takımlar.
    if let Some(t) = kok_obj.get("takimlar") {
        if let Some(o) = t.as_object() {
            alan_denetle(&mut h, "takimlar", o, &["ev", "dep"]);
            for (rol, tv) in o {
                if !matches!(rol.as_str(), "ev" | "dep") {
                    continue;
                }
                if let Some(team) = tv.as_object() {
                    alan_denetle(&mut h, &format!("takimlar.{rol}"), team, &["kisa", "renk", "yazi", "kaleci", "oyuncular"]);
                    for k in ["kisa", "renk", "yazi", "kaleci"] {
                        if let Some(x) = team.get(k)
                            && !x.is_string()
                        {
                            h.push(format!("takimlar.{rol}: '{k}' metin olmalı (ör. \"KAS\" ya da \"#16245c\")."));
                        }
                    }
                } else {
                    h.push(format!("takimlar.{rol}: bir nesne olmalı (ör. {{\"kisa\": \"KAS\", \"renk\": \"#16245c\"}})."));
                }
            }
        } else {
            h.push("senaryo: 'takimlar' bir nesne olmalı (ev ve dep takımları).".into());
        }
    }

    // Kütüphane.
    let mut kutuphane: Vec<PathBuf> = Vec::new();
    match kok_obj.get("kutuphane") {
        None => h.push("kütüphane klasörü bulunamadı: senaryoda 'kutuphane' yok. \"kutuphane\": [\"Studyo/public/kisa/kp2\"] ekle.".into()),
        Some(v) => {
            if let Some(a) = v.as_array() {
                for (i, x) in a.iter().enumerate() {
                    if !x.is_string() {
                        h.push(format!("senaryo: kutuphane[{i}] metin olmalı (klasör yolu, ör. \"Studyo/public/kisa/kp2\")."));
                    }
                }
            }
            match kutuphane_coz(&senaryo, &senaryo_dizin, &kok) {
                Ok(v) => kutuphane = v,
                Err(e) => h.push(format!("{e}")),
            }
        }
    }

    // Zeminler.
    let mut zeminler: HashMap<String, String> = HashMap::new();
    if let Some(z) = kok_obj.get("zeminler") {
        if let Some(o) = z.as_object() {
            alan_denetle(&mut h, "zeminler", o, &["kenar", "pankart", "tribun", "saha", "kale"]);
            for (tur, val) in o {
                if !["kenar", "pankart", "tribun", "saha", "kale"].contains(&tur.as_str()) {
                    continue;
                }
                if let Some(s) = val.as_str().filter(|s| !s.trim().is_empty()) {
                    zeminler.insert(tur.clone(), s.to_string());
                    if !zemin_var_mi(&kutuphane, &senaryo_dizin, &kok, s) {
                        h.push(format!("zeminler.{tur}: '{s}' bulunamadı (kütüphane klasörleri, senaryo klasörü ve Kanallar kökünde arandı). Dosya adını ya da yolu düzelt."));
                    }
                } else {
                    h.push(format!("zeminler.{tur}: dosya adı metin olmalı (ör. \"z_kenar_kp.jpg\")."));
                }
            }
        } else {
            h.push("senaryo: 'zeminler' bir nesne olmalı (ör. {\"kenar\": \"z_kenar_kp.jpg\"}).".into());
        }
    }

    // Sahneler.
    let takimlar_kale = match kok_obj.get("takimlar") {
        Some(Value::Object(o)) => {
            let mut o = o.clone();
            o.insert("kutuphane".into(), Value::Array(kutuphane.iter().map(|p| Value::String(yol_yaz(p))).collect()));
            Value::Object(o)
        }
        _ => serde_json::json!({ "kutuphane": kutuphane.iter().map(|p| Value::String(yol_yaz(p))).collect::<Vec<_>>() }),
    };
    let efekt_adlari = efekt_adlari(&senaryo_dizin, &depo);
    let mut toplam = 0.0f64;
    let mut idler: HashSet<String> = HashSet::new();
    match kok_obj.get("sahneler") {
        Some(Value::Array(sahneler)) => {
            if sahneler.is_empty() {
                h.push("senaryo: 'sahneler' boş; en az bir sahne ekle.".into());
            }
            for (i, scv) in sahneler.iter().enumerate() {
                let Some(sc) = scv.as_object() else {
                    h.push(format!("sahneler[{i}]: bir nesne olmalı (id, tur, sure ...)."));
                    continue;
                };
                let sid = match sc.get("id") {
                    Some(Value::String(s)) if !s.trim().is_empty() => s.trim().to_string(),
                    Some(Value::String(_)) => {
                        h.push(format!("sahneler[{i}]: 'id' boş olmamalı; kısa bir ad ver (ör. \"v1\")."));
                        format!("sahneler[{i}]")
                    }
                    Some(_) => {
                        h.push(format!("sahneler[{i}]: 'id' metin olmalı (ör. \"v1\")."));
                        format!("sahneler[{i}]")
                    }
                    None => {
                        h.push(format!("sahneler[{i}]: 'id' eksik; kısa bir ad ver (ör. \"v1\")."));
                        format!("sahneler[{i}]")
                    }
                };
                if sc.get("id").and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty()) && !idler.insert(sid.clone()) {
                    h.push(format!("{sid}: bu 'id' başka sahnede de var; her sahneye benzersiz id ver (ör. \"{sid}2\")."));
                }
                let tur = match sc.get("tur").and_then(Value::as_str) {
                    Some(t) if SAHNE_TURLERI.contains(&t) => t.to_string(),
                    Some(t) => {
                        h.push(format!("{sid}: bilinmeyen sahne türü '{t}'. Geçerli türler: {}.", SAHNE_TURLERI.join(", ")));
                        t.to_string()
                    }
                    None => {
                        h.push(format!("{sid}: 'tur' eksik; ör. \"tur\": \"kenar\" ekle. Geçerli türler: {}.", SAHNE_TURLERI.join(", ")));
                        String::new()
                    }
                };
                if SAHNE_TURLERI.contains(&tur.as_str()) {
                    let izin = sahne_izinleri(&tur);
                    alan_denetle(&mut h, &sid, sc, &izin);
                }
                let sure = match sc.get("sure") {
                    Some(v) => match v.as_f64() {
                        Some(x) if x > 0.0 && x.is_finite() => {
                            toplam += x;
                            Some(x)
                        }
                        Some(x) => {
                            h.push(format!("{sid}: 'sure' 0'dan büyük olmalı (şu an {x}); ör. \"sure\": 2.0"));
                            None
                        }
                        None => {
                            h.push(format!("{sid}: 'sure' sayı olmalı (ör. 2.0), metin yazma."));
                            None
                        }
                    },
                    None => {
                        h.push(format!("{sid}: 'sure' eksik; sahnenin saniye süresini yaz (ör. \"sure\": 2.0)."));
                        None
                    }
                };
                if let Some(v) = sc.get("ad")
                    && !v.is_string()
                {
                    h.push(format!("{sid}: 'ad' metin olmalı (sahnenin açıklaması)."));
                }
                if let Some(v) = sc.get("dakika") {
                    dakika_denetle(&mut h, &sid, v);
                }
                if let Some(v) = sc.get("skor")
                    && !v.is_string()
                {
                    h.push(format!("{sid}: 'skor' metin olmalı (ör. \"0-0\")."));
                }
                if let Some(v) = sc.get("serit")
                    && !(v.is_string() || v.is_boolean())
                {
                    h.push(format!("{sid}: 'serit' true/false ya da \"yok\" metni olmalı."));
                }
                if let Some(v) = sc.get("ofsayt")
                    && !v.is_boolean()
                {
                    h.push(format!("{sid}: 'ofsayt' true ya da false olmalı."));
                }
                if let Some(v) = sc.get("ofsayt_t")
                    && v.as_f64().is_none()
                {
                    h.push(format!("{sid}: 'ofsayt_t' sayı olmalı (ör. 0.05)."));
                }
                if let Some(v) = sc.get("efekt") {
                    efekt_denetle(&mut h, &sid, v, &efekt_adlari);
                }
                rozet_alan_denetle(&mut h, &sid, "etiket", sc.get("etiket"), false);
                rozet_alan_denetle(&mut h, &sid, "damga", sc.get("damga"), false);
                rozet_alan_denetle(&mut h, &sid, "satirlar", sc.get("satirlar"), true);

                // Kişiler.
                let mut kisi_sayisi = 0usize;
                match sc.get("kisiler") {
                    Some(Value::Array(a)) => {
                        kisi_sayisi = a.len();
                        for (ki, kisi) in a.iter().enumerate() {
                            kisi_denetle(&mut h, &sid, ki, kisi, &kutuphane);
                        }
                    }
                    Some(_) => h.push(format!("{sid}: 'kisiler' bir liste olmalı (ör. [{{\"kim\": \"emre\", \"pozlar\": [\"dur\"]}}]).")),
                    None => {}
                }
                match tur.as_str() {
                    "kenar" => {
                        if kisi_sayisi == 0 {
                            h.push(format!("{sid}: kenar sahnesinde kişi yok; 'kisiler' listesine en az bir {{\"kim\": ..., \"pozlar\": [...]}} ekle."));
                        }
                        if !zeminler.contains_key("kenar") {
                            h.push(format!("{sid}: kenar sahnesi için zeminler.kenar tanımlı değil; zeminler.kenar = \"z_kenar_kp.jpg\" ekle."));
                        }
                    }
                    "pankart" => {
                        if !zeminler.contains_key("pankart") {
                            h.push(format!("{sid}: pankart sahnesi için zeminler.pankart tanımlı değil; zeminler.pankart = \"z_pankart_kp3.jpg\" ekle."));
                        }
                    }
                    "tribun" => {
                        if !["tribun", "pankart", "kenar"].iter().any(|k| zeminler.contains_key(*k)) {
                            h.push(format!("{sid}: tribun sahnesi için zeminler.tribun (ya da pankart/kenar) tanımlı değil; zeminler.tribun ekle."));
                        }
                    }
                    "kart" => {
                        for k in ["zemin", "yazi_zemin"] {
                            if let Some(v) = sc.get(k)
                                && !v.is_string()
                            {
                                h.push(format!("{sid}: '{k}' metin olmalı (ör. \"#10161f\")."));
                            }
                        }
                    }
                    "son_kart" => {
                        if !zeminler.contains_key("kenar") {
                            h.push(format!("{sid}: son_kart için zeminler.kenar tanımlı değil; zeminler.kenar = \"z_kenar_kp.jpg\" ekle."));
                        }
                    }
                    "saha" => match sc.get("mac") {
                        Some(mac) => {
                            mac_alan_denetle(&mut h, &sid, mac, "saha");
                            if !kutuphane.is_empty() && sure.is_some() {
                                mac_denetle(&mut h, &sid, mac, &kutuphane, &senaryo_dizin, &kok);
                            }
                        }
                        None => h.push(format!("{sid}: saha sahnesi 'mac' ister (MAC.md saha verisi); \"mac\": {{...}} ekle.")),
                    },
                    "kale" => {
                        let semantik_var = sc.get("vurucu").is_some();
                        let mac_var = sc.get("mac").is_some();
                        if !semantik_var && !mac_var {
                            h.push(format!("{sid}: kale sahnesi için ya 'mac' verisi ya da vurucu, sonuc gibi anlamsal alanlar gerekli; 'vurucu' ve 'sonuc' ekle."));
                        }
                        if let Some(mac) = sc.get("mac") {
                            mac_alan_denetle(&mut h, &sid, mac, "kale");
                        }
                        // Anlamsal alanlardaki kişi adlarını şablon hatasından bağımsız denetle (bir hata ötekini gizlemesin).
                        if !kutuphane.is_empty() {
                            for alan in ["vurucu", "kaleci"] {
                                if let Some(kim) = sc.get(alan).and_then(Value::as_str)
                                    && !kim_var(&kutuphane, kim)
                                {
                                    h.push(format!("{sid}: {alan} '{kim}' kütüphanede yok (s_{kim}_*.webp bulunamadı). Adı düzelt ya da çizimini ekle."));
                                }
                            }
                        }
                        if !kutuphane.is_empty() && sure.is_some() && (semantik_var || mac_var) {
                            match crate::kale_sablon::kale_verisi(&Value::Object(sc.clone()), &takimlar_kale) {
                                Ok(veri) => mac_denetle(&mut h, &sid, &veri, &kutuphane, &senaryo_dizin, &kok),
                                Err(e) => h.push(format!("{sid}: {e}")),
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        Some(_) => h.push("senaryo: 'sahneler' bir liste olmalı.".into()),
        None => h.push("senaryo: 'sahneler' listesi yok; sahneleri ekle (ör. [{\"id\": \"v1\", \"tur\": \"kenar\", \"sure\": 2.0, \"kisiler\": [...]}]).".into()),
    }

    // Ses.
    let mut muzik_yol: Option<PathBuf> = None;
    if let Some(ses) = kok_obj.get("ses") {
        if let Some(o) = ses.as_object() {
            alan_denetle(&mut h, "ses", o, &["muzik", "sozler", "seviye", "spiker"]);
            if let Some(v) = o.get("seviye")
                && v.as_f64().is_none()
            {
                h.push("ses.seviye: sayı olmalı (ör. 1.0).".into());
            }
            if let Some(m) = o.get("muzik") {
                if let Some(s) = m.as_str().filter(|s| !s.trim().is_empty()) {
                    match dosya_bul_kontrol(&kutuphane, &senaryo_dizin, &kok, &depo, s) {
                        Some(yol) => muzik_yol = Some(yol),
                        None => h.push(format!("ses.muzik '{s}' dosyası yok: dosyayı senaryo klasörüne koy ya da yolu düzelt.")),
                    }
                } else {
                    h.push("ses.muzik: dosya adı metin olmalı (ör. \"sarki.mp3\").".into());
                }
            }
            if let Some(z) = o.get("sozler") {
                if let Some(s) = z.as_str().filter(|s| !s.trim().is_empty()) {
                    if dosya_bul_kontrol(&kutuphane, &senaryo_dizin, &kok, &depo, s).is_none() {
                        h.push(format!("ses.sozler '{s}' dosyası yok: dosyayı senaryo klasörüne koy ya da yolu düzelt."));
                    }
                } else {
                    h.push("ses.sozler: kelime zamanları dosyasının adı metin olmalı (ör. \"sarki_zaman.json\").".into());
                }
            }
            if let Some(sp) = o.get("spiker") {
                match sp.as_array() {
                    Some(a) => {
                        for (i, x) in a.iter().enumerate() {
                            let yer = format!("ses.spiker[{i}]");
                            let Some(so) = x.as_object() else {
                                h.push(format!("{yer}: bir nesne olmalı (ör. {{\"dosya\": \"sp_kanca.wav\", \"bas\": 0.05}})."));
                                continue;
                            };
                            alan_denetle(&mut h, &yer, so, &["dosya", "bas", "seviye"]);
                            match so.get("dosya").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                                Some(s) => {
                                    if dosya_bul_kontrol(&kutuphane, &senaryo_dizin, &kok, &depo, s).is_none() {
                                        h.push(format!("{yer}: '{s}' dosyası yok: dosyayı senaryo klasörüne koy ya da yolu düzelt."));
                                    }
                                }
                                None => h.push(format!("{yer}: 'dosya' eksik; spiker kaydının dosya adını yaz (ör. \"sp_kanca.wav\").")),
                            }
                            for k in ["bas", "seviye"] {
                                if let Some(v) = so.get(k)
                                    && v.as_f64().is_none()
                                {
                                    h.push(format!("{yer}: '{k}' sayı olmalı (ör. 0.05)."));
                                }
                            }
                        }
                    }
                    None => h.push("ses.spiker: bir liste olmalı (ör. [{\"dosya\": \"sp_kanca.wav\", \"bas\": 0.05}]).".into()),
                }
            }
        } else {
            h.push("senaryo: 'ses' bir nesne olmalı (muzik, sozler, spiker).".into());
        }
    }
    if let Some(yol) = muzik_yol {
        match raven_ses::sure(&yol) {
            Ok(mus) => {
                let fark = (toplam - mus).abs();
                if fark > 0.5 {
                    let oneri = if mus < toplam {
                        format!("müziği {toplam:.2} sn'ye uzat ya da sahne sürelerini toplam {mus:.2} sn yap")
                    } else {
                        format!("müziği {toplam:.2} sn'ye kısalt ya da sahne sürelerine {:.2} sn ekle", fark)
                    };
                    h.push(format!("müzik süresi {mus:.2} sn, toplam video {toplam:.2} sn (fark {fark:.2} sn): {oneri}."));
                }
            }
            Err(e) => h.push(format!("ses.muzik '{}' süresi okunamadı: {e:#}. Dosyanın bozuk olmadığını doğrula.", yol.display())),
        }
    }

    if h.is_empty() {
        Ok(format!("0 sorun: senaryo geçerli. Video {toplam:.2} sn.\n"))
    } else {
        let mut cikti = String::new();
        for satir in &h {
            cikti.push_str(satir);
            cikti.push('\n');
        }
        cikti.push_str(&format!("{} sorun\n", h.len()));
        Ok(cikti)
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn op_ve_yol_hesabi() {
        assert_eq!(op_metin(0.0, None, 2.0), "0:1");
        assert_eq!(op_metin(0.0, Some(1.0), 2.0), "0:1,0.999:1,1.000:0");
        assert_eq!(op_metin(0.5, None, 2.0), "0:0,0.499:0,0.500:1");
        assert_eq!(sayi_temiz(1.0), "1");
        assert!(fnv("abc").len() == 12);
    }

    #[test]
    fn rozet_olculeri_paytone_a_yakin() {
        let yol = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/PaytoneOne.ttf");
        let font = rozet::font_oku(&yol).unwrap();
        let hedef = std::env::temp_dir().join(format!("raven_rozet_test_{}.png", std::process::id()));
        let [w, h] = rozet::etiket(&font, "90+1' LUKAKU", [255, 214, 0], [22, 36, 92], 52.0, &hedef).unwrap();
        assert!((w as i32 - 404).abs() <= 3, "genişlik {w}");
        assert!((h as i32 - 81).abs() <= 2, "yükseklik {h}");
        let _ = std::fs::remove_file(&hedef);
        let [w, h] = rozet::damga(&font, "KURTARDI!", [236, 106, 12], 130.0, &hedef).unwrap();
        assert!((w as i32 - 825).abs() <= 10, "damga genişlik {w}");
        assert!((h as i32 - 190).abs() <= 4, "damga yükseklik {h}");
        let _ = std::fs::remove_file(&hedef);
    }

    #[test]
    fn senaryo_sahneleri_sureleri_toplar() {
        let s: Value = serde_json::from_str(r#"{"ad":"x","sahneler":[{"id":"a","tur":"kenar","sure":1.5},{"id":"b","tur":"son_kart","sure":2.5,"dakika":"10","skor":"1-0"}]}"#).unwrap();
        let v = senaryo_sahneleri(&s).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].bas, 0.0);
        assert_eq!(v[1].bas, 1.5);
        assert_eq!(v[1].dk, "MS");
        assert_eq!(v[1].skor, "1-0");
    }

    #[test]
    fn birlestirme_ic_ice_alanlari_korur() {
        let a = serde_json::json!({"vur": 0.5, "kaleci": {"hazir": "a", "yon": -1}});
        let b = serde_json::json!({"vur": 0.8, "kaleci": {"ad": "X"}});
        let c = birlestir(a, b);
        assert_eq!(c["vur"], 0.8);
        assert_eq!(c["kaleci"]["hazir"], "a");
        assert_eq!(c["kaleci"]["yon"], -1);
        assert_eq!(c["kaleci"]["ad"], "X");
    }

    #[test]
    fn kale_otomatik_olaylari() {
        let v = serde_json::json!({"vur": 0.6, "gol": 1.2, "dokun": {"t": 1.1}, "disari": true});
        let sc = serde_json::json!({"sonuc": "kurtaris"});
        let mut o = Vec::new();
        Kurulum::kale_otomatik(&v, &sc, &mut o);
        assert!(o.iter().any(|x| x.ad == "vurus" && (x.t - 0.6).abs() < 1e-9));
        assert!(o.iter().any(|x| x.ad == "eldiven" && (x.t - 1.1).abs() < 1e-9));
        assert!(!o.iter().any(|x| x.ad == "ag"));
    }

    fn gecici_klasor(ad: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("raven_kur_test_{}_{}", ad, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn ornek_kenar_hazirla(d: &Path) -> (PathBuf, PathBuf) {
        let varlik = d.join("varliklar");
        std::fs::create_dir_all(&varlik).unwrap();
        let bg = d.join("bg.png");
        image::RgbImage::from_pixel(1080, 1920, image::Rgb([40, 120, 50])).save(&bg).unwrap();
        let hm = serde_json::json!({
            "tur": "kenar",
            "ayak": {"y_arka": 1200, "y_on": 1500, "x": [40, 1040]},
            "boy": {"arka": 400, "on": 600},
            "yasak": [[0, 0, 1080, 1100]]
        });
        std::fs::write(crate::harita::yan_yol(&bg), serde_json::to_string(&hm).unwrap()).unwrap();
        let poz = varlik.join("s_a_dur.png");
        let mut im = image::RgbaImage::new(100, 200);
        for y in 40..190 {
            for x in 30..70 {
                im.put_pixel(x, y, image::Rgba([220, 120, 50, 255]));
            }
        }
        im.save(&poz).unwrap();
        std::fs::write(crate::poz::yan_yol(&poz), r#"{"oran":1.0,"top":false}"#).unwrap();
        (bg, varlik)
    }

    #[test]
    fn kenar_sahnesi_kurulur() {
        let d = gecici_klasor("kenar");
        let (_bg, varlik) = ornek_kenar_hazirla(&d);
        let senaryo = d.join("senaryo.json");
        let s = serde_json::json!({
            "ad": "Deneme",
            "takimlar": {"ev": {"kisa": "EV", "renk": "#16245c"}, "dep": {"kisa": "DP", "renk": "#ffd600", "yazi": "#16245c"}},
            "kutuphane": [varlik.to_string_lossy()],
            "zeminler": {"kenar": "bg.png"},
            "sahneler": [{
                "id": "s1", "tur": "kenar", "sure": 2.0, "dakika": "10", "skor": "0-0",
                "kisiler": [{"kim": "a", "pozlar": ["dur"], "yer": "orta"}],
                "etiket": ["DENEME"], "damga": {"metin": "GOL!", "t": 0.5}, "efekt": []
            }]
        });
        std::fs::write(&senaryo, serde_json::to_string(&s).unwrap()).unwrap();
        let proje = d.join("Proje").join("Proje.raven.json");
        let rapor = kur(&senaryo, Some(proje.clone()), &[]).unwrap();
        assert!(rapor.contains("1 sahne kuruldu"), "{rapor}");
        let p = Proje::oku(&proje).unwrap();
        assert_eq!(p.sahneler.len(), 1);
        assert!((p.sure() - 2.0).abs() < 1e-6);
        let ids: Vec<&str> = p.sahneler[0].katmanlar.iter().map(|k| k.id.as_str()).collect();
        for beklenen in ["arka", "a", "a_g", "gecis", "skor", "logo", "et1", "dm1"] {
            assert!(ids.contains(&beklenen), "{beklenen} yok: {ids:?}");
        }
        // Skor şeridinde dakika 10' olarak çizilir.
        let skor = p.sahneler[0].katmanlar.iter().find(|k| k.id == "skor").unwrap();
        let raven_model::Icerik::Resim { kaynak, .. } = &skor.icerik else { panic!() };
        assert!(p.bul(proje.parent().unwrap(), kaynak).is_some(), "skor resmi yok: {kaynak}");
        let sorunlar: Vec<_> = crate::denetim::hizli(&p, proje.parent().unwrap()).into_iter().filter(|s| s.onem != crate::denetim::Onem::Bilgi).collect();
        assert!(sorunlar.is_empty(), "sorunlar: {sorunlar:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn kenar_kisi_yoksa_hata_verir() {
        let d = gecici_klasor("kisisiz");
        let (_bg, _varlik) = ornek_kenar_hazirla(&d);
        let senaryo = d.join("senaryo.json");
        let s = serde_json::json!({
            "ad": "x", "kutuphane": [_varlik.to_string_lossy()], "zeminler": {"kenar": "bg.png"},
            "sahneler": [{"id": "s1", "tur": "kenar", "sure": 1.0}]
        });
        std::fs::write(&senaryo, serde_json::to_string(&s).unwrap()).unwrap();
        let hata = kur(&senaryo, Some(d.join("P/P.raven.json")), &[]).unwrap_err().to_string();
        assert!(hata.contains("kişi yok"), "{hata}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn duragan_poz_uzun_sahnede_cogaltilmaz() {
        let d = gecici_klasor("duragan");
        let (_bg, varlik) = ornek_kenar_hazirla(&d);
        let diz = varlik.join("s_a_diz.png");
        let mut im = image::RgbaImage::new(100, 200);
        for y in 100..190 {
            for x in 20..80 {
                im.put_pixel(x, y, image::Rgba([220, 120, 50, 255]));
            }
        }
        im.save(&diz).unwrap();
        std::fs::write(crate::poz::yan_yol(&diz), r#"{"oran":0.9,"top":false}"#).unwrap();
        let senaryo = d.join("senaryo.json");
        let s = serde_json::json!({
            "ad": "Deneme",
            "kutuphane": [varlik.to_string_lossy()],
            "zeminler": {"kenar": "bg.png"},
            "sahneler": [{
                "id": "s1", "tur": "kenar", "sure": 2.0, "dakika": "10", "skor": "0-0",
                "kisiler": [{"kim": "a", "pozlar": ["diz"], "yer": "orta"}], "efekt": []
            }]
        });
        std::fs::write(&senaryo, serde_json::to_string(&s).unwrap()).unwrap();
        let proje = d.join("Proje").join("Proje.raven.json");
        let rapor = kur(&senaryo, Some(proje.clone()), &[]).unwrap();
        assert!(rapor.contains("1 sahne kuruldu"), "{rapor}");
        let p = Proje::oku(&proje).unwrap();
        let a = p.sahneler[0].katmanlar.iter().find(|k| k.id == "a").expect("a katmanı yok");
        assert!(matches!(a.icerik, raven_model::Icerik::Resim { .. }), "durağan poz 2 sn için tek kalmalı");
        assert!(p.sahneler[0].katmanlar.iter().all(|k| !k.id.starts_with("a_p")), "durağan poz çoğaltılmış");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn kutuphane_klasoru_yoksa_acik_hata_verir() {
        let d = gecici_klasor("kutuphanesiz");
        let senaryo = d.join("senaryo.json");
        let yok = d.join("olmayan_kutuphane");
        let s = serde_json::json!({
            "ad": "x", "kutuphane": [yok.to_string_lossy()], "zeminler": {"kenar": "bg.png"},
            "sahneler": [{"id": "s1", "tur": "kenar", "sure": 1.0, "kisiler": [{"kim": "a", "pozlar": ["dur"]}]}]
        });
        std::fs::write(&senaryo, serde_json::to_string(&s).unwrap()).unwrap();
        let hata = kur(&senaryo, Some(d.join("P/P.raven.json")), &[]).unwrap_err().to_string();
        assert!(hata.contains("kütüphane klasörü bulunamadı: denenenler:"), "{hata}");
        assert!(hata.contains("olmayan_kutuphane"), "{hata}");
        let _ = std::fs::remove_dir_all(&d);
    }

    fn wav_yaz(yol: &Path, saniye: f64) {
        let hz = 8000u32;
        let n = (hz as f64 * saniye).round() as u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + n * 2).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&hz.to_le_bytes());
        b.extend_from_slice(&(hz * 2).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(n * 2).to_le_bytes());
        for _ in 0..n {
            b.extend_from_slice(&0i16.to_le_bytes());
        }
        std::fs::write(yol, b).unwrap();
    }

    #[test]
    fn kontrol_gecerli_senaryo_sifir_sorun_der() {
        let d = gecici_klasor("kontrol_ok");
        let (_bg, varlik) = ornek_kenar_hazirla(&d);
        wav_yaz(&d.join("muzik.wav"), 2.0);
        std::fs::write(d.join("soz.json"), "{}").unwrap();
        let senaryo = d.join("senaryo.json");
        let s = serde_json::json!({
            "ad": "Deneme",
            "takimlar": {"ev": {"kisa": "EV", "renk": "#16245c"}, "dep": {"kisa": "DP", "renk": "#ffd600"}},
            "kutuphane": [varlik.to_string_lossy()],
            "zeminler": {"kenar": "bg.png"},
            "ses": {"muzik": "muzik.wav", "sozler": "soz.json", "spiker": [{"dosya": "muzik.wav", "bas": 0.0, "seviye": 0.5}]},
            "sahneler": [{
                "id": "s1", "tur": "kenar", "sure": 2.0, "dakika": "90+1", "skor": "0-0",
                "kisiler": [{"kim": "a", "pozlar": ["dur"], "yer": "orta"}],
                "etiket": ["DENEME"], "damga": {"metin": "GOL!", "t": 0.5}, "efekt": [["vurus", 0.5]]
            }]
        });
        std::fs::write(&senaryo, serde_json::to_string(&s).unwrap()).unwrap();
        let rapor = kontrol(&senaryo).unwrap();
        assert_eq!(rapor.trim(), "0 sorun: senaryo geçerli. Video 2.00 sn.", "{rapor}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn kontrol_hatalari_ve_duzeltmeleri_yazar() {
        let d = gecici_klasor("kontrol_hata");
        let (_bg, varlik) = ornek_kenar_hazirla(&d);
        wav_yaz(&d.join("muzik.wav"), 1.0);
        let senaryo = d.join("senaryo.json");
        let s = serde_json::json!({
            "ad": "Deneme",
            "kutuphane": [varlik.to_string_lossy()],
            "zeminler": {"kenar": "bg.png"},
            "ses": {"muzik": "muzik.wav", "sozler": "olmayan_sozler.json"},
            "sahneler": [
                {
                    "id": "s1", "tur": "kenar", "sure": 2.0, "dakika": 90,
                    "kisler": [],
                    "kisiler": [{"kim": "a", "pozlar": ["dur", "yok"], "renk": "kirmizi"}]
                },
                {"id": "s1", "tur": "kenar", "sure": 1.0, "dakika": "90+1"}
            ]
        });
        std::fs::write(&senaryo, serde_json::to_string(&s).unwrap()).unwrap();
        let r = kontrol(&senaryo).unwrap();
        assert!(r.contains("bilinmeyen alan 'kisler'") && r.contains("Belki 'kisiler'?"), "{r}");
        assert!(r.contains("bilinmeyen alan 'renk'"), "{r}");
        assert!(r.contains("a için 'yok' pozu yok"), "{r}");
        assert!(r.contains("müzik süresi 1.00 sn, toplam video 3.00 sn"), "{r}");
        assert!(r.contains("ses.sozler 'olmayan_sozler.json' dosyası yok"), "{r}");
        assert!(r.contains("'dakika' metin olmalı"), "{r}");
        assert!(r.contains("bu 'id' başka sahnede de var"), "{r}");
        assert!(r.contains("kenar sahnesinde kişi yok"), "{r}");
        assert!(r.trim_end().ends_with("sorun"), "{r}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn kontrol_bilinmeyen_kim_ve_eksik_alanlari_yazar() {
        let d = gecici_klasor("kontrol_eksik");
        let (_bg, varlik) = ornek_kenar_hazirla(&d);
        let senaryo = d.join("senaryo.json");
        let s = serde_json::json!({
            "ad": "Deneme",
            "kutuphane": [varlik.to_string_lossy()],
            "sahneler": [
                {"id": "s1", "tur": "kenar", "sure": 1.0, "kisiler": [{"kim": "b", "pozlar": ["dur"]}]},
                {"id": "s2"},
                {"id": "s3", "tur": "kale", "sure": 1.0},
                {"id": "s4", "tur": "saha", "sure": 1.0},
                {"id": "s5", "tur": "kenar", "sure": 1.0, "kisiler": [{"kim": "a"}]}
            ]
        });
        std::fs::write(&senaryo, serde_json::to_string(&s).unwrap()).unwrap();
        let r = kontrol(&senaryo).unwrap();
        assert!(r.contains("bilinmeyen kim 'b'"), "{r}");
        assert!(r.contains("zeminler.kenar tanımlı değil"), "{r}");
        assert!(r.contains("'tur' eksik"), "{r}");
        assert!(r.contains("'sure' eksik"), "{r}");
        assert!(r.contains("'vurucu' ve 'sonuc' ekle"), "{r}");
        assert!(r.contains("'mac' ister"), "{r}");
        assert!(r.contains("'pozlar' eksik"), "{r}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn olmayan_poz_var_olanlari_sayar() {
        let d = gecici_klasor("poz");
        let (_bg, _varlik) = ornek_kenar_hazirla(&d);
        let senaryo = d.join("senaryo.json");
        let s = serde_json::json!({
            "ad": "x", "kutuphane": [_varlik.to_string_lossy()], "zeminler": {"kenar": "bg.png"},
            "sahneler": [{"id": "s1", "tur": "kenar", "sure": 1.0, "kisiler": [{"kim": "a", "pozlar": ["yok"], "yer": "orta"}]}]
        });
        std::fs::write(&senaryo, serde_json::to_string(&s).unwrap()).unwrap();
        let hata = kur(&senaryo, Some(d.join("P/P.raven.json")), &[]).unwrap_err().to_string();
        assert!(hata.contains("için 'yok' pozu yok") && hata.contains("dur"), "{hata}");
        let _ = std::fs::remove_dir_all(&d);
    }
}




