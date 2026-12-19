//! Windows açılışında başlatma. `HKCU\...\Run` anahtarına yazılır, yalnız ayar açıksa.

use anyhow::Result;
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};

const RUN_YOLU: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const AD: &str = "RavenYakala";

/// Açılışta başlatmayı açar ya da kapatır.
pub fn ayarla(acik: bool) -> Result<()> {
    let run = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_YOLU, KEY_SET_VALUE)?;
    if acik {
        let exe = std::env::current_exe()?;
        run.set_value(AD, &format!("\"{}\"", exe.display()))?;
    } else if let Err(e) = run.delete_value(AD) {
        if e.kind() != std::io::ErrorKind::NotFound {
            return Err(e.into());
        }
    }
    Ok(())
}
