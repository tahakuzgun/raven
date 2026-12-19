//! İndirici: yt-dlp ve ffmpeg üstüne video, ses, altyazı ve küçük resim indirme.
//! Komut satırı (`raven indir`) ve bağımsız egui paneli aynı çekirdeği kullanır.

pub mod ad;
pub mod ayar;
pub mod bilgi;
pub mod hata;
pub mod ilerleme;
pub mod indir;
pub mod kuyruk;
#[cfg(feature = "panel")]
pub mod panel;
#[cfg(feature = "panel")]
pub mod tema;
