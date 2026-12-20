//! `yt-dlp -J` çıktısını okur: başlık, süre, kanal, küçük resim, biçimler ve oynatma listesi öğeleri.

use raven_dil::t;
use anyhow::{Context, Result, anyhow};
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bicim {
    pub bicim_id: String,
    pub cozunurluk: String,
    pub genislik: Option<u32>,
    pub yukseklik: Option<u32>,
    pub kodek: String,
    pub ses_kodek: Option<String>,
    pub boyut_mb: Option<f64>,
    pub not: Option<String>,
}

impl Bicim {
    pub fn ses_mi(&self) -> bool {
        self.yukseklik.is_none() && self.genislik.is_none()
    }

    /// "1920x1080 · h264 · 12,5 MB" gibi tek satır.
    pub fn yazi(&self) -> String {
        let mut p = Vec::new();
        p.push(if self.ses_mi() { "ses".to_string() } else { self.cozunurluk.clone() });
        if !self.kodek.is_empty() {
            p.push(self.kodek.clone());
        }
        if let Some(s) = self.ses_kodek.as_deref().filter(|s| !s.is_empty()) {
            if !self.ses_mi() {
                p.push(s.to_string());
            }
        }
        if let Some(m) = self.boyut_mb {
            p.push(format!("{m:.1} MB").replace('.', ","));
        }
        if let Some(n) = self.not.as_deref().filter(|n| !n.is_empty()) {
            p.push(n.to_string());
        }
        p.join(" · ")
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OgeOzeti {
    pub id: String,
    pub url: String,
    pub baslik: String,
    pub sure: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoBilgi {
    pub id: String,
    pub baslik: String,
    pub sure: f64,
    pub kanal: String,
    pub kucuk_resim: String,
    /// Denenecek küçük resim adresleri (ilki çalışmazsa sıradaki).
    pub kucuk_adaylar: Vec<String>,
    pub web_url: String,
    pub bicimler: Vec<Bicim>,
    pub oynatma_listesi: Vec<OgeOzeti>,
    pub oynatma_listesi_mi: bool,
}

fn metin(v: &Value, alan: &str) -> Option<String> {
    v.get(alan).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn sayi(v: &Value, alan: &str) -> Option<f64> {
    v.get(alan).and_then(Value::as_f64).filter(|x| x.is_finite())
}

fn bicim_oku(v: &Value) -> Bicim {
    let genislik = v.get("width").and_then(Value::as_u64).map(|x| x as u32);
    let yukseklik = v.get("height").and_then(Value::as_u64).map(|x| x as u32);
    let cozunurluk = match (genislik, yukseklik) {
        (Some(g), Some(y)) => format!("{g}x{y}"),
        _ => metin(v, "resolution").unwrap_or_else(|| "ses".to_string()),
    };
    let vcodek = metin(v, "vcodec").filter(|s| s != "none");
    let acodek = metin(v, "acodec").filter(|s| s != "none");
    let kodek = vcodek.clone().or_else(|| acodek.clone()).unwrap_or_default();
    let boyut = sayi(v, "filesize").or_else(|| sayi(v, "filesize_approx")).map(|b| b / (1024.0 * 1024.0));
    Bicim {
        bicim_id: metin(v, "format_id").unwrap_or_default(),
        cozunurluk,
        genislik,
        yukseklik,
        kodek,
        ses_kodek: if vcodek.is_some() { acodek } else { None },
        boyut_mb: boyut,
        not: metin(v, "format_note"),
    }
}

fn oge_oku(v: &Value) -> OgeOzeti {
    let id = metin(v, "id").unwrap_or_default();
    let url = metin(v, "webpage_url")
        .or_else(|| metin(v, "url").filter(|u| u.starts_with("http")))
        .or_else(|| metin(v, "url"))
        .unwrap_or_default();
    OgeOzeti {
        id,
        url,
        baslik: metin(v, "title").unwrap_or_else(|| t!("untitled", "başlıksız").to_string()),
        sure: sayi(v, "duration").unwrap_or(0.0),
    }
}

/// Küçük resim adayları: önce "thumbnail", sonra tercih ve genişliğe göre sıralı liste; YouTube'da hqdefault yedek.
fn kucuk_adaylar(v: &Value) -> Vec<String> {
    let mut l: Vec<(f64, f64, String)> = v
        .get("thumbnails")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    let u = metin(x, "url")?;
                    Some((x.get("preference").and_then(Value::as_f64).unwrap_or(0.0), x.get("width").and_then(Value::as_f64).unwrap_or(0.0), u))
                })
                .collect()
        })
        .unwrap_or_default();
    l.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.total_cmp(&a.1)));
    let mut sonuc: Vec<String> = Vec::new();
    if let Some(t) = metin(v, "thumbnail") {
        sonuc.push(t);
    }
    for (_, _, u) in l {
        if !sonuc.contains(&u) {
            sonuc.push(u);
        }
    }
    let web = metin(v, "webpage_url").unwrap_or_default();
    if let Some(id) = metin(v, "id").filter(|_| web.contains("youtube.com") || web.contains("youtu.be")) {
        sonuc.push(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));
    }
    sonuc.truncate(8);
    sonuc
}

fn kucuk_resim(v: &Value) -> String {
    if let Some(t) = metin(v, "thumbnail") {
        return t;
    }
    v.get("thumbnails")
        .and_then(Value::as_array)
        .and_then(|l| l.iter().rev().find_map(|x| metin(x, "url")))
        .unwrap_or_default()
}

/// `yt-dlp -J` JSON metnini okur.
pub fn coz(json: &str) -> Result<VideoBilgi> {
    let v: Value = serde_json::from_str(json).context(t!("yt-dlp output is not JSON", "yt-dlp çıktısı JSON değil"))?;
    if let Some(hata) = metin_alan(&v, "error") {
        return Err(anyhow!(hata));
    }
    let tur = metin(&v, "_type").unwrap_or_else(|| "video".to_string());
    let mut b = VideoBilgi {
        id: metin(&v, "id").unwrap_or_default(),
        baslik: metin(&v, "title").unwrap_or_else(|| t!("untitled", "başlıksız").to_string()),
        sure: sayi(&v, "duration").unwrap_or(0.0),
        kanal: metin(&v, "channel").or_else(|| metin(&v, "uploader")).unwrap_or_default(),
        kucuk_resim: kucuk_resim(&v),
        kucuk_adaylar: kucuk_adaylar(&v),
        web_url: metin(&v, "webpage_url").unwrap_or_default(),
        bicimler: Vec::new(),
        oynatma_listesi: Vec::new(),
        oynatma_listesi_mi: tur == "playlist" || tur == "multi_video",
    };
    if let Some(l) = v.get("formats").and_then(Value::as_array) {
        b.bicimler = l.iter().map(bicim_oku).collect();
    }
    if let Some(l) = v.get("entries").and_then(Value::as_array) {
        b.oynatma_listesi = l.iter().filter(|x| x.is_object()).map(oge_oku).collect();
        if !b.oynatma_listesi.is_empty() && b.bicimler.is_empty() {
            b.oynatma_listesi_mi = true;
        }
    }
    Ok(b)
}

fn metin_alan(v: &Value, alan: &str) -> Option<String> {
    v.get(alan).and_then(Value::as_str).map(str::to_string)
}

/// Bilgiyi yazdırılacak düz metne çevirir (komut satırı `--bilgi`).
pub fn yaz(b: &VideoBilgi) -> String {
    let mut s = String::new();
    s.push_str(&format!("Başlık: {}\n", b.baslik));
    if !b.kanal.is_empty() {
        s.push_str(&format!("Kanal: {}\n", b.kanal));
    }
    if b.sure > 0.0 {
        s.push_str(&format!("Süre: {}\n", sure_yazi(b.sure)));
    }
    if !b.kucuk_resim.is_empty() {
        s.push_str(&format!("Küçük resim: {}\n", b.kucuk_resim));
    }
    if b.oynatma_listesi_mi {
        s.push_str(&format!("Oynatma listesi: {} öğe\n", b.oynatma_listesi.len()));
        for (i, o) in b.oynatma_listesi.iter().enumerate() {
            let sure = if o.sure > 0.0 { format!(" ({})", sure_yazi(o.sure)) } else { String::new() };
            s.push_str(&format!("  {}. {}{}\n     {}\n", i + 1, o.baslik, sure, o.url));
        }
        return s;
    }
    if b.bicimler.is_empty() {
        s.push_str("Biçim yok.\n");
    } else {
        s.push_str("Biçimler:\n");
        for f in &b.bicimler {
            s.push_str(&format!("  {:>6}  {}\n", f.bicim_id, f.yazi()));
        }
    }
    s
}

pub fn sure_yazi(t: f64) -> String {
    let s = t.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn video_json() {
        let j = r#"{
            "id":"abc","title":"Maç Özeti","duration":95.5,"channel":"Spor",
            "thumbnail":"https://x/t.jpg","webpage_url":"https://youtu.be/abc",
            "formats":[
              {"format_id":"137","width":1920,"height":1080,"vcodec":"avc1.640028","acodec":"none","filesize":52428800,"format_note":"1080p"},
              {"format_id":"140","vcodec":"none","acodec":"mp4a.40.2","filesize_approx":1572864}
            ]}"#;
        let b = coz(j).unwrap();
        assert_eq!(b.baslik, "Maç Özeti");
        assert_eq!(b.sure, 95.5);
        assert_eq!(b.kanal, "Spor");
        assert!(!b.oynatma_listesi_mi);
        assert_eq!(b.bicimler.len(), 2);
        assert_eq!(b.bicimler[0].cozunurluk, "1920x1080");
        assert_eq!(b.bicimler[0].kodek, "avc1.640028");
        assert_eq!(b.bicimler[0].boyut_mb, Some(50.0));
        assert!(!b.bicimler[0].ses_mi());
        assert!(b.bicimler[1].ses_mi());
        assert_eq!(b.bicimler[1].kodek, "mp4a.40.2");
        assert!(b.bicimler[1].yazi().starts_with("ses · mp4a"));
    }

    #[test]
    fn liste_json() {
        let j = r#"{"_type":"playlist","title":"Liste","entries":[
            {"id":"a","url":"https://youtu.be/a","title":"Bir","duration":10},
            {"id":"b","webpage_url":"https://youtu.be/b","title":"İki"}
        ]}"#;
        let b = coz(j).unwrap();
        assert!(b.oynatma_listesi_mi);
        assert_eq!(b.oynatma_listesi.len(), 2);
        assert_eq!(b.oynatma_listesi[0].baslik, "Bir");
        assert_eq!(b.oynatma_listesi[0].sure, 10.0);
        assert_eq!(b.oynatma_listesi[1].url, "https://youtu.be/b");
    }

    #[test]
    fn hata_json() {
        assert!(coz(r#"{"error":"Video unavailable"}"#).is_err());
        assert!(coz("bu json değil").is_err());
    }
}
