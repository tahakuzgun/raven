//! Altyazı: konuşmadan kelime zamanlı yazı (faster-whisper, Python alt süreci), SRT/VTT/JSON çıktısı,
//! satır bölme, `raven altyazi` komutu ve bağımsız egui paneli. Komut ve panel aynı çekirdeği kullanır.

pub mod bicim;
pub mod bolme;
pub mod isler;
pub mod komut;
pub mod model;
#[cfg(feature = "panel")]
pub mod panel;
pub mod stt;
#[cfg(feature = "panel")]
pub mod tema;
