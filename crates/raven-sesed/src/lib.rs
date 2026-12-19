//! Ses editörü: dalga biçimi önbelleği, yıkıcı olmayan düzenleme (geri al/yinele), LUFS normalleştirme,
//! sessizlik algılama, spiker kesiti, dönüştürme, çalma ve bağımsız egui paneli.
//! Komut satırı (`raven ses`) ve panel aynı çekirdeği kullanır.

pub mod bilgi;
pub mod dalga;
pub mod donustur;
pub mod duzen;
#[cfg(feature = "panel")]
pub mod editor;
pub mod ffmpeg;
pub mod isler;
pub mod kes;
pub mod komut;
pub mod lufs;
#[cfg(feature = "panel")]
pub mod panel;
pub mod png;
pub mod spiker;
pub mod tema;

/// Editörün çalıştığı örnek hızı (crates/ses ile aynı).
pub const HIZ: u32 = raven_ses::HIZ;
