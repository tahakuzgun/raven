//! Raven Yakala: ekran yakalama çekirdeği (ShareX benzeri). Arayüz içermez, egui'ye bağlı değildir.
//!
//! Modüller: yakalama (tam ekran, bölge, pencere, dondurma, imleç), kaydetme ve pano,
//! dosya adı şablonu, geçmiş, ayarlar, ekran kaydı (ffmpeg), renk alma, OCR, genel kısayollar.

pub mod ayar;
pub mod gecmis;
pub mod islem;
pub mod kaydet;
pub mod kayit;
pub mod kisayol;
pub mod ocr;
pub mod renk;
pub mod sablon;
pub mod yakalama;

use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};

/// Süreci DPI farkında yapar. Koordinatlar fiziksel piksel olur. Her ikili başta bir kez çağırmalı.
pub fn dpi_farkinda_yap() {
    // SAFETY: Yalnız süreç bayrağını ayarlar; başka bellek erişimi yoktur.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Testler için geçici klasör. Her çağrıda temiz bir klasör döner.
#[cfg(test)]
pub(crate) fn gecici_klasor(ad: &str) -> std::path::PathBuf {
    let klasor = std::env::temp_dir().join(format!("raven-yakala-{ad}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&klasor);
    std::fs::create_dir_all(&klasor).expect("geçici klasör oluşturulamadı");
    klasor
}
