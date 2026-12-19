//! Çıktı biçimleri: SRT, WebVTT (VTT), kelime zamanlı Raven karaoke JSON'u ve zaman biçimlendirme.

use crate::bolme::{Satir, karaoke_kelimeleri};

/// Saniyeyi SRT zamanına çevirir: `SS:DD:SS,mmm`.
pub fn srt_zaman(sn: f64) -> String {
    let ms = (sn.max(0.0) * 1000.0).round() as u64;
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, (ms / 60_000) % 60, (ms / 1000) % 60, ms % 1000)
}

/// Saniyeyi WebVTT zamanına çevirir: `SS:DD:SS.mmm`.
pub fn vtt_zaman(sn: f64) -> String {
    srt_zaman(sn).replace(',', ".")
}

/// Kullanıcıya gösterilen kısa zaman: `dk:ss.ss` ya da `ss.ss sn`.
pub fn kisa_zaman(sn: f64) -> String {
    let sn = sn.max(0.0);
    let dk = (sn / 60.0).floor() as u64;
    let kalan = sn - dk as f64 * 60.0;
    if dk > 0 { format!("{dk}:{kalan:05.2}") } else { format!("{kalan:.2} sn") }
}

/// SRT metni. Numaralar 1'den başlar; boş satırlar atlanır.
pub fn srt_yaz(satirlar: &[Satir]) -> String {
    let mut s = String::new();
    let mut no = 0usize;
    for x in satirlar {
        let satirlar_metin = x.satirlar();
        if satirlar_metin.is_empty() {
            continue;
        }
        no += 1;
        s.push_str(&format!("{no}\n{} --> {}\n{}\n\n", srt_zaman(x.bas), srt_zaman(x.son), satirlar_metin.join("\n")));
    }
    s
}

/// WebVTT metni (`WEBVTT` başlığıyla).
pub fn vtt_yaz(satirlar: &[Satir]) -> String {
    let mut s = String::from("WEBVTT\n\n");
    for x in satirlar {
        let satirlar_metin = x.satirlar();
        if satirlar_metin.is_empty() {
            continue;
        }
        s.push_str(&format!("{} --> {}\n{}\n\n", vtt_zaman(x.bas), vtt_zaman(x.son), satirlar_metin.join("\n")));
    }
    s
}

/// Raven karaoke biçimi: `{"model","dil","sure","kelimeler":[{"w","bas","bitis","satir_sonu"}]}`.
pub fn json_yaz(satirlar: &[Satir], sure: f64, dil: Option<&str>, model: &str) -> String {
    let deger = serde_json::json!({
        "model": model,
        "dil": dil,
        "sure": sure,
        "kelimeler": karaoke_kelimeleri(satirlar),
    });
    serde_json::to_string_pretty(&deger).unwrap_or_default() + "\n"
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::model::Kelime;

    fn satir(bas: f64, son: f64, metin: &str) -> Satir {
        Satir {
            bas,
            son,
            metin: metin.into(),
            kelimeler: vec![Kelime { w: metin.replace('\n', " "), bas, bitis: son }],
        }
    }

    #[test]
    fn srt_zaman_bicimi() {
        assert_eq!(srt_zaman(0.0), "00:00:00,000");
        assert_eq!(srt_zaman(1.5), "00:00:01,500");
        assert_eq!(srt_zaman(61.25), "00:01:01,250");
        assert_eq!(srt_zaman(3661.9994), "01:01:01,999");
    }

    #[test]
    fn vtt_zaman_bicimi() {
        assert_eq!(vtt_zaman(0.0), "00:00:00.000");
        assert_eq!(vtt_zaman(61.25), "00:01:01.250");
    }

    #[test]
    fn kisa_zaman_bicimi() {
        assert_eq!(kisa_zaman(2.5), "2.50 sn");
        assert_eq!(kisa_zaman(62.5), "1:02.50");
    }

    #[test]
    fn srt_metni_dogru() {
        let satirlar = vec![satir(0.0, 1.0, "Gol oldu."), satir(1.5, 2.75, "Iki\nsatir")];
        let s = srt_yaz(&satirlar);
        assert_eq!(s, "1\n00:00:00,000 --> 00:00:01,000\nGol oldu.\n\n2\n00:00:01,500 --> 00:00:02,750\nIki\nsatir\n\n");
    }

    #[test]
    fn vtt_metni_dogru() {
        let satirlar = vec![satir(0.0, 1.0, "Gol oldu.")];
        let s = vtt_yaz(&satirlar);
        assert_eq!(s, "WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nGol oldu.\n\n");
    }

    #[test]
    fn json_kelimeler_ve_alanlar() {
        let s = satir(0.0, 1.0, "Gol");
        let j = json_yaz(&[s], 1.0, Some("tr"), "small");
        let v: serde_json::Value = serde_json::from_str(&j).unwrap();
        assert_eq!(v["dil"], "tr");
        assert_eq!(v["model"], "small");
        let k = &v["kelimeler"][0];
        assert_eq!(k["w"], "Gol");
        assert_eq!(k["bas"], 0.0);
        assert_eq!(k["bitis"], 1.0);
        assert_eq!(k["satir_sonu"], true);
    }

    #[test]
    fn bos_satir_srt_de_atlanir() {
        let s = srt_yaz(&[satir(0.0, 1.0, "  "), satir(1.0, 2.0, "Var")]);
        assert!(s.starts_with("1\n00:00:01,000 --> 00:00:02,000\nVar"));
    }
}
