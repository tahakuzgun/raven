//! İkonu exe'nin içine gömer (Gezgin ve görev çubuğu için). Windows SDK'nın rc.exe'si yoksa atlanır.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=ikon.ico");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let Some(rc) = std::fs::read_dir("C:/Program Files (x86)/Windows Kits/10/bin")
        .ok()
        .and_then(|d| d.flatten().map(|e| e.path().join("x64/rc.exe")).filter(|p| p.exists()).max())
    else {
        return;
    };
    // rc.exe Türkçe harfli yolu bozuyor: her şey çıktı klasörüne alınır ve oradan çalışır.
    let cikti = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());
    if std::fs::copy("ikon.ico", cikti.join("ikon.ico")).is_err() || std::fs::write(cikti.join("ikon.rc"), "1 ICON \"ikon.ico\"\n").is_err() {
        return;
    }
    if Command::new(rc).current_dir(&cikti).args(["/nologo", "/fo", "ikon.res", "ikon.rc"]).status().is_ok_and(|s| s.success()) {
        println!("cargo:rustc-link-arg-bins={}", cikti.join("ikon.res").display());
    }
}
