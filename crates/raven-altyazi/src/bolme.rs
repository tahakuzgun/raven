//! Kelime zamanlarından altyazı satırları üretir: en çok 2 satır, satır başına en çok 32 karakter,
//! okuma hızı sınırı (en az süre), cümle sonlarında ve uzun boşluklarda bölme.
//! Ayrıca Raven karaoke JSON biçimi için düz kelime listesi (`w`, `bas`, `bitis`, `satir_sonu`) üretir.

use crate::model::Kelime;
use serde::Serialize;

/// Bir altyazı satırındaki en fazla karakter.
pub const SATIR_KARAKTER: usize = 32;
/// Bir altyazıda en fazla satır.
pub const EN_FAZLA_SATIR: usize = 2;
/// Okuma hızı sınırı (karakter/sn): satırın süresi en az `karakter / OKUMA_HIZI` olmalı.
pub const OKUMA_HIZI: f64 = 21.0;
/// Tek altyazının en uzun süresi (sn); aşarsa sonraki kelimeden yeni satır başlar.
pub const EN_UZUN_SN: f64 = 6.0;
/// Kelimeler arası bu süreden (sn) uzun boşlukta yeni altyazı başlar.
pub const BOSLUK_BOL: f64 = 0.7;

#[derive(Clone, Debug, PartialEq)]
pub struct Satir {
    pub bas: f64,
    pub son: f64,
    /// Görünen metin; iki satır varsa arasında '\n' bulunur. Panelde düzenlenebilir.
    pub metin: String,
    /// Yazıya çevirmeden gelen orijinal kelimeler ve zamanları.
    pub kelimeler: Vec<Kelime>,
}

impl Satir {
    /// Ekranda gösterilecek satırlar: metinde '\n' varsa onlar, yoksa 32 karaktere sarılır.
    pub fn satirlar(&self) -> Vec<String> {
        if self.metin.contains('\n') {
            self.metin.lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
        } else {
            satirlara_bol(self.metin.trim(), SATIR_KARAKTER)
        }
    }
}

/// Metni kelime sınırlarından, satır başına en çok `en` karakter olacak biçimde böler.
/// Tek kelime `en`'den uzunsa kendi satırında kalır. İki satır çıkarsa uzunlukları dengelenir.
pub fn satirlara_bol(metin: &str, en: usize) -> Vec<String> {
    let en = en.max(1);
    let kelimeler: Vec<&str> = metin.split_whitespace().collect();
    if kelimeler.is_empty() {
        return Vec::new();
    }
    let mut satirlar: Vec<String> = Vec::new();
    let mut simdi = String::new();
    for k in &kelimeler {
        if simdi.is_empty() {
            simdi.push_str(k);
        } else if simdi.chars().count() + 1 + k.chars().count() <= en {
            simdi.push(' ');
            simdi.push_str(k);
        } else {
            satirlar.push(std::mem::take(&mut simdi));
            simdi.push_str(k);
        }
    }
    if !simdi.is_empty() {
        satirlar.push(simdi);
    }
    if satirlar.len() == 2 {
        let n = kelimeler.len();
        let mevcut = satirlar[0].chars().count().max(satirlar[1].chars().count());
        let mut en_iyi = mevcut;
        let mut bolum = None;
        for j in 1..n {
            let (a, b) = (kelimeler[..j].join(" "), kelimeler[j..].join(" "));
            let (la, lb) = (a.chars().count(), b.chars().count());
            if la <= en && lb <= en {
                let skor = la.max(lb);
                if skor < en_iyi {
                    en_iyi = skor;
                    bolum = Some((a, b));
                }
            }
        }
        if let Some((a, b)) = bolum {
            satirlar = vec![a, b];
        }
    }
    satirlar
}

fn cumle_bitti(kelime: &str) -> bool {
    let t = kelime.trim_end_matches(|c: char| matches!(c, '"' | '\'' | ')' | ']' | '»' | '”' | '’'));
    matches!(t.chars().last(), Some('.' | '!' | '?' | '…'))
}

fn birlestir(kelimeler: &[Kelime]) -> String {
    kelimeler.iter().map(|k| k.w.trim()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

fn karakter_sayisi(metin: &str) -> usize {
    metin.chars().filter(|c| *c != '\n').count()
}

/// Kelimeleri altyazı satırlarına böler: cümle sonu, uzun boşluk, süre ya da satır sınırında yeni satır açar,
/// sonra okuma hızı için süreyi (ve gerekirse başlangıcı) boşluğa doğru genişletir.
pub fn satirlar_uret(kelimeler: &[Kelime]) -> Vec<Satir> {
    let temiz: Vec<Kelime> = kelimeler
        .iter()
        .filter_map(|k| {
            let w = k.w.trim();
            if w.is_empty() {
                return None;
            }
            let bas = k.bas.max(0.0);
            Some(Kelime { w: w.to_string(), bas, bitis: k.bitis.max(bas) })
        })
        .collect();
    let mut gruplar: Vec<Vec<Kelime>> = Vec::new();
    let mut gecerli: Vec<Kelime> = Vec::new();
    for k in temiz {
        if gecerli.is_empty() {
            gecerli.push(k);
            continue;
        }
        let onceki = gecerli.last().expect("bos degil");
        let bosluk = k.bas - onceki.bitis;
        let aday = format!("{} {}", birlestir(&gecerli), k.w);
        let satirlar = satirlara_bol(&aday, SATIR_KARAKTER);
        let sure = k.bitis - gecerli[0].bas;
        if bosluk > BOSLUK_BOL || cumle_bitti(&onceki.w) || satirlar.len() > EN_FAZLA_SATIR || sure > EN_UZUN_SN {
            gruplar.push(std::mem::take(&mut gecerli));
        }
        gecerli.push(k);
    }
    if !gecerli.is_empty() {
        gruplar.push(gecerli);
    }
    let mut satirlar: Vec<Satir> = gruplar
        .into_iter()
        .map(|kelimeler| {
            let ham = birlestir(&kelimeler);
            let cizgiler = satirlara_bol(&ham, SATIR_KARAKTER);
            let metin = cizgiler.join("\n");
            let bas = kelimeler[0].bas;
            let son = kelimeler.last().map_or(bas, |k| k.bitis.max(bas));
            Satir { bas, son, metin, kelimeler }
        })
        .collect();
    okuma_hizi_duzelt(&mut satirlar);
    satirlar
}

fn okuma_hizi_duzelt(satirlar: &mut [Satir]) {
    for i in 0..satirlar.len() {
        let karakter = karakter_sayisi(&satirlar[i].metin).max(1);
        let gerek = karakter as f64 / OKUMA_HIZI;
        let bas = satirlar[i].bas;
        if satirlar[i].son - bas >= gerek {
            continue;
        }
        let en_son = satirlar.get(i + 1).map_or(f64::MAX, |s| s.bas - 0.04);
        if en_son > bas {
            let hedef = (bas + gerek).min(en_son);
            if hedef > satirlar[i].son {
                satirlar[i].son = hedef;
            }
        }
        let kalan = gerek - (satirlar[i].son - bas);
        if kalan > 0.0 {
            let en_erken = if i == 0 { 0.0 } else { satirlar[i - 1].son + 0.04 };
            let yeni_bas = (bas - kalan).max(en_erken.min(bas));
            if yeni_bas < bas {
                satirlar[i].bas = yeni_bas;
            }
        }
    }
}

/// Panelde düzenlenen satır metnini kelime zamanlarıyla eşler: kelime sayısı aynıysa orijinal zamanları
/// korur, değiştiyse süreyi karakter uzunluğuna göre kelimelere paylaştırır.
pub fn kelimeleri_esle(s: &Satir) -> Vec<Kelime> {
    let yeni: Vec<&str> = s.metin.split_whitespace().collect();
    if yeni.is_empty() {
        return Vec::new();
    }
    if yeni.len() == s.kelimeler.len() {
        return s
            .kelimeler
            .iter()
            .zip(&yeni)
            .map(|(o, w)| Kelime { w: (*w).to_string(), bas: o.bas, bitis: o.bitis })
            .collect();
    }
    let toplam: usize = yeni.iter().map(|w| w.chars().count().max(1)).sum::<usize>().max(1);
    let sure = (s.son - s.bas).max(0.001);
    let mut t = s.bas;
    let mut out = Vec::with_capacity(yeni.len());
    for w in &yeni {
        let pay = w.chars().count().max(1) as f64 / toplam as f64 * sure;
        out.push(Kelime { w: (*w).to_string(), bas: t, bitis: t + pay });
        t += pay;
    }
    out
}

/// Raven karaoke JSON'unun tek kelimesi (`crates/yardimci/src/kisa.rs` `altyazi` komutunun beklediği biçim).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct JsonKelime {
    pub w: String,
    pub bas: f64,
    pub bitis: f64,
    pub satir_sonu: bool,
}

/// Tüm satırların kelimelerini tek düz listede, satır sonlarında `satir_sonu: true` ile döndürür.
pub fn karaoke_kelimeleri(satirlar: &[Satir]) -> Vec<JsonKelime> {
    let mut out = Vec::new();
    for s in satirlar {
        let kelimeler = kelimeleri_esle(s);
        let cizgiler = s.satirlar();
        let mut sinirlar: Vec<usize> = Vec::with_capacity(cizgiler.len());
        let mut toplam = 0usize;
        for c in &cizgiler {
            toplam += c.split_whitespace().count();
            sinirlar.push(toplam);
        }
        let eslesir = toplam == kelimeler.len();
        for (i, k) in kelimeler.iter().enumerate() {
            let satir_sonu = if eslesir { sinirlar.contains(&(i + 1)) } else { i + 1 == kelimeler.len() };
            out.push(JsonKelime { w: k.w.clone(), bas: k.bas, bitis: k.bitis, satir_sonu });
        }
    }
    out
}

#[cfg(test)]
mod test {
    use super::*;

    fn k(w: &str, bas: f64, bitis: f64) -> Kelime {
        Kelime { w: w.into(), bas, bitis }
    }

    #[test]
    fn satir_bosluklardan_bolunur_ve_kelimeler_bozulmaz() {
        let s = satirlara_bol("yerden cevirdi sut", 10);
        assert_eq!(s, vec!["yerden".to_string(), "cevirdi".to_string(), "sut".to_string()]);
        assert_eq!(s.join(" "), "yerden cevirdi sut");
    }

    #[test]
    fn satir_en_fazla_sinirda_kalir() {
        let metin = "bir iki uc dort bes alti yedi sekiz dokuz on bir";
        let s = satirlara_bol(metin, 16);
        for l in &s {
            // tek kelime 16'dan uzun degilse sinir asilmaz
            assert!(l.chars().count() <= 16, "uzun satir: {l}");
        }
        assert_eq!(s.join(" "), metin);
    }

    #[test]
    fn iki_satir_dengelenir() {
        let s = satirlara_bol("kaleci Gianniotis topu kornere celdi", 32);
        assert_eq!(s.len(), 2);
        assert!(s.iter().all(|l| l.chars().count() <= 32));
        assert!(s[0].chars().count() <= 32 && s[1].chars().count() <= 32);
    }

    #[test]
    fn uzun_kelime_kendi_satirinda_kalir() {
        let s = satirlara_bol("cok uzun bir kelime", 6);
        assert!(s.contains(&"kelime".to_string()));
        assert_eq!(s.join(" "), "cok uzun bir kelime");
    }

    #[test]
    fn cumle_sonunda_yeni_satir_baslar() {
        let kelimeler = vec![k("Gol", 0.0, 0.3), k("oldu.", 0.3, 0.6), k("Simdi", 0.6, 0.9), k("basliyor", 0.9, 1.4)];
        let s = satirlar_uret(&kelimeler);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].metin, "Gol oldu.");
        assert_eq!(s[1].metin, "Simdi basliyor");
    }

    #[test]
    fn boslukta_yeni_satir_baslar() {
        let kelimeler = vec![k("bir", 0.0, 0.3), k("iki", 0.3, 0.6), k("uc", 1.8, 2.1)];
        let s = satirlar_uret(&kelimeler);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].metin, "bir iki");
        assert_eq!(s[1].metin, "uc");
    }

    #[test]
    fn en_fazla_iki_satir_ve_32_karakter() {
        let kelimeler: Vec<Kelime> = (0..30).map(|i| k("kelime", i as f64 * 0.5, i as f64 * 0.5 + 0.4)).collect();
        let s = satirlar_uret(&kelimeler);
        assert!(s.len() > 1);
        for x in &s {
            let satirlar = x.satirlar();
            assert!(satirlar.len() <= EN_FAZLA_SATIR, "{} satir: {satirlar:?}", satirlar.len());
            for l in &satirlar {
                assert!(l.chars().count() <= SATIR_KARAKTER, "uzun satir: {l}");
            }
        }
    }

    #[test]
    fn okuma_hizi_icin_sure_uzatilir() {
        // tek kisa kelime cok kisa surede: okuma hizi icin sure uzamali
        let kelimeler = vec![k("Gianniotis", 0.0, 0.1)];
        let s = satirlar_uret(&kelimeler);
        let gerek = 10.0 / OKUMA_HIZI;
        assert!(s[0].son - s[0].bas >= gerek - 1e-6, "sure {} < {gerek}", s[0].son - s[0].bas);
    }

    #[test]
    fn okuma_hizi_satirlar_ust_uste_binmez() {
        let kelimeler = vec![
            k("Gianniotis", 0.0, 0.2),
            k("topu", 0.2, 0.4),
            k("tutuyor.", 0.4, 0.6),
            k("Lukaku", 0.8, 1.0),
        ];
        let s = satirlar_uret(&kelimeler);
        assert_eq!(s.len(), 2);
        assert!(s[0].son <= s[1].bas + 1e-9, "{} > {}", s[0].son, s[1].bas);
    }

    #[test]
    fn karaoke_json_satir_sonu_dogru() {
        let kelimeler = vec![k("Gol", 0.0, 0.3), k("oldu.", 0.3, 0.6), k("Simdi", 0.6, 0.9), k("basliyor", 0.9, 1.4)];
        let s = satirlar_uret(&kelimeler);
        let jk = karaoke_kelimeleri(&s);
        assert_eq!(jk.len(), 4);
        let bayraklar: Vec<bool> = jk.iter().map(|k| k.satir_sonu).collect();
        assert_eq!(bayraklar, vec![false, true, false, true]);
        assert_eq!(jk[1].w, "oldu.");
        assert!((jk[1].bas - 0.3).abs() < 1e-9);
    }

    #[test]
    fn duzenlenen_metin_kelime_zamanlarini_korur() {
        let s = Satir {
            bas: 1.0,
            son: 3.0,
            metin: "yerden cevirdi sut".into(),
            kelimeler: vec![k("yerden", 1.0, 1.5), k("cevirdi", 1.5, 2.2), k("sut", 2.2, 3.0)],
        };
        let es = kelimeleri_esle(&s);
        assert_eq!(es, s.kelimeler);
    }

    #[test]
    fn duzenlenen_metin_kelime_sayisi_degisirse_paylastirilir() {
        let s = Satir {
            bas: 1.0,
            son: 2.0,
            metin: "yerden aldi".into(),
            kelimeler: vec![k("yerden", 1.0, 1.5), k("cevirdi", 1.5, 1.8), k("sut", 1.8, 2.0)],
        };
        let es = kelimeleri_esle(&s);
        assert_eq!(es.len(), 2);
        assert!((es[0].bas - 1.0).abs() < 1e-9);
        assert!((es[1].bitis - 2.0).abs() < 1e-9);
        assert!(es[0].bitis <= es[1].bas + 1e-9);
    }
}
