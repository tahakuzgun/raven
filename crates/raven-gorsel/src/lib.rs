//! Görsel araçları: PNG sıkıştırma, biçim dönüştürme, magenta zemin anahtarlama ve
//! çizim sayfası kesme. Komut satırı (`raven gorsel`) ve panel aynı çekirdeği kullanır.

pub mod anahtarla;
pub mod donustur;
pub mod isler;
pub mod kes;
#[cfg(feature = "panel")]
pub mod onizleme;
pub mod komut;
pub mod pano;
#[cfg(feature = "panel")]
pub mod panel;
pub mod resim;
pub mod sikistir;
#[cfg(feature = "panel")]
pub mod tema;
