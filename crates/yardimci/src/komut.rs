//! Projeyi değiştiren komutlar. Yapay zekâ projeyi elle yazmaz, bu komutlarla değiştirir.

use anyhow::{Context, Result, anyhow, bail};
use raven_model::{Anahtar, Anim, Icerik, Katman, Proje, Sahne, SesKlip, Yumusatma, etkin_sahneler};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::fmt::Write as _;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "komut", rename_all = "snake_case")]
pub enum Komut {
    /// alan: x, y, olcek, olcek_x, olcek_y, donme, opaklik, gorunur, kilitli, karisim, ad, merkez, ekran,
    /// maske, davranislar, kaynak, metin, renk, boyut, font, hiza, icerik
    KatmanDegistir { sahne: String, katman: String, alan: String, deger: Value },
    KatmanEkle { sahne: String, katman: Katman, #[serde(default)] sira: Option<usize> },
    KatmanSil { sahne: String, katman: String },
    KatmanSirala { sahne: String, katman: String, sira: usize },
    /// Anahtar kare koyar/günceller. alan: x, y, olcek, olcek_x, olcek_y, donme, opaklik. t sahne saati.
    AnahtarKoy { sahne: String, katman: String, alan: String, t: f64, deger: f64, #[serde(default)] yumusak: bool },
    SahneEkle { sahne: Sahne },
    /// alan: ad, bas, sure, gecis, kayma, kamera, parlaklik
    SahneDegistir { sahne: String, alan: String, deger: Value },
    SahneSil { sahne: String },
    SahneKopyala { sahne: String, yeni_id: String, bas: f64 },
    SesKlipEkle { iz: String, klip: SesKlip },
    /// alan: kaynak, bas, sure, ofset, seviye, giris, cikis, dongu
    SesKlipDegistir { iz: String, sira: usize, alan: String, deger: Value },
    SesKlipSil { iz: String, sira: usize },
    /// alan: ad, kategori, etiketler, genislik, yukseklik, fps, arka, perde, klasorler
    ProjeDegistir { alan: String, deger: Value },
}

const KATMAN_ALANLAR: [&str; 8] = ["gorunur", "kilitli", "ekran", "ad", "karisim", "merkez", "maske", "davranislar"];
const ICERIK_ALANLAR: [&str; 6] = ["kaynak", "metin", "renk", "boyut", "font", "hiza"];
const TUM_KATMAN_ALANLARI: &str = "x, y, olcek, olcek_x, olcek_y, donme, opaklik, gorunur, kilitli, ekran, ad, karisim, merkez, maske, davranislar, kaynak, metin, renk, boyut, font, hiza, icerik";

/// Komutu uygular, ne yaptığını Türkçe tek cümleyle döndürür. Hata durumunda proje değişmez.
pub fn uygula(p: &mut Proje, k: &Komut) -> Result<String> {
    let mut q = p.clone();
    let mesaj = degistir(&mut q, k)?;
    q.sahneler.sort_by(|a, b| a.bas.total_cmp(&b.bas));
    *p = q;
    Ok(mesaj)
}

/// Yapay zekâ için kısa metin özeti (bütün JSON'u dökmek yerine). `t` verilirse o andaki sahne ayrıntılı yazılır.
pub fn ozet(p: &Proje, t: Option<f64>) -> String {
    let mut s = String::new();
    let sure = p.sure();
    let kategori = if p.kategori.is_empty() { String::new() } else { format!(" ({})", p.kategori) };
    let _ = writeln!(s, "Proje \"{}\"{kategori}, {}x{}, {} fps, süre {sure:.2} sn ({:.1} dk), {} kare.", p.ad, p.genislik, p.yukseklik, p.fps, sure / 60.0, p.kare_sayisi());
    if let Some(t) = t {
        let _ = writeln!(s, "Zaman: {t:.2} sn");
    }
    if p.ses.is_empty() {
        s += "Ses: yok\n";
    }
    for iz in &p.ses {
        let sessiz = if iz.sessiz { " (sessiz)" } else { "" };
        let _ = writeln!(s, "Ses izi \"{}\": {} klip{sessiz}", iz.ad, iz.klipler.len());
        if iz.klipler.len() <= 12 {
            for (i, k) in iz.klipler.iter().enumerate() {
                let _ = writeln!(s, "  [{i}] {} {:.2}-{:.2} sn", k.kaynak, k.bas, k.bas + k.sure);
            }
        }
    }
    let n = p.sahneler.len();
    // Çok sahne varsa t'nin çevresi (t yoksa baştan) 40 tane gösterilir.
    let aralik = if n <= 40 {
        0..n
    } else {
        let merkez = t.and_then(|t| p.sahneler.iter().rposition(|s| s.bas <= t)).unwrap_or(0);
        let bas = merkez.saturating_sub(20).min(n - 40);
        bas..bas + 40
    };
    let _ = writeln!(s, "Sahneler ({n} tane{}):", if n > 40 { format!(", {} gösteriliyor", aralik.len()) } else { String::new() });
    for sc in &p.sahneler[aralik] {
        let _ = writeln!(s, "- {} | {} | {:.2}-{:.2} sn ({:.2} sn) | {} katman", sc.id, sc.ad, sc.bas, sc.bas + sc.sure, sc.sure, sc.katmanlar.len());
    }
    if let Some(t) = t {
        for (i, yerel, _) in etkin_sahneler(p, t) {
            let sc = &p.sahneler[i];
            let _ = writeln!(s, "Aktif sahne \"{}\" (kendi saati {yerel:.2} sn):", sc.id);
            katman_yaz(&sc.katmanlar, yerel + sc.kayma, 1, &mut s);
        }
    }
    s
}

/// Kimlik listesi (hata mesajlarında). En çok 60 tane.
pub(crate) fn kimlikler(ids: impl Iterator<Item = String>) -> String {
    let v: Vec<String> = ids.collect();
    if v.is_empty() {
        return "yok".into();
    }
    let fazla = v.len().saturating_sub(60);
    let mut s = v.iter().take(60).cloned().collect::<Vec<_>>().join(", ");
    if fazla > 0 {
        let _ = write!(s, " (+{fazla} tane daha)");
    }
    s
}

fn degistir(p: &mut Proje, k: &Komut) -> Result<String> {
    Ok(match k {
        Komut::KatmanDegistir { sahne, katman, alan, deger } => {
            let s = sahne_mut(p, sahne)?;
            let yol = katman_yolu(s, katman)?;
            let kat = katman_at(&mut s.katmanlar, &yol).context("katman yolu bozuk")?;
            katman_alan(kat, alan, deger)?;
            format!("'{sahne}' sahnesindeki '{katman}' katmanının {alan} alanı güncellendi.")
        }
        Komut::KatmanEkle { sahne, katman, sira } => {
            let s = sahne_mut(p, sahne)?;
            let mut var = Vec::new();
            tum_kimlikler(&s.katmanlar, &mut var);
            let mut yeni = Vec::new();
            tum_kimlikler(std::slice::from_ref(katman), &mut yeni);
            for id in yeni {
                if var.contains(&id) {
                    bail!("'{id}' kimliği '{sahne}' sahnesinde zaten var.");
                }
                var.push(id);
            }
            let n = s.katmanlar.len();
            match sira {
                Some(i) if *i > n => bail!("sıra {i} geçersiz; bu sahnede en fazla {n} sıra var."),
                Some(i) => s.katmanlar.insert(*i, katman.clone()),
                None => s.katmanlar.push(katman.clone()),
            }
            format!("'{sahne}' sahnesine '{}' katmanı eklendi.", katman.id)
        }
        Komut::KatmanSil { sahne, katman } => {
            let s = sahne_mut(p, sahne)?;
            let yol = katman_yolu(s, katman)?;
            let liste = ust_liste(&mut s.katmanlar, &yol).context("katman yolu bozuk")?;
            let son = *yol.last().context("katman yolu bozuk")?;
            liste.remove(son);
            format!("'{sahne}' sahnesinden '{katman}' katmanı silindi.")
        }
        Komut::KatmanSirala { sahne, katman, sira } => {
            let s = sahne_mut(p, sahne)?;
            let yol = katman_yolu(s, katman)?;
            let liste = ust_liste(&mut s.katmanlar, &yol).context("katman yolu bozuk")?;
            let eski = *yol.last().context("katman yolu bozuk")?;
            if *sira >= liste.len() {
                bail!("sıra {sira} geçersiz; bu listede {} katman var (0 en alttır).", liste.len());
            }
            let k = liste.remove(eski);
            liste.insert(*sira, k);
            format!("'{katman}' katmanı {sira}. sıraya taşındı (0 en alt, ilk çizilen).")
        }
        Komut::AnahtarKoy { sahne, katman, alan, t, deger, yumusak } => {
            let s = sahne_mut(p, sahne)?;
            // Anahtarlar sahnenin süren saatinde tutulur: t sahne başından, kayma eklenir.
            let zaman = *t + s.kayma;
            let yol = katman_yolu(s, katman)?;
            let kat = katman_at(&mut s.katmanlar, &yol).context("katman yolu bozuk")?;
            for h in anim_hedefleri(kat, alan)? {
                anahtar_koy(h, zaman, *deger, *yumusak);
            }
            format!("'{katman}' katmanının {alan} alanına {t:.2} sn'de {deger} değerinde anahtar kare konuldu.")
        }
        Komut::SahneEkle { sahne } => {
            sahne_yok(p, &sahne.id)?;
            sure_kontrol(&sahne.id, sahne.sure)?;
            p.sahneler.push(sahne.clone());
            format!("'{}' sahnesi eklendi ({:.2} sn'de başlıyor, {:.2} sn sürüyor).", sahne.id, sahne.bas, sahne.sure)
        }
        Komut::SahneDegistir { sahne, alan, deger } => {
            let s = sahne_mut(p, sahne)?;
            alan_yaz(s, alan, deger, &["ad", "bas", "sure", "gecis", "kayma", "kamera", "parlaklik"])?;
            sure_kontrol(sahne, s.sure)?;
            format!("'{sahne}' sahnesinin {alan} alanı güncellendi.")
        }
        Komut::SahneSil { sahne } => {
            let i = sahne_no(p, sahne)?;
            p.sahneler.remove(i);
            format!("'{sahne}' sahnesi silindi.")
        }
        Komut::SahneKopyala { sahne, yeni_id, bas } => {
            let i = sahne_no(p, sahne)?;
            sahne_yok(p, yeni_id)?;
            let mut kopya = p.sahneler[i].clone();
            kopya.id = yeni_id.clone();
            kopya.bas = *bas;
            p.sahneler.push(kopya);
            format!("'{sahne}' sahnesi '{yeni_id}' adıyla {bas:.2} sn'ye kopyalandı.")
        }
        Komut::SesKlipEkle { iz, klip } => {
            let i = iz_no(p, iz)?;
            p.ses[i].klipler.push(klip.clone());
            format!("'{iz}' izine '{}' klibi eklendi ({:.2} sn'de, {:.2} sn).", klip.kaynak, klip.bas, klip.sure)
        }
        Komut::SesKlipDegistir { iz, sira, alan, deger } => {
            let i = iz_no(p, iz)?;
            let n = p.ses[i].klipler.len();
            let klip = p.ses[i].klipler.get_mut(*sira).ok_or_else(|| anyhow!("'{iz}' izinde {sira}. klip yok (klip sayısı: {n})."))?;
            alan_yaz(klip, alan, deger, &["kaynak", "bas", "sure", "ofset", "seviye", "giris", "cikis", "dongu"])?;
            format!("'{iz}' izinin {sira}. klibinin {alan} alanı güncellendi.")
        }
        Komut::SesKlipSil { iz, sira } => {
            let i = iz_no(p, iz)?;
            let n = p.ses[i].klipler.len();
            if *sira >= n {
                bail!("'{iz}' izinde {sira}. klip yok (klip sayısı: {n}).");
            }
            p.ses[i].klipler.remove(*sira);
            format!("'{iz}' izinin {sira}. klibi silindi.")
        }
        Komut::ProjeDegistir { alan, deger } => {
            alan_yaz(p, alan, deger, &["ad", "kategori", "etiketler", "genislik", "yukseklik", "fps", "arka", "perde", "klasorler"])?;
            format!("Proje ayarı '{alan}' güncellendi.")
        }
    })
}

fn sahne_no(p: &Proje, id: &str) -> Result<usize> {
    p.sahneler.iter().position(|s| s.id == id).ok_or_else(|| anyhow!("'{id}' sahnesi yok. Sahneler: {}", kimlikler(p.sahneler.iter().map(|s| s.id.clone()))))
}

fn sahne_mut<'a>(p: &'a mut Proje, id: &str) -> Result<&'a mut Sahne> {
    let i = sahne_no(p, id)?;
    Ok(&mut p.sahneler[i])
}

fn sahne_yok(p: &Proje, id: &str) -> Result<()> {
    if p.sahneler.iter().any(|s| s.id == id) {
        bail!("'{id}' sahne kimliği zaten var.");
    }
    Ok(())
}

fn sure_kontrol(id: &str, sure: f64) -> Result<()> {
    if sure <= 0.0 {
        bail!("'{id}' sahnesinin süresi 0'dan büyük olmalı.");
    }
    Ok(())
}

fn iz_no(p: &Proje, ad: &str) -> Result<usize> {
    p.ses.iter().position(|i| i.ad == ad).ok_or_else(|| anyhow!("'{ad}' ses izi yok. İzler: {}", kimlikler(p.ses.iter().map(|i| i.ad.clone()))))
}

/// Katman kimliğinin yolu (her düzeyde dizin). İç içe gruplar da aranır.
fn yol_bul(l: &[Katman], id: &str) -> Option<Vec<usize>> {
    for (i, k) in l.iter().enumerate() {
        if k.id == id {
            return Some(vec![i]);
        }
        if let Icerik::Grup { katmanlar } = &k.icerik
            && let Some(mut alt) = yol_bul(katmanlar, id)
        {
            alt.insert(0, i);
            return Some(alt);
        }
    }
    None
}

fn katman_yolu(s: &Sahne, id: &str) -> Result<Vec<usize>> {
    yol_bul(&s.katmanlar, id).ok_or_else(|| {
        let mut ids = Vec::new();
        tum_kimlikler(&s.katmanlar, &mut ids);
        anyhow!("'{id}' katmanı yok. '{}' sahnesindeki katmanlar: {}", s.id, kimlikler(ids.into_iter()))
    })
}

fn tum_kimlikler(l: &[Katman], cikti: &mut Vec<String>) {
    for k in l {
        cikti.push(k.id.clone());
        if let Icerik::Grup { katmanlar } = &k.icerik {
            tum_kimlikler(katmanlar, cikti);
        }
    }
}

fn katman_at<'a>(l: &'a mut Vec<Katman>, yol: &[usize]) -> Option<&'a mut Katman> {
    let (&ilk, kalan) = yol.split_first()?;
    let k = l.get_mut(ilk)?;
    if kalan.is_empty() {
        return Some(k);
    }
    match &mut k.icerik {
        Icerik::Grup { katmanlar } => katman_at(katmanlar, kalan),
        _ => None,
    }
}

/// Yolun son katmanını içeren liste (sahnenin listesi ya da bir grubun listesi).
fn ust_liste<'a>(l: &'a mut Vec<Katman>, yol: &[usize]) -> Option<&'a mut Vec<Katman>> {
    let (&ilk, kalan) = yol.split_first()?;
    if kalan.is_empty() {
        return Some(l);
    }
    match &mut l.get_mut(ilk)?.icerik {
        Icerik::Grup { katmanlar } => ust_liste(katmanlar, kalan),
        _ => None,
    }
}

/// Bir alanı serileştirip değiştirir, sonra geri çözer. Hem alan adı hem öğede o alanın varlığı denetlenir.
fn alan_yaz<T: Serialize + DeserializeOwned>(nesne: &mut T, alan: &str, deger: &Value, izinli: &[&str]) -> Result<()> {
    let mut j = serde_json::to_value(&*nesne)?;
    let mevcut: Vec<&str> = izinli.iter().copied().filter(|a| j.get(*a).is_some()).collect();
    if !mevcut.contains(&alan) {
        bail!("'{alan}' alanı bu öğede yok. Kullanılabilir alanlar: {}", mevcut.join(", "));
    }
    let Some(o) = j.as_object_mut() else { bail!("iç hata: öğe nesne değil") };
    o.insert(alan.to_string(), deger.clone());
    *nesne = serde_json::from_value(j).map_err(|e| anyhow!("'{alan}' değeri geçersiz: {e}"))?;
    Ok(())
}

fn coz<T: DeserializeOwned>(v: &Value) -> Result<T> {
    serde_json::from_value(v.clone()).map_err(|e| anyhow!("değer çözülemedi: {e}"))
}

/// Sayı (sabit) ya da anahtar kare listesi.
fn anim_coz(v: &Value) -> Result<Anim> {
    if let Some(n) = v.as_f64() {
        return Ok(Anim::Sabit(n));
    }
    let mut k: Vec<Anahtar> = serde_json::from_value(v.clone()).map_err(|_| anyhow!("değer bir sayı ya da anahtar kare listesi olmalı, örn. [{{\"t\":0,\"d\":0}},{{\"t\":2,\"d\":100,\"e\":\"yumusak\"}}]"))?;
    k.sort_by(|a, b| a.t.total_cmp(&b.t));
    Ok(Anim::Anahtarlar(k))
}

fn anim_hedefleri<'a>(k: &'a mut Katman, alan: &str) -> Result<Vec<&'a mut Anim>> {
    Ok(match alan {
        "x" => vec![&mut k.x],
        "y" => vec![&mut k.y],
        "olcek_x" => vec![&mut k.olcek_x],
        "olcek_y" => vec![&mut k.olcek_y],
        "olcek" => vec![&mut k.olcek_x, &mut k.olcek_y],
        "donme" => vec![&mut k.donme],
        "opaklik" => vec![&mut k.opaklik],
        _ => bail!("'{alan}' animasyonlu bir alan değil. Kullanılabilir: x, y, olcek, olcek_x, olcek_y, donme, opaklik."),
    })
}

/// Anahtar kare koyar. Sabit alan önce 0'daki değerle anahtar listesine çevrilir. 1/60 sn içindeki anahtar değişir.
fn anahtar_koy(a: &mut Anim, zaman: f64, d: f64, yumusak: bool) {
    let e = if yumusak { Yumusatma::Yumusak } else { Yumusatma::Dogrusal };
    let mut liste: Vec<Anahtar> = match a {
        Anim::Sabit(v) => vec![Anahtar { t: 0.0, d: *v, e: Yumusatma::Dogrusal }],
        Anim::Anahtarlar(k) => std::mem::take(k),
    };
    match liste.iter().position(|k| (k.t - zaman).abs() < 1.0 / 60.0) {
        Some(i) => {
            liste[i].d = d;
            liste[i].e = e;
        }
        None => liste.push(Anahtar { t: zaman, d, e }),
    }
    liste.sort_by(|x, y| x.t.total_cmp(&y.t));
    *a = Anim::Anahtarlar(liste);
}

fn katman_alan(k: &mut Katman, alan: &str, deger: &Value) -> Result<()> {
    match alan {
        "x" | "y" | "olcek" | "olcek_x" | "olcek_y" | "donme" | "opaklik" => {
            let a = anim_coz(deger)?;
            for h in anim_hedefleri(k, alan)? {
                *h = a.clone();
            }
        }
        "kaynak" | "metin" | "renk" | "boyut" | "font" | "hiza" => alan_yaz(&mut k.icerik, alan, deger, &ICERIK_ALANLAR)?,
        "icerik" => k.icerik = coz(deger)?,
        "gorunur" | "kilitli" | "ekran" | "ad" | "karisim" | "merkez" | "maske" | "davranislar" => alan_yaz(k, alan, deger, &KATMAN_ALANLAR)?,
        _ => bail!("'{alan}' katman alanı değil. Kullanılabilir alanlar: {TUM_KATMAN_ALANLARI}"),
    }
    Ok(())
}

fn katman_yaz(l: &[Katman], suren: f64, derinlik: usize, s: &mut String) {
    for k in l {
        let (tur, kaynak) = icerik_bilgi(&k.icerik);
        let gizli = if k.gorunur { "" } else { " (gizli)" };
        let _ = writeln!(
            s,
            "{}- {} | {} | {tur}{gizli} | {kaynak} | x={:.0} y={:.0} olcek={:.2},{:.2} opaklik={:.2}",
            "  ".repeat(derinlik),
            k.id,
            k.ad,
            k.x.deger(suren),
            k.y.deger(suren),
            k.olcek_x.deger(suren),
            k.olcek_y.deger(suren),
            k.opaklik.deger(suren)
        );
        if let Icerik::Grup { katmanlar } = &k.icerik {
            katman_yaz(katmanlar, suren, derinlik + 1, s);
        }
    }
}

fn icerik_bilgi(ic: &Icerik) -> (&'static str, String) {
    match ic {
        Icerik::Resim { kaynak, .. } => ("resim", kaynak.clone()),
        Icerik::IkiPoz { a, b } => ("ikipoz", format!("{a} / {b}")),
        Icerik::Dizi { kareler, fps, .. } => ("dizi", format!("{} kare, {fps} fps", kareler.len())),
        Icerik::Agiz { zamanlar, fps, .. } => ("agiz", format!("{} konuşma aralığı, {fps} fps", zamanlar.len())),
        Icerik::Duz { renk, .. } => ("duz", renk.clone()),
        Icerik::Video { kaynak, .. } => ("video", kaynak.clone()),
        Icerik::Sekil { .. } => ("sekil", String::new()),
        Icerik::Yazi { metin, .. } => ("yazi", metin.chars().take(30).collect()),
        Icerik::Panorama { kaynak, .. } => ("panorama", kaynak.clone()),
        Icerik::Su { kaynak, .. } => ("su", kaynak.clone()),
        Icerik::Yagmur { .. } => ("yagmur", String::new()),
        Icerik::Toz { .. } => ("toz", String::new()),
        Icerik::Buhar { kaynak, .. } => ("buhar", kaynak.clone()),
        Icerik::Kus { kaynak, .. } => ("kus", kaynak.clone()),
        Icerik::Grup { katmanlar } => ("grup", format!("{} alt katman", katmanlar.len())),
        Icerik::Betik { ad, .. } => ("betik", ad.clone()),
        Icerik::Efekt { ad, .. } => ("efekt", ad.clone()),
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use serde_json::json;

    fn k(v: Value) -> Komut {
        serde_json::from_value(v).expect("komut çözülmeli")
    }

    fn sahne(id: &str, bas: f64, katmanlar: Value) -> Sahne {
        serde_json::from_value(json!({"id": id, "ad": id, "bas": bas, "sure": 10.0, "katmanlar": katmanlar})).unwrap()
    }

    fn ornek() -> Proje {
        let mut p = Proje::bos("deneme", 1920, 1080, 30.0);
        let logo = json!({"id": "logo", "ad": "Logo", "x": 10, "icerik": {"tur": "resim", "kaynak": "logo.png"}});
        let grup = json!({"id": "grup", "ad": "Grup", "icerik": {"tur": "grup", "katmanlar": [{"id": "ic", "ad": "İç", "x": 5, "icerik": {"tur": "duz", "renk": "#ff0000"}}]}});
        p.sahneler = vec![sahne("a", 0.0, json!([logo])), sahne("b", 10.0, json!([grup]))];
        p
    }

    fn grup_icindeki(p: &Proje) -> &Katman {
        match &p.sahneler[1].katmanlar[0].icerik {
            Icerik::Grup { katmanlar } => &katmanlar[0],
            _ => panic!("grup bekleniyordu"),
        }
    }

    #[test]
    fn katman_degistir_ust_ve_ic_katman() {
        let mut p = ornek();
        uygula(&mut p, &k(json!({"komut": "katman_degistir", "sahne": "a", "katman": "logo", "alan": "x", "deger": 120}))).unwrap();
        assert_eq!(p.sahneler[0].katmanlar[0].x.deger(0.0), 120.0);
        let mesaj = uygula(&mut p, &k(json!({"komut": "katman_degistir", "sahne": "b", "katman": "ic", "alan": "olcek", "deger": 2}))).unwrap();
        assert!(mesaj.contains("'ic'"));
        assert_eq!(grup_icindeki(&p).olcek_x.deger(0.0), 2.0);
        assert_eq!(grup_icindeki(&p).olcek_y.deger(0.0), 2.0);
    }

    #[test]
    fn hata_proje_degistirmez_ve_kimlikleri_listeler() {
        let mut p = ornek();
        let once = serde_json::to_string(&p).unwrap();
        let e = uygula(&mut p, &k(json!({"komut": "katman_degistir", "sahne": "a", "katman": "yok", "alan": "x", "deger": 1}))).unwrap_err();
        assert!(e.to_string().contains("logo"), "{e}");
        assert_eq!(serde_json::to_string(&p).unwrap(), once);
        // Geçerli görünen ama alanı olmayan bir değişiklik de projeyi bozmaz.
        assert!(uygula(&mut p, &k(json!({"komut": "katman_degistir", "sahne": "b", "katman": "ic", "alan": "metin", "deger": "x"}))).is_err());
        assert_eq!(serde_json::to_string(&p).unwrap(), once);
    }

    #[test]
    fn alan_ve_icerik_kontrolu() {
        let mut p = ornek();
        // Resimde metin alanı yok.
        assert!(uygula(&mut p, &k(json!({"komut": "katman_degistir", "sahne": "a", "katman": "logo", "alan": "metin", "deger": "x"}))).is_err());
        assert!(uygula(&mut p, &k(json!({"komut": "katman_degistir", "sahne": "a", "katman": "logo", "alan": "bilinmez", "deger": 1}))).is_err());
        uygula(&mut p, &k(json!({"komut": "katman_degistir", "sahne": "a", "katman": "logo", "alan": "kaynak", "deger": "yeni.png"}))).unwrap();
        uygula(&mut p, &k(json!({"komut": "katman_degistir", "sahne": "a", "katman": "logo", "alan": "icerik", "deger": {"tur": "yazi", "metin": "Merhaba", "boyut": 40, "renk": "#ffffff", "hiza": "orta"}}))).unwrap();
        assert!(matches!(&p.sahneler[0].katmanlar[0].icerik, Icerik::Yazi { metin, .. } if metin == "Merhaba"));
        uygula(&mut p, &k(json!({"komut": "katman_degistir", "sahne": "a", "katman": "logo", "alan": "opaklik", "deger": [{"t": 1, "d": 0}, {"t": 0, "d": 1}]}))).unwrap();
        // Anahtar kareler sıralanır.
        assert_eq!(p.sahneler[0].katmanlar[0].opaklik, Anim::Anahtarlar(vec![Anahtar { t: 0.0, d: 1.0, e: Yumusatma::Dogrusal }, Anahtar { t: 1.0, d: 0.0, e: Yumusatma::Dogrusal }]));
    }

    #[test]
    fn anahtar_koy_sabiti_listeye_cevirir_ve_degistirir() {
        let mut p = ornek();
        p.sahneler[0].kayma = 2.0;
        p.sahneler[0].katmanlar[0].x = Anim::Sabit(100.0);
        k_uygula(&mut p, json!({"komut": "anahtar_koy", "sahne": "a", "katman": "logo", "alan": "x", "t": 1.0, "deger": 0.5}));
        let Anim::Anahtarlar(v) = &p.sahneler[0].katmanlar[0].x else { panic!("liste bekleniyordu") };
        assert_eq!(v.iter().map(|a| a.t).collect::<Vec<_>>(), vec![0.0, 3.0]);
        assert_eq!(p.sahneler[0].katmanlar[0].x.deger(0.0), 100.0);
        assert_eq!(p.sahneler[0].katmanlar[0].x.deger(3.0), 0.5);
        // 1/60 sn içindeki anahtar değişir, yenisi eklenmez.
        k_uygula(&mut p, json!({"komut": "anahtar_koy", "sahne": "a", "katman": "logo", "alan": "x", "t": 1.01, "deger": 0.7, "yumusak": true}));
        let Anim::Anahtarlar(v) = &p.sahneler[0].katmanlar[0].x else { panic!() };
        assert_eq!(v.len(), 2);
        assert_eq!(v[1].d, 0.7);
        assert_eq!(v[1].e, Yumusatma::Yumusak);
        // Ölçek iki eksene birden yazılır.
        // Kayma 2 sn: sahne saati 0 anahtarı süren saati 2'ye konur.
        k_uygula(&mut p, json!({"komut": "anahtar_koy", "sahne": "a", "katman": "logo", "alan": "olcek", "t": 0.0, "deger": 3.0}));
        assert_eq!(p.sahneler[0].katmanlar[0].olcek_y.deger(2.0), 3.0);
        assert_eq!(p.sahneler[0].katmanlar[0].olcek_x.deger(2.0), 3.0);
    }

    fn k_uygula(p: &mut Proje, v: Value) {
        uygula(p, &k(v)).expect("komut uygulanmalı");
    }

    #[test]
    fn sahne_ekle_sirali_kopyala_ve_tekrar() {
        let mut p = ornek();
        k_uygula(&mut p, json!({"komut": "sahne_ekle", "sahne": {"id": "c", "ad": "c", "bas": 5.0, "sure": 4.0}}));
        let kimlikler: Vec<&str> = p.sahneler.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(kimlikler, vec!["a", "c", "b"]);
        assert!(uygula(&mut p, &k(json!({"komut": "sahne_ekle", "sahne": {"id": "a", "ad": "a", "bas": 0.0, "sure": 1.0}}))).is_err());
        k_uygula(&mut p, json!({"komut": "sahne_kopyala", "sahne": "a", "yeni_id": "a2", "bas": 30.0}));
        let son = p.sahneler.last().unwrap();
        assert_eq!((son.id.as_str(), son.bas, son.katmanlar.len()), ("a2", 30.0, 1));
        assert!(uygula(&mut p, &k(json!({"komut": "sahne_kopyala", "sahne": "a", "yeni_id": "b", "bas": 1.0}))).is_err());
        k_uygula(&mut p, json!({"komut": "sahne_degistir", "sahne": "c", "alan": "bas", "deger": 20.0}));
        assert_eq!(p.sahneler.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), vec!["a", "b", "c", "a2"]);
        assert!(uygula(&mut p, &k(json!({"komut": "sahne_degistir", "sahne": "c", "alan": "sure", "deger": 0}))).is_err());
    }

    #[test]
    fn katman_ekle_sirala_sil() {
        let mut p = ornek();
        // Aynı kimlik tekrar edemez.
        assert!(uygula(&mut p, &k(json!({"komut": "katman_ekle", "sahne": "a", "katman": {"id": "logo", "ad": "x", "icerik": {"tur": "duz", "renk": "#000000"}}}))).is_err());
        // Başka bir gruptaki (iç içe) kimlik de çakışmamalı: 'ic' sahne b'nin grubunda.
        assert!(uygula(&mut p, &k(json!({"komut": "katman_ekle", "sahne": "b", "katman": {"id": "ic", "ad": "x", "icerik": {"tur": "duz", "renk": "#000000"}}}))).is_err());
        k_uygula(&mut p, json!({"komut": "katman_ekle", "sahne": "a", "sira": 0, "katman": {"id": "arka", "ad": "Arka", "icerik": {"tur": "duz", "renk": "#000000"}}}));
        assert_eq!(p.sahneler[0].katmanlar[0].id, "arka");
        k_uygula(&mut p, json!({"komut": "katman_sirala", "sahne": "a", "katman": "arka", "sira": 1}));
        assert_eq!(p.sahneler[0].katmanlar[1].id, "arka");
        assert!(uygula(&mut p, &k(json!({"komut": "katman_sirala", "sahne": "a", "katman": "arka", "sira": 5}))).is_err());
        k_uygula(&mut p, json!({"komut": "katman_sil", "sahne": "b", "katman": "ic"}));
        assert!(grup_icindeki_yok(&p));
        assert!(uygula(&mut p, &k(json!({"komut": "katman_sil", "sahne": "b", "katman": "ic"}))).is_err());
    }

    fn grup_icindeki_yok(p: &Proje) -> bool {
        matches!(&p.sahneler[1].katmanlar[0].icerik, Icerik::Grup { katmanlar } if katmanlar.is_empty())
    }

    #[test]
    fn ses_ve_proje_ayarlari() {
        let mut p = ornek();
        assert!(uygula(&mut p, &k(json!({"komut": "ses_klip_ekle", "iz": "Muzik", "klip": {"kaynak": "a.mp3", "bas": 0, "sure": 5}}))).is_err());
        p.ses.push(serde_json::from_value(json!({"ad": "Muzik", "klipler": []})).unwrap());
        k_uygula(&mut p, json!({"komut": "ses_klip_ekle", "iz": "Muzik", "klip": {"kaynak": "a.mp3", "bas": 0, "sure": 5}}));
        k_uygula(&mut p, json!({"komut": "ses_klip_degistir", "iz": "Muzik", "sira": 0, "alan": "sure", "deger": 20}));
        assert_eq!(p.ses[0].klipler[0].sure, 20.0);
        assert!(uygula(&mut p, &k(json!({"komut": "ses_klip_degistir", "iz": "Muzik", "sira": 0, "alan": "fazla", "deger": 1}))).is_err());
        k_uygula(&mut p, json!({"komut": "ses_klip_sil", "iz": "Muzik", "sira": 0}));
        assert!(p.ses[0].klipler.is_empty());
        k_uygula(&mut p, json!({"komut": "proje_degistir", "alan": "fps", "deger": 60}));
        assert_eq!(p.fps, 60.0);
        assert!(uygula(&mut p, &k(json!({"komut": "proje_degistir", "alan": "sahneler", "deger": []}))).is_err());
    }

    #[test]
    fn ozet_pencere_ve_aktif_katmanlar() {
        let mut p = Proje::bos("uzun", 1920, 1080, 30.0);
        for i in 0..50 {
            p.sahneler.push(sahne(&format!("s{i}"), i as f64 * 10.0, json!([{"id": format!("k{i}"), "ad": "K", "icerik": {"tur": "duz", "renk": "#000000"}}])));
        }
        let genel = ozet(&p, None);
        assert!(genel.contains("50 tane, 40 gösteriliyor"));
        assert!(genel.contains("s39") && !genel.contains("s40 |"));
        let t = 255.0;
        let pencere = ozet(&p, Some(t));
        assert!(pencere.contains("- s25 |") && pencere.contains("s25 | s25"), "{pencere}");
        assert!(pencere.contains("Aktif sahne \"s25\""));
        assert!(pencere.contains("k25 | K | duz"));
    }
}
