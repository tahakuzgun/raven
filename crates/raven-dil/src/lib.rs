//! Raven panel languages. English is the base language, Turkish the second; more languages come later.
//!
//! The host (ui-egui) calls [`set_turkish`] from its language setting every frame. Panel crates write
//! `t!("English", "Türkçe")` for plain text and `t!("Saved {n} files", "{n} dosya kaydedildi")` for
//! text with values (inline `{name}` captures and extra arguments work as in `format!`).

use std::sync::atomic::{AtomicBool, Ordering};

static TURKISH: AtomicBool = AtomicBool::new(false);

/// Sets the panel language. `true` = Turkish, `false` = English.
pub fn set_turkish(on: bool) {
    TURKISH.store(on, Ordering::Relaxed);
}

/// Whether panels draw Turkish.
pub fn turkish() -> bool {
    TURKISH.load(Ordering::Relaxed)
}

/// Picks the text for the current language.
pub fn pick(en: &'static str, tr: &'static str) -> &'static str {
    if turkish() { tr } else { en }
}

/// `t!("English", "Türkçe")` gives `&'static str`; with `{…}` placeholders or extra arguments it gives `String`.
#[macro_export]
macro_rules! t {
    ($en:literal, $tr:literal) => {
        $crate::pick($en, $tr)
    };
    ($en:literal, $tr:literal, $($arg:tt)+) => {
        if $crate::turkish() { format!($tr, $($arg)+) } else { format!($en, $($arg)+) }
    };
}

/// `tf!("{n} files", "{n} dosya")`: always a `String`, for templates that only use inline captures.
#[macro_export]
macro_rules! tf {
    ($en:literal, $tr:literal) => {
        if $crate::turkish() { format!($tr) } else { format!($en) }
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn picks_language() {
        let n = 3;
        super::set_turkish(false);
        assert_eq!(t!("Save", "Kaydet"), "Save");
        assert_eq!(tf!("{n} files", "{n} dosya"), "3 files");
        assert_eq!(t!("{} of {}", "{} / {}", 1, 2), "1 of 2");
        super::set_turkish(true);
        assert_eq!(t!("Save", "Kaydet"), "Kaydet");
        assert_eq!(tf!("{n} files", "{n} dosya"), "3 dosya");
        super::set_turkish(false);
    }
}
