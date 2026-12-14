//! Ses motoru. Dosya çözme ffmpeg borusuyla ve akışla yapılır (bütün dosya belleğe ALINMAZ: 108 dakikalık
//! anlatım var), çalma cpal ile. Karışım hem önizlemede hem render'da aynı koddan geçer.
//!
//! AŞAĞIDAKİ PUBLIC İMZALAR SÖZLEŞMEDİR: başka kod bunları çağırıyor, değiştirme.

use anyhow::Result;
use raven_model::SesIzi;
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod ffmpeg;
mod karistir;
mod kaynak;
mod kayit;
mod motor;
mod sym;

pub use motor::SesMotoru;

pub const HIZ: u32 = 48_000;

/// Kaynak adını dosya yoluna çevirir.
pub type Cozucu = Arc<dyn Fn(&str) -> Option<PathBuf> + Send + Sync>;

#[derive(Debug, Default, Clone)]
pub struct KarisimBilgi {
    pub tepe: f32,
    pub rms: f32,
    /// 1.0'ı aşıp kırpılan örnek sayısı.
    pub kirpilan: u64,
    /// 2 saniyeden uzun tam sessizlikler (başlangıç, bitiş), proje saati.
    pub sessizlikler: Vec<(f64, f64)>,
}

/// [bas, bas+sure) aralığını 48 kHz stereo 16 bit WAV olarak yazar (render için).
pub fn karisim_yaz(izler: &[SesIzi], coz: &dyn Fn(&str) -> Option<PathBuf>, bas: f64, sure: f64, cikti: &Path) -> Result<KarisimBilgi> {
    kayit::karisim_yaz(izler, coz, bas, sure, cikti)
}

/// Dosyanın süresi (ffprobe).
pub fn sure(yol: &Path) -> Result<f64> {
    kaynak::sure(yol)
}

/// Çizelgedeki dalga biçimi: saniyede `saniyede` adet tepe değeri (0..1).
pub fn dalga(yol: &Path, saniyede: u32) -> Result<Vec<f32>> {
    kaynak::dalga(yol, saniyede)
}
