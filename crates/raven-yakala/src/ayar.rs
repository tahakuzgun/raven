//! Ayarlar: `%LOCALAPPDATA%\Raven\yakala_ayar.json`. Dosya yoksa varsayılanlar kullanılır.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::sablon;

/// Genel kısayollar. Metin biçimi: `Ctrl+Shift+End`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kisayollar {
    pub bolge: String,
    pub tam_ekran: String,
    pub pencere: String,
    pub kayit: String,
}

impl Default for Kisayollar {
    fn default() -> Self {
        Kisayollar {
            bolge: "End".into(),
            tam_ekran: "Shift+End".into(),
            pencere: "Ctrl+End".into(),
            kayit: "Alt+End".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ayar {
    /// Boşsa `%USERPROFILE%\Pictures\Raven\Yakala`.
    pub klasor: Option<PathBuf>,
    /// `png`, `jpg` ya da `webp`.
    pub bicim: String,
    pub sablon: String,
    /// Yakalanan resmi panoya da koyar.
    pub panoya_kopyala: bool,
    /// Yakalamaya fare imlecini de koyar.
    pub imlec: bool,
    pub kayit_fps: u32,
    /// Kayıt GIF olsun mu (değilse MP4).
    pub kayit_gif: bool,
    /// dshow mikrofon adı.
    pub mikrofon: Option<String>,
    /// dshow sistem sesi adı (örn. Stereo Mix). Boşsa sistem sesi yok.
    pub sistem_sesi: Option<String>,
    /// Windows açılışında başlasın mı (HKCU Run anahtarı).
    pub otobaslat: bool,
    pub kisayollar: Kisayollar,
}

impl Default for Ayar {
    fn default() -> Self {
        Ayar {
            klasor: None,
            bicim: "png".into(),
            sablon: sablon::VARSAYILAN.into(),
            panoya_kopyala: true,
            imlec: false,
            kayit_fps: 30,
            kayit_gif: false,
            mikrofon: None,
            sistem_sesi: None,
            otobaslat: false,
            kisayollar: Kisayollar::default(),
        }
    }
}

impl Ayar {
    /// Kayıt klasörü: ayardaki ya da varsayılan.
    pub fn klasor(&self) -> PathBuf {
        self.klasor.clone().unwrap_or_else(sablon::varsayilan_klasor)
    }

    /// Ayar dosyasını okur. Dosya yoksa varsayılanı döner.
    pub fn yukle() -> Result<Self> {
        Self::yukle_yoldan(&ayar_yolu())
    }

    pub fn yukle_yoldan(yol: &Path) -> Result<Self> {
        match std::fs::read_to_string(yol) {
            Ok(metin) => serde_json::from_str(&metin)
                .with_context(|| format!("ayar dosyası bozuk: {}", yol.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("ayar okunamadı: {}", yol.display())),
        }
    }

    pub fn kaydet(&self) -> Result<()> {
        self.kaydet_yoluna(&ayar_yolu())
    }

    pub fn kaydet_yoluna(&self, yol: &Path) -> Result<()> {
        if let Some(klasor) = yol.parent() {
            std::fs::create_dir_all(klasor)?;
        }
        std::fs::write(yol, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    /// Biçim metnini doğrular (`png`, `jpg`, `webp`).
    pub fn bicim_dogrula(&self) -> Result<()> {
        match self.bicim.to_ascii_lowercase().as_str() {
            "png" | "jpg" | "webp" => Ok(()),
            _ => bail!("bilinmeyen biçim: {} (png, jpg, webp olmalı)", self.bicim),
        }
    }
}

/// `%LOCALAPPDATA%\Raven\yakala_ayar.json`.
pub fn ayar_yolu() -> PathBuf {
    match std::env::var_os("LOCALAPPDATA") {
        Some(p) => PathBuf::from(p).join("Raven").join("yakala_ayar.json"),
        None => PathBuf::from("yakala_ayar.json"),
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn eksik_alanlar_varsayilanla_dolar() {
        let klasor = crate::gecici_klasor("ayar");
        let yol = klasor.join("a.json");
        std::fs::write(&yol, r#"{"bicim":"webp"}"#).unwrap();
        let a = Ayar::yukle_yoldan(&yol).unwrap();
        assert_eq!(a.bicim, "webp");
        assert_eq!(a.kisayollar.bolge, "End");
        assert!(a.panoya_kopyala);
    }

    #[test]
    fn kaydet_ve_geri_oku() {
        let klasor = crate::gecici_klasor("ayar-kaydet");
        let yol = klasor.join("a.json");
        let mut a = Ayar::default();
        a.otobaslat = true;
        a.kaydet_yoluna(&yol).unwrap();
        assert_eq!(Ayar::yukle_yoldan(&yol).unwrap(), a);
    }

    #[test]
    fn bilinmeyen_bicim_reddedilir() {
        let a = Ayar { bicim: "bmp".into(), ..Ayar::default() };
        assert!(a.bicim_dogrula().is_err());
    }
}
