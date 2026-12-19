//! Dosya adı şablonu ve varsayılan kayıt klasörü.

use anyhow::{Result, bail};
use chrono::{DateTime, Local};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Varsayılan dosya adı şablonu.
pub const VARSAYILAN: &str = "Raven_%Y-%m-%d_%H-%M-%S";

/// Şablondaki chrono biçim belirteçlerini (`%Y`, `%m`, ...) `zaman` ile doldurur.
/// Geçersiz belirteç hata döndürür. Windows dosya adında olmayan karakterler `_` olur.
pub fn dosya_adi(sablon: &str, zaman: &DateTime<Local>) -> Result<String> {
    let mut ham = String::new();
    if write!(ham, "{}", zaman.format(sablon)).is_err() {
        bail!("dosya adı şablonu geçersiz: {sablon}");
    }
    let temiz: String = ham
        .chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c })
        .collect();
    let temiz = temiz.trim();
    Ok(if temiz.is_empty() { "Raven".to_string() } else { temiz.to_string() })
}

/// Klasörde yoksa `ad.uzanti`, varsa `ad_2.uzanti`, `ad_3.uzanti` ... döner. Üzerine yazmaz.
pub fn benzersiz_yol(klasor: &Path, ad: &str, uzanti: &str) -> PathBuf {
    let ilk = klasor.join(format!("{ad}.{uzanti}"));
    if !ilk.exists() {
        return ilk;
    }
    for n in 2u32.. {
        let aday = klasor.join(format!("{ad}_{n}.{uzanti}"));
        if !aday.exists() {
            return aday;
        }
    }
    unreachable!("u32 sayaç taşmadan boş bir ad bulunur")
}

/// `%USERPROFILE%\Pictures\Raven\Yakala`. Değişken yoksa geçerli klasördeki `Raven\Yakala`.
pub fn varsayilan_klasor() -> PathBuf {
    match std::env::var_os("USERPROFILE") {
        Some(p) => PathBuf::from(p).join("Pictures").join("Raven").join("Yakala"),
        None => PathBuf::from("Raven").join("Yakala"),
    }
}

#[cfg(test)]
mod testler {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn varsayilan_sablon_dogru_biçimlenir() {
        let zaman = Local.with_ymd_and_hms(2026, 1, 2, 3, 4, 5).unwrap();
        assert_eq!(dosya_adi(VARSAYILAN, &zaman).unwrap(), "Raven_2026-01-02_03-04-05");
    }

    #[test]
    fn gecersiz_belirtec_hata_verir() {
        let zaman = Local.with_ymd_and_hms(2026, 1, 2, 3, 4, 5).unwrap();
        assert!(dosya_adi("Raven_%Q", &zaman).is_err());
    }

    #[test]
    fn dosya_adindaki_yasak_karakterler_temizlenir() {
        let zaman = Local.with_ymd_and_hms(2026, 1, 2, 3, 4, 5).unwrap();
        assert_eq!(dosya_adi("a/b:%Y?", &zaman).unwrap(), "a_b_2026_");
    }

    #[test]
    fn cakisan_ad_numara_alir() {
        let klasor = crate::gecici_klasor("sablon");
        std::fs::write(klasor.join("x.png"), b"1").unwrap();
        assert_eq!(benzersiz_yol(&klasor, "x", "png"), klasor.join("x_2.png"));
        std::fs::write(klasor.join("x_2.png"), b"1").unwrap();
        assert_eq!(benzersiz_yol(&klasor, "x", "png"), klasor.join("x_3.png"));
        assert_eq!(benzersiz_yol(&klasor, "yeni", "png"), klasor.join("yeni.png"));
    }
}
