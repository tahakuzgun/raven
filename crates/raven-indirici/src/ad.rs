//! Windows'ta dosya adı temizleme ve şablon çözme. Türkçe harfler korunur; yalnızca
//! Windows'un yasakladığı karakterler boşluğa çevrilir, son boşluk ve noktalar atılır.

use crate::bilgi::VideoBilgi;
use std::path::{Path, PathBuf};

/// Şablon değişkenleri için gereken alanlar.
#[derive(Clone, Debug, Default)]
pub struct AdBilgisi {
    pub baslik: String,
    pub id: String,
    pub kanal: String,
}

impl From<&VideoBilgi> for AdBilgisi {
    fn from(b: &VideoBilgi) -> Self {
        Self { baslik: b.baslik.clone(), id: b.id.clone(), kanal: b.kanal.clone() }
    }
}

const YASAK: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

fn rezerve_ad(ad: &str) -> bool {
    let govde = ad.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    matches!(govde.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (govde.len() == 4
            && (govde.starts_with("COM") || govde.starts_with("LPT"))
            && govde.as_bytes()[3].is_ascii_digit()
            && govde.as_bytes()[3] != b'0')
}

/// Dosya adını Windows için temizler: yasak karakterler ve denetim karakterleri boşluk olur,
/// arka arkaya gelen boşluklar tekile iner, baştaki/sondaki boşluk ve noktalar atılır,
/// ayrılmış aygıt adlarına (`CON`, `NUL`, `COM1`...) alt çizgi eklenir. Türkçe harflere dokunulmaz.
pub fn temizle(ad: &str) -> String {
    let mut s = String::with_capacity(ad.len());
    let mut bosluk = true;
    for c in ad.chars() {
        let degis = c.is_control() || YASAK.contains(&c) || c == '\u{feff}';
        if degis || c.is_whitespace() {
            if !bosluk {
                s.push(' ');
                bosluk = true;
            }
        } else {
            s.push(c);
            bosluk = false;
        }
    }
    let mut s = s.trim_matches(|c: char| c == ' ' || c == '.').to_string();
    if s.is_empty() {
        return "video".to_string();
    }
    if rezerve_ad(&s) {
        s.insert(0, '_');
    }
    if s.chars().count() > 150 {
        s = s.chars().take(150).collect();
        s = s.trim_end_matches(|c: char| c == ' ' || c == '.').to_string();
        if s.is_empty() {
            s = "video".to_string();
        }
    }
    s
}

const EXT_ISARET: char = '\u{E000}';

/// Şablonu bilgiyle doldurur. `%(ext)s` yt-dlp için olduğu gibi bırakılır; şablonda yoksa
/// eklenmez (indirme hedefi oluştururken `hedef_sablonu` ekler).
pub fn sablon_coz(sablon: &str, b: &AdBilgisi) -> String {
    let mut s = sablon.replace("%(ext)s", &EXT_ISARET.to_string());
    for (k, v) in [
        ("%(title)s", temizle(&b.baslik)),
        ("%(id)s", temizle(&b.id)),
        ("%(uploader)s", temizle(&b.kanal)),
        ("%(channel)s", temizle(&b.kanal)),
    ] {
        s = s.replace(k, &v);
    }
    // Tanınmayan yt-dlp değişkenlerini boşalt.
    while let Some(bas) = s.find("%(") {
        let Some(bit) = s[bas + 2..].find(')') else { break };
        let son = bas + 2 + bit + 1;
        let devam = s[son..].starts_with('s');
        let son = if devam { son + 1 } else { son };
        s.replace_range(bas..son, "");
    }
    // Özel kare işareti temizlemeden geçer; böylece uzantıdan önceki nokta korunur.
    let sonuc = temizle(&s).replace(EXT_ISARET, "%(ext)s");
    if sonuc.is_empty() {
        "video%(ext)s".to_string()
    } else {
        sonuc
    }
}

/// yt-dlp'ye verilecek tam çıktı şablonu (klasör + temizlenmiş ad + `%(ext)s`).
pub fn hedef_sablonu(klasor: &Path, sablon: &str, b: &AdBilgisi) -> PathBuf {
    let coz = sablon_coz(sablon, b);
    let ad = if coz.contains("%(ext)s") { coz } else { format!("{coz}.%(ext)s") };
    klasor.join(ad)
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn yasak_karakterler_ve_turkce() {
        assert_eq!(temizle("Şampiyonlar Ligi: Ağustos/Özet?"), "Şampiyonlar Ligi Ağustos Özet");
        assert_eq!(temizle("  ...a\\b|c<d>e\"f*g... "), "a b c d e f g");
        assert_eq!(temizle("ÇĞİÖŞÜ çğıöşü"), "ÇĞİÖŞÜ çğıöşü");
    }

    #[test]
    fn bos_ve_ayrilmis_adlar() {
        assert_eq!(temizle(":::"), "video");
        assert_eq!(temizle("CON"), "_CON");
        assert_eq!(temizle("con.txt"), "_con.txt");
        assert_eq!(temizle("COM1"), "_COM1");
        assert_eq!(temizle("COM10"), "COM10");
        assert_eq!(temizle("NUL.jpg"), "_NUL.jpg");
    }

    #[test]
    fn uzun_ad_kisalir() {
        let ad = "a".repeat(300);
        assert_eq!(temizle(&ad).chars().count(), 150);
    }

    #[test]
    fn sablon_degiskenleri() {
        let b = AdBilgisi { baslik: "Maç: 2/1 Özet?".into(), id: "abc123".into(), kanal: "Kanal/Ad".into() };
        assert_eq!(sablon_coz("%(title)s", &b), "Maç 2 1 Özet");
        assert_eq!(sablon_coz("%(uploader)s - %(title)s [%(id)s]", &b), "Kanal Ad - Maç 2 1 Özet [abc123]");
        assert_eq!(sablon_coz("%(title)s.%(ext)s", &b), "Maç 2 1 Özet.%(ext)s");
        assert_eq!(sablon_coz("%(bilinmeyen)s%(title)s", &b), "Maç 2 1 Özet");
        assert_eq!(hedef_sablonu(Path::new("C:/x"), "%(title)s", &b), PathBuf::from("C:/x").join("Maç 2 1 Özet.%(ext)s"));
        assert_eq!(hedef_sablonu(Path::new("C:/x"), "%(title)s.%(ext)s", &b), PathBuf::from("C:/x").join("Maç 2 1 Özet.%(ext)s"));
    }
}
