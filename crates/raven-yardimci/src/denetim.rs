//! Sorun bulma. Daha önce videolarda yaşananlar: eksik dosya, boş (siyah) an, magenta artık, 1 saniyeden
//! uzun donuk görüntü, ekrandan taşan yazı, ses boşluğu, ses patlaması.

use crate::harita;
use crate::poz::{self, PozKarti};
use anyhow::Result;
use raven_model::{Anim, BetikCalistir, Hiza, Icerik, Katman, KoyBilgi, Proje, Sahne, degerlendir};
use raven_sahne::{Cizim, Mat};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Onem {
    Hata,
    Uyari,
    Bilgi,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Sorun {
    pub onem: Onem,
    /// Kısa tür adı: "eksik-dosya", "siyah", "magenta", "donuk", "bosluk", "yazi-tasma", "ses-bosluk", "ses-kirpma", ...
    pub tur: String,
    /// Sorunun görüldüğü an (sn).
    pub t: f64,
    pub sahne: Option<String>,
    pub katman: Option<String>,
    /// Türkçe, tek cümle.
    pub mesaj: String,
}

/// Küçültülmüş kare (RGBA, w*h*4 bayt).
#[derive(Clone)]
pub struct Kucuk {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

/// İki sorun arasındaki boşluk ve çakışma eşiği (sn). Bunun altı kayan sayı gürültüsüdür.
const ESIK: f64 = 0.05;

/// Kanal kuralı: formadaki yazı ve armalar ters dönmesin diye karakter aynalanmaz.
pub(crate) const AYNA_UYARI: &str = "aynalanmış karakter: formadaki yazı ve armalar ters görünür (kanal kuralı: aynalama yok)";

/// `crates/gpu/src/doku.rs` `font_dosyasi` ile aynı yerleşik font adları. Windows'tan okunur, eksik sayılmaz.
fn yerlesik_font(ad: &str) -> bool {
    matches!(
        ad,
        "" | "segoe" | "kalin" | "segoe-kalin" | "ince" | "segoe-ince" | "georgia" | "georgia-egik" | "impact" | "arial" | "consolas" | "bahnschrift" | "cizgi" | "comic"
    )
}

/// `crates/raven/src/sahneler.rs` içindeki gömülü betikler; dosyası proje klasöründe aranmaz.
const GOMULU_BETIKLER: [&str; 9] = ["kuzgun", "telgraf", "supurme", "lombar", "karagoz", "mac_saha", "mac_kale", "mac_kafa", "mac_serit"];

/// Kare çizmeden yapılan denetim (anında): dosyalar, çizelge, katmanlar, yazılar, ses klipleri.
pub fn hizli(p: &Proje, proje_dizini: &Path) -> Vec<Sorun> {
    let mut v = Vec::new();
    eksik_dosyalar(p, proje_dizini, &mut v);
    zaman_cizelgesi(p, &mut v);
    gorunmezler(p, &mut v);
    yazilar(p, &mut v);
    kural_kitabi(p, &mut v);
    mac_kurallari(p, &mut v);
    sesler(p, proje_dizini, &mut v);
    sirala(&mut v);
    v
}

/// Kare çizerek yapılan denetim: siyah, magenta, donuk görüntü. `kare(t)` o anın küçük karesini verir.
/// `ilerleme(0..1)` false dönerse iş yarıda bırakılır.
pub fn kareli(p: &Proje, kare: &mut dyn FnMut(f64) -> Result<Kucuk>, ilerleme: &mut dyn FnMut(f32) -> bool) -> Vec<Sorun> {
    let mut v = Vec::new();
    let son = p.sure();
    let mut sirali: Vec<&Sahne> = p.sahneler.iter().collect();
    sirali.sort_by(|a, b| a.bas.total_cmp(&b.bas));
    // Her sahnede en çok 4 kare (başı, ortası, sonu, ortanın 1 sn sonrası). Toplam 600'ü aşarsa sahneler seyreltilir.
    let adim = (sirali.len() * 4).div_ceil(600).max(1);
    let secilen: Vec<&Sahne> = sirali.into_iter().step_by(adim).collect();
    let toplam: usize = secilen.iter().map(|s| if s.sure > 2.0 { 4 } else { 3 }).sum();
    let mut bitti = 0usize;
    'tara: for s in secilen {
        let orta = s.bas + s.sure / 2.0;
        let mut zamanlar = vec![s.bas + s.sure * 0.1, orta, s.bas + s.sure * 0.9];
        if s.sure > 2.0 {
            zamanlar.push(orta + 1.0);
        }
        let (mut orta_kare, mut sonra_kare) = (None, None);
        for (j, &t) in zamanlar.iter().enumerate() {
            bitti += 1;
            if !ilerleme(bitti as f32 / toplam.max(1) as f32) {
                break 'tara;
            }
            let k = match kare(t) {
                Ok(k) if gecerli(&k) => k,
                Ok(_) => {
                    v.push(sorun(Onem::Hata, "cizim-hatasi", t, Some(&s.id), None, format!("{t:.2} sn karesi bozuk veri döndü")));
                    continue;
                }
                Err(e) => {
                    v.push(sorun(Onem::Hata, "cizim-hatasi", t, Some(&s.id), None, format!("{t:.2} sn karesi çizilemedi: {e:#}")));
                    continue;
                }
            };
            if t >= 3.0 && t <= son - 3.0 {
                let parlak = parlaklik(&k);
                if parlak < 6.0 {
                    v.push(sorun(Onem::Hata, "siyah", t, Some(&s.id), None, format!("Ekran siyah (ortalama parlaklık {parlak:.1}/255)")));
                }
            }
            let pay = magenta_payi(&k);
            if pay > 0.0005 {
                v.push(sorun(Onem::Hata, "magenta", t, Some(&s.id), None, format!("Magenta leke: piksellerin %{:.2}'si", pay * 100.0)));
            }
            match j {
                1 => orta_kare = Some(k),
                3 => sonra_kare = Some(k),
                _ => {}
            }
        }
        if let (Some(a), Some(b)) = (&orta_kare, &sonra_kare)
            && let Some(fark) = ortalama_fark(a, b)
            && fark < 0.15
        {
            v.push(sorun(Onem::Uyari, "donuk", orta, Some(&s.id), None, format!("1 sn boyunca görüntü değişmiyor (ortalama fark {fark:.2}/255)")));
        }
    }
    sirala(&mut v);
    v
}

fn sorun(onem: Onem, tur: &str, t: f64, sahne: Option<&str>, katman: Option<&str>, mesaj: String) -> Sorun {
    Sorun { onem, tur: tur.into(), t, sahne: sahne.map(String::from), katman: katman.map(String::from), mesaj }
}

fn sirala(v: &mut [Sorun]) {
    v.sort_by(|a, b| a.onem.cmp(&b.onem).then(a.t.total_cmp(&b.t)));
}

/// Dosya adları ve bunları kullanan katman kimlikleri. İç içe gruplar da taranır.
fn dosya_adlari(l: &[Katman], cikti: &mut Vec<(String, String)>) {
    for k in l {
        let adlar: Vec<String> = match &k.icerik {
            Icerik::Resim { kaynak, .. } | Icerik::Video { kaynak, .. } | Icerik::Panorama { kaynak, .. } | Icerik::Su { kaynak, .. } | Icerik::Buhar { kaynak, .. } => vec![kaynak.clone()],
            Icerik::IkiPoz { a, b } => vec![a.clone(), b.clone()],
            Icerik::Dizi { kareler, .. } => kareler.clone(),
            Icerik::Agiz { kapali, acik, .. } => vec![kapali.clone(), acik.clone()],
            Icerik::Kus { kaynak, .. } => (0..4).map(|i| format!("{kaynak}{i}.png")).collect(),
            Icerik::Efekt { resim, .. } => if resim.is_empty() { Vec::new() } else { vec![resim.clone()] },
            Icerik::Betik { ad, .. } => if GOMULU_BETIKLER.contains(&ad.as_str()) { Vec::new() } else { vec![format!("betik/{ad}.rs")] },
            Icerik::Grup { katmanlar } => {
                dosya_adlari(katmanlar, cikti);
                Vec::new()
            }
            _ => Vec::new(),
        };
        cikti.extend(adlar.into_iter().map(|a| (a, k.id.clone())));
    }
}

/// Her dosya için tek sorun. Kaç yerde kullanıldığı mesajda yazar.
fn eksik_dosyalar(p: &Proje, dizin: &Path, v: &mut Vec<Sorun>) {
    // dosya adı -> (kullanım sayısı, ilk an, ilk sahne, ilk katman)
    let mut kullanim: BTreeMap<String, (usize, f64, Option<String>, Option<String>)> = BTreeMap::new();
    for s in &p.sahneler {
        let mut liste = Vec::new();
        dosya_adlari(&s.katmanlar, &mut liste);
        for (ad, katman) in liste {
            kullanim.entry(ad).or_insert((0, s.bas, Some(s.id.clone()), Some(katman))).0 += 1;
        }
    }
    for iz in &p.ses {
        for k in &iz.klipler {
            kullanim.entry(k.kaynak.clone()).or_insert((0, k.bas, None, None)).0 += 1;
        }
    }
    for (ad, (n, t, sahne, katman)) in kullanim {
        if p.bul(dizin, &ad).is_some() {
            continue;
        }
        let mesaj = if n > 1 { format!("'{ad}' dosyası bulunamadı ({n} yerde kullanılıyor)") } else { format!("'{ad}' dosyası bulunamadı") };
        v.push(sorun(Onem::Hata, "eksik-dosya", t, sahne.as_deref(), katman.as_deref(), mesaj));
    }
    for (t, sahne, katman, mesaj) in eksik_fontlar(p, dizin) {
        v.push(sorun(Onem::Hata, "font-yok", t, sahne.as_deref(), katman.as_deref(), mesaj));
    }
    let mut mac_kullanim: BTreeMap<String, (usize, f64, Option<String>, Option<String>)> = BTreeMap::new();
    for s in &p.sahneler {
        mac_eksikleri_tara(dizin, &s.katmanlar, s, &mut mac_kullanim);
    }
    for (ad, (n, t, sahne, katman)) in mac_kullanim {
        let mesaj = if n > 1 { format!("'{ad}' dosyası bulunamadı ({n} yerde kullanılıyor)") } else { format!("'{ad}' dosyası bulunamadı") };
        v.push(sorun(Onem::Hata, "eksik-dosya", t, sahne.as_deref(), katman.as_deref(), mesaj));
    }
}

/// Mac motoru ayarındaki klasörler: `klasor`, `klasorler`, sonra proje `varliklar` ve proje klasörü.
fn mac_klasorleri(dizin: &Path, ayar: &serde_json::Value) -> Vec<PathBuf> {
    let coz = |s: &str| {
        let p = Path::new(s);
        if p.is_absolute() { p.to_path_buf() } else { dizin.join(p) }
    };
    let mut v = Vec::new();
    if let Some(k) = ayar.get("klasor").and_then(|x| x.as_str()).filter(|s| !s.is_empty()) {
        v.push(coz(k));
    }
    if let Some(l) = ayar.get("klasorler").and_then(|x| x.as_array()) {
        for s in l.iter().filter_map(|x| x.as_str()).filter(|s| !s.is_empty()) {
            v.push(coz(s));
        }
    }
    v.push(dizin.join("varliklar"));
    v.push(dizin.to_path_buf());
    v
}

fn mac_bul(klasorler: &[PathBuf], ad: &str) -> Option<PathBuf> {
    let p = Path::new(ad);
    if p.is_absolute() {
        return p.is_file().then(|| p.to_path_buf());
    }
    klasorler.iter().map(|d| d.join(ad)).find(|y| y.is_file())
}

/// Mac motoru betiğinin fontu kendi klasörlerinde aranır; yerleşik adlar da geçerli.
fn mac_font_var(dizin: &Path, ayar: &serde_json::Value, ad: &str) -> bool {
    yerlesik_font(ad) || mac_bul(&mac_klasorleri(dizin, ayar), ad).is_some()
}

fn mac_poz_bul(klasorler: &[PathBuf], ad: &str) -> Option<PathBuf> {
    if ad.is_empty() {
        return None;
    }
    let adaylar = [format!("s_{ad}.webp"), format!("s_{ad}.png"), format!("{ad}.webp"), format!("{ad}.png")];
    adaylar.iter().find_map(|d| mac_bul(klasorler, d))
}

/// Mac motoru `d.poz(ad)` arıyor; `ad*` kare dizisidir (`ad_1`... ya da taban ad).
fn mac_poz_var(klasorler: &[PathBuf], ad: &str) -> bool {
    if ad.is_empty() {
        return false;
    }
    if let Some(kok) = ad.strip_suffix('*') {
        (1..=64).any(|i| mac_poz_bul(klasorler, &format!("{kok}_{i}")).is_some()) || mac_poz_bul(klasorler, kok).is_some()
    } else {
        mac_poz_bul(klasorler, ad).is_some()
    }
}

fn mac_kaydet(harita: &mut BTreeMap<String, (usize, f64, Option<String>, Option<String>)>, ad: &str, s: &Sahne, katman: &str) {
    let giris = harita.entry(ad.to_string()).or_insert_with(|| (0, s.bas, Some(s.id.clone()), Some(katman.to_string())));
    giris.0 += 1;
}

/// Mac motoru katmanının ayarında adı geçip diskte bulunmayan resimler.
fn mac_eksikleri_tara(dizin: &Path, l: &[Katman], s: &Sahne, harita: &mut BTreeMap<String, (usize, f64, Option<String>, Option<String>)>) {
    for k in l {
        if let Icerik::Betik { ad, ayar } = &k.icerik
            && matches!(ad.as_str(), "mac_saha" | "mac_kale" | "mac_kafa" | "mac_serit")
        {
            let klasorler = mac_klasorleri(dizin, ayar);
            let mut eksik = Vec::new();
            let resim_alani = |alan: &str, eksik: &mut Vec<String>| {
                if let Some(d) = ayar.get(alan).and_then(|x| x.as_str()).filter(|s| !s.is_empty()) && mac_bul(&klasorler, d).is_none() {
                    eksik.push(d.to_string());
                }
            };
            if ad != "mac_serit" {
                resim_alani("top_resim", &mut eksik);
                resim_alani("kale_resim", &mut eksik);
            }
            if ad == "mac_saha" {
                resim_alani("tribun", &mut eksik);
            }
            let mut poz = |deger: Option<&serde_json::Value>, eksik: &mut Vec<String>| {
                let mut liste = Vec::new();
                if let Some(v) = deger {
                    poz_listesi(v, &mut liste);
                }
                for p in liste {
                    if !mac_poz_var(&klasorler, &p) {
                        eksik.push(p);
                    }
                }
            };
            if let Some(oy) = ayar.get("oyuncular").and_then(|x| x.as_array()) {
                for o in oy {
                    poz(o.get("dur"), &mut eksik);
                    poz(o.get("kos"), &mut eksik);
                    if let Some(ps) = o.get("poz").and_then(|x| x.as_array()) {
                        for p in ps {
                            if let Some(n) = p.as_array().and_then(|a| a.get(2)).and_then(|x| x.as_str())
                                && !n.is_empty()
                                && !mac_poz_var(&klasorler, n)
                            {
                                eksik.push(n.to_string());
                            }
                        }
                    }
                }
            }
            if let Some(kaleci) = ayar.get("kaleci") {
                if let Some(ad) = kaleci.as_str() {
                    if !ad.is_empty() && !mac_poz_var(&klasorler, ad) {
                        eksik.push(ad.to_string());
                    }
                } else {
                    for alan in ["hazir", "atla", "yerde"] {
                        poz(kaleci.get(alan), &mut eksik);
                    }
                }
            }
            if let Some(v) = ayar.get("vurucu") {
                poz(v.get("poz"), &mut eksik);
                poz(v.get("kos"), &mut eksik);
            }
            for alan in ["vurucu_sonra", "onde"] {
                if let Some(v) = ayar.get(alan) {
                    poz(v.get("poz"), &mut eksik);
                }
            }
            if ad == "mac_kafa" {
                poz(ayar.get("poz"), &mut eksik);
            }
            for e in eksik {
                mac_kaydet(harita, &e, s, &k.id);
            }
        }
        if let Icerik::Grup { katmanlar } = &k.icerik {
            mac_eksikleri_tara(dizin, katmanlar, s, harita);
        }
    }
}

fn font_ekle(harita: &mut BTreeMap<String, (usize, f64, Option<String>, Option<String>)>, ad: &str, t: f64, sahne: &str, katman: &str) {
    let giris = harita.entry(ad.to_string()).or_insert_with(|| (0, t, Some(sahne.to_string()), Some(katman.to_string())));
    giris.0 += 1;
}

fn fontlari_tara(p: &Proje, dizin: &Path, l: &[Katman], s: &Sahne, harita: &mut BTreeMap<String, (usize, f64, Option<String>, Option<String>)>) {
    for k in l {
        match &k.icerik {
            Icerik::Yazi { font, .. } => {
                if !yerlesik_font(font) && p.bul(dizin, font).is_none() {
                    font_ekle(harita, font, s.bas, &s.id, &k.id);
                }
            }
            Icerik::Betik { ad, ayar } if ad.starts_with("mac_") => {
                if let Some(font) = ayar.get("font").and_then(|x| x.as_str()).filter(|s| !s.is_empty()) && !mac_font_var(dizin, ayar, font) {
                    font_ekle(harita, font, s.bas, &s.id, &k.id);
                }
            }
            Icerik::Grup { katmanlar } => fontlari_tara(p, dizin, katmanlar, s, harita),
            _ => {}
        }
    }
}

/// Eksik fontlar: yazı katmanlarında ve mac motoru ayarlarında. Yerleşik adlar (`kalin`, `ince`...) atlanır.
/// Dönen: (ilk an, ilk sahne, ilk katman, Türkçe mesaj), font adına göre sıralı.
fn eksik_fontlar(p: &Proje, dizin: &Path) -> Vec<(f64, Option<String>, Option<String>, String)> {
    let mut harita: BTreeMap<String, (usize, f64, Option<String>, Option<String>)> = BTreeMap::new();
    for s in &p.sahneler {
        fontlari_tara(p, dizin, &s.katmanlar, s, &mut harita);
    }
    harita
        .into_iter()
        .map(|(ad, (n, t, sahne, katman))| {
            let ilk = katman.clone().unwrap_or_else(|| "?".into());
            let yer = if n > 1 { format!("{ilk} ve {n} yazı katmanı") } else { format!("{ilk} yazı katmanı") };
            let mesaj = format!("font yok: {ad} ({yer}). Varsayılan fonta düşülüyor, video yanlış görünür.");
            (t, sahne, katman, mesaj)
        })
        .collect()
}

/// `raven kare` ve `raven aktar` için eksik font uyarıları (her font için tek satır).
pub fn font_uyarilari(p: &Proje, dizin: &Path) -> Vec<String> {
    eksik_fontlar(p, dizin).into_iter().map(|x| x.3).collect()
}

fn zaman_cizelgesi(p: &Proje, v: &mut Vec<Sorun>) {
    let mut sirali: Vec<&Sahne> = p.sahneler.iter().collect();
    sirali.sort_by(|a, b| a.bas.total_cmp(&b.bas));
    let mut bitis = 0.0f64;
    for (i, s) in sirali.iter().enumerate() {
        let fark = s.bas - bitis;
        if fark > ESIK {
            let mesaj = if i == 0 {
                format!("İlk sahneden önce {fark:.2} sn boş ekran var")
            } else {
                format!("{bitis:.2}-{:.2} sn arasında sahne yok ({fark:.2} sn boşluk)", s.bas)
            };
            v.push(sorun(Onem::Hata, "bosluk", bitis, Some(&s.id), None, mesaj));
        } else if i > 0 && -fark > ESIK {
            v.push(sorun(Onem::Uyari, "cakisma", s.bas, Some(&s.id), None, format!("Önceki sahneyle {:.2} sn çakışıyor", -fark)));
        }
        bitis = bitis.max(s.bas + s.sure);
    }
    for s in &p.sahneler {
        if s.gecis > s.sure {
            v.push(sorun(Onem::Uyari, "gecis", s.bas, Some(&s.id), None, format!("Geçiş süresi ({:.2} sn) sahnenin süresinden ({:.2} sn) uzun", s.gecis, s.sure)));
        }
        if s.katmanlar.is_empty() {
            v.push(sorun(Onem::Uyari, "bos-sahne", s.bas, Some(&s.id), None, "Sahnenin içinde hiç katman yok".into()));
        }
    }
}

fn sabit_sifir(a: &Anim) -> bool {
    matches!(a, Anim::Sabit(v) if *v <= 0.0)
}

fn gizliler(l: &[Katman], cikti: &mut Vec<String>) {
    for k in l {
        if !k.gorunur || sabit_sifir(&k.opaklik) {
            cikti.push(k.id.clone());
        }
        if let Icerik::Grup { katmanlar } = &k.icerik {
            gizliler(katmanlar, cikti);
        }
    }
}

/// Sahne başına tek bilgi: gizli ya da tamamen saydam katmanlar.
fn gorunmezler(p: &Proje, v: &mut Vec<Sorun>) {
    for s in &p.sahneler {
        let mut ids = Vec::new();
        gizliler(&s.katmanlar, &mut ids);
        if !ids.is_empty() {
            let liste = ids.iter().take(10).cloned().collect::<Vec<_>>().join(", ");
            v.push(sorun(Onem::Bilgi, "gorunmez", s.bas, Some(&s.id), None, format!("{} katman görünmez: {liste}", ids.len())));
        }
    }
}

/// Yazı kutularını (katman kimliği, [x0, y0, x1, y1] piksel) toplar. Yazı kutusu, yerleşimi ve
/// ölçeği tahmini: genişlik = en uzun satırın karakter sayısı * boyut * 0.55, yükseklik = satır * boyut * 1.2.
/// Kameranın dönüşümü hesaba katılmaz, ana öteleme (grup x, y) eklenir.
fn yazi_kutulari(l: &[Katman], suren: f64, ox: f64, oy: f64, cikti: &mut Vec<(String, [f64; 4])>) {
    for k in l {
        if !k.gorunur {
            continue;
        }
        let (ax, ay) = if k.ekran { (0.0, 0.0) } else { (ox, oy) };
        let (x, y) = (ax + k.x.deger(suren), ay + k.y.deger(suren));
        match &k.icerik {
            Icerik::Yazi { metin, boyut, hiza, .. } => {
                let en_uzun = metin.lines().map(|s| s.chars().count()).max().unwrap_or(0) as f64;
                let satir = metin.lines().count().max(1) as f64;
                let genislik = en_uzun * f64::from(*boyut) * 0.55 * k.olcek_x.deger(suren);
                let yukseklik = satir * f64::from(*boyut) * 1.2 * k.olcek_y.deger(suren);
                let sol = match hiza {
                    Hiza::Sol => x,
                    Hiza::Orta => x - genislik / 2.0,
                    Hiza::Sag => x - genislik,
                };
                cikti.push((k.id.clone(), [sol, y, sol + genislik, y + yukseklik]));
            }
            Icerik::Grup { katmanlar } => yazi_kutulari(katmanlar, suren, x, y, cikti),
            _ => {}
        }
    }
}

/// Kural kitabından ölçülebilen maddeler: aynalama yok (forma yazısı ters çıkar), tek pozlu uzun sahne yok.
fn kural_kitabi(p: &Proje, v: &mut Vec<Sorun>) {
    fn aynali(a: &Anim) -> bool {
        match a {
            Anim::Sabit(d) => *d < -0.001,
            Anim::Anahtarlar(l) => l.iter().any(|k| k.d < -0.001),
        }
    }
    fn kaynak_karakter(k: &Katman) -> bool {
        match &k.icerik {
            Icerik::Resim { kaynak, .. } | Icerik::Video { kaynak, .. } | Icerik::Panorama { kaynak, .. } | Icerik::Su { kaynak, .. } | Icerik::Buhar { kaynak, .. } => kaynak_s_mi(kaynak),
            Icerik::Dizi { kareler, .. } => kareler.iter().any(|s| kaynak_s_mi(s)),
            Icerik::IkiPoz { a, b } => kaynak_s_mi(a) || kaynak_s_mi(b),
            Icerik::Agiz { kapali, acik, .. } => kaynak_s_mi(kapali) || kaynak_s_mi(acik),
            _ => false,
        }
    }
    fn tara(l: &[Katman], s: &Sahne, v: &mut Vec<Sorun>) {
        for k in l {
            let cizim = matches!(k.icerik, Icerik::Resim { .. } | Icerik::Dizi { .. } | Icerik::IkiPoz { .. } | Icerik::Video { .. } | Icerik::Agiz { .. });
            let negatif = aynali(&k.olcek_x) || aynali(&k.olcek_y);
            let koy_ayna = k.koy.as_ref().is_some_and(|b| b.ayna);
            if koy_ayna || (negatif && (k.koy.is_some() || kaynak_karakter(k))) {
                v.push(sorun(Onem::Uyari, "aynalama", s.bas, Some(&s.id), Some(&k.id), AYNA_UYARI.into()));
            } else if cizim && negatif {
                v.push(sorun(Onem::Uyari, "aynalama", s.bas, Some(&s.id), Some(&k.id), "Çizim aynalanmış (negatif ölçek): formadaki yazı ve arma ters çıkar. Ters yönü ayrıca çizdir.".into()));
            }
            if let Icerik::Dizi { kareler, .. } = &k.icerik
                && kareler.len() < 2
                && s.sure > 1.0
            {
                v.push(sorun(Onem::Uyari, "tek-poz", s.bas, Some(&s.id), Some(&k.id), format!("Kare dizisinde tek kare var ve sahne {:.1} sn: 1 sn'den uzun tek pozlu sahne olmaz.", s.sure)));
            }
            if let Icerik::Grup { katmanlar } = &k.icerik {
                tara(katmanlar, s, v);
            }
        }
    }
    for s in &p.sahneler {
        tara(&s.katmanlar, s, v);
    }
}

/// Maç motoru verisinden ölçülebilen Kural kitabı maddeleri (§5): yayın kamerası uzak olmasın (odak >= 5400),
/// vuruştan ağa en az 0,6 sn, aynı X çizgisinde koşan iki oyuncu arası en az 2,5 m.
fn mac_kurallari(p: &Proje, v: &mut Vec<Sorun>) {
    fn say(x: &serde_json::Value) -> Option<f64> {
        x.as_f64()
    }
    fn ayna_true_var(v: &serde_json::Value) -> bool {
        match v {
            serde_json::Value::Object(o) => o.iter().any(|(k, x)| ((k == "ayna" || k == "hazir_ayna") && *x == serde_json::Value::Bool(true)) || ayna_true_var(x)),
            serde_json::Value::Array(a) => a.iter().any(ayna_true_var),
            _ => false,
        }
    }
    fn yatay_hareket(yol: &[serde_json::Value]) -> bool {
        let xs: Vec<f64> = yol.iter().filter_map(|a| a.as_array().and_then(|l| l.get(1)).and_then(|x| x.as_f64())).collect();
        xs.windows(2).any(|w| (w[1] - w[0]).abs() > 0.05)
    }
    fn mac_aynali(ad: &str, ayar: &serde_json::Value) -> bool {
        if ayna_true_var(ayar) {
            return true;
        }
        match ad {
            "mac_saha" => {
                if let Some(liste) = ayar.get("oyuncular").and_then(|x| x.as_array()) {
                    for o in liste {
                        let aynasiz = o.get("aynasiz").and_then(|x| x.as_bool()).unwrap_or(false);
                        let ters = o.get("ters").and_then(|x| x.as_str()).is_some_and(|s| !s.is_empty());
                        if !aynasiz && !ters && o.get("yol").and_then(|x| x.as_array()).is_some_and(|y| yatay_hareket(y)) {
                            return true;
                        }
                    }
                }
                false
            }
            "mac_kale" => {
                if let Some(v) = ayar.get("vurucu") {
                    let aynasiz = v.get("aynasiz").and_then(|x| x.as_bool()).unwrap_or(false);
                    if !aynasiz && let (Some(x), Some(x0)) = (v.get("x").and_then(say), v.get("x0").and_then(say)) && x < x0 {
                        return true;
                    }
                }
                if let Some(k) = ayar.get("kaleci") {
                    let aynasiz = k.get("aynasiz").and_then(|x| x.as_bool()).unwrap_or(false);
                    let yon = k.get("yon").and_then(say).unwrap_or(0.0);
                    if !aynasiz && yon < 0.0 {
                        return true;
                    }
                }
                false
            }
            _ => false,
        }
    }
    /// [[t, x, y], ...] yolunda t anındaki (x, y), doğrusal ara değerle.
    fn yol_noktasi(yol: &[serde_json::Value], t: f64) -> Option<(f64, f64)> {
        let n: Vec<(f64, f64, f64)> = yol.iter().filter_map(|a| Some((say(a.get(0)?)?, say(a.get(1)?)?, say(a.get(2)?)?))).collect();
        let (ilk, son) = (n.first()?, n.last()?);
        if t < ilk.0 || t > son.0 {
            return None; // yolu olmayan anda oyuncu o noktada değil
        }
        for w in n.windows(2) {
            if t >= w[0].0 && t <= w[1].0 {
                let u = if w[1].0 > w[0].0 { (t - w[0].0) / (w[1].0 - w[0].0) } else { 0.0 };
                return Some((w[0].1 + (w[1].1 - w[0].1) * u, w[0].2 + (w[1].2 - w[0].2) * u));
            }
        }
        None
    }
    fn tara(l: &[Katman], s: &Sahne, v: &mut Vec<Sorun>) {
        for k in l {
            if let Icerik::Betik { ad, ayar } = &k.icerik {
                if ad.starts_with("mac_") && mac_aynali(ad, ayar) {
                    v.push(sorun(Onem::Uyari, "aynalama", s.bas, Some(&s.id), Some(&k.id), AYNA_UYARI.into()));
                }
                if ad == "mac_saha" {
                    if let Some(kam) = ayar.get("kam").and_then(|a| a.as_array()) {
                        let en_az = kam.iter().filter_map(|a| say(a.get(1)?)).fold(f64::MAX, f64::min);
                        if en_az < 5400.0 {
                            v.push(sorun(Onem::Uyari, "mac-kamera-uzak", s.bas, Some(&s.id), Some(&k.id), format!("Yayın kamerası odağı {en_az:.0}; 5400'ün altına inmez (kamera uzak, oyuncular küçük kalır).")));
                        }
                    }
                    if let Some(oy) = ayar.get("oyuncular").and_then(|a| a.as_array()) {
                        let yollar: Vec<(String, &Vec<serde_json::Value>)> = oy.iter().filter_map(|o| Some((o.get("ad").and_then(|a| a.as_str()).or(o.get("kim").and_then(|a| a.as_str())).unwrap_or("?").to_string(), o.get("yol")?.as_array()?))).collect();
                        let mut bildirildi = std::collections::HashSet::new();
                        'cift: for i in 0..yollar.len() {
                            for j in (i + 1)..yollar.len() {
                                let mut t = 0.0;
                                while t < s.sure {
                                    if let (Some(a), Some(b)) = (yol_noktasi(yollar[i].1, t), yol_noktasi(yollar[j].1, t)) {
                                        if (a.0 - b.0).abs() < 0.5 && (a.1 - b.1).abs() < 2.5 && bildirildi.insert((i, j)) {
                                            v.push(sorun(Onem::Uyari, "mac-oyuncu-yakin", s.bas + t, Some(&s.id), Some(&k.id), format!("{} ve {} aynı X çizgisinde {:.1} m arayla (koşarken en az 2,5 m olmalı; kasıtlı düello ya da temas sahnesiyse sorun değil).", yollar[i].0, yollar[j].0, (a.1 - b.1).abs())));
                                            continue 'cift;
                                        }
                                    }
                                    t += 0.1;
                                }
                            }
                        }
                    }
                }
                if ad == "mac_kale" {
                    if let (Some(vur), Some(gol)) = (ayar.get("vur").and_then(say), ayar.get("gol").and_then(say)) {
                        if gol - vur < 0.6 {
                            v.push(sorun(Onem::Uyari, "mac-vurus-ag", s.bas + vur, Some(&s.id), Some(&k.id), format!("Vuruştan ağa {:.2} sn; en az 0,6 sn olmalı.", gol - vur)));
                        }
                    }
                }
            }
            if let Icerik::Grup { katmanlar } = &k.icerik {
                tara(katmanlar, s, v);
            }
        }
    }
    for s in &p.sahneler {
        tara(&s.katmanlar, s, v);
    }
}

/// Güvenli alan dışına taşan yazılar. Her sahnenin ortasında denetlenir.
fn yazilar(p: &Proje, v: &mut Vec<Sorun>) {
    let (w, h) = (f64::from(p.genislik), f64::from(p.yukseklik));
    let (x0, y0, x1, y1) = (0.04 * w, 0.04 * h, 0.96 * w, 0.96 * h);
    for s in &p.sahneler {
        let orta = s.sure * 0.5;
        let mut kutular = Vec::new();
        yazi_kutulari(&s.katmanlar, orta + s.kayma, 0.0, 0.0, &mut kutular);
        for (id, [a, b, c, d]) in kutular {
            if a < x0 || b < y0 || c > x1 || d > y1 {
                let mesaj = format!("Yazı güvenli alanın dışına taşıyor (kutu {a:.0},{b:.0}-{c:.0},{d:.0} px, güvenli alan {x0:.0},{y0:.0}-{x1:.0},{y1:.0} px)");
                v.push(sorun(Onem::Uyari, "yazi-tasma", s.bas + orta, Some(&s.id), Some(&id), mesaj));
            }
        }
    }
}

fn sesler(p: &Proje, dizin: &Path, v: &mut Vec<Sorun>) {
    let toplam: usize = p.ses.iter().map(|i| i.klipler.len()).sum();
    if toplam == 0 {
        v.push(sorun(Onem::Bilgi, "ses-yok", 0.0, None, None, "Projede ses yok".into()));
        return;
    }
    // Her dosyanın süresi bir kez okunur (raven_ses::sure ffprobe çalıştırır).
    let mut sureler: HashMap<PathBuf, Option<f64>> = HashMap::new();
    for k in p.ses.iter().flat_map(|i| i.klipler.iter()) {
        let Some(yol) = p.bul(dizin, &k.kaynak) else { continue };
        let Some(len) = *sureler.entry(yol.clone()).or_insert_with(|| raven_ses::sure(&yol).ok()) else { continue };
        let kalan = len - k.ofset;
        if !k.dongu && k.sure > kalan + ESIK {
            let mesaj = format!("'{}' klibi {:.2} sn, dosyanın kalanı {kalan:.2} sn; klip sonunda ses kesilir", k.kaynak, k.sure);
            v.push(sorun(Onem::Uyari, "ses-kisa", k.bas, None, None, mesaj));
        }
    }
    // Duyulabilir klipler: sessiz izde değil, sesi 0'dan büyük olan.
    let mut aralik: Vec<(f64, f64)> = p
        .ses
        .iter()
        .filter(|i| !i.sessiz)
        .flat_map(|i| i.klipler.iter())
        .filter(|k| k.seviye > 0.0 && k.sure > 0.0)
        .map(|k| (k.bas, k.bas + k.sure))
        .collect();
    aralik.sort_by(|a, b| a.0.total_cmp(&b.0));
    let son = p.sure();
    let mut ucu = 0.0f64;
    for (bas, bit) in aralik.into_iter().chain(std::iter::once((son, son))) {
        if bas - ucu > 3.0 {
            let mesaj = format!("{ucu:.1}-{bas:.1} sn arasında duyulabilir ses yok ({:.1} sn)", bas - ucu);
            v.push(sorun(Onem::Uyari, "ses-bosluk", ucu, None, None, mesaj));
        }
        ucu = ucu.max(bit);
    }
}

fn gecerli(k: &Kucuk) -> bool {
    k.w > 0 && k.h > 0 && k.rgba.len() == k.w as usize * k.h as usize * 4
}

/// Ortalama parlaklık, 0..255 (Rec. 709 katsayılarıyla).
fn parlaklik(k: &Kucuk) -> f64 {
    let n = (k.w * k.h) as f64;
    k.rgba.chunks_exact(4).map(|c| 0.2126 * f64::from(c[0]) + 0.7152 * f64::from(c[1]) + 0.0722 * f64::from(c[2])).sum::<f64>() / n
}

/// Magenta (r>235, g<25, b>235) piksellerin oranı.
fn magenta_payi(k: &Kucuk) -> f64 {
    let n = (k.w * k.h) as f64;
    let adet = k.rgba.chunks_exact(4).filter(|c| c[0] > 235 && c[1] < 25 && c[2] > 235).count();
    adet as f64 / n
}

/// İki karenin RGB kanallarındaki ortalama mutlak fark (0..255). Boyutlar farklıysa None.
fn ortalama_fark(a: &Kucuk, b: &Kucuk) -> Option<f64> {
    if (a.w, a.h) != (b.w, b.h) {
        return None;
    }
    let toplam: u64 = a.rgba.chunks_exact(4).zip(b.rgba.chunks_exact(4)).map(|(x, y)| (0..3).map(|i| u64::from(x[i].abs_diff(y[i]))).sum::<u64>()).sum();
    Some(toplam as f64 / ((a.w * a.h) as f64 * 3.0))
}

const KARE_ADIM: f64 = 0.25;
const KADRAJ_PAY: f64 = 0.06;
const KADRAJ_PAY_KALE: f64 = 0.12;
const KALE_SUR: f64 = 0.4;
const ALTYAZI_Y: f64 = 1530.0;
const HAVADA_PAY: f64 = 12.0;
const USTUSTE_ORAN: f64 = 0.25;
const USTUSTE_SUR: f64 = 0.3;

#[derive(Clone)]
struct KatmanKayit {
    id: String,
    ad: String,
    koy: Option<KoyBilgi>,
    kaynaklar: Vec<String>,
    betik: bool,
    betik_ad: String,
    betik_klasor: String,
    mac_vurucu: Vec<String>,
    mac_kaleci: Vec<String>,
    opaklik: Anim,
}

#[derive(Clone)]
struct GorunenResim {
    kaynak: String,
    ikinci: Option<String>,
    mat: Mat,
    boyut: [f32; 2],
}

struct Karakter {
    mat: Mat,
    boyut: [f32; 2],
    kutu: [f32; 4],
    anahtar: String,
    ad: String,
    katman: Option<String>,
    koy: Option<KoyBilgi>,
    kart: Option<PozKarti>,
    betik: bool,
    betik_ad: String,
    mac_hedef: Option<&'static str>,
}

struct Tespit {
    key: String,
    onem: Onem,
    tur: &'static str,
    katman: Option<String>,
    mesaj: String,
    olcu: f64,
    en_az_sure: f64,
}

struct Acilis {
    bas: f64,
    son: f64,
    sayi: usize,
    onem: Onem,
    tur: &'static str,
    sahne: String,
    katman: Option<String>,
    mesaj: String,
    olcu: f64,
    en_az_sure: f64,
}

fn dosya_adi(s: &str) -> &str {
    s.rsplit(['/', '\\']).next().unwrap_or(s)
}

fn kaynak_esit(a: &str, b: &str) -> bool {
    a == b || dosya_adi(a).eq_ignore_ascii_case(dosya_adi(b))
}

/// Karakter çizimi mi: `s_<ad>_<poz>`. Skor şeritleri de `s_` ile başlıyor (`s_00_10`, `s_ms`, `s_901`): onlar karakter değil.
fn kaynak_s_mi(kaynak: &str) -> bool {
    let ad = dosya_adi(kaynak).to_ascii_lowercase();
    let Some(govde) = ad.strip_prefix("s_") else { return false };
    let ilk = govde.split(['_', '.']).next().unwrap_or("");
    !(ilk.is_empty() || ilk.chars().all(|c| c.is_ascii_digit()) || ilk == "ms")
}

fn kaynak_top_mu(kaynak: &str) -> bool {
    dosya_adi(kaynak).to_ascii_lowercase().contains("top")
}

fn katman_top_mu(l: &KatmanKayit) -> bool {
    l.id.to_ascii_lowercase().contains("top") || l.ad.to_ascii_lowercase().contains("top")
}

fn dosya_stem(s: &str) -> String {
    let ad = dosya_adi(s).to_ascii_lowercase();
    ad.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or(ad)
}

/// Maç motoru poz adının bu çizim dosyasına ait olup olmadığı (`d_lukV*`, `lukaku_kosA`, ...).
fn poz_esles(desen: &str, kaynak: &str) -> bool {
    let d = desen.trim().to_ascii_lowercase();
    let joker = d.ends_with('*');
    let govde = d.trim_end_matches('*').trim_start_matches("s_").trim_start_matches("d_");
    let mut stem = dosya_stem(kaynak);
    if let Some(x) = stem.strip_prefix("s_") {
        stem = x.to_string();
    }
    if let Some(x) = stem.strip_prefix("d_") {
        stem = x.to_string();
    }
    if govde.is_empty() {
        return false;
    }
    if joker { stem == govde || stem.starts_with(&format!("{govde}_")) } else { stem == govde }
}

fn poz_listesi(v: &serde_json::Value, cikti: &mut Vec<String>) {
    if let Some(s) = v.as_str() {
        if !s.is_empty() {
            cikti.push(s.to_string());
        }
    } else if let Some(a) = v.as_array() {
        for x in a {
            if let Some(s) = x.as_str() {
                cikti.push(s.to_string());
            }
        }
    }
}

fn mac_pozlari(ayar: &serde_json::Value, vurucu: &mut Vec<String>, kaleci: &mut Vec<String>) {
    if let Some(v) = ayar.get("vurucu") {
        poz_listesi(v.get("poz").unwrap_or(&serde_json::Value::Null), vurucu);
        if let Some(k) = v.get("kos") {
            poz_listesi(k, vurucu);
        }
    }
    if let Some(v) = ayar.get("vurucu_sonra") {
        poz_listesi(v.get("poz").unwrap_or(&serde_json::Value::Null), vurucu);
    }
    if let Some(v) = ayar.get("kaleci") {
        if v.is_string() {
            poz_listesi(v, kaleci);
        } else {
            for alan in ["hazir", "atla", "yerde"] {
                poz_listesi(v.get(alan).unwrap_or(&serde_json::Value::Null), kaleci);
            }
        }
    }
}

fn mac_hedef_bul(l: &KatmanKayit, kaynak: &str) -> Option<&'static str> {
    if l.betik_ad != "mac_kale" {
        return None;
    }
    if l.mac_kaleci.iter().any(|p| poz_esles(p, kaynak)) {
        return Some("kaleci");
    }
    if l.mac_vurucu.iter().any(|p| poz_esles(p, kaynak)) {
        return Some("vurucu");
    }
    None
}

/// Katman ağacını çizim sırasına göre düzleştirir. Görünmeyen katmanlar atlanır.
fn katman_kaydet(l: &[Katman], cikti: &mut Vec<KatmanKayit>) {
    katman_kaydet_miras(l, cikti, None);
}

/// `grup` içindeki çok pozlu `koy` katmanlarının bilgisi çocuklara geçer (havada ve çizgi denetimi için).
fn katman_kaydet_miras(l: &[Katman], cikti: &mut Vec<KatmanKayit>, miras: Option<&KoyBilgi>) {
    for k in l {
        if !k.gorunur {
            continue;
        }
        if let Icerik::Grup { katmanlar } = &k.icerik {
            let yeni = k.koy.as_ref().or(miras);
            katman_kaydet_miras(katmanlar, cikti, yeni);
            continue;
        }
        let mut kaynaklar = Vec::new();
        let mut betik = false;
        let mut betik_ad = String::new();
        let mut klasor = String::new();
        let mut mac_vurucu = Vec::new();
        let mut mac_kaleci = Vec::new();
        match &k.icerik {
            Icerik::Resim { kaynak, .. } | Icerik::Panorama { kaynak, .. } => kaynaklar.push(kaynak.clone()),
            Icerik::IkiPoz { a, b } => {
                kaynaklar.push(a.clone());
                kaynaklar.push(b.clone());
            }
            Icerik::Dizi { kareler, .. } => kaynaklar.extend(kareler.iter().cloned()),
            Icerik::Agiz { kapali, acik, .. } => {
                kaynaklar.push(kapali.clone());
                kaynaklar.push(acik.clone());
            }
            Icerik::Kus { kaynak, .. } => {
                for i in 0..4 {
                    kaynaklar.push(format!("{kaynak}{i}.png"));
                }
            }
            Icerik::Betik { ad, ayar } => {
                betik = true;
                betik_ad = ad.clone();
                klasor = ayar.get("klasor").and_then(|v| v.as_str()).unwrap_or("").replace('\\', "/").to_lowercase();
                if ad == "mac_kale" {
                    mac_pozlari(ayar, &mut mac_vurucu, &mut mac_kaleci);
                }
            }
            _ => {}
        }
        if let Some(koy) = &k.koy {
            kaynaklar.extend(koy.pozlar.iter().cloned());
        }
        let koy_bilgi = k.koy.clone().or_else(|| miras.cloned());
        if kaynaklar.is_empty() && !betik && koy_bilgi.is_none() {
            continue;
        }
        cikti.push(KatmanKayit {
            id: k.id.clone(),
            ad: k.ad.clone(),
            koy: koy_bilgi,
            kaynaklar,
            betik,
            betik_ad,
            betik_klasor: klasor,
            mac_vurucu,
            mac_kaleci,
            opaklik: k.opaklik.clone(),
        });
    }
}

fn resimleri_topla(cizimler: &[Cizim], opaklik: f32, cikti: &mut Vec<GorunenResim>) {
    for c in cizimler {
        match c {
            Cizim::Grup { icerik, opaklik: gop, .. } => {
                let op = opaklik * *gop;
                if op > 0.001 {
                    resimleri_topla(icerik, op, cikti);
                }
            }
            Cizim::Resim { kaynak, mat, boyut, opaklik: rop, ikinci, .. } => {
                if opaklik * *rop > 0.001 {
                    cikti.push(GorunenResim {
                        kaynak: kaynak.clone(),
                        ikinci: ikinci.as_ref().map(|(k, _)| k.clone()),
                        mat: *mat,
                        boyut: *boyut,
                    });
                }
            }
            _ => {}
        }
    }
}

/// O karede görünür bir altyazı yazısı var mı: altyazı bölgesinde (y >= 1530), opaklığı sıfırdan büyük Yazi çizimi.
fn altyazi_var_mi(cizimler: &[Cizim], opaklik: f32) -> bool {
    for c in cizimler {
        match c {
            Cizim::Grup { icerik, opaklik: gop, .. } => {
                let op = opaklik * *gop;
                if op > 0.001 && altyazi_var_mi(icerik, op) {
                    return true;
                }
            }
            Cizim::Yazi { mat, opaklik: yop, .. } => {
                if opaklik * *yop > 0.001 && f64::from(mat.nokta(0.0, 0.0).1) >= ALTYAZI_Y - 0.5 {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn eslestir<'a>(kayitlar: &'a [KatmanKayit], kullanildi: &mut [bool], r: &GorunenResim, suren: f64) -> Option<&'a KatmanKayit> {
    let uyar = |l: &KatmanKayit| l.kaynaklar.iter().any(|k| k == &r.kaynak || r.ikinci.as_ref().is_some_and(|i| k == i) || (l.koy.is_some() && (kaynak_esit(k, &r.kaynak) || r.ikinci.as_ref().is_some_and(|i| kaynak_esit(k, i)))));
    for (i, l) in kayitlar.iter().enumerate() {
        if l.betik || kullanildi[i] || l.opaklik.deger(suren) <= 0.001 {
            continue;
        }
        if uyar(l) {
            kullanildi[i] = true;
            return Some(l);
        }
    }
    let kaynak = r.kaynak.to_lowercase().replace('\\', "/");
    let mut aday: Option<&KatmanKayit> = None;
    for l in kayitlar.iter().filter(|l| l.betik) {
        if !l.betik_klasor.is_empty() && kaynak.contains(&l.betik_klasor) {
            return Some(l);
        }
        if aday.is_none() {
            aday = Some(l);
        }
    }
    aday
}

fn alan_kutu(mat: Mat, x0: f32, y0: f32, x1: f32, y1: f32) -> [f32; 4] {
    let p = [mat.nokta(x0, y0), mat.nokta(x1, y0), mat.nokta(x0, y1), mat.nokta(x1, y1)];
    let (mut ax0, mut ay0, mut ax1, mut ay1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (x, y) in p {
        ax0 = ax0.min(x);
        ay0 = ay0.min(y);
        ax1 = ax1.max(x);
        ay1 = ay1.max(y);
    }
    [ax0, ay0, ax1, ay1]
}

fn dikdortgen_kutu(mat: Mat, boyut: [f32; 2]) -> [f32; 4] {
    alan_kutu(mat, 0.0, 0.0, boyut[0], boyut[1])
}

fn karakter_kutusu(r: &GorunenResim, kart: Option<&PozKarti>) -> [f32; 4] {
    let Some(k) = kart else {
        return dikdortgen_kutu(r.mat, r.boyut);
    };
    let (nw, nh) = (k.boyut[0] as f32, k.boyut[1] as f32);
    if nw <= 0.0 || nh <= 0.0 {
        return dikdortgen_kutu(r.mat, r.boyut);
    }
    let sx = r.boyut[0] / nw;
    let sy = r.boyut[1] / nh;
    alan_kutu(r.mat, k.kutu[0] as f32 * sx, k.kutu[1] as f32 * sy, k.kutu[2] as f32 * sx, k.kutu[3] as f32 * sy)
}

fn ortusme_orani(a: [f32; 4], b: [f32; 4]) -> f32 {
    let (x0, y0) = (a[0].max(b[0]), a[1].max(b[1]));
    let (x1, y1) = (a[2].min(b[2]), a[3].min(b[3]));
    if x1 <= x0 || y1 <= y0 {
        return 0.0;
    }
    let kesisim = (x1 - x0) * (y1 - y0);
    let alan = |k: [f32; 4]| ((k[2] - k[0]).max(0.0) * (k[3] - k[1]).max(0.0)).max(0.0);
    let kucuk = alan(a).min(alan(b));
    if kucuk <= 0.0 { 0.0 } else { kesisim / kucuk }
}

fn kart_al(cache: &mut HashMap<String, Option<PozKarti>>, p: &Proje, dizin: &Path, kaynak: &str) -> Option<PozKarti> {
    if !cache.contains_key(kaynak) {
        let v = p.bul(dizin, kaynak).and_then(|y| poz::oku(&y).ok());
        cache.insert(kaynak.to_string(), v);
    }
    cache.get(kaynak).and_then(|x| x.clone())
}

fn zemin_yolu(p: &Proje, dizin: &Path, zemin: &str) -> PathBuf {
    if let Some(y) = p.bul(dizin, zemin) {
        return y;
    }
    let y = Path::new(zemin);
    if y.is_absolute() { y.to_path_buf() } else { dizin.join(y) }
}

fn resim_boyutu(cache: &mut HashMap<PathBuf, Option<(f32, f32)>>, yol: &Path) -> Option<(f32, f32)> {
    if !cache.contains_key(yol) {
        let v = image::image_dimensions(yol).ok().map(|(w, h)| (w as f32, h as f32));
        cache.insert(yol.to_path_buf(), v);
    }
    cache.get(yol).copied().flatten()
}

fn tespit(key: String, onem: Onem, tur: &'static str, katman: Option<String>, mesaj: String, olcu: f64) -> Tespit {
    Tespit { key, onem, tur, katman, mesaj, olcu, en_az_sure: 0.0 }
}

fn acilis_bitir(v: &mut Vec<Sorun>, a: Acilis) {
    let sure = a.son - a.bas + KARE_ADIM;
    if a.tur == "ust-uste" && sure + 1e-9 < USTUSTE_SUR {
        return;
    }
    if a.tur != "ust-uste" && a.en_az_sure > 0.0 && sure + 1e-9 <= a.en_az_sure {
        return;
    }
    let mesaj = if a.sayi > 1 {
        format!("{:.2}-{:.2} sn: {}", a.bas, a.son, a.mesaj)
    } else {
        a.mesaj
    };
    v.push(Sorun { onem: a.onem, tur: a.tur.into(), t: a.bas, sahne: Some(a.sahne), katman: a.katman, mesaj });
}

fn aktif_guncelle(v: &mut Vec<Sorun>, aktif: &mut HashMap<String, Acilis>, t: f64, tespitler: Vec<Tespit>, sahne: &str) {
    let mut simdi: HashMap<String, Tespit> = HashMap::new();
    for x in tespitler {
        let gir = match simdi.get(&x.key) {
            Some(eski) => x.olcu > eski.olcu,
            None => true,
        };
        if gir {
            simdi.insert(x.key.clone(), x);
        }
    }
    let eskiler: Vec<String> = aktif.keys().filter(|k| !simdi.contains_key(*k)).cloned().collect();
    for k in eskiler {
        if let Some(a) = aktif.remove(&k) {
            acilis_bitir(v, a);
        }
    }
    for (key, x) in simdi {
        match aktif.get_mut(&key) {
            Some(a) => {
                a.son = t;
                a.sayi += 1;
                if x.olcu > a.olcu {
                    a.olcu = x.olcu;
                    a.mesaj = x.mesaj;
                }
            }
            None => {
                aktif.insert(key, Acilis { bas: t, son: t, sayi: 1, onem: x.onem, tur: x.tur, sahne: sahne.to_string(), katman: x.katman, mesaj: x.mesaj, olcu: x.olcu, en_az_sure: x.en_az_sure });
            }
        }
    }
}

/// `raven denetle <proje> --yerlesim`: sahneleri saniyede 4 kare örnekleyip çizim listesinden kadraj dışı,
/// altyazı çakışması, havada, üst üste, çift top ve kesik çizim sorunlarını çıkarır. Ekran kartı gerekmez.
pub fn yerlesim(p: &Proje, dizin: &Path, betik: &mut dyn BetikCalistir) -> Vec<Sorun> {
    let mut v = Vec::new();
    let mut tek = p.clone();
    tek.ses.clear();
    tek.perde = Anim::Sabit(0.0);
    let mut pozlar: HashMap<String, Option<PozKarti>> = HashMap::new();
    let mut boyutlar: HashMap<PathBuf, Option<(f32, f32)>> = HashMap::new();
    for (i, s) in p.sahneler.iter().enumerate() {
        let mut kopya = s.clone();
        kopya.gecis = 0.0;
        devam_eden_altyazilari_gizle(p, i, &mut kopya);
        tek.sahneler = vec![kopya.clone()];
        let mut kayitlar = Vec::new();
        katman_kaydet(&kopya.katmanlar, &mut kayitlar);
        let mut aktif: HashMap<String, Acilis> = HashMap::new();
        let mut harita_eksik: Option<String> = None;
        let adet = (s.sure / KARE_ADIM).ceil() as i64;
        for k in 0..adet.max(0) {
            let yerel = k as f64 * KARE_ADIM;
            if yerel >= s.sure - 1e-9 {
                break;
            }
            let t = s.bas + yerel;
            let suren = yerel + s.kayma;
            let kare = degerlendir(&tek, t, betik);
            let mut resimler = Vec::new();
            resimleri_topla(&kare.cizimler, 1.0, &mut resimler);
            let altyazi_var = altyazi_var_mi(&kare.cizimler, 1.0);
            let tespitler = kare_denetle(p, dizin, &kayitlar, suren, &resimler, altyazi_var, &mut pozlar, &mut boyutlar, &mut harita_eksik);
            aktif_guncelle(&mut v, &mut aktif, t, tespitler, &s.id);
        }
        for (_, a) in aktif {
            acilis_bitir(&mut v, a);
        }
        if let Some(zemin) = harita_eksik {
            v.push(sorun(Onem::Bilgi, "harita-yok", s.bas, Some(&s.id), None, format!("harita yok: '{zemin}' için .harita.json bulunamadı; bu sahnede havada denetimi atlandı. Zemin haritası ekle.")));
        }
    }
    sirala(&mut v);
    v
}

/// Önceki sahnede başlayıp kesme anında hâlâ görünen `as_` altyazı katmanı bu sahnede devam eden
/// altyazıdır; yeni satır sayılmaz. (Örn. son sahnesine taşan son karaoke satırı.)
fn devam_eden_altyazilari_gizle(p: &Proje, i: usize, kopya: &mut Sahne) {
    let Some(onceki) = p
        .sahneler
        .iter()
        .enumerate()
        .filter(|(j, x)| *j != i && x.bas < kopya.bas - 1e-6)
        .max_by(|a, b| a.1.bas.total_cmp(&b.1.bas))
        .map(|(_, x)| x)
    else {
        return;
    };
    if (onceki.bas + onceki.sure - kopya.bas).abs() > 0.05 {
        return;
    }
    let yerel = (kopya.bas - onceki.bas).clamp(0.0, onceki.sure);
    let devam: Vec<String> = onceki
        .katmanlar
        .iter()
        .filter(|k| k.id.starts_with("as_") && matches!(k.icerik, Icerik::Yazi { .. }) && k.gorunur && k.opaklik.deger((yerel - 1e-6).max(0.0)) > 0.001)
        .map(|k| k.id.clone())
        .collect();
    if devam.is_empty() {
        return;
    }
    for k in &mut kopya.katmanlar {
        if devam.contains(&k.id) && matches!(k.icerik, Icerik::Yazi { .. }) {
            k.gorunur = false;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn kare_denetle(
    p: &Proje,
    dizin: &Path,
    kayitlar: &[KatmanKayit],
    suren: f64,
    resimler: &[GorunenResim],
    altyazi_var: bool,
    pozlar: &mut HashMap<String, Option<PozKarti>>,
    boyutlar: &mut HashMap<PathBuf, Option<(f32, f32)>>,
    harita_eksik: &mut Option<String>,
) -> Vec<Tespit> {
    let (gw, gh) = (p.genislik as f32, p.yukseklik as f32);
    let mut v = Vec::new();
    let mut kullanildi = vec![false; kayitlar.len()];
    let mut karakterler: Vec<Karakter> = Vec::new();
    let mut toplar: Vec<String> = Vec::new();
    for r in resimler {
        let kayit = eslestir(kayitlar, &mut kullanildi, r, suren);
        let mac_hedef = kayit.and_then(|l| mac_hedef_bul(l, &r.kaynak));
        let charakter = kayit.is_some_and(|l| l.koy.is_some()) || mac_hedef.is_some() || kaynak_s_mi(&r.kaynak) || r.ikinci.as_deref().is_some_and(kaynak_s_mi);
        let ad = match kayit {
            Some(l) if l.betik => format!("{}/{}", l.id, dosya_adi(&r.kaynak)),
            Some(l) => l.id.clone(),
            None => dosya_adi(&r.kaynak).to_string(),
        };
        let anahtar = match kayit {
            Some(l) if l.betik => format!("{}:{}", l.id, dosya_adi(&r.kaynak).to_ascii_lowercase()),
            Some(l) => l.id.clone(),
            None => format!("?:{}", dosya_adi(&r.kaynak).to_ascii_lowercase()),
        };
        let kart = if charakter { kart_al(pozlar, p, dizin, &r.kaynak) } else { None };
        let top_mu = kaynak_top_mu(&r.kaynak)
            || r.ikinci.as_deref().is_some_and(kaynak_top_mu)
            || kayit.is_some_and(katman_top_mu)
            || (charakter && kart.as_ref().is_some_and(|k| k.top));
        let kutu = if charakter { karakter_kutusu(r, kart.as_ref()) } else { dikdortgen_kutu(r.mat, r.boyut) };
        let gorunur = kutu[2] > 0.0 && kutu[0] < gw && kutu[3] > 0.0 && kutu[1] < gh;
        if !gorunur {
            continue;
        }
        if top_mu {
            toplar.push(ad.clone());
        }
        if charakter {
            karakterler.push(Karakter {
                mat: r.mat,
                boyut: r.boyut,
                kutu,
                anahtar,
                ad,
                katman: kayit.map(|l| l.id.clone()),
                koy: kayit.and_then(|l| l.koy.clone()),
                kart,
                betik: kayit.is_some_and(|l| l.betik),
                betik_ad: kayit.map(|l| l.betik_ad.clone()).unwrap_or_default(),
                mac_hedef,
            });
        }
    }

    for k in &karakterler {
        let [pa, pb, pc, pd, _, _] = k.mat.0;
        let aynali_mat = pa * pd - pb * pc < -1e-6;
        let koy_ayna = k.koy.as_ref().is_some_and(|b| b.ayna);
        if aynali_mat || koy_ayna {
            v.push(tespit(format!("ayna|{}", k.anahtar), Onem::Uyari, "aynalama", k.katman.clone(), AYNA_UYARI.into(), 1.0));
        }
        let [x0, y0, x1, y1] = k.kutu;
        let (bw, bh) = (x1 - x0, y1 - y0);
        let sol = (-x0).max(0.0);
        let sag = (x1 - gw).max(0.0);
        let ust = (-y0).max(0.0);
        let alt = (y1 - gh).max(0.0);
        let yatay = sol + sag;
        let dikey = ust + alt;
        let mac_kale = k.betik && k.betik_ad == "mac_kale" && k.mac_hedef.is_some();
        let pay = if mac_kale { KADRAJ_PAY_KALE } else { KADRAJ_PAY };
        let kadraj = (bw > 0.0 && yatay > (bw as f64 * pay) as f32) || (bh > 0.0 && dikey > (bh as f64 * pay) as f32);
        if kadraj && (!k.betik || mac_kale) {
            let mut parcalar = Vec::new();
            if sag > 0.0 {
                parcalar.push(format!("sağdan {sag:.0} px"));
            }
            if sol > 0.0 {
                parcalar.push(format!("soldan {sol:.0} px"));
            }
            if alt > 0.0 {
                parcalar.push(format!("alttan {alt:.0} px"));
            }
            if ust > 0.0 {
                parcalar.push(format!("üstten {ust:.0} px"));
            }
            let oneri = if let Some(koy) = &k.koy {
                if sol > 0.0 || sag > 0.0 {
                    let genis = f64::from(gw) - 48.0;
                    let genis = if genis > 1.0 { genis } else { 1.0 };
                    let yeni = (koy.yer + f64::from(sol - sag) / genis).clamp(0.0, 1.0);
                    format!("yer={yeni:.2} ya da daha küçük boy dene")
                } else {
                    "boyu küçült ya da karakteri aşağı al".to_string()
                }
            } else {
                let dx = sol - sag;
                let dy = ust - alt;
                if (sol > 0.0 || sag > 0.0) && dx.abs() >= dy.abs() {
                    format!("katmanı {:.0} px {} al", dx.abs(), if dx > 0.0 { "sağa" } else { "sola" })
                } else {
                    format!("katmanı {:.0} px {} al", dy.abs(), if dy > 0.0 { "aşağı" } else { "yukarı" })
                }
            };
            let olcu = sol.max(sag).max(ust).max(alt) as f64;
            let mut tp = tespit(format!("kadraj|{}", k.anahtar), Onem::Uyari, "kadraj-disi", k.katman.clone(), format!("kadraj dışı: {}. Öneri: {oneri}", parcalar.join(", ")), olcu);
            if mac_kale {
                tp.en_az_sure = KALE_SUR;
            }
            v.push(tp);
        }
        if altyazi_var && bh > 0.0 && !k.betik {
            let etkin_alt = y0 + bh * 0.75;
            if f64::from(etkin_alt) > ALTYAZI_Y {
                let icerde = f64::from(etkin_alt) - ALTYAZI_Y;
                let oneri = format!("karakteri {} px yukarı al ya da boyu küçült", icerde.ceil());
                v.push(tespit(format!("altyazi|{}", k.anahtar), Onem::Uyari, "altyazi-cakismasi", k.katman.clone(), format!("altyazı çakışması: karakterin alt %25'i hariç kısmı altyazı bölgesine giriyor ({icerde:.0} px). Öneri: {oneri}."), icerde));
            }
        }
        if let Some(kart) = &k.kart
            && !kart.kesikler.is_empty()
        {
            let ilk = &kart.kesikler[0];
            let mesaj = format!("kesik çizim: {} ({} px, {} kesik grubu). Öneri: çizimi yeniden kes ya da sağlam pozu kullan.", ilk.yer, ilk.uzunluk, kart.kesikler.len());
            v.push(tespit(format!("kesik|{}", k.anahtar), Onem::Uyari, "kesik-cizim", k.katman.clone(), mesaj, f64::from(ilk.uzunluk)));
        }
        if let Some(koy) = &k.koy {
            havada_kontrol(p, dizin, k, koy, resimler, boyutlar, harita_eksik, &mut v);
        }
    }

    for i in 0..karakterler.len() {
        for j in (i + 1)..karakterler.len() {
            let a = &karakterler[i];
            let b = &karakterler[j];
            let mac_kale_cift = a.betik
                && b.betik
                && a.betik_ad == "mac_kale"
                && b.betik_ad == "mac_kale"
                && matches!(
                    (a.mac_hedef, b.mac_hedef),
                    (Some("vurucu"), Some("kaleci")) | (Some("kaleci"), Some("vurucu"))
                );
            if a.anahtar == b.anahtar || ((a.betik || b.betik) && !mac_kale_cift) {
                continue;
            }
            let oran = ortusme_orani(a.kutu, b.kutu);
            if oran > USTUSTE_ORAN as f32 {
                let (ka, kb) = if a.anahtar < b.anahtar { (&a.anahtar, &b.anahtar) } else { (&b.anahtar, &a.anahtar) };
                let mesaj = format!("üst üste: `{}` ve `{}` kutuları %{:.0} örtüşüyor. Öneri: birini yana al ya da boyu küçült.", a.ad, b.ad, oran * 100.0);
                v.push(tespit(format!("ust|{ka}|{kb}"), Onem::Uyari, "ust-uste", None, mesaj, f64::from(oran)));
            }
        }
    }

    if toplar.len() > 1 {
        let liste = toplar.join(", ");
        let mesaj = format!("çift top: aynı karede {} top görünüyor ({liste}). Öneri: yalnız bir top bırak.", toplar.len());
        v.push(tespit("cift-top".to_string(), Onem::Uyari, "cift-top", None, mesaj, toplar.len() as f64));
    }
    v
}

#[allow(clippy::too_many_arguments)]
fn havada_kontrol(
    p: &Proje,
    dizin: &Path,
    k: &Karakter,
    koy: &KoyBilgi,
    resimler: &[GorunenResim],
    boyutlar: &mut HashMap<PathBuf, Option<(f32, f32)>>,
    harita_eksik: &mut Option<String>,
    v: &mut Vec<Tespit>,
) {
    let zemin_yol = zemin_yolu(p, dizin, &koy.zemin);
    let h = match harita::oku(&zemin_yol) {
        Ok(Some(h)) => h,
        Ok(None) | Err(_) => {
            if harita_eksik.is_none() {
                *harita_eksik = Some(if koy.zemin.is_empty() { "arka plan".to_string() } else { koy.zemin.clone() });
            }
            return;
        }
    };
    let arka = resimler.iter().find(|r| kaynak_esit(&r.kaynak, &koy.zemin));
    let Some(arka) = arka else { return };
    let nat = resim_boyutu(boyutlar, &zemin_yol).unwrap_or((arka.boyut[0], arka.boyut[1]));
    if nat.0 <= 0.0 || nat.1 <= 0.0 {
        return;
    }
    let sx = arka.boyut[0] / nat.0;
    let sy = arka.boyut[1] / nat.1;
    let [a, b, c, d, e, f] = arka.mat.0;
    let (m00, m01, m10, m11) = (a * sx, c * sy, b * sx, d * sy);
    let det = m00 * m11 - m01 * m10;
    if det.abs() < 1e-9 {
        return;
    }
    if !h.cizgiler.is_empty() {
        let x_img = (h.ayak.x[0] + h.ayak.x[1]) * 0.5;
        let (y0, y1) = (f64::from(k.kutu[1]), f64::from(k.kutu[3]));
        let bas_alt = y0 + 0.22 * (y1 - y0);
        for (i, &cy) in h.cizgiler.iter().enumerate() {
            let (_, sy_scene) = arka.mat.nokta((x_img * f64::from(sx)) as f32, (cy * f64::from(sy)) as f32);
            let sy_scene = f64::from(sy_scene);
            if sy_scene >= y0 - 0.5 && sy_scene <= bas_alt + 0.5 {
                let mesaj = format!("arka plan çizgisi başın içinden geçiyor (y={sy_scene:.0}), derin= ya da boy= değiştir.");
                v.push(tespit(format!("cizgi|{}|{i}", k.anahtar), Onem::Uyari, "cizgi-bas", k.katman.clone(), mesaj, 1.0));
            }
        }
    }
    let (fx, fy) = if let Some(kart) = &k.kart {
        let (nw, nh) = (kart.boyut[0] as f32, kart.boyut[1] as f32);
        let lx = if nw > 0.0 { kart.ayak[0] * k.boyut[0] / nw } else { 0.0 };
        let ly = if nh > 0.0 { kart.ayak[1] * k.boyut[1] / nh } else { 0.0 };
        k.mat.nokta(lx, ly)
    } else {
        (koy.ayak[0] as f32, koy.ayak[1] as f32)
    };
    let u = (m11 * (fx - e) - m01 * (fy - f)) / det;
    let vv = (-m10 * (fx - e) + m00 * (fy - f)) / det;
    let px_x = m00.hypot(m10);
    let px_y = m01.hypot(m11);
    let (xh0, xh1) = (h.ayak.x[0].min(h.ayak.x[1]) as f32, h.ayak.x[0].max(h.ayak.x[1]) as f32);
    let (ylo, yhi) = (h.ayak.y_arka.min(h.ayak.y_on) as f32, h.ayak.y_arka.max(h.ayak.y_on) as f32);
    let dx = if u < xh0 { xh0 - u } else if u > xh1 { u - xh1 } else { 0.0 };
    let dy = if vv < ylo { ylo - vv } else if vv > yhi { vv - yhi } else { 0.0 };
    let mesafe = ((dx * px_x).powi(2) + (dy * px_y).powi(2)).sqrt();
    if mesafe > HAVADA_PAY as f32 {
        let yukseklik = (h.ayak.y_on - h.ayak.y_arka).abs().max(1e-6);
        let derin = ((vv as f64 - h.ayak.y_arka.min(h.ayak.y_on)) / yukseklik).clamp(0.0, 1.0);
        let oneri = if (dx * px_x) > (dy * px_y) {
            "karakteri yatayda ayak bandının içine al (yer değerini değiştir)".to_string()
        } else {
            format!("derin={derin:.2} dene ya da karakteri zemine indir")
        };
        v.push(tespit(format!("havada|{}", k.anahtar), Onem::Uyari, "havada", k.katman.clone(), format!("havada: ayak noktası ayak bandının {mesafe:.0} px dışında. Öneri: {oneri}."), f64::from(mesafe)));
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use anyhow::anyhow;
    use serde_json::{Value, json};
    use std::cell::Cell;

    fn sahne(id: &str, bas: f64, sure: f64, katmanlar: Value) -> Sahne {
        serde_json::from_value(json!({"id": id, "ad": id, "bas": bas, "sure": sure, "katmanlar": katmanlar})).unwrap()
    }

    fn duz(id: &str) -> Value {
        json!({"id": id, "ad": id, "icerik": {"tur": "duz", "renk": "#202020"}})
    }

    fn proje(sahneler: Vec<Sahne>) -> Proje {
        let mut p = Proje::bos("test", 320, 180, 30.0);
        p.sahneler = sahneler;
        p
    }

    /// Var olmayan bir klasör: dosya araması hep başarısız olur.
    fn yok_dizin() -> PathBuf {
        std::env::temp_dir().join("raven_yardimci_olmayan_klasor_7f3a")
    }

    fn turu(v: &[Sorun], tur: &str) -> Vec<Sorun> {
        v.iter().filter(|s| s.tur == tur).cloned().collect()
    }

    fn renkli(r: u8, g: u8, b: u8) -> Kucuk {
        Kucuk { w: 2, h: 2, rgba: [r, g, b, 255].repeat(4) }
    }

    #[test]
    fn boşluk_ve_çakışma() {
        let p = proje(vec![sahne("a", 0.0, 5.0, json!([duz("x")])), sahne("b", 6.0, 5.0, json!([duz("x")])), sahne("c", 10.0, 5.0, json!([duz("x")]))]);
        let v = hizli(&p, &yok_dizin());
        let bosluk = turu(&v, "bosluk");
        assert_eq!(bosluk.len(), 1);
        assert_eq!(bosluk[0].onem, Onem::Hata);
        assert!((bosluk[0].t - 5.0).abs() < 1e-9);
        let cakisma = turu(&v, "cakisma");
        assert_eq!(cakisma.len(), 1);
        assert_eq!(cakisma[0].onem, Onem::Uyari);
        assert_eq!(cakisma[0].sahne.as_deref(), Some("c"));
        assert_eq!(turu(&v, "ses-yok").len(), 1);
    }

    #[test]
    fn eksik_dosya_her_dosya_icin_tek_sorun() {
        let resim = json!({"id": "r", "ad": "r", "icerik": {"tur": "resim", "kaynak": "yok.png"}});
        let p = proje(vec![sahne("a", 0.0, 2.0, json!([resim])), sahne("b", 2.0, 2.0, json!([resim])), sahne("c", 4.0, 2.0, json!([resim]))]);
        let v = hizli(&p, &yok_dizin());
        let eksik = turu(&v, "eksik-dosya");
        assert_eq!(eksik.len(), 1);
        assert_eq!(eksik[0].onem, Onem::Hata);
        assert!(eksik[0].mesaj.contains("3 yerde"), "{}", eksik[0].mesaj);
    }

    #[test]
    fn eksik_font_yazi_katmanlari() {
        let d = gecici("font");
        std::fs::write(d.join("var.ttf"), b"font").unwrap();
        let yazi = |id: &str, font: &str| json!({"id": id, "ad": id, "icerik": {"tur": "yazi", "metin": "merhaba", "font": font, "boyut": 20, "renk": "#ffffff"}});
        let grup = json!({"id": "grup", "ad": "grup", "icerik": {"tur": "grup", "katmanlar": [yazi("g_ic", "yok.ttf")]}});
        let p = proje(vec![
            sahne("a", 0.0, 2.0, json!([yazi("as_1", "yok.ttf"), yazi("as_2", "kalin"), yazi("as_3", "var.ttf"), yazi("as_4", "ince"), yazi("as_5", "")])),
            sahne("b", 2.0, 2.0, json!([grup])),
        ]);
        let v = hizli(&p, &d);
        let font = turu(&v, "font-yok");
        assert_eq!(font.len(), 1, "{v:?}");
        assert_eq!(font[0].onem, Onem::Hata);
        assert_eq!(font[0].sahne.as_deref(), Some("a"));
        assert_eq!(font[0].katman.as_deref(), Some("as_1"));
        assert_eq!(font[0].mesaj, "font yok: yok.ttf (as_1 ve 2 yazı katmanı). Varsayılan fonta düşülüyor, video yanlış görünür.");
        let u = font_uyarilari(&p, &d);
        assert_eq!(u, vec![font[0].mesaj.clone()]);
    }

    #[test]
    fn mac_font_ayari_ve_klasoru() {
        let d = gecici("macfont");
        std::fs::create_dir_all(d.join("cizim")).unwrap();
        std::fs::write(d.join("cizim").join("var.ttf"), b"font").unwrap();
        let betik = |ayar: Value| json!({"id": "kale", "ad": "kale", "icerik": {"tur": "betik", "ad": "mac_kale", "ayar": ayar}});
        let p = proje(vec![sahne("a", 0.0, 1.0, json!([betik(json!({"font": "yok.ttf"})), betik(json!({"font": "kalin"})), betik(json!({"klasor": "cizim", "font": "var.ttf"}))]))]);
        let v = hizli(&p, &d);
        let font = turu(&v, "font-yok");
        assert_eq!(font.len(), 1, "{v:?}");
        assert!(font[0].mesaj.contains("font yok: yok.ttf"), "{}", font[0].mesaj);
        assert!(turu(&v, "eksik-dosya").is_empty(), "{v:?}");
    }

    #[test]
    fn mac_resim_ve_poz_eksikleri() {
        let d = gecici("macres");
        std::fs::create_dir_all(d.join("cizim")).unwrap();
        std::fs::write(d.join("cizim").join("s_oyuncu_dur.webp"), b"x").unwrap();
        let ayar = json!({
            "klasor": "cizim",
            "kale_resim": "yok.jpg",
            "vurucu": {"poz": "oyuncu_dur", "kos": ["oyuncu_kosA"]}
        });
        let kale = json!({"id": "kale", "ad": "kale", "icerik": {"tur": "betik", "ad": "mac_kale", "ayar": ayar}});
        let p = proje(vec![sahne("a", 0.0, 1.0, json!([kale]))]);
        let v = hizli(&p, &d);
        let eksik = turu(&v, "eksik-dosya");
        assert_eq!(eksik.len(), 2, "{v:?}");
        assert!(eksik.iter().any(|s| s.mesaj.contains("'yok.jpg'")), "{eksik:?}");
        assert!(eksik.iter().any(|s| s.mesaj.contains("'oyuncu_kosA'")), "{eksik:?}");
        assert!(!eksik.iter().any(|s| s.mesaj.contains("'oyuncu_dur'")), "{eksik:?}");
    }

    #[test]
    fn efekt_resmi_ve_proje_betigi_eksik() {
        let d = gecici("ek");
        std::fs::create_dir_all(d.join("betik")).unwrap();
        std::fs::write(d.join("betik").join("var_sahne.rs"), b"// sahne").unwrap();
        let efekt = |resim: &str| json!({"id": "ef", "ad": "ef", "icerik": {"tur": "efekt", "ad": "parilti", "resim": resim}});
        let betik = |ad: &str| json!({"id": ad, "ad": ad, "icerik": {"tur": "betik", "ad": ad, "ayar": {}}});
        let p = proje(vec![sahne("a", 0.0, 1.0, json!([efekt("doku.png"), efekt(""), betik("kendi_sahnem"), betik("var_sahne"), betik("mac_saha")]))]);
        let v = hizli(&p, &d);
        let eksik = turu(&v, "eksik-dosya");
        assert_eq!(eksik.len(), 2, "{v:?}");
        assert!(eksik.iter().all(|s| s.onem == Onem::Hata));
        assert!(eksik.iter().any(|s| s.mesaj.contains("'doku.png' dosyası bulunamadı")), "{eksik:?}");
        assert!(eksik.iter().any(|s| s.mesaj.contains("'betik/kendi_sahnem.rs' dosyası bulunamadı")), "{eksik:?}");
    }

    #[test]
    fn yazi_tasmasi_ve_gizli_katman() {
        let uzun = json!({"id": "y", "ad": "y", "x": 300, "y": 20, "icerik": {"tur": "yazi", "metin": "Uzun bir yazı", "boyut": 40, "renk": "#ffffff"}});
        let kisa = json!({"id": "z", "ad": "z", "x": 20, "y": 10, "icerik": {"tur": "yazi", "metin": "ok", "boyut": 10, "renk": "#ffffff"}});
        let gizli = json!({"id": "g", "ad": "g", "gorunur": false, "icerik": {"tur": "duz", "renk": "#000000"}});
        let p = proje(vec![sahne("a", 0.0, 4.0, json!([uzun, kisa, gizli]))]);
        let v = hizli(&p, &yok_dizin());
        let tasma = turu(&v, "yazi-tasma");
        assert_eq!(tasma.len(), 1);
        assert_eq!(tasma[0].katman.as_deref(), Some("y"));
        let gorunmez = turu(&v, "gorunmez");
        assert_eq!(gorunmez.len(), 1);
        assert_eq!(gorunmez[0].onem, Onem::Bilgi);
    }

    #[test]
    fn ses_bosluğu_ve_eksik_klip() {
        let mut p = proje(vec![sahne("a", 0.0, 20.0, json!([duz("x")]))]);
        p.ses.push(serde_json::from_value(json!({"ad": "Muzik", "klipler": [{"kaynak": "yok.mp3", "bas": 0, "sure": 2}]})).unwrap());
        let v = hizli(&p, &yok_dizin());
        let bosluk = turu(&v, "ses-bosluk");
        assert_eq!(bosluk.len(), 1);
        assert!((bosluk[0].t - 2.0).abs() < 1e-9);
        assert_eq!(turu(&v, "eksik-dosya").len(), 1);
        assert!(turu(&v, "ses-yok").is_empty());
    }

    #[test]
    fn kareli_siyah_magenta_donuk() {
        let p = proje(vec![sahne("a", 0.0, 10.0, json!([duz("x")])), sahne("b", 10.0, 10.0, json!([duz("x")]))]);
        let mut kare = |t: f64| Ok(if t < 10.0 { renkli(0, 0, 0) } else { renkli(255, 0, 255) });
        let v = kareli(&p, &mut kare, &mut |_| true);
        // Proje 20 sn: 3-17 sn arası denetlenir. İlk sahnenin 5, 6 ve 9 sn'deki kareleri siyah (1 sn'deki denetlenmez).
        // Her sahnede dört kare: başı, ortası, sonu ve ortanın 1 sn sonrası.
        let siyah = turu(&v, "siyah");
        assert_eq!(siyah.iter().map(|s| s.t).collect::<Vec<_>>(), vec![5.0, 6.0, 9.0]);
        assert_eq!(turu(&v, "magenta").len(), 4);
        // Siyah ve magenta sahnelerinin ortası 1 sn sonra da aynı: iki donuk.
        assert_eq!(turu(&v, "donuk").len(), 2);
    }

    #[test]
    fn kareli_degisen_görüntü_donuk_degil() {
        let p = proje(vec![sahne("a", 0.0, 10.0, json!([duz("x")]))]);
        let mut kare = |t: f64| Ok(if (t.floor() as i64) % 2 == 0 { renkli(128, 128, 128) } else { renkli(40, 40, 40) });
        let v = kareli(&p, &mut kare, &mut |_| true);
        assert!(turu(&v, "donuk").is_empty());
        assert!(turu(&v, "siyah").is_empty());
    }

    #[test]
    fn kareli_cizim_hatasi_ve_iptal() {
        let p = proje(vec![sahne("a", 0.0, 10.0, json!([duz("x")]))]);
        let mut kare = |_t: f64| -> Result<Kucuk> { Err(anyhow!("motor yok")) };
        let v = kareli(&p, &mut kare, &mut |_| true);
        let hata = turu(&v, "cizim-hatasi");
        assert_eq!(hata.len(), 4);
        assert!(hata[0].mesaj.contains("motor yok"));

        let sayac = Cell::new(0usize);
        let mut say = |_t: f64| {
            sayac.set(sayac.get() + 1);
            Ok(renkli(0, 0, 0))
        };
        let v = kareli(&p, &mut say, &mut |_| false);
        assert_eq!(sayac.get(), 0, "ilk ilerleme iste�Yinde durmal��");
        assert!(v.is_empty());
    }

    fn resim_json(id: &str, kaynak: &str, w: f32, h: f32, x: f32, y: f32) -> Value {
        json!({"id": id, "ad": id, "x": x, "y": y, "icerik": {"tur": "resim", "kaynak": kaynak, "w": w, "h": h}})
    }

    fn yazi_json(id: &str, y: f64, opaklik: Value) -> Value {
        json!({
            "id": id, "ad": id, "x": 540.0, "y": y, "opaklik": opaklik, "ekran": true,
            "icerik": {"tur": "yazi", "metin": "altyazı", "boyut": 64.0, "renk": "#ffffff"}
        })
    }

    fn gecici(ad: &str) -> PathBuf {
        let kok = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap_or(Path::new("."));
        let d = kok.join("test_veri").join("gecici").join(format!("denetim_{ad}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn yerlesim_denetle(p: &Proje, dizin: &Path) -> Vec<Sorun> {
        yerlesim(p, dizin, &mut raven_model::BetikYok)
    }

    #[test]
    fn yerlesim_kadraj_altyazi_ve_birlesme() {
        let p = Proje {
            genislik: 1080,
            yukseklik: 1920,
            ..Proje::bos("d", 1080, 1920, 30.0)
        };
        let p = Proje {
            sahneler: vec![sahne(
                "a",
                0.0,
                1.0,
                json!([
                    resim_json("char1", "s_kafa.png", 200.0, 300.0, 950.0, 500.0),
                    resim_json("char2", "s_boy.png", 200.0, 300.0, 100.0, 1400.0),
                    yazi_json("altyazi", 1530.0, json!(1.0))
                ]),
            )],
            ..p
        };
        let v = yerlesim_denetle(&p, &yok_dizin());
        let kadraj = turu(&v, "kadraj-disi");
        assert_eq!(kadraj.len(), 1, "{v:?}");
        assert_eq!(kadraj[0].sahne.as_deref(), Some("a"));
        assert_eq!(kadraj[0].katman.as_deref(), Some("char1"));
        assert!(kadraj[0].mesaj.contains("sağdan 70 px"), "{}", kadraj[0].mesaj);
        assert!(kadraj[0].mesaj.contains("Öneri:"), "{}", kadraj[0].mesaj);
        assert!(kadraj[0].mesaj.contains("0.00-0.75 sn"), "{}", kadraj[0].mesaj);
        let altyazi = turu(&v, "altyazi-cakismasi");
        assert_eq!(altyazi.len(), 1, "{v:?}");
        assert_eq!(altyazi[0].katman.as_deref(), Some("char2"));
        assert!(turu(&v, "ust-uste").is_empty());
    }

    #[test]
    fn yerlesim_altyazi_yalniz_gorunur_yazi_varken() {
        let mut p = Proje::bos("d", 1080, 1920, 30.0);
        let char2 = resim_json("char2", "s_boy.png", 200.0, 300.0, 100.0, 1400.0);
        p.sahneler = vec![
            sahne("yok", 0.0, 0.5, json!([char2.clone()])),
            sahne("gizli", 0.5, 0.5, json!([char2.clone(), yazi_json("altyazi", 1530.0, json!(0.0))])),
            sahne("ustte", 1.0, 0.5, json!([char2.clone(), yazi_json("baska_yazi", 1400.0, json!(1.0))])),
            sahne("gorunur", 1.5, 0.5, json!([char2.clone(), yazi_json("altyazi", 1530.0, json!(1.0))])),
        ];
        let v = yerlesim_denetle(&p, &yok_dizin());
        let altyazi = turu(&v, "altyazi-cakismasi");
        assert_eq!(altyazi.len(), 1, "{v:?}");
        assert_eq!(altyazi[0].sahne.as_deref(), Some("gorunur"));
        assert_eq!(altyazi[0].katman.as_deref(), Some("char2"));
    }

    #[test]
    fn yerlesim_altyazi_yazi_sonince_kapanir() {
        let mut p = Proje::bos("d", 1080, 1920, 30.0);
        let op = json!([{"t": 0.0, "d": 1.0, "e": "basamak"}, {"t": 0.5, "d": 0.0, "e": "basamak"}]);
        p.sahneler = vec![sahne(
            "a",
            0.0,
            1.0,
            json!([
                resim_json("char2", "s_boy.png", 200.0, 300.0, 100.0, 1400.0),
                yazi_json("altyazi", 1530.0, op)
            ]),
        )];
        let v = yerlesim_denetle(&p, &yok_dizin());
        let altyazi = turu(&v, "altyazi-cakismasi");
        assert_eq!(altyazi.len(), 1, "{v:?}");
        assert!(altyazi[0].mesaj.contains("0.00-0.25 sn"), "{}", altyazi[0].mesaj);
    }

    #[test]
    fn yerlesim_devam_eden_altyazi_yeni_sayilmaz() {
        let mut p = Proje::bos("d", 1080, 1920, 30.0);
        let char2 = resim_json("char2", "s_boy.png", 200.0, 300.0, 100.0, 1400.0);
        let op = json!([{"t": 0.0, "d": 1.0, "e": "basamak"}, {"t": 0.56, "d": 0.0, "e": "basamak"}]);
        p.sahneler = vec![
            sahne("a", 0.0, 1.0, json!([char2.clone(), yazi_json("as_1_0", 1530.0, json!(1.0))])),
            sahne("b", 1.0, 1.0, json!([char2.clone(), yazi_json("as_1_0", 1530.0, op)])),
        ];
        let v = yerlesim_denetle(&p, &yok_dizin());
        let altyazi = turu(&v, "altyazi-cakismasi");
        assert_eq!(altyazi.len(), 1, "{v:?}");
        assert_eq!(altyazi[0].sahne.as_deref(), Some("a"));
    }

    #[test]
    fn yerlesim_ust_uste_ve_kisa_sure() {
        let mut p = Proje::bos("d", 1080, 1920, 30.0);
        p.sahneler = vec![
            sahne(
                "a",
                0.0,
                1.0,
                json!([
                    resim_json("sol", "s_sol.png", 200.0, 300.0, 100.0, 500.0).clone(),
                    resim_json("sag", "s_sag.png", 200.0, 300.0, 150.0, 520.0)
                ]),
            ),
            sahne(
                "b",
                1.0,
                0.25,
                json!([
                    resim_json("sol", "s_sol.png", 200.0, 300.0, 100.0, 500.0),
                    resim_json("sag", "s_sag.png", 200.0, 300.0, 150.0, 520.0)
                ]),
            ),
        ];
        let v = yerlesim_denetle(&p, &yok_dizin());
        let ust = turu(&v, "ust-uste");
        assert_eq!(ust.len(), 1, "{v:?}");
        assert_eq!(ust[0].sahne.as_deref(), Some("a"));
        assert_eq!(ust[0].t, 0.0);
        assert!(ust[0].mesaj.contains("Öneri:"), "{}", ust[0].mesaj);
        assert!(ust[0].mesaj.contains("0.00-0.75 sn"), "{}", ust[0].mesaj);
    }

    #[test]
    fn yerlesim_cift_top() {
        let mut p = Proje::bos("d", 1080, 1920, 30.0);
        p.sahneler = vec![
            sahne(
                "a",
                0.0,
                0.5,
                json!([
                    resim_json("top1", "top.png", 100.0, 100.0, 300.0, 800.0),
                    resim_json("top2", "top2.png", 100.0, 100.0, 500.0, 800.0)
                ]),
            ),
            sahne(
                "b",
                0.5,
                0.5,
                json!([resim_json("top1", "top.png", 100.0, 100.0, 300.0, 800.0)]),
            ),
        ];
        let v = yerlesim_denetle(&p, &yok_dizin());
        let top = turu(&v, "cift-top");
        assert_eq!(top.len(), 1, "{v:?}");
        assert_eq!(top[0].sahne.as_deref(), Some("a"));
        assert!(top[0].mesaj.contains("2 top"), "{}", top[0].mesaj);
    }

    #[test]
    fn skor_seridi_karakter_degil() {
        assert!(kaynak_s_mi("s_gianniotis_yatis_ab12.webp"));
        assert!(kaynak_s_mi("../_depo/s_lukaku_diz.webp"));
        assert!(!kaynak_s_mi("s_00_10_1b88e14a7928.png"));
        assert!(!kaynak_s_mi("s_ms_77aa.png"));
        assert!(!kaynak_s_mi("s_901.png"));
        assert!(!kaynak_s_mi("z_kenar_kp.jpg"));
    }

    #[test]
    fn yerlesim_kesik_cizim_ve_saglam() {
        let d = gecici("kesik");
        let kesik = d.join("s_kesik.png");
        let saglam = d.join("s_saglam.png");
        image::RgbaImage::from_pixel(100, 100, image::Rgba([220, 40, 40, 255])).save(&kesik).unwrap();
        // Sağlam: saydam zeminde koyu konturlu daire (gerçek çizim gibi, kenara dayanmıyor).
        let mut iyi = image::RgbaImage::from_pixel(100, 100, image::Rgba([0, 0, 0, 0]));
        for y in 0..100u32 {
            for x in 0..100u32 {
                let r = ((x as f32 - 50.0).powi(2) + (y as f32 - 50.0).powi(2)).sqrt();
                if r < 36.0 {
                    iyi.put_pixel(x, y, image::Rgba([220, 40, 40, 255]));
                } else if r < 40.0 {
                    iyi.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
                }
            }
        }
        iyi.save(&saglam).unwrap();
        let mut p = Proje::bos("d", 1080, 1920, 30.0);
        p.sahneler = vec![sahne(
            "a",
            0.0,
            0.5,
            json!([
                resim_json("kesik", "s_kesik.png", 100.0, 100.0, 100.0, 100.0),
                resim_json("saglam", "s_saglam.png", 100.0, 100.0, 300.0, 100.0)
            ]),
        )];
        let v = yerlesim_denetle(&p, &d);
        let k = turu(&v, "kesik-cizim");
        assert_eq!(k.len(), 1, "{v:?}");
        assert_eq!(k[0].katman.as_deref(), Some("kesik"));
        assert!(k[0].mesaj.contains("kesik çizim"), "{}", k[0].mesaj);
    }

    #[test]
    fn yerlesim_havada_ve_harita_yok() {
        let d = gecici("havada");
        image::RgbaImage::from_pixel(108, 192, image::Rgba([255, 255, 255, 255])).save(d.join("z_bg.png")).unwrap();
        // Sağlam: saydam zeminde koyu konturlu daire (gerçek çizim gibi, kenara dayanmıyor).
        let mut iyi = image::RgbaImage::from_pixel(100, 100, image::Rgba([0, 0, 0, 0]));
        for y in 0..100u32 {
            for x in 0..100u32 {
                let r = ((x as f32 - 50.0).powi(2) + (y as f32 - 50.0).powi(2)).sqrt();
                if r < 36.0 {
                    iyi.put_pixel(x, y, image::Rgba([220, 40, 40, 255]));
                } else if r < 40.0 {
                    iyi.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
                }
            }
        }
        iyi.save(d.join("s_karakter.png")).unwrap();
        let harita_json = json!({
            "tur": "kenar",
            "ayak": {"y_arka": 100, "y_on": 180, "x": [0, 108]},
            "boy": {"arka": 60, "on": 100},
            "yasak": []
        });
        let harita_yolu = harita::yan_yol(&d.join("z_bg.png"));
        std::fs::write(&harita_yolu, serde_json::to_string(&harita_json).unwrap()).unwrap();
        let mut p = Proje::bos("d", 1080, 1920, 30.0);
        let koy = json!({"zemin": "z_bg.png", "pozlar": ["s_karakter.png"], "yer": 0.5, "derin": 0.6});
        let karakter = json!({
            "id": "k", "ad": "k", "x": 0.0, "y": 0.0, "koy": koy,
            "icerik": {"tur": "resim", "kaynak": "s_karakter.png", "w": 100.0, "h": 100.0}
        });
        p.sahneler = vec![sahne(
            "a",
            0.0,
            0.5,
            json!([resim_json("arka", "z_bg.png", 1080.0, 1920.0, 0.0, 0.0), karakter]),
        )];
        let v = yerlesim_denetle(&p, &d);
        let h = turu(&v, "havada");
        assert_eq!(h.len(), 1, "{v:?}");
        assert_eq!(h[0].katman.as_deref(), Some("k"));
        assert!(h[0].mesaj.contains("dışında"), "{}", h[0].mesaj);
        assert!(turu(&v, "harita-yok").is_empty());

        std::fs::remove_file(&harita_yolu).unwrap();
        let v = yerlesim_denetle(&p, &d);
        let yok = turu(&v, "harita-yok");
        assert_eq!(yok.len(), 1, "{v:?}");
        assert_eq!(yok[0].onem, Onem::Bilgi);
        assert!(turu(&v, "havada").is_empty());
    }

    struct SahteBetik {
        vx: f32,
        esik: f64,
    }

    fn sahte_cizim(kaynak: &str, x: f32, y: f32, w: f32, h: f32) -> Cizim {
        Cizim::Resim { kaynak: kaynak.into(), mat: Mat::otele(x, y), boyut: [w, h], opaklik: 1.0, karisim: raven_sahne::Karisim::Normal, maske: None, ikinci: None }
    }

    impl raven_model::BetikCalistir for SahteBetik {
        fn calistir(&mut self, ad: &str, g: &raven_sahne::Girdi) -> Vec<Cizim> {
            if ad == "mac_saha" {
                return vec![sahte_cizim("s_lukaku_kosA.webp", -60.0, 500.0, 400.0, 500.0)];
            }
            let vx = if g.t < self.esik { self.vx } else { 100.0 };
            vec![
                sahte_cizim("d_lukV_1.webp", vx, 500.0, 500.0, 600.0),
                sahte_cizim("s_gianniotis_hazir.webp", 500.0, 600.0, 300.0, 400.0),
            ]
        }
    }

    fn mac_senaryosu(vx: f32, esik: f64) -> Vec<Sorun> {
        let kale = json!({
            "id": "kale", "ad": "kale",
            "icerik": {"tur": "betik", "ad": "mac_kale", "ayar": {
                "vurucu": {"poz": "d_lukV*", "kos": ["lukaku_kosA"]},
                "kaleci": {"hazir": "gianniotis_hazir", "atla": "gianniotis_atla", "yerde": "gianniotis_yatis"}
            }}
        });
        let saha = json!({"id": "saha", "ad": "saha", "icerik": {"tur": "betik", "ad": "mac_saha", "ayar": {}}});
        let mut p = Proje::bos("d", 1080, 1920, 30.0);
        p.sahneler = vec![sahne("k", 0.0, 1.0, json!([kale])), sahne("s", 1.0, 0.5, json!([saha]))];
        yerlesim(&p, &yok_dizin(), &mut SahteBetik { vx, esik })
    }

    #[test]
    fn yerlesim_mac_kale_kadraj_esikleri() {
        let uzun = mac_senaryosu(-80.0, 0.4);
        let kadraj = turu(&uzun, "kadraj-disi");
        assert_eq!(kadraj.len(), 1, "{uzun:?}");
        assert_eq!(kadraj[0].sahne.as_deref(), Some("k"));
        assert_eq!(kadraj[0].katman.as_deref(), Some("kale"));
        assert!(kadraj[0].mesaj.contains("soldan 80 px"), "{}", kadraj[0].mesaj);
        assert!(kadraj[0].mesaj.contains("0.00-0.25 sn"), "{}", kadraj[0].mesaj);

        let az = mac_senaryosu(-20.0, 10.0);
        assert!(turu(&az, "kadraj-disi").is_empty(), "{az:?}");

        let kisa = mac_senaryosu(-80.0, 0.25);
        assert!(turu(&kisa, "kadraj-disi").is_empty(), "{kisa:?}");
    }

    struct SahteSahaUst;

    impl raven_model::BetikCalistir for SahteSahaUst {
        fn calistir(&mut self, ad: &str, _g: &raven_sahne::Girdi) -> Vec<Cizim> {
            if ad == "mac_saha" {
                return vec![
                    sahte_cizim("s_lukaku_kosA.webp", 100.0, 300.0, 400.0, 500.0),
                    sahte_cizim("s_vedat_kosA.webp", 150.0, 300.0, 400.0, 500.0),
                ];
            }
            Vec::new()
        }
    }

    #[test]
    fn yerlesim_mac_kale_vurucu_kaleci_ust_uste() {
        // Eski g1: vurucu x=300, kaleci de sola uzanıp onunla aynı yerde -> %25 üstü, 0.3 sn'den uzun.
        let eski = mac_senaryosu(300.0, 10.0);
        let ust = turu(&eski, "ust-uste");
        assert_eq!(ust.len(), 1, "{eski:?}");
        assert_eq!(ust[0].sahne.as_deref(), Some("k"));
        assert_eq!(ust[0].katman, None);
        assert!(ust[0].mesaj.contains("üst üste"), "{}", ust[0].mesaj);
        assert!(ust[0].mesaj.contains("kale/d_lukV_1.webp"), "{}", ust[0].mesaj);
        assert!(ust[0].mesaj.contains("kale/s_gianniotis_hazir.webp"), "{}", ust[0].mesaj);

        // Düzeltilmiş g1: vurucu sağa alındı (x=780), kaleciyle örtüşme %25 altında.
        let yeni = mac_senaryosu(780.0, 10.0);
        assert!(turu(&yeni, "ust-uste").is_empty(), "{yeni:?}");

        // Saha sahnesinde iki betik çizimi üst üste olsa da bu uyarı verilmez.
        let saha = json!({"id": "saha", "ad": "saha", "icerik": {"tur": "betik", "ad": "mac_saha", "ayar": {}}});
        let mut p = Proje::bos("d", 1080, 1920, 30.0);
        p.sahneler = vec![sahne("s", 0.0, 1.0, json!([saha]))];
        let v = yerlesim(&p, &yok_dizin(), &mut SahteSahaUst);
        assert!(turu(&v, "ust-uste").is_empty(), "{v:?}");
    }

    #[test]
    fn yerlesim_cizgi_bas_uyarisi() {
        let d = gecici("cizgi");
        image::RgbaImage::from_pixel(108, 192, image::Rgba([255, 255, 255, 255])).save(d.join("z_bg.png")).unwrap();
        let mut iyi = image::RgbaImage::from_pixel(100, 100, image::Rgba([0, 0, 0, 0]));
        for y in 0..100u32 {
            for x in 0..100u32 {
                let r = ((x as f32 - 50.0).powi(2) + (y as f32 - 50.0).powi(2)).sqrt();
                if r < 36.0 {
                    iyi.put_pixel(x, y, image::Rgba([220, 40, 40, 255]));
                } else if r < 40.0 {
                    iyi.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
                }
            }
        }
        iyi.save(d.join("s_karakter.png")).unwrap();
        let harita_json = json!({
            "tur": "kenar",
            "ayak": {"y_arka": 100, "y_on": 180, "x": [0, 108]},
            "boy": {"arka": 60, "on": 100},
            "yasak": [],
            "cizgiler": [1.5]
        });
        std::fs::write(harita::yan_yol(&d.join("z_bg.png")), serde_json::to_string(&harita_json).unwrap()).unwrap();
        let mut p = Proje::bos("d", 1080, 1920, 30.0);
        let koy = json!({"zemin": "z_bg.png", "pozlar": ["s_karakter.png"], "yer": 0.5, "derin": 0.6});
        let karakter = json!({
            "id": "k", "ad": "k", "x": 0.0, "y": 0.0, "koy": koy,
            "icerik": {"tur": "resim", "kaynak": "s_karakter.png", "w": 100.0, "h": 100.0}
        });
        p.sahneler = vec![sahne(
            "a",
            0.0,
            0.5,
            json!([resim_json("arka", "z_bg.png", 1080.0, 1920.0, 0.0, 0.0), karakter]),
        )];
        let v = yerlesim_denetle(&p, &d);
        let c = turu(&v, "cizgi-bas");
        assert_eq!(c.len(), 1, "{v:?}");
        assert!(c[0].mesaj.contains("arka plan çizgisi başın içinden geçiyor"), "{}", c[0].mesaj);
        assert!(c[0].mesaj.contains("derin= ya da boy="), "{}", c[0].mesaj);
    }

    #[test]
    fn aynalanmis_karakter_uyarisi() {
        let karakter = json!({
            "id": "x", "ad": "x", "olcek_x": -1.0,
            "koy": {"zemin": "z.png", "pozlar": ["s_a_dur.png"]},
            "icerik": {"tur": "resim", "kaynak": "s_a_dur.png", "w": 100, "h": 200}
        });
        let p = proje(vec![sahne("a", 0.0, 1.0, json!([karakter]))]);
        let v = hizli(&p, &yok_dizin());
        let a = turu(&v, "aynalama");
        assert_eq!(a.len(), 1, "{v:?}");
        assert_eq!(a[0].katman.as_deref(), Some("x"));
        assert!(a[0].mesaj.contains(AYNA_UYARI), "{}", a[0].mesaj);

        let karakter2 = json!({
            "id": "y", "ad": "y",
            "koy": {"zemin": "z.png", "pozlar": ["s_a_dur.png"], "ayna": true},
            "icerik": {"tur": "resim", "kaynak": "y.png", "w": 100, "h": 200}
        });
        let p2 = proje(vec![sahne("a", 0.0, 1.0, json!([karakter2]))]);
        let v2 = hizli(&p2, &yok_dizin());
        assert_eq!(turu(&v2, "aynalama").len(), 1, "{v2:?}");

        let kale = |ayar: Value| json!({"id": "kale", "ad": "kale", "icerik": {"tur": "betik", "ad": "mac_kale", "ayar": ayar}});
        let p3 = proje(vec![sahne("k", 0.0, 1.0, json!([kale(json!({"vurucu": {"poz": "x", "ayna": true}}))]))]);
        assert_eq!(turu(&hizli(&p3, &yok_dizin()), "aynalama").len(), 1);
        let p4 = proje(vec![sahne("k", 0.0, 1.0, json!([kale(json!({"vurucu": {"poz": "x", "ayna": false, "aynasiz": true}}))]))]);
        assert!(turu(&hizli(&p4, &yok_dizin()), "aynalama").is_empty());
        let p3b = proje(vec![sahne("k", 0.0, 1.0, json!([kale(json!({"kaleci": {"hazir": "x", "yon": -1, "aynasiz": false}}))]))]);
        assert_eq!(turu(&hizli(&p3b, &yok_dizin()), "aynalama").len(), 1);

        let saha = |ayar: Value| json!({"id": "s", "ad": "s", "icerik": {"tur": "betik", "ad": "mac_saha", "ayar": ayar}});
        let p5 = proje(vec![sahne("s", 0.0, 1.0, json!([saha(json!({"oyuncular": [{"kim": "a", "yol": [[0, 10, 0], [1, 20, 0]]}]}))]))]);
        assert_eq!(turu(&hizli(&p5, &yok_dizin()), "aynalama").len(), 1);
        let p6 = proje(vec![sahne("s", 0.0, 1.0, json!([saha(json!({"oyuncular": [{"kim": "a", "aynasiz": true, "yol": [[0, 10, 0], [1, 20, 0]]}]}))]))]);
        assert!(turu(&hizli(&p6, &yok_dizin()), "aynalama").is_empty());
    }

    #[test]
    fn yerlesim_aynalanmis_karakter() {
        let mut p = Proje::bos("d", 1080, 1920, 30.0);
        let mut k = resim_json("x", "s_karakter.png", 100.0, 200.0, 100.0, 100.0);
        k["olcek_x"] = json!(-1.0);
        p.sahneler = vec![sahne("a", 0.0, 0.5, json!([k]))];
        let v = yerlesim_denetle(&p, &yok_dizin());
        let a = turu(&v, "aynalama");
        assert_eq!(a.len(), 1, "{v:?}");
        assert_eq!(a[0].katman.as_deref(), Some("x"));
        assert!(a[0].mesaj.contains(AYNA_UYARI), "{}", a[0].mesaj);

        let mut p2 = Proje::bos("d", 1080, 1920, 30.0);
        p2.sahneler = vec![sahne("a", 0.0, 0.5, json!([resim_json("x", "s_karakter.png", 100.0, 200.0, 100.0, 100.0)]))];
        let v2 = yerlesim_denetle(&p2, &yok_dizin());
        assert!(turu(&v2, "aynalama").is_empty(), "{v2:?}");
    }
}
