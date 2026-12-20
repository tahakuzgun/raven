//! Ses dönüştürme: WAV / MP3 / M4A / OGG / FLAC, örnekleme hızı ve mono/stereo; dosya ya da klasör.

use raven_dil::{t, tf};
use crate::ffmpeg;
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::str::FromStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bicim {
    Wav,
    Mp3,
    M4a,
    Ogg,
    Flac,
}

impl Bicim {
    pub fn ad(self) -> &'static str {
        match self {
            Bicim::Wav => "WAV",
            Bicim::Mp3 => "MP3",
            Bicim::M4a => "M4A",
            Bicim::Ogg => "OGG",
            Bicim::Flac => "FLAC",
        }
    }
    pub fn uzanti(self) -> &'static str {
        match self {
            Bicim::Wav => "wav",
            Bicim::Mp3 => "mp3",
            Bicim::M4a => "m4a",
            Bicim::Ogg => "ogg",
            Bicim::Flac => "flac",
        }
    }
    pub fn kayipli(self) -> bool {
        matches!(self, Bicim::Mp3 | Bicim::M4a | Bicim::Ogg)
    }
    pub fn hepsi() -> [Bicim; 5] {
        [Bicim::Wav, Bicim::Mp3, Bicim::M4a, Bicim::Ogg, Bicim::Flac]
    }
}

impl FromStr for Bicim {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Bicim> {
        match s.trim().to_lowercase().as_str() {
            "wav" => Ok(Bicim::Wav),
            "mp3" => Ok(Bicim::Mp3),
            "m4a" | "aac" | "mp4" => Ok(Bicim::M4a),
            "ogg" | "vorbis" | "opus" => Ok(Bicim::Ogg),
            "flac" => Ok(Bicim::Flac),
            x => bail!(tf!("unknown format: {x} (wav, mp3, m4a, ogg, flac)", "bilinmeyen biçim: {x} (wav, mp3, m4a, ogg, flac)")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kanal {
    Mono,
    Stereo,
}

impl Kanal {
    pub fn ad(self) -> &'static str {
        match self {
            Kanal::Mono => "mono",
            Kanal::Stereo => "stereo",
        }
    }
    pub fn sayi(self) -> u32 {
        match self {
            Kanal::Mono => 1,
            Kanal::Stereo => 2,
        }
    }
}

impl FromStr for Kanal {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Kanal> {
        match s.trim().to_lowercase().as_str() {
            "mono" | "1" => Ok(Kanal::Mono),
            "stereo" | "2" => Ok(Kanal::Stereo),
            x => bail!(tf!("channel must be mono or stereo: {x}", "kanal mono ya da stereo olmalı: {x}")),
        }
    }
}

#[derive(Clone, Debug)]
pub struct DonusturAyar {
    pub bicim: Bicim,
    /// Kayıplı biçimlerde bit hızı (kb/sn).
    pub kalite: u32,
    /// İstenen örnekleme hızı (Hz); None = kaynaktaki gibi.
    pub ornek_hz: Option<u32>,
    /// İstenen kanal sayısı; None = kaynaktaki gibi.
    pub kanal: Option<Kanal>,
}

impl Default for DonusturAyar {
    fn default() -> Self {
        DonusturAyar { bicim: Bicim::Mp3, kalite: 192, ornek_hz: None, kanal: None }
    }
}

impl DonusturAyar {
    fn denetle(&self) -> Result<()> {
        if !(8..=512).contains(&self.kalite) {
            bail!(t!("quality must be between 8 and 512 kb/s: {}", "kalite 8..512 kb/sn arasında olmalı: {}", self.kalite));
        }
        if let Some(hz) = self.ornek_hz {
            if !(8000..=192_000).contains(&hz) {
                bail!(tf!("sample rate must be between 8000 and 192000 Hz: {hz}", "örnekleme hızı 8000..192000 Hz arasında olmalı: {hz}"));
            }
        }
        Ok(())
    }
    fn ffmpeg_args(&self) -> Vec<String> {
        let mut a: Vec<String> = Vec::new();
        match self.bicim {
            Bicim::Wav => a.extend(["-c:a".into(), "pcm_s16le".into()]),
            Bicim::Mp3 => a.extend(["-c:a".into(), "libmp3lame".into(), "-b:a".into(), format!("{}k", self.kalite)]),
            Bicim::M4a => a.extend(["-c:a".into(), "aac".into(), "-b:a".into(), format!("{}k", self.kalite)]),
            Bicim::Ogg => a.extend(["-c:a".into(), "libvorbis".into(), "-b:a".into(), format!("{}k", self.kalite)]),
            Bicim::Flac => a.extend(["-c:a".into(), "flac".into()]),
        }
        if let Some(hz) = self.ornek_hz {
            a.extend(["-ar".into(), hz.to_string()]);
        }
        if let Some(k) = self.kanal {
            a.extend(["-ac".into(), k.sayi().to_string()]);
        }
        a
    }
}

#[derive(Debug, Clone)]
pub struct DonusturSonuc {
    pub kaynak: PathBuf,
    pub cikti: PathBuf,
    pub bayt: u64,
}

pub fn donustur_dosya(kaynak: &Path, cikti: &Path, ayar: &DonusturAyar) -> Result<DonusturSonuc> {
    ayar.denetle()?;
    if !kaynak.is_file() {
        bail!("dosya yok: {}", kaynak.display());
    }
    if let Some(d) = cikti.parent() {
        std::fs::create_dir_all(d).with_context(|| t!("could not open folder: {}", "klasör açılamadı: {}", d.display()))?;
    }
    let mut args: Vec<String> = vec![
        "-i".into(),
        kaynak.to_string_lossy().into_owned(),
        "-vn".into(),
        "-map".into(),
        "0:a:0".into(),
    ];
    args.extend(ayar.ffmpeg_args());
    args.push(cikti.to_string_lossy().into_owned());
    ffmpeg::ffmpeg(&args).with_context(|| t!("{} could not be converted", "{} dönüştürülemedi", kaynak.display()))?;
    if !cikti.is_file() {
        bail!(t!("output was not written: {}", "çıktı yazılmadı: {}", cikti.display()));
    }
    let bayt = std::fs::metadata(cikti).map(|m| m.len()).unwrap_or(0);
    Ok(DonusturSonuc { kaynak: kaynak.to_path_buf(), cikti: cikti.to_path_buf(), bayt })
}

fn ses_uzantisi(yol: &Path) -> bool {
    let u = yol.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
    matches!(u.as_str(), "wav" | "mp3" | "m4a" | "aac" | "ogg" | "oga" | "opus" | "flac" | "wma" | "aiff" | "aif" | "mp4" | "mov" | "mkv" | "webm")
}

/// Dosya/klasör karışık girdilerden ses dosyalarını toplar (klasörler tek düzey taranır).
pub fn yollari_topla(girdiler: &[String]) -> Result<Vec<PathBuf>> {
    if girdiler.is_empty() {
        bail!(t!("give a file or folder", "dosya ya da klasör ver"));
    }
    let mut yollar = Vec::new();
    for g in girdiler {
        let p = PathBuf::from(g);
        if p.is_dir() {
            let mut yerliler: Vec<PathBuf> = std::fs::read_dir(&p)
                .with_context(|| t!("{} folder could not be read", "{} klasörü okunamadı", p.display()))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|y| y.is_file() && ses_uzantisi(y))
                .collect();
            yerliler.sort();
            yollar.extend(yerliler);
        } else if p.is_file() {
            yollar.push(p);
        } else {
            bail!("yol yok: {}", p.display());
        }
    }
    Ok(yollar)
}

pub fn dosya_adi(yol: &Path) -> String {
    yol.file_name().and_then(|s| s.to_str()).unwrap_or("ses").to_string()
}

pub fn kok(yol: &Path) -> String {
    yol.file_stem().and_then(|s| s.to_str()).unwrap_or("ses").to_string()
}

/// Hedefle kaynak aynıysa (`_donus` ekli) çakışmayı önler.
pub fn cakismayan_yol(hedef: PathBuf, girdi: &Path) -> PathBuf {
    if hedef == girdi {
        let stem = hedef.file_stem().and_then(|s| s.to_str()).unwrap_or("ses");
        let uz = hedef.extension().and_then(|s| s.to_str()).unwrap_or("wav");
        hedef.with_file_name(format!("{stem}_donus.{uz}"))
    } else {
        hedef
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::ffmpeg::wav_yaz;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SAYAC: AtomicU64 = AtomicU64::new(0);

    fn gecici(ad: &str) -> PathBuf {
        let n = SAYAC.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("raven_sesed_don_{}_{n}_{ad}", std::process::id()))
    }

    fn ornek_wav(yol: &Path) {
        let n = 48_000usize;
        let mut v = Vec::with_capacity(n * 2);
        for i in 0..n {
            let x = 0.3 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 48_000.0).sin();
            v.push(x);
            v.push(x);
        }
        wav_yaz(yol, &v, 48_000).unwrap();
    }

    #[test]
    fn bicim_kanal_ayristirma() {
        assert_eq!("MP3".parse::<Bicim>().unwrap(), Bicim::Mp3);
        assert_eq!("jpeg".parse::<Bicim>().is_err(), true);
        assert_eq!("m4a".parse::<Bicim>().unwrap().uzanti(), "m4a");
        assert_eq!("mono".parse::<Kanal>().unwrap().sayi(), 1);
        assert!("iki".parse::<Kanal>().is_err());
    }

    #[test]
    fn ayar_denetimi() {
        let mut a = DonusturAyar::default();
        assert!(a.denetle().is_ok());
        a.kalite = 0;
        assert!(a.denetle().is_err());
        a.kalite = 192;
        a.ornek_hz = Some(4000);
        assert!(a.denetle().is_err());
    }

    #[test]
    fn wav_mp3_ve_flac_donusturme() {
        let d = gecici("d");
        std::fs::create_dir_all(&d).unwrap();
        let kaynak = d.join("girdi.wav");
        ornek_wav(&kaynak);
        // MP3 + mono + 22050 Hz
        let mp3 = d.join("cikti.mp3");
        let ayar = DonusturAyar { bicim: Bicim::Mp3, kalite: 128, ornek_hz: Some(22_050), kanal: Some(Kanal::Mono) };
        let s = donustur_dosya(&kaynak, &mp3, &ayar).unwrap();
        assert!(s.bayt > 1000);
        let b = crate::bilgi::oku(&mp3, false).unwrap();
        assert_eq!(b.ornek_hz, Some(22_050));
        assert_eq!(b.kanal, Some(1));
        assert!(b.sure > 0.8 && b.sure < 1.2, "süre {}", b.sure);
        // FLAC
        let flac = d.join("cikti.flac");
        donustur_dosya(&kaynak, &flac, &DonusturAyar { bicim: Bicim::Flac, ..Default::default() }).unwrap();
        assert!(flac.is_file());
        let _ = std::fs::remove_dir_all(&d);
    }
}
