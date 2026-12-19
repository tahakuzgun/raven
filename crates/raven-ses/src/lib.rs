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

/// Proje ses çizelgesinden 48 kHz stereo bloklar üreten karışım (film karesi kaynağı, render).
pub struct Karisim {
    ic: karistir::Karisici,
    _onbellek: karistir::Onbellek,
}

impl Karisim {
    /// Çizelgeyi karışıma hazırlar; kaynaklar `coz` ile dosyaya çevrilir.
    pub fn kur(izler: &[SesIzi], coz: &dyn Fn(&str) -> Option<PathBuf>) -> Karisim {
        let mut onbellek = karistir::Onbellek::new();
        let ic = karistir::Karisici::kur(izler, coz, &mut onbellek);
        Karisim { ic, _onbellek: onbellek }
    }

    /// `bas_ornek` (48 kHz örnek) başından başlayan `cikti` kadar (stereo, araya konmuş) karışımı yazar.
    /// Negatif başlangıç sessiz kalır. Dönen: 1.0'ı aşıp kırpılan örnek sayısı.
    pub fn blok_uret(&mut self, bas_ornek: i64, cikti: &mut [f32]) -> u64 {
        let kare = cikti.len() / 2;
        let atla = if bas_ornek < 0 { (-bas_ornek).min(kare as i64) as usize } else { 0 };
        if atla > 0 {
            cikti[..2 * atla].fill(0.0);
        }
        let bas = bas_ornek.saturating_add(atla as i64).max(0) as u64;
        let n = self.ic.blok_uret(bas, &mut cikti[2 * atla..2 * kare]);
        if cikti.len() > 2 * kare {
            cikti[2 * kare..].fill(0.0);
        }
        n
    }
}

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

/// Dosyanın tüm sesi 48 kHz stereo f32 örnekleri (ses editörü için).
pub fn ornekler(yol: &Path) -> Result<Vec<f32>> {
    kaynak::ornekler(yol)
}

/// Dosyanın `bas` saniyesinden `sure` saniyelik bölümü, 48 kHz stereo f32 örnekleri.
pub fn aralik_oku(yol: &Path, bas: f64, sure: f64) -> Result<Vec<f32>> {
    kaynak::aralik_oku(yol, bas, sure)
}

/// Dalga biçimi için kova başına (en küçük, en büyük) örnek değerleri.
pub fn dalga_tepe(yol: &Path, saniyede: u32) -> Result<Vec<[f32; 2]>> {
    kaynak::dalga_tepe(yol, saniyede)
}
