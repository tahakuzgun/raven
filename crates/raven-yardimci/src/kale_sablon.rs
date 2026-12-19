//! Kale sahnesi şablonu: anlamsal alanlardan MAC.md `kale` verisi üretir.
//! Girdi alanları `kale.md`'de; çıktı doğrudan `mac ... kale` katmanına verilebilir.

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const KALE_RESMI: &str = "z_kale_kp2.jpg";
const TOP_RESMI: &str = "top.webp";
const KALE_OLCU: [(&str, u32); 4] = [("x0", 32), ("x1", 1029), ("ust", 699), ("alt", 1136)];
const VURUS_ARALIK: f64 = 0.62;
const SONRA_GECIKME: f64 = 0.23;

/// `kale_verisi`: sahne alanlarını MAC.md `kale` verisine çevirir.
/// `sahne.mac` verilmişse en son derin birleştirmeyle üstüne yazar.
pub fn kale_verisi(sahne: &Value, takimlar: &Value) -> Result<Value> {
    let o = sahne
        .as_object()
        .context("sahne bir nesne olmalı (sure, vurucu, sonuc ...)")?;
    // Anlamsal alan yoksa ve ham MAC.md verisi verilmişse onu olduğu gibi kullan (elle yazılmış eski sahneler).
    if !o.contains_key("vurucu") {
        if let Some(ham @ Value::Object(_)) = o.get("mac") {
            return Ok(ham.clone());
        }
    }
    let kutuphane = Kutuphane::yeni(sahne, takimlar)?;
    let sure = sayi(sahne, "sure").context("sahne.sure gerekli")?;
    if !sure.is_finite() || sure <= 0.0 {
        bail!("sahne.sure sıfırdan büyük olmalı");
    }
    let vurucu_kim = metin(sahne, "vurucu").context("sahne.vurucu gerekli")?;
    let vurus = metin_ya_da(sahne, "vurus", "ayak");
    let sonuc = metin(sahne, "sonuc").context("sahne.sonuc gerekli")?;
    let yon = metin_ya_da(sahne, "yon", "orta");
    let yukseklik = metin_ya_da(sahne, "yukseklik", "orta");
    let _mesafe = metin_ya_da(sahne, "mesafe", "orta");

    dogrula(&vurus, &["ayak", "kafa", "kayarak", "voleybol"], "vuruş")?;
    dogrula(&sonuc, &["gol", "kurtaris", "yakaladi", "disari", "direk", "ust"], "sonuç")?;
    dogrula(&yon, &["sol", "sag", "orta"], "yön")?;
    dogrula(&yukseklik, &["yerden", "orta", "yuksek"], "yükseklik")?;
    dogrula(&_mesafe, &["yakin", "orta", "uzak"], "mesafe")?;

    let kaleci_acik = sahne.get("kaleci").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let (savunan, saldiran) = takim_bul(takimlar, sahne, &vurucu_kim, kaleci_acik);
    let kaleci_kim = match kaleci_acik {
        Some(k) => k.to_string(),
        None => savunan
            .and_then(|t| t.get("kaleci"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .context("sahne.kaleci yok; takimlar.ev/dep.kaleci de vermiyor")?,
    };

    let vur = match sahne.get("vur").and_then(Value::as_f64) {
        Some(v) if v.is_finite() && v >= 0.0 => v,
        Some(_) => bail!("sahne.vur sıfır ya da pozitif olmalı"),
        None => sure * 0.3,
    };
    let gol = yuvarla(vur + VURUS_ARALIK);

    // `yon` senaryoda topun kalenin hangi bölgesine gittiğini anlatır. Vurucu her zaman solda
    // durduğu için kaleci yerleşim kuralı gereği ekranın sağına (vurucudan uzağa) uzanır; çakışma
    // varsa bu kural senaryodaki yönün önüne geçer. Aynalama yasak: vurucu sola bakmaz.
    let yon_orta = yon == "orta";

    let (hazir, atla, yerde) = kaleci_pozlari(&kutuphane, &kaleci_kim, &vurus, &sonuc)?;
    let dalis = if matches!(sonuc.as_str(), "disari" | "ust") { 99.0 } else { yuvarla(vur + 0.15) };
    let uzak = match yukseklik.as_str() {
        "yerden" => 0.3,
        "orta" => 0.2,
        _ => 0.15,
    };

    let gz_hedef = match yukseklik.as_str() {
        "yerden" => 0.15,
        "orta" => 0.45,
        _ => 0.7,
    };
    let gz_dokun = match yukseklik.as_str() {
        "yerden" => 0.08,
        "orta" => 0.25,
        _ => 0.45,
    };
    let gx_hedef = match sonuc.as_str() {
        "gol" => {
            if yon_orta {
                0.2
            } else {
                0.6
            }
        }
        "kurtaris" => {
            if yon_orta {
                1.0
            } else {
                1.5
            }
        }
        "yakaladi" => {
            if yon_orta {
                0.1
            } else {
                0.3
            }
        }
        "disari" => 1.45,
        "direk" => 1.0,
        "ust" => {
            if yon_orta {
                0.1
            } else {
                0.4
            }
        }
        _ => 0.1,
    };
    let gz_hedef = if sonuc == "ust" { 1.6 } else { gz_hedef };
    let tepe = if sonuc == "ust" {
        60.0
    } else {
        match yukseklik.as_str() {
            "yerden" => 8.0,
            _ => 20.0,
        }
    };
    let cikis = if yukseklik == "yerden" {
        json!([500, 1480, 60])
    } else {
        json!([500, 1430, 70])
    };
    let mut kaleci = Map::new();
    kaleci.insert("hazir".into(), json!(hazir));
    kaleci.insert("atla".into(), json!(atla));
    kaleci.insert("yerde".into(), json!(yerde));
    kaleci.insert("yon".into(), json!(1));
    if dalis >= 90.0 {
        // Kaleci ortada kalan dışarı/üst vuruşlarında vurucunun kutusundan uzak dursun.
        kaleci.insert("x0".into(), json!(560));
    }
    kaleci.insert("dalis".into(), sayi_json(dalis));
    kaleci.insert("uzak".into(), sayi_json(uzak));
    kaleci.insert("aynasiz".into(), json!(true));
    kaleci.insert("ad".into(), Value::Null);
    if let Some(renk) = savunan.and_then(|t| t.get("renk")).and_then(Value::as_str) {
        kaleci.insert("renk".into(), json!(renk));
    }

    let vurus_pozu = kutuphane.vurus_dizisi(&vurucu_kim, &vurus)?;
    let kos = kutuphane.kosu(&vurucu_kim)?;
    let mut vurucu = Map::new();
    vurucu.insert("poz".into(), json!(vurus_pozu));
    vurucu.insert("x".into(), json!(300));
    vurucu.insert("x0".into(), json!(-80));
    vurucu.insert("h".into(), json!(if vurus == "kafa" { 600 } else { 560 }));
    vurucu.insert("kos".into(), json!(kos));
    vurucu.insert("ayna".into(), json!(false));
    vurucu.insert("aynasiz".into(), json!(true));
    vurucu.insert("ad".into(), Value::Null);
    if let Some(renk) = saldiran.and_then(|t| t.get("renk")).and_then(Value::as_str) {
        vurucu.insert("renk".into(), json!(renk));
    }

    let mut cikti = Map::new();
    if let Some(klasor) = kutuphane.klasor_yazisi() {
        cikti.insert("klasor".into(), json!(klasor));
    }
    if kutuphane.klasorler.len() > 1 {
        let digerleri: Vec<String> = kutuphane.klasorler.iter().skip(1).map(|k| yol_yazisi(k)).collect();
        cikti.insert("klasorler".into(), json!(digerleri));
    }
    cikti.insert(
        "kale_resim".into(),
        sahne.get("kale_resim").and_then(Value::as_str).map_or_else(|| json!(KALE_RESMI), |s| json!(s)),
    );
    cikti.insert(
        "top_resim".into(),
        sahne.get("top_resim").and_then(Value::as_str).map_or_else(|| json!(TOP_RESMI), |s| json!(s)),
    );
    let mut kale_olcu = Map::new();
    for (ad, varsayilan) in KALE_OLCU {
        let deger = sahne.get("kale").and_then(|k| k.get(ad)).and_then(Value::as_f64).unwrap_or(varsayilan as f64);
        kale_olcu.insert(ad.into(), sayi_json(deger));
    }
    cikti.insert("kale".into(), Value::Object(kale_olcu));
    cikti.insert("vur".into(), sayi_json(vur));
    cikti.insert("gol".into(), sayi_json(gol));
    cikti.insert("hedef".into(), json!([sayi_deger(gx_hedef), sayi_deger(gz_hedef)]));
    cikti.insert("disari".into(), json!(matches!(sonuc.as_str(), "kurtaris" | "disari" | "ust")));
    cikti.insert("direk".into(), json!(sonuc == "direk"));
    cikti.insert("tut".into(), json!(sonuc == "yakaladi"));
    cikti.insert("tepe".into(), sayi_json(tepe));
    cikti.insert("cikis".into(), cikis);
    cikti.insert("kaleci".into(), Value::Object(kaleci));
    cikti.insert("vurucu".into(), Value::Object(vurucu));
    if sonuc == "kurtaris" {
        let dokun_gx = if yukseklik == "yerden" { 0.3 } else { 0.25 };
        cikti.insert(
            "dokun".into(),
            json!({
                "t": sayi_deger(yuvarla((gol - 0.12).max(vur + 0.01))),
                "gx": sayi_deger(dokun_gx),
                "gz": gz_dokun
            }),
        );
    }
    if let Some((poz, t)) = sonra_oku(sahne)? {
        let ad = kutuphane.oyuncu_pozu(&vurucu_kim, &poz)?;
        let t = t.unwrap_or_else(|| yuvarla(gol + SONRA_GECIKME));
        cikti.insert("vurucu_sonra".into(), json!({"t": sayi_deger(t), "poz": ad}));
    }
    if vurus == "kafa" {
        cikti.insert("kafa".into(), json!([0.9, 0.12]));
    }

    if let Some(mac) = sahne.get("mac") {
        let ek = mac.as_object().context("sahne.mac bir nesne olmalı")?;
        birlestir(&mut cikti, ek);
    }
    Ok(Value::Object(cikti))
}

fn dogrula(deger: &str, izin: &[&str], ad: &str) -> Result<()> {
    if izin.contains(&deger) {
        return Ok(());
    }
    bail!("bilinmeyen {ad}: '{deger}'. Geçerli değerler: {}", izin.join(", "))
}

fn metin(sahne: &Value, ad: &str) -> Option<String> {
    sahne.get(ad).and_then(Value::as_str).map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty())
}

fn metin_ya_da(sahne: &Value, ad: &str, varsayilan: &str) -> String {
    metin(sahne, ad).unwrap_or_else(|| varsayilan.to_string())
}

fn sayi(sahne: &Value, ad: &str) -> Option<f64> {
    sahne.get(ad).and_then(Value::as_f64)
}

fn sayi_deger(x: f64) -> f64 {
    if x == 0.0 {
        0.0
    } else {
        yuvarla(x)
    }
}

fn sayi_json(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 1e9 {
        json!(x as i64)
    } else {
        json!(sayi_deger(x))
    }
}

fn yuvarla(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

fn sonra_oku(sahne: &Value) -> Result<Option<(String, Option<f64>)>> {
    match sahne.get("sonra") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let s = s.trim();
            if s.is_empty() {
                return Ok(None);
            }
            Ok(Some((s.to_string(), None)))
        }
        Some(Value::Object(o)) => {
            let poz = o
                .get("poz")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .context("sahne.sonra.poz gerekli")?;
            let t = o.get("t").and_then(Value::as_f64);
            Ok(Some((poz.to_string(), t)))
        }
        Some(_) => bail!("sahne.sonra metin ya da {{poz, t}} olmalı"),
    }
}

fn yol_yazisi(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

struct Kutuphane {
    klasorler: Vec<PathBuf>,
    dosyalar: BTreeSet<String>,
    esnek: bool,
}

impl Kutuphane {
    fn yeni(sahne: &Value, takimlar: &Value) -> Result<Kutuphane> {
        let mut adaylar = Vec::new();
        for v in [sahne, takimlar] {
            for ad in ["kutuphane", "klasor", "klasorler"] {
                klasor_ekle(v.get(ad), &mut adaylar);
            }
        }
        if adaylar.is_empty() {
            if let Ok(ortam) = std::env::var("RAVEN_KUTUPHANE") {
                for parca in ortam.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                    adaylar.push(PathBuf::from(parca));
                }
            }
        }
        if adaylar.is_empty() {
            let adaylar_ad = [
                PathBuf::from("Kutuphane/oyuncular"),
                PathBuf::from("Studyo/public/kisa/kp2"),
                PathBuf::from("Studyo/public/kisa/kp"),
            ];
            let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
            let kok_adaylar = [
                PathBuf::from("."),
                manifest.join("../.."),
            ];
            for kok in kok_adaylar {
                for ad in &adaylar_ad {
                    let p = kok.join(ad);
                    if !adaylar.iter().any(|k| k == &p) {
                        adaylar.push(p);
                    }
                }
            }
        }
        let denenen: Vec<String> = adaylar.iter().map(|p| yol_yazisi(p)).collect();
        if denenen.is_empty() {
            bail!("kütüphane klasörü bulunamadı: denenenler: yok. Senaryodaki 'kutuphane' listesine klasör ekle.");
        }
        let mut tekil = Vec::new();
        for k in adaylar {
            if k.is_dir() && !tekil.iter().any(|x: &PathBuf| x == &k) {
                tekil.push(k);
            }
        }
        if tekil.is_empty() {
            bail!("kütüphane klasörü bulunamadı: denenenler: {}. Senaryodaki 'kutuphane' yollarını düzelt (senaryo klasörüne ya da Kanallar köküne göre).", denenen.join(", "));
        }
        let mut dosyalar = BTreeSet::new();
        for k in &tekil {
            if let Ok(rd) = std::fs::read_dir(k) {
                for e in rd.flatten() {
                    let y = e.path();
                    if !y.is_file() {
                        continue;
                    }
                    let uzanti = y.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
                    if !matches!(uzanti.as_str(), "webp" | "png") {
                        continue;
                    }
                    if let Some(ad) = y.file_stem().and_then(|s| s.to_str()) {
                        dosyalar.insert(ad.to_lowercase());
                    }
                }
            }
        }
        let esnek = false;
        Ok(Kutuphane { klasorler: tekil, dosyalar, esnek })
    }

    fn klasor_yazisi(&self) -> Option<String> {
        self.klasorler.first().map(|k| yol_yazisi(k))
    }

    fn var(&self, ad: &str) -> bool {
        if self.esnek {
            return true;
        }
        let a = ad.to_lowercase();
        self.dosyalar.contains(&a) || self.dosyalar.contains(&format!("s_{a}"))
    }

    fn pozlari(&self, kim: &str) -> Vec<String> {
        let onek = format!("{kim}_");
        let onek_s = format!("s_{kim}_");
        let mut v = BTreeSet::new();
        for d in &self.dosyalar {
            let d = d.strip_prefix("s_").unwrap_or(d);
            let _ = &onek_s;
            for p in [&onek, &format!("s_{}", kim)] {
                if let Some(kalan) = d.strip_prefix(p.as_str()) {
                    if !kalan.chars().all(|c| c.is_ascii_digit()) {
                        v.insert(kalan.to_string());
                    }
                }
            }
        }
        v.into_iter().collect()
    }

    fn dizi_var(&self, ad: &str, kare: usize) -> bool {
        (1..=kare).all(|i| self.var(&format!("{ad}_{i}")))
    }

    fn vurus_dizisi(&self, kim: &str, vurus: &str) -> Result<String> {
        let harf = if vurus == "kafa" { 'K' } else { 'V' };
        let kisa: String = kim.chars().take(3).collect();
        let beklenen = format!("d_{kisa}{harf}");
        let adaylar = [beklenen.clone(), format!("d_{kim}{harf}"), format!("d_{kim}_{harf}")];
        if self.esnek {
            return Ok(format!("{}*", beklenen));
        }
        for ad in &adaylar {
            if self.dizi_var(ad, 4) {
                return Ok(format!("{ad}*"));
            }
        }
        // Adlandırma ilk üç harften farklıysa dosyalardan bul.
        let mut tabanlar: BTreeSet<String> = BTreeSet::new();
        for d in &self.dosyalar {
            let temiz = d.strip_prefix("s_").unwrap_or(d);
            if let Some((taban, son)) = temiz.rsplit_once('_')
                && son.chars().all(|c| c.is_ascii_digit())
                && taban.starts_with("d_")
                && taban.ends_with(harf)
            {
                let orta = taban.trim_start_matches("d_").trim_end_matches(harf);
                if orta.starts_with(&kisa) {
                    tabanlar.insert(taban.to_string());
                }
            }
        }
        for ad in tabanlar {
            if self.dizi_var(&ad, 4) {
                return Ok(format!("{ad}*"));
            }
        }
        bail!("{kim} için vuruş dizisi yok: {beklenen}_1..4 bekleniyordu")
    }

    fn kosu(&self, kim: &str) -> Result<Vec<String>> {
        let mut v = Vec::new();
        for h in ["A", "C", "B", "D"] {
            let ad = format!("{kim}_kos{h}");
            if !self.var(&ad) {
                let liste = self.pozlari(kim);
                let ek = if liste.is_empty() { String::new() } else { format!(" Var olanlar: {}", liste.join(", ")) };
                bail!("{kim} için koşu karesi yok: s_{ad} bekleniyordu.{ek}");
            }
            v.push(ad);
        }
        Ok(v)
    }

    fn oyuncu_pozu(&self, kim: &str, poz: &str) -> Result<String> {
        let ad = format!("{kim}_{poz}");
        if self.var(&ad) {
            return Ok(ad);
        }
        let liste = self.pozlari(kim);
        let ek = if liste.is_empty() { " (klasörde poz bulunamadı)".to_string() } else { format!(" Var olanlar: {}", liste.join(", ")) };
        bail!("{kim} için '{poz}' pozu yok.{ek}")
    }

    fn kaleci_pozu(&self, kaleci: &str, adaylar: &[&str], aciklama: &str) -> Result<String> {
        for ad in adaylar {
            let tam = format!("{kaleci}_{ad}");
            if self.var(&tam) {
                return Ok(tam);
            }
        }
        let liste = self.pozlari(kaleci);
        let ek = if liste.is_empty() { " (klasörde poz bulunamadı)".to_string() } else { format!(" Var olanlar: {}", liste.join(", ")) };
        bail!("{kaleci} için {aciklama} pozu yok ({} denendi).{ek}", adaylar.join(", "))
    }
}

fn klasor_ekle(v: Option<&Value>, out: &mut Vec<PathBuf>) {
    match v {
        Some(Value::String(s)) if !s.trim().is_empty() => out.push(PathBuf::from(s.trim())),
        Some(Value::Array(a)) => {
            for x in a.iter().filter_map(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                out.push(PathBuf::from(x));
            }
        }
        _ => {}
    }
}

fn kaleci_pozlari(kutuphane: &Kutuphane, kaleci: &str, vurus: &str, sonuc: &str) -> Result<(String, String, String)> {
    let hazir = kutuphane.kaleci_pozu(kaleci, &["hazir", "dur"], "hazır")?;
    let (atla, yerde) = if sonuc == "yakaladi" {
        let p = kutuphane.kaleci_pozu(kaleci, &["tut", "yakala", "tutUst", "yakalaUst"], "top tutan")?;
        (p.clone(), p)
    } else if vurus == "kayarak" && !matches!(sonuc, "disari" | "ust") {
        let p = kutuphane.kaleci_pozu(kaleci, &["yatis", "kay_tut", "yerde", "atla", "dalis", "zipla"], "yatarak dalış")?;
        (p.clone(), p)
    } else {
        let p = kutuphane.kaleci_pozu(kaleci, &["atla", "zipla", "dalis", "yatis", "yerde"], "dalış")?;
        (p.clone(), p)
    };
    Ok((hazir, atla, yerde))
}

fn takim_bul<'a>(takimlar: &'a Value, sahne: &Value, vurucu: &str, kaleci: Option<&str>) -> (Option<&'a Value>, Option<&'a Value>) {
    let ev = takimlar.get("ev").filter(|v| v.is_object());
    let dep = takimlar.get("dep").filter(|v| v.is_object());
    let rol_sec = |rol: &str| -> Option<&'a Value> {
        match rol.trim().to_lowercase().as_str() {
            "ev" => ev,
            "dep" => dep,
            _ => None,
        }
    };
    let ters = |rol: &str| -> &'static str { if rol == "ev" { "dep" } else { "ev" } };
    let mut savunan_rol: Option<String> = None;
    if let Some(k) = kaleci.map(str::to_lowercase) {
        for (rol, t) in [("ev", ev), ("dep", dep)] {
            if let Some(t) = t
                && t.get("kaleci").and_then(Value::as_str).is_some_and(|x| x.trim().to_lowercase() == k)
            {
                savunan_rol = Some(rol.to_string());
                break;
            }
        }
    }
    if savunan_rol.is_none() {
        for ad in ["savunan", "savunma", "kale_takim", "rakip_kaleci"] {
            if let Some(r) = sahne.get(ad).and_then(Value::as_str) {
                let r = r.trim().to_lowercase();
                if matches!(r.as_str(), "ev" | "dep") {
                    savunan_rol = Some(r);
                    break;
                }
            }
        }
    }
    if savunan_rol.is_none() {
        for ad in ["takim", "taraf", "saldiran", "hucum"] {
            if let Some(r) = sahne.get(ad).and_then(Value::as_str) {
                let r = r.trim().to_lowercase();
                if matches!(r.as_str(), "ev" | "dep") {
                    savunan_rol = Some(ters(&r).to_string());
                    break;
                }
            }
        }
    }
    if savunan_rol.is_none() {
        for (rol, t) in [("ev", ev), ("dep", dep)] {
            if let Some(t) = t
                && takim_oyuncusu(t, vurucu)
            {
                savunan_rol = Some(ters(rol).to_string());
                break;
            }
        }
    }
    if savunan_rol.is_none() {
        // Yalnız bir takımın kalecisi yazılmışsa o savunuyor demektir.
        let ev_k = ev.and_then(|t| t.get("kaleci")).and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty());
        let dep_k = dep.and_then(|t| t.get("kaleci")).and_then(Value::as_str).is_some_and(|s| !s.trim().is_empty());
        savunan_rol = match (ev_k, dep_k) {
            (true, false) => Some("ev".into()),
            (false, true) => Some("dep".into()),
            (true, true) => Some("ev".into()),
            _ => None,
        };
    }
    let savunan = savunan_rol.as_deref().and_then(rol_sec);
    let saldiran = savunan_rol.as_deref().map(ters).and_then(rol_sec);
    (savunan, saldiran)
}

fn takim_oyuncusu(takim: &Value, vurucu: &str) -> bool {
    let v = vurucu.to_lowercase();
    match takim.get("oyuncular") {
        Some(Value::Array(a)) => a.iter().any(|x| match x {
            Value::String(s) => s.to_lowercase() == v,
            Value::Object(o) => ["kim", "ad"].iter().any(|k| o.get(*k).and_then(Value::as_str).is_some_and(|s| s.to_lowercase() == v)),
            _ => false,
        }),
        Some(Value::Object(o)) => o.keys().any(|k| k.to_lowercase() == v),
        _ => false,
    }
}

fn birlestir(hedef: &mut Map<String, Value>, kaynak: &Map<String, Value>) {
    for (k, v) in kaynak {
        match (hedef.get_mut(k), v) {
            (Some(Value::Object(h)), Value::Object(s)) => birlestir(h, s),
            _ => {
                hedef.insert(k.clone(), v.clone());
            }
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use serde_json::json;

    fn kutuphane_yolu() -> String {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/veri/kutuphane_adlar")
            .to_string_lossy()
            .replace('\\', "/")
    }

    fn takimlar() -> Value {
        json!({
            "ev": {"kisa": "KAS", "renk": "#ec6a0c", "kaleci": "gianniotis"},
            "dep": {"kisa": "FB", "renk": "#16245c", "kaleci": "ederson"}
        })
    }

    fn sahne(alanlar: Value) -> Value {
        let mut o = alanlar.as_object().cloned().unwrap_or_default();
        o.entry("kutuphane").or_insert_with(|| json!([kutuphane_yolu()]));
        Value::Object(o)
    }

    fn sayi_al(v: &Value, yol: &[&str]) -> f64 {
        let mut x = v;
        for p in yol {
            x = match p.parse::<usize>() {
                Ok(i) => &x[i],
                Err(_) => &x[*p],
            };
        }
        x.as_f64().unwrap_or_else(|| panic!("sayı değil: {yol:?} = {x}"))
    }

    fn k1_sahnesi() -> Value {
        sahne(json!({
            "id": "k1", "tur": "kale", "sure": 2.03,
            "vurucu": "lukaku", "kaleci": "gianniotis",
            "vurus": "kayarak", "sonuc": "kurtaris", "yon": "sag",
            "yukseklik": "yerden", "mesafe": "yakin", "vur": 0.6, "sonra": "diz"
        }))
    }

    fn g1_sahnesi() -> Value {
        sahne(json!({
            "id": "g1", "tur": "kale", "sure": 2.46,
            "vurucu": "vedat", "kaleci": "gianniotis",
            "vurus": "ayak", "sonuc": "kurtaris", "yon": "sol",
            "yukseklik": "yuksek", "mesafe": "orta", "vur": 0.45, "sonra": "bas"
        }))
    }

    fn d2_sahnesi() -> Value {
        sahne(json!({
            "id": "d2", "tur": "kale", "sure": 2.65,
            "vurucu": "benedyczak", "kaleci": "ederson",
            "vurus": "ayak", "sonuc": "ust", "yon": "orta",
            "yukseklik": "yuksek", "mesafe": "yakin", "vur": 0.95, "sonra": "yuz"
        }))
    }

    #[test]
    fn k1_semantik_veri_s_py_ile_uyumlu() {
        let v = kale_verisi(&k1_sahnesi(), &takimlar()).unwrap();
        // s.py k1: vur=0.6, gol=1.22, hedef=[1.5,0.15], disari, dokun t=1.1 gx=0.3 gz=0.08, tepe=8
        assert!((sayi_al(&v, &["vur"]) - 0.6).abs() < 1e-9);
        assert!((sayi_al(&v, &["gol"]) - 1.22).abs() < 0.05, "{v}");
        assert!(sayi_al(&v, &["hedef", "0"]) > 0.0);
        assert!((sayi_al(&v, &["hedef", "1"]) - 0.15).abs() < 1e-9);
        assert_eq!(v["disari"], json!(true));
        assert_eq!(v["direk"], json!(false));
        assert_eq!(v["tut"], json!(false));
        assert!((sayi_al(&v, &["dokun", "t"]) - 1.1).abs() < 0.05);
        assert!((sayi_al(&v, &["dokun", "gx"]) - 0.3).abs() < 1e-9);
        assert!((sayi_al(&v, &["dokun", "gz"]) - 0.08).abs() < 1e-9);
        assert!((sayi_al(&v, &["tepe"]) - 8.0).abs() < 1e-9);
        let c = v["cikis"].as_array().unwrap();
        assert_eq!(c, &vec![json!(500), json!(1480), json!(60)]);
        assert!(sayi_al(&v, &["cikis", "1"]) <= 1480.0);
        // Kaleci sağa uzanır, yatış pozu topsuz.
        assert_eq!(v["kaleci"]["hazir"], json!("gianniotis_hazir"));
        assert_eq!(v["kaleci"]["atla"], json!("gianniotis_yatis"));
        assert_eq!(v["kaleci"]["yerde"], json!("gianniotis_yatis"));
        assert_eq!(sayi_al(&v, &["kaleci", "yon"]), 1.0);
        assert!((sayi_al(&v, &["kaleci", "dalis"]) - 0.75).abs() < 1e-9);
        assert!((sayi_al(&v, &["kaleci", "uzak"]) - 0.3).abs() < 1e-9);
        assert_eq!(v["kaleci"]["aynasiz"], json!(true));
        // Vurucu kadraj kuralı ve diziler.
        assert_eq!(v["vurucu"]["poz"], json!("d_lukV*"));
        assert!(sayi_al(&v, &["vurucu", "x"]) >= 260.0);
        assert!(v["vurucu"].get("x0").is_some());
        assert!(sayi_al(&v, &["vurucu", "x0"]) >= -80.0);
        assert_eq!(sayi_al(&v, &["vurucu", "h"]), 560.0);
        assert_eq!(
            v["vurucu"]["kos"],
            json!(["lukaku_kosA", "lukaku_kosC", "lukaku_kosB", "lukaku_kosD"])
        );
        assert_eq!(v["vurucu"]["aynasiz"], json!(true));
        assert_eq!(v["vurucu"]["ayna"], json!(false));
        assert_eq!(v["vurucu_sonra"]["poz"], json!("lukaku_diz"));
        assert!((sayi_al(&v, &["vurucu_sonra", "t"]) - 1.45).abs() < 0.05);
    }

    #[test]
    fn g1_semantik_veri_s_py_ile_uyumlu() {
        let v = kale_verisi(&g1_sahnesi(), &takimlar()).unwrap();
        // s.py g1: vur=0.45, gol=1.08; aynı tarafta çakışma olmasın diye kaleci sağa, hedef[0] > 0.
        assert!((sayi_al(&v, &["gol"]) - 1.08).abs() < 0.06, "{v}");
        assert!(sayi_al(&v, &["hedef", "0"]) > 0.0, "{v}");
        assert!((sayi_al(&v, &["hedef", "1"]) - 0.7).abs() < 1e-9);
        assert_eq!(v["disari"], json!(true));
        assert!((sayi_al(&v, &["dokun", "gx"]) - 0.25).abs() < 1e-9);
        assert!((sayi_al(&v, &["dokun", "gz"]) - 0.45).abs() < 1e-9);
        assert!((sayi_al(&v, &["tepe"]) - 20.0).abs() < 1e-9);
        assert!(sayi_al(&v, &["cikis", "1"]) <= 1480.0);
        assert_eq!(v["kaleci"]["atla"], json!("gianniotis_atla"));
        assert_eq!(v["kaleci"]["yerde"], json!("gianniotis_atla"));
        assert_eq!(sayi_al(&v, &["kaleci", "yon"]), 1.0);
        assert!((sayi_al(&v, &["kaleci", "uzak"]) - 0.15).abs() < 1e-9);
        assert!(sayi_al(&v, &["kaleci", "dalis"]) < sayi_al(&v, &["gol"]));
        assert_eq!(v["vurucu"]["poz"], json!("d_vedV*"));
        assert_eq!(
            v["vurucu"]["kos"],
            json!(["vedat_kosA", "vedat_kosC", "vedat_kosB", "vedat_kosD"])
        );
        // Aynalama yok: vurucu solda (x=300) kalır, formadaki yazı ters dönmez.
        assert_eq!(sayi_al(&v, &["vurucu", "x"]), 300.0);
        assert_eq!(sayi_al(&v, &["vurucu", "x0"]), -80.0);
        assert_eq!(v["vurucu"]["ayna"], json!(false));
        assert_eq!(v["vurucu"]["aynasiz"], json!(true));
        assert_eq!(sayi_al(&v, &["cikis", "0"]), 500.0);
        assert_eq!(v["vurucu_sonra"]["poz"], json!("vedat_bas"));
        assert!((sayi_al(&v, &["vurucu_sonra", "t"]) - 1.3).abs() < 0.06);
    }

    #[test]
    fn d2_semantik_veri_s_py_ile_uyumlu() {
        let v = kale_verisi(&d2_sahnesi(), &takimlar()).unwrap();
        // s.py d2: vur=0.95, gol=1.62, hedef=[0.1,1.6], disari, tepe=60, kaleci dalis=99
        assert!((sayi_al(&v, &["gol"]) - 1.62).abs() < 0.08, "{v}");
        assert!(sayi_al(&v, &["hedef", "0"]) > 0.0 && sayi_al(&v, &["hedef", "0"]) < 0.5);
        assert!((sayi_al(&v, &["hedef", "1"]) - 1.6).abs() < 1e-9);
        assert_eq!(v["disari"], json!(true));
        assert!((sayi_al(&v, &["tepe"]) - 60.0).abs() < 1e-9);
        assert!(v.get("dokun").is_none());
        assert_eq!(v["cikis"], json!([500, 1430, 70]));
        assert_eq!(v["kaleci"]["hazir"], json!("ederson_hazir"));
        assert_eq!(v["kaleci"]["atla"], json!("ederson_atla"));
        assert_eq!(v["kaleci"]["yerde"], json!("ederson_atla"));
        assert!(sayi_al(&v, &["kaleci", "dalis"]) > 90.0);
        assert_eq!(sayi_al(&v, &["kaleci", "yon"]), 1.0);
        assert!(sayi_al(&v, &["kaleci", "x0"]) > 540.0);
        assert_eq!(sayi_al(&v, &["vurucu", "x"]), 300.0);
        assert_eq!(v["vurucu"]["ayna"], json!(false));
        assert_eq!(v["vurucu"]["aynasiz"], json!(true));
        assert_eq!(v["vurucu"]["poz"], json!("d_benV*"));
        assert_eq!(
            v["vurucu"]["kos"],
            json!(["benedyczak_kosA", "benedyczak_kosC", "benedyczak_kosB", "benedyczak_kosD"])
        );
        assert_eq!(v["vurucu_sonra"]["poz"], json!("benedyczak_yuz"));
        assert!((sayi_al(&v, &["vurucu_sonra", "t"]) - 1.85).abs() < 0.08);
    }

    #[test]
    fn kafa_yakaladi_ve_diger_sonuclar() {
        let kafa = sahne(json!({
            "sure": 3.85, "vurucu": "baldursson", "kaleci": "ederson",
            "vurus": "kafa", "sonuc": "yakaladi", "yon": "orta",
            "yukseklik": "yuksek", "mesafe": "orta", "vur": 1.2, "sonra": "alkis"
        }));
        let v = kale_verisi(&kafa, &takimlar()).unwrap();
        assert_eq!(v["vurucu"]["poz"], json!("d_balK*"));
        assert_eq!(v["tut"], json!(true));
        assert_eq!(v["disari"], json!(false));
        assert!(v.get("dokun").is_none());
        let atla = v["kaleci"]["atla"].as_str().unwrap();
        assert!(atla.contains("_tut") || atla.contains("yakala"), "{atla}");
        assert_eq!(v["kafa"], json!([0.9, 0.12]));
        assert_eq!(v["vurucu_sonra"]["poz"], json!("baldursson_alkis"));

        let gol = sahne(json!({
            "sure": 2.0, "vurucu": "lukaku", "kaleci": "gianniotis",
            "vurus": "ayak", "sonuc": "gol", "yon": "sag",
            "yukseklik": "orta", "mesafe": "orta"
        }));
        let g = kale_verisi(&gol, &takimlar()).unwrap();
        assert_eq!(g["disari"], json!(false));
        assert_eq!(g["direk"], json!(false));
        assert_eq!(g["tut"], json!(false));
        assert!(g.get("dokun").is_none());
        assert!(sayi_al(&g, &["hedef", "0"]) > 0.0 && sayi_al(&g, &["hedef", "0"]) < 1.0);
        assert!(sayi_al(&g, &["hedef", "1"]) > 0.0 && sayi_al(&g, &["hedef", "1"]) < 1.0);
        assert!(sayi_al(&g, &["gol"]) - sayi_al(&g, &["vur"]) >= 0.6);
        assert!((sayi_al(&g, &["vur"]) - 0.6).abs() < 1e-9);

        let direk = sahne(json!({
            "sure": 2.0, "vurucu": "lukaku", "kaleci": "gianniotis",
            "vurus": "ayak", "sonuc": "direk", "yon": "sol",
            "yukseklik": "orta", "mesafe": "orta"
        }));
        let d = kale_verisi(&direk, &takimlar()).unwrap();
        assert_eq!(d["direk"], json!(true));
        assert_eq!(d["disari"], json!(false));
        assert!((sayi_al(&d, &["hedef", "0"]) - 1.0).abs() < 1e-9);
        assert_eq!(d["kaleci"]["atla"], json!("gianniotis_atla"));

        let disari = sahne(json!({
            "sure": 2.0, "vurucu": "lukaku", "kaleci": "gianniotis",
            "vurus": "ayak", "sonuc": "disari", "yon": "sol",
            "yukseklik": "orta", "mesafe": "orta"
        }));
        let w = kale_verisi(&disari, &takimlar()).unwrap();
        assert_eq!(w["disari"], json!(true));
        assert!(sayi_al(&w, &["hedef", "0"]) > 1.0);
        assert!(sayi_al(&w, &["kaleci", "dalis"]) > 90.0);
    }

    #[test]
    fn kaleci_takimdan_bulunur_ve_kurallar() {
        let takimlar_yedek = json!({
            "ev": {"kaleci": "gianniotis", "renk": "#ec6a0c"},
            "dep": {"oyuncular": ["lukaku"], "renk": "#16245c"}
        });
        let s = sahne(json!({
            "sure": 2.0, "vurucu": "lukaku",
            "vurus": "ayak", "sonuc": "gol", "yon": "sag",
            "yukseklik": "orta", "mesafe": "orta"
        }));
        let v = kale_verisi(&s, &takimlar_yedek).unwrap();
        assert_eq!(v["kaleci"]["hazir"], json!("gianniotis_hazir"));
        assert_eq!(v["vurucu"]["renk"], json!("#16245c"));
        assert_eq!(v["kaleci"]["renk"], json!("#ec6a0c"));

        let s2 = sahne(json!({
            "sure": 2.0, "vurucu": "lukaku", "savunan": "dep",
            "vurus": "ayak", "sonuc": "kurtaris", "yon": "solda",
            "yukseklik": "orta", "mesafe": "orta"
        }));
        let e = kale_verisi(&s2, &takimlar()).unwrap_err().to_string();
        assert!(e.contains("bilinmeyen yön"), "{e}");
        let s3 = sahne(json!({
            "sure": 2.0, "vurucu": "lukaku", "savunan": "dep",
            "vurus": "ayak", "sonuc": "kurtaris", "yon": "sol",
            "yukseklik": "orta", "mesafe": "orta"
        }));
        let k = kale_verisi(&s3, &takimlar()).unwrap();
        assert_eq!(k["kaleci"]["hazir"], json!("ederson_hazir"));
    }

    #[test]
    fn eksik_poz_ve_dizi_acik_hata_verir() {
        let s = sahne(json!({
            "sure": 2.0, "vurucu": "vedat", "kaleci": "gianniotis",
            "vurus": "kafa", "sonuc": "gol", "yon": "orta",
            "yukseklik": "orta", "mesafe": "orta"
        }));
        let e = kale_verisi(&s, &takimlar()).unwrap_err().to_string();
        assert!(e.contains("vedat için vuruş dizisi yok"), "{e}");
        assert!(e.contains("d_vedK_1..4"), "{e}");

        let s2 = sahne(json!({
            "sure": 2.0, "vurucu": "lukaku", "kaleci": "gianniotis",
            "vurus": "ayak", "sonuc": "gol", "yon": "sag",
            "yukseklik": "orta", "mesafe": "orta", "sonra": "olmayan"
        }));
        let e2 = kale_verisi(&s2, &takimlar()).unwrap_err().to_string();
        assert!(e2.contains("lukaku için 'olmayan' pozu yok"), "{e2}");
        assert!(e2.contains("Var olanlar:"), "{e2}");
        assert!(e2.contains("diz"), "{e2}");

        let s3 = sahne(json!({
            "sure": 2.0, "vurucu": "lukaku", "kaleci": "kimse",
            "vurus": "ayak", "sonuc": "gol", "yon": "sag",
            "yukseklik": "orta", "mesafe": "orta"
        }));
        let e3 = kale_verisi(&s3, &takimlar()).unwrap_err().to_string();
        assert!(e3.contains("kimse için hazır pozu yok"), "{e3}");
    }

    #[test]
    fn kutuphane_klasoru_yoksa_acik_hata_verir() {
        let yok = std::env::temp_dir().join(format!("raven_olmayan_kutuphane_{}", std::process::id()));
        let s = json!({
            "sure": 2.0, "kutuphane": [yok.to_string_lossy()],
            "vurucu": "lukaku", "kaleci": "gianniotis",
            "vurus": "ayak", "sonuc": "gol", "yon": "sag",
            "yukseklik": "orta", "mesafe": "orta"
        });
        let e = kale_verisi(&s, &takimlar()).unwrap_err().to_string();
        assert!(e.contains("kütüphane klasörü bulunamadı: denenenler:"), "{e}");
        assert!(e.contains("raven_olmayan_kutuphane"), "{e}");
    }

    #[test]
    fn vurucusuz_ham_mac_aynen_doner() {
        let ham = json!({"vur": 0.6, "kaleci": {"hazir": "x_hazir"}, "vurucu": {"poz": "d_xV*"}});
        let s = json!({"sure": 2.0, "mac": ham.clone()});
        assert_eq!(kale_verisi(&s, &takimlar()).unwrap(), ham);
    }

    fn ayna_true_var(v: &Value) -> bool {
        match v {
            Value::Object(o) => o.iter().any(|(k, x)| (k == "ayna" && x == &json!(true)) || ayna_true_var(x)),
            Value::Array(a) => a.iter().any(ayna_true_var),
            _ => false,
        }
    }

    #[test]
    fn hic_ayna_yok_kaleci_hep_sagda() {
        for sonuc in ["gol", "kurtaris", "yakaladi", "disari", "direk", "ust"] {
            for yon in ["sol", "sag", "orta"] {
                let kaleci = if sonuc == "yakaladi" { "ederson" } else { "gianniotis" };
                let s = sahne(json!({
                    "sure": 2.0, "vurucu": "lukaku", "kaleci": kaleci,
                    "vurus": "ayak", "sonuc": sonuc, "yon": yon,
                    "yukseklik": "orta", "mesafe": "orta"
                }));
                let v = kale_verisi(&s, &takimlar()).unwrap();
                assert_eq!(v["vurucu"]["x"], json!(300), "{sonuc}/{yon}: {v}");
                assert_eq!(v["vurucu"]["x0"], json!(-80), "{sonuc}/{yon}: {v}");
                assert_eq!(v["vurucu"]["ayna"], json!(false), "{sonuc}/{yon}: {v}");
                assert_eq!(v["vurucu"]["aynasiz"], json!(true), "{sonuc}/{yon}: {v}");
                assert_eq!(v["kaleci"]["yon"], json!(1), "{sonuc}/{yon}: {v}");
                if matches!(sonuc, "disari" | "ust") {
                    assert!(sayi_al(&v, &["kaleci", "x0"]) > 540.0, "{sonuc}/{yon}: {v}");
                }
                assert!(sayi_al(&v, &["hedef", "0"]) > 0.0, "{sonuc}/{yon}: {v}");
                assert_eq!(sayi_al(&v, &["cikis", "0"]), 500.0, "{sonuc}/{yon}: {v}");
                assert!(!ayna_true_var(&v), "{sonuc}/{yon}: ayna true kaldı: {v}");
            }
        }
    }

    #[test]
    fn ham_mac_derin_birlesir() {
        let s = sahne(json!({
            "sure": 2.03, "vurucu": "lukaku", "kaleci": "gianniotis",
            "vurus": "kayarak", "sonuc": "kurtaris", "yon": "sag",
            "yukseklik": "yerden", "mesafe": "yakin", "vur": 0.6,
            "mac": {"gol": 1.5, "kaleci": {"uzak": 0.9, "ad": "GIANNIOTIS"}, "tepe": 4}
        }));
        let v = kale_verisi(&s, &takimlar()).unwrap();
        assert_eq!(sayi_al(&v, &["gol"]), 1.5);
        assert_eq!(sayi_al(&v, &["kaleci", "uzak"]), 0.9);
        assert_eq!(v["kaleci"]["ad"], json!("GIANNIOTIS"));
        assert_eq!(v["kaleci"]["hazir"], json!("gianniotis_hazir"));
        assert_eq!(sayi_al(&v, &["tepe"]), 4.0);
    }
}
