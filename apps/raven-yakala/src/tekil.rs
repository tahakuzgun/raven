//! Tek örnek. İkinci açılış ilk örneğe haber verip kapanır.

use anyhow::Result;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::w;

use crate::tepsi;

/// Bu süreç birincil örnekse tutamacı döner (süreç bitene kadar tutulmalı). Değilse `None`.
pub fn birincil_mi() -> Result<Option<HANDLE>> {
    // SAFETY: Adlandırılmış mutex oluşturur. Tutamaç süreç sonuna kadar açık kalır.
    let tutamac = unsafe { CreateMutexW(None, false, w!("Local\\RavenYakala-Tekil"))? };
    // SAFETY: Hemen önceki çağrıdan hemen sonra hata kodunu okur.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // SAFETY: Pencere sınıf adıyla arar, bulursa mesaj gönderir.
        unsafe {
            if let Ok(hwnd) = FindWindowW(tepsi::pencere_sinifi(), None) {
                let _ = PostMessageW(Some(hwnd), tepsi::WM_IKINCI, WPARAM(0), LPARAM(0));
            }
        }
        return Ok(None);
    }
    Ok(Some(tutamac))
}
