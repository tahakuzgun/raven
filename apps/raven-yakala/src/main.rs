//! Raven Yakala: arka planda çalışan tepsi uygulaması ve komut satırı aracı.
//!
//! `raven-yakala` (argümansız): bildirim alanında çalışır, kısayolları dinler.
//! `raven-yakala ekran|bolge|pencere|kayit-basla|kayit-dur|renk|ocr|gecmis|ayar|monitorler`: komut satırı.

// Tepsi modu konsol penceresi açmasın. Komut satırı modu konsola bağlanır (cli.rs).
#![windows_subsystem = "windows"]

mod cli;
mod eylem;
mod katman;
mod otomatik;
mod tekil;
mod tepsi;

fn main() {
    raven_yakala::dpi_farkinda_yap();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let sonuc = if args.is_empty() {
        tepsi::calistir()
    } else {
        cli::konsola_bagla();
        cli::calistir(&args)
    };
    if let Err(e) = sonuc {
        eprintln!("hata: {e:#}");
        std::process::exit(1);
    }
}
