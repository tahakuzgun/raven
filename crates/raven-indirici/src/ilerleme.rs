//! yt-dlp ilerleme satırlarını ayrıştırır. Satır, `--progress-template` ile sabitlenen
//! `RAVEN|durum|indirilen|toplam|tahmini_toplam|hiz|kalan` biçimindedir.

/// yt-dlp'ye verilen ilerleme şablonu (`--progress-template` değeri).
pub const SABLON: &str = "download:RAVEN|%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s";

#[derive(Clone, Debug, PartialEq)]
pub struct Ilerleme {
    pub durum: String,
    /// 0-100; toplam bilinmiyorsa 0.
    pub yuzde: f32,
    pub indirilen: u64,
    pub toplam: u64,
    /// Bayt/sn.
    pub hiz: Option<f64>,
    /// Kalan saniye.
    pub kalan: Option<u64>,
}

fn sayi(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() || matches!(s.to_ascii_lowercase().as_str(), "na" | "none" | "n/a" | "null") {
        None
    } else {
        s.parse::<f64>().ok()
    }
}

fn bayt(s: &str) -> Option<f64> {
    sayi(s).filter(|x| *x >= 0.0)
}

/// `RAVEN|...` satırını ayrıştırır; başka satırlar için `None`.
pub fn ayristir(satir: &str) -> Option<Ilerleme> {
    let s = satir.trim();
    let govde = s.strip_prefix("RAVEN|").or_else(|| s.split_once("RAVEN|").map(|x| x.1))?;
    let p: Vec<&str> = govde.split('|').collect();
    if p.len() < 6 {
        return None;
    }
    let durum = p[0].trim().to_string();
    let indirilen = bayt(p[1]).unwrap_or(0.0) as u64;
    let toplam = bayt(p[2]).or_else(|| bayt(p[3])).unwrap_or(0.0) as u64;
    let hiz = bayt(p[4]).filter(|x| *x > 0.0);
    let kalan = bayt(p[5]).map(|x| x as u64);
    let yuzde = if durum == "finished" {
        100.0
    } else if toplam > 0 {
        (indirilen as f64 / toplam as f64 * 100.0).clamp(0.0, 100.0) as f32
    } else {
        0.0
    };
    Some(Ilerleme { durum, yuzde, indirilen, toplam, hiz, kalan })
}

pub fn hiz_yazi(hiz: Option<f64>) -> String {
    match hiz {
        Some(h) if h >= 1024.0 * 1024.0 => format!("{:.1} MB/sn", h / (1024.0 * 1024.0)),
        Some(h) if h >= 1024.0 => format!("{:.0} KB/sn", h / 1024.0),
        Some(h) => format!("{h:.0} B/sn"),
        None => "-".to_string(),
    }
}

pub fn kalan_yazi(kalan: Option<u64>) -> String {
    match kalan {
        Some(s) if s >= 3600 => format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60),
        Some(s) => format!("{}:{:02}", s / 60, s % 60),
        None => "-".to_string(),
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn normal_satir() {
        let i = ayristir("RAVEN|downloading|524288|1048576|1048576|262144.0|2").unwrap();
        assert_eq!(i.durum, "downloading");
        assert_eq!(i.yuzde, 50.0);
        assert_eq!(i.indirilen, 524288);
        assert_eq!(i.toplam, 1048576);
        assert_eq!(i.hiz, Some(262144.0));
        assert_eq!(i.kalan, Some(2));
    }

    #[test]
    fn tahmini_toplam_ve_na() {
        let i = ayristir("RAVEN|downloading|100|NA|400|NA|NA").unwrap();
        assert_eq!(i.toplam, 400);
        assert_eq!(i.yuzde, 25.0);
        assert_eq!(i.hiz, None);
        assert_eq!(i.kalan, None);
    }

    #[test]
    fn bitmis_ve_baska_satir() {
        let i = ayristir("RAVEN|finished|1000|1000|NA|NA|0").unwrap();
        assert_eq!(i.yuzde, 100.0);
        assert!(ayristir("[download] Destination: x.mp4").is_none());
        assert!(ayristir("RAVEN|eksik").is_none());
    }

    #[test]
    fn yazilar() {
        assert_eq!(hiz_yazi(Some(2.0 * 1024.0 * 1024.0)), "2.0 MB/sn");
        assert_eq!(hiz_yazi(None), "-");
        assert_eq!(kalan_yazi(Some(65)), "1:05");
        assert_eq!(kalan_yazi(Some(3661)), "1:01:01");
    }
}
