//! Yakalama sonrası iş hattı: imleç, dosya adı, dosyaya yazma, panoya kopyalama ve geçmiş.

use anyhow::Result;
use chrono::Local;
use std::path::{Path, PathBuf};

use crate::ayar::Ayar;
use crate::gecmis::{self, Kayit};
use crate::kaydet::{self, Bicim};
use crate::sablon;
use crate::yakalama::Yakalama;

/// Yakalamayı kaydeder. `cikti` verilmezse ayardaki klasör ve şablon kullanılır.
/// Dönen yol, kaydedilen dosyanın tam yoludur.
pub fn yakalamayi_kaydet(
    yakalama: &mut Yakalama,
    tur: &str,
    ayar: &Ayar,
    cikti: Option<&Path>,
    imlec: bool,
) -> Result<PathBuf> {
    if imlec {
        yakalama.imlec_ekle()?;
    }
    let (bicim, yol) = match cikti {
        Some(p) => (Bicim::yoldan(p), p.to_path_buf()),
        None => {
            ayar.bicim_dogrula()?;
            let bicim = Bicim::adindan(&ayar.bicim)?;
            let ad = sablon::dosya_adi(&ayar.sablon, &Local::now())?;
            (bicim, sablon::benzersiz_yol(&ayar.klasor(), &ad, bicim.uzanti()))
        }
    };
    kaydet::dosyaya(&yakalama.rgba, bicim, &yol)?;
    if ayar.panoya_kopyala {
        if let Err(e) = kaydet::panoya_resim(&yakalama.rgba) {
            eprintln!("uyarı: panoya kopyalanamadı: {e:#}");
        }
    }
    let (w, h) = yakalama.rgba.dimensions();
    if let Err(e) = gecmis::ekle(Kayit::yeni(tur, &yol, w, h)) {
        eprintln!("uyarı: geçmişe yazılamadı: {e:#}");
    }
    Ok(yol)
}

/// Kayıt dosyası için yeni bir yol (MP4 ya da GIF).
pub fn kayit_yolu(ayar: &Ayar, gif: bool) -> Result<PathBuf> {
    let ad = sablon::dosya_adi(&ayar.sablon, &Local::now())?;
    let uzanti = if gif { "gif" } else { "mp4" };
    Ok(sablon::benzersiz_yol(&ayar.klasor(), &ad, uzanti))
}

/// Kayıt bittikten sonra geçmişe ekler (hata olursa yalnız uyarı).
pub fn kayiti_gecmise_ekle(yol: &Path, genislik: u32, yukseklik: u32) {
    if let Err(e) = gecmis::ekle(Kayit::yeni("kayit", yol, genislik, yukseklik)) {
        eprintln!("uyarı: geçmişe yazılamadı: {e:#}");
    }
}
