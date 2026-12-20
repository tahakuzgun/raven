//! İndirme ayarları ve yt-dlp komut satırı kurma. Biçim seçimi burada; komut satırı ve
//! panel aynı kuralları kullanır.

use raven_dil::{t, tf};
use crate::ad::{self, AdBilgisi};
use crate::ilerleme;
use anyhow::{Result, bail};
use std::path::PathBuf;
use std::str::FromStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tur {
    Mp4,
    Mp3,
    M4a,
    Wav,
}

impl Tur {
    pub fn ad(self) -> &'static str {
        match self {
            Tur::Mp4 => t!("MP4 (video)", "MP4 (video)"),
            Tur::Mp3 => t!("MP3 (audio)", "MP3 (ses)"),
            Tur::M4a => t!("M4A (audio)", "M4A (ses)"),
            Tur::Wav => t!("WAV (audio)", "WAV (ses)"),
        }
    }
}

impl FromStr for Tur {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        match s.to_ascii_lowercase().as_str() {
            "mp4" | "video" => Ok(Tur::Mp4),
            "mp3" => Ok(Tur::Mp3),
            "m4a" => Ok(Tur::M4a),
            "wav" => Ok(Tur::Wav),
            x => bail!(tf!("unknown format: {x} (mp4, mp3, m4a, wav)", "bilinmeyen biçim: {x} (mp4, mp3, m4a, wav)")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cozunurluk {
    EnIyi,
    P1080,
    P720,
    P480,
}

impl Cozunurluk {
    pub fn yukseklik(self) -> Option<u32> {
        match self {
            Cozunurluk::EnIyi => None,
            Cozunurluk::P1080 => Some(1080),
            Cozunurluk::P720 => Some(720),
            Cozunurluk::P480 => Some(480),
        }
    }
    pub fn ad(self) -> &'static str {
        match self {
            Cozunurluk::EnIyi => t!("Best", "En iyi"),
            Cozunurluk::P1080 => "1080p",
            Cozunurluk::P720 => "720p",
            Cozunurluk::P480 => "480p",
        }
    }
    pub fn secenekler() -> [Cozunurluk; 4] {
        [Cozunurluk::EnIyi, Cozunurluk::P1080, Cozunurluk::P720, Cozunurluk::P480]
    }
}

impl FromStr for Cozunurluk {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "en" | "eniyi" | "en-iyi" | "best" | "0" => Ok(Cozunurluk::EnIyi),
            "1080" | "1080p" => Ok(Cozunurluk::P1080),
            "720" | "720p" => Ok(Cozunurluk::P720),
            "480" | "480p" => Ok(Cozunurluk::P480),
            x => bail!(tf!("resolution must be best, 1080, 720 or 480: {x}", "çözünürlük en, 1080, 720 ya da 480 olmalı: {x}")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mp3Kalite {
    K128,
    K192,
    K320,
}

impl Mp3Kalite {
    pub fn deger(self) -> u16 {
        match self {
            Mp3Kalite::K128 => 128,
            Mp3Kalite::K192 => 192,
            Mp3Kalite::K320 => 320,
        }
    }
    pub fn yt_deger(self) -> &'static str {
        match self {
            Mp3Kalite::K128 => "128K",
            Mp3Kalite::K192 => "192K",
            Mp3Kalite::K320 => "320K",
        }
    }
    pub fn ad(self) -> &'static str {
        match self {
            Mp3Kalite::K128 => "128 kb/s",
            Mp3Kalite::K192 => "192 kb/s",
            Mp3Kalite::K320 => "320 kb/s",
        }
    }
    pub fn secenekler() -> [Mp3Kalite; 3] {
        [Mp3Kalite::K128, Mp3Kalite::K192, Mp3Kalite::K320]
    }
}

impl FromStr for Mp3Kalite {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        match s.trim().trim_end_matches(|c: char| c == 'k' || c == 'K' || c == 'b') {
            "128" => Ok(Mp3Kalite::K128),
            "192" => Ok(Mp3Kalite::K192),
            "320" => Ok(Mp3Kalite::K320),
            x => bail!(tf!("MP3 quality must be 128, 192 or 320: {x}", "MP3 kalitesi 128, 192 ya da 320 olmalı: {x}")),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct IndirmeAyar {
    pub url: String,
    pub tur: Tur,
    pub cozunurluk: Cozunurluk,
    pub mp3_kalite: Mp3Kalite,
    pub hedef_klasor: PathBuf,
    /// Dosya adı şablonu (`%(title)s`, `%(id)s`, `%(uploader)s`, `%(ext)s`).
    pub dosya_sablonu: String,
    pub altyazi: bool,
    pub kucuk_resim: bool,
    /// URL oynatma listesiyse bütün öğeleri indir.
    pub oynatma_listesi: bool,
    /// Yalnız bu aralığı indir (saniye).
    pub aralik: Option<(f64, f64)>,
    /// Giriş gerektiren siteler için tarayıcı çerezleri (firefox, chrome, edge, brave).
    pub cerez_tarayici: Option<String>,
}

impl IndirmeAyar {
    pub fn yeni(url: impl Into<String>, tur: Tur, hedef_klasor: impl Into<PathBuf>) -> Self {
        Self {
            url: url.into(),
            tur,
            cozunurluk: Cozunurluk::EnIyi,
            mp3_kalite: Mp3Kalite::K192,
            hedef_klasor: hedef_klasor.into(),
            dosya_sablonu: "%(title)s".to_string(),
            altyazi: false,
            kucuk_resim: false,
            oynatma_listesi: false,
            aralik: None,
            cerez_tarayici: None,
        }
    }
}

/// yt-dlp `-f` seçicisi. MP4'te H.264+AAC önce, olmazsa MP4 kapsayıcı, o da olmazsa en iyi.
pub fn bicim_secim(ayar: &IndirmeAyar) -> String {
    match ayar.tur {
        Tur::Mp4 => {
            let h = ayar.cozunurluk.yukseklik().map(|y| format!("[height<={y}]")).unwrap_or_default();
            format!(
                "bv*{h}[ext=mp4][vcodec^=avc1]+ba[ext=m4a][acodec^=mp4a]/bv*{h}[ext=mp4]+ba[ext=m4a]/b{h}[ext=mp4]/bv*{h}+ba/b{h}"
            )
        }
        Tur::Mp3 | Tur::M4a | Tur::Wav => "ba/b".to_string(),
    }
}

/// Saniyeyi yt-dlp aralık biçimine çevirir: 75.5 -> "00:01:15.50".
pub fn sure_yt(sn: f64) -> String {
    let sn = sn.max(0.0);
    let t = sn.floor() as u64;
    format!("{:02}:{:02}:{:02}.{:02}", t / 3600, (t / 60) % 60, t % 60, ((sn - sn.floor()) * 100.0).round().min(99.0) as u64)
}

/// İndirme için yt-dlp argümanları (program adı hariç).
pub fn argumanlar(ayar: &IndirmeAyar, b: &AdBilgisi) -> Vec<String> {
    let mut hedef = ad::hedef_sablonu(&ayar.hedef_klasor, &ayar.dosya_sablonu, b).to_string_lossy().into_owned();
    if let Some((bas, son)) = ayar.aralik {
        // Aralığı dosya adına yaz: "Başlık (01-15 - 02-30).mp4".
        let ek = format!(" ({} - {})", sure_yt(bas).replace(':', "-").replace(".00", ""), sure_yt(son).replace(':', "-").replace(".00", ""));
        hedef = hedef.replacen(".%(ext)s", &format!("{ek}.%(ext)s"), 1);
    }
    let mut a: Vec<String> = vec![
        "--ignore-config".into(),
        "--no-color".into(),
        "--newline".into(),
        "--progress".into(),
        "--progress-template".into(),
        ilerleme::SABLON.into(),
        "--no-simulate".into(),
        "--print".into(),
        "after_move:RAVEN_DOSYA=%(filepath)s".into(),
        "--no-playlist".into(),
        "-o".into(),
        hedef,
        "-f".into(),
        bicim_secim(ayar),
    ];
    match ayar.tur {
        Tur::Mp4 => a.extend(["--merge-output-format".into(), "mp4".into()]),
        Tur::Mp3 => a.extend([
            "-x".into(),
            "--audio-format".into(),
            "mp3".into(),
            "--audio-quality".into(),
            ayar.mp3_kalite.yt_deger().into(),
        ]),
        Tur::M4a => a.extend(["-x".into(), "--audio-format".into(), "m4a".into(), "--audio-quality".into(), "0".into()]),
        Tur::Wav => a.extend(["-x".into(), "--audio-format".into(), "wav".into()]),
    }
    if let Some((bas, son)) = ayar.aralik {
        a.extend(["--download-sections".into(), format!("*{}-{}", sure_yt(bas), sure_yt(son))]);
        // Kesimi tam noktadan yap: olmazsa ses akışı 10 sn'lik parçalara yuvarlanıyor (20 sn isteyince 30 sn geliyor),
        // videoda da başta donan görüntü oluyor.
        a.push("--force-keyframes-at-cuts".into());
    }
    if let Some(t) = ayar.cerez_tarayici.as_ref().filter(|t| !t.trim().is_empty()) {
        a.extend(["--cookies-from-browser".into(), t.trim().to_string()]);
    }
    if ayar.altyazi {
        a.extend(["--write-subs".into(), "--sub-langs".into(), "tr,en".into()]);
    }
    if ayar.kucuk_resim {
        a.extend(["--write-thumbnail".into(), "--convert-thumbnails".into(), "jpg".into()]);
    }
    a.push(ayar.url.clone());
    a
}

#[cfg(test)]
mod testler {
    use super::*;

    fn ayar(tur: Tur) -> IndirmeAyar {
        IndirmeAyar::yeni("https://ornek/v", tur, "C:/x")
    }

    #[test]
    fn cozunurluk_secimi() {
        let mut a = ayar(Tur::Mp4);
        a.cozunurluk = Cozunurluk::P720;
        let s = bicim_secim(&a);
        assert!(s.contains("bv*[height<=720][ext=mp4][vcodec^=avc1]"));
        assert!(s.contains("/b[height<=720]"));
        a.cozunurluk = Cozunurluk::EnIyi;
        let s = bicim_secim(&a);
        assert!(!s.contains("height<="));
        assert!(s.starts_with("bv*[ext=mp4][vcodec^=avc1]"));
    }

    #[test]
    fn ses_secimi() {
        let mut a = ayar(Tur::Mp3);
        a.mp3_kalite = Mp3Kalite::K320;
        let s = argumanlar(&a, &AdBilgisi::default());
        assert_eq!(bicim_secim(&a), "ba/b");
        for gerekli in ["-x", "--audio-format", "mp3", "--audio-quality", "320K"] {
            assert!(s.iter().any(|x| x == gerekli), "eksik: {gerekli}");
        }
        let s = argumanlar(&ayar(Tur::Wav), &AdBilgisi::default());
        assert!(s.iter().any(|x| x == "wav"));
        let s = argumanlar(&ayar(Tur::M4a), &AdBilgisi::default());
        assert!(s.iter().any(|x| x == "m4a"));
    }

    #[test]
    fn mp4_birlestirme_ve_ekler() {
        let mut a = ayar(Tur::Mp4);
        a.altyazi = true;
        a.kucuk_resim = true;
        let b = AdBilgisi { baslik: "Deneme: 1".into(), id: "i".into(), kanal: "k".into() };
        let s = argumanlar(&a, &b);
        for gerekli in ["--merge-output-format", "mp4", "--write-subs", "--sub-langs", "tr,en", "--write-thumbnail"] {
            assert!(s.iter().any(|x| x == gerekli), "eksik: {gerekli}");
        }
        assert!(s.iter().any(|x| x.contains("Deneme 1")));
        assert_eq!(s.last().unwrap(), "https://ornek/v");
    }

    #[test]
    fn aralik_ve_cerez() {
        let mut a = ayar(Tur::Mp4);
        a.aralik = Some((75.5, 150.0));
        a.cerez_tarayici = Some("firefox".into());
        let s = argumanlar(&a, &AdBilgisi { baslik: "Maç".into(), id: "i".into(), kanal: "k".into() });
        let i = s.iter().position(|x| x == "--download-sections").unwrap();
        assert_eq!(s[i + 1], "*00:01:15.50-00:02:30.00");
        assert!(s.iter().any(|x| x == "--force-keyframes-at-cuts"));
        assert!(s.windows(2).any(|w| w[0] == "--cookies-from-browser" && w[1] == "firefox"));
        assert!(s.iter().any(|x| x.contains("Maç (00-01-15.50 - 00-02-30).%(ext)s")));
    }

    #[test]
    fn ayristirma() {
        assert_eq!("720".parse::<Cozunurluk>().unwrap(), Cozunurluk::P720);
        assert_eq!("en".parse::<Cozunurluk>().unwrap(), Cozunurluk::EnIyi);
        assert_eq!("320".parse::<Mp3Kalite>().unwrap(), Mp3Kalite::K320);
        assert_eq!("mp4".parse::<Tur>().unwrap(), Tur::Mp4);
        assert!("1440".parse::<Cozunurluk>().is_err());
        assert!("99".parse::<Mp3Kalite>().is_err());
    }
}
