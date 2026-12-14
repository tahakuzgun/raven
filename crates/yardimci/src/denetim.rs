//! Sorun bulma. Daha önce videolarda yaşananlar: eksik dosya, boş (siyah) an, magenta artık, 1 saniyeden
//! uzun donuk görüntü, ekrandan taşan yazı, ses boşluğu, ses patlaması.

use anyhow::Result;
use raven_model::{Anim, Hiza, Icerik, Katman, Proje, Sahne};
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

/// Kare çizmeden yapılan denetim (anında): dosyalar, çizelge, katmanlar, yazılar, ses klipleri.
pub fn hizli(p: &Proje, proje_dizini: &Path) -> Vec<Sorun> {
    let mut v = Vec::new();
    eksik_dosyalar(p, proje_dizini, &mut v);
    zaman_cizelgesi(p, &mut v);
    gorunmezler(p, &mut v);
    yazilar(p, &mut v);
    kural_kitabi(p, &mut v);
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
    fn tara(l: &[Katman], s: &Sahne, v: &mut Vec<Sorun>) {
        for k in l {
            let cizim = matches!(k.icerik, Icerik::Resim { .. } | Icerik::Dizi { .. } | Icerik::IkiPoz { .. } | Icerik::Video { .. } | Icerik::Agiz { .. });
            if cizim && (aynali(&k.olcek_x) || aynali(&k.olcek_y)) {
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
        assert_eq!(sayac.get(), 0, "ilk ilerleme isteğinde durmalı");
        assert!(v.is_empty());
    }
}
