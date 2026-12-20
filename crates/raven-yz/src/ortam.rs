//! DeepSeek (OpenCode) oturum ortamı: her oturumun kendi veri klasörü, kimlik dosyasına sabit
//! bağlantı (hard link) ve dış klasör iznini kapatan ayar dosyası.

use raven_dil::t;
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

#[cfg(windows)]
pub const VARSAYILAN_KOK: &str = r"C:\KuzgunBuild\oc";
#[cfg(windows)]
pub const VARSAYILAN_AUTH: &str = r"C:\KuzgunBuild\tmp\deepseek_dene\xdg\opencode\auth.json";
#[cfg(not(windows))]
pub const VARSAYILAN_KOK: &str = "/tmp/kuzgunbuild/oc";
#[cfg(not(windows))]
pub const VARSAYILAN_AUTH: &str = "/tmp/kuzgunbuild/deepseek_dene/xdg/opencode/auth.json";

pub const AYAR_ICERIGI: &str = r#"{"permission":{"external_directory":"deny"}}"#;

#[derive(Clone, Debug, PartialEq)]
pub struct OpencodeOrtami {
    pub veri_klasoru: PathBuf,
    pub ayar_dosyasi: PathBuf,
}

/// Oturum adını klasör adı olarak güvenli hale getirir (ASCII harf, rakam, `-`, `_`).
pub fn guvenli_ad(ad: &str) -> String {
    let s: String = ad
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    if s.is_empty() { "oturum".into() } else { s }
}

/// `C:\KuzgunBuild\tools\oc_ortam.ps1` betiğinin yaptığı işin Rust karşılığı.
pub fn opencode_ortami(oturum_adi: &str) -> Result<OpencodeOrtami> {
    let kok = std::env::var_os("RAVEN_YZ_OC_KOK").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(VARSAYILAN_KOK));
    let auth = std::env::var_os("RAVEN_YZ_OC_AUTH").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(VARSAYILAN_AUTH));
    opencode_ortami_kok(&kok, &auth, oturum_adi)
}

/// Testlerde kök ve kimlik yolu verilerek çağrılabilen sürüm.
pub fn opencode_ortami_kok(kok: &Path, auth_kaynak: &Path, oturum_adi: &str) -> Result<OpencodeOrtami> {
    if !auth_kaynak.is_file() {
        bail!(t!("DeepSeek auth file not found: {} (set it up with oc_ortam.ps1)", "DeepSeek kimlik dosyası yok: {} (oc_ortam.ps1 ile kurulmalı)", auth_kaynak.display()));
    }
    let veri = kok.join(guvenli_ad(oturum_adi));
    let opencode = veri.join("opencode");
    std::fs::create_dir_all(&opencode).with_context(|| t!("could not open the DeepSeek data folder: {}", "DeepSeek veri klasörü açılamadı: {}", opencode.display()))?;
    let hedef = opencode.join("auth.json");
    if !hedef.exists() {
        std::fs::hard_link(auth_kaynak, &hedef)
            .with_context(|| t!("could not link the auth file: {} -> {}", "kimlik dosyasına sabit bağlantı kurulamadı: {} -> {}", auth_kaynak.display(), hedef.display()))?;
    }
    let ayar_dosyasi = veri.join("ayar.json");
    std::fs::write(&ayar_dosyasi, AYAR_ICERIGI).with_context(|| t!("could not write the OpenCode settings file: {}", "OpenCode ayar dosyası yazılamadı: {}", ayar_dosyasi.display()))?;
    Ok(OpencodeOrtami { veri_klasoru: veri, ayar_dosyasi })
}

#[cfg(test)]
mod testler {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static SAYAC: AtomicUsize = AtomicUsize::new(0);

    fn gecici_klasor(ad: &str) -> PathBuf {
        let n = SAYAC.fetch_add(1, Ordering::Relaxed);
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test_veri/gecici").join(format!("ortam_{}_{}_{}", std::process::id(), n, ad));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn guvenli_ad_temizler() {
        assert_eq!(guvenli_ad("yz: 1/2?"), "yz__1_2_");
        assert_eq!(guvenli_ad(""), "oturum");
        assert_eq!(guvenli_ad("a-b_c"), "a-b_c");
    }

    #[test]
    fn ortam_klasoru_kimlik_baglantisi_ve_ayar() {
        let kok = gecici_klasor("kok");
        let kaynak = kok.join("kaynak_auth.json");
        std::fs::create_dir_all(&kok).unwrap();
        std::fs::write(&kaynak, r#"{"test":"kimlik"}"#).unwrap();
        let o = opencode_ortami_kok(&kok.join("oc"), &kaynak, "oturum 1").unwrap();
        let auth = o.veri_klasoru.join("opencode").join("auth.json");
        assert!(auth.is_file());
        assert_eq!(std::fs::read_to_string(&auth).unwrap(), r#"{"test":"kimlik"}"#);
        assert_eq!(std::fs::read_to_string(&o.ayar_dosyasi).unwrap(), AYAR_ICERIGI);
        // Sabit bağlantı: hedefe yazılan kaynağa da yansır.
        {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new().append(true).open(&auth).unwrap();
            f.write_all(b"x").unwrap();
        }
        assert!(std::fs::read_to_string(&kaynak).unwrap().ends_with('x'));
        // İkinci çağrı var olan bağlantıyı bozmaz.
        let o2 = opencode_ortami_kok(&kok.join("oc"), &kaynak, "oturum 1").unwrap();
        assert_eq!(o, o2);
        assert!(auth.is_file());
        let _ = std::fs::remove_dir_all(&kok);
    }

    #[test]
    fn kimlik_yoksa_hata() {
        let kok = gecici_klasor("yok");
        let e = opencode_ortami_kok(&kok, &kok.join("olmayan.json"), "x").unwrap_err();
        assert!(format!("{e:#}").contains("auth file not found"));
        let _ = std::fs::remove_dir_all(&kok);
    }
}
