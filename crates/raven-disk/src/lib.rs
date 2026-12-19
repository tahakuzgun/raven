//! Disk temizliği: hızlı klasör taraması, bilinen önbellekler, kopya dosyalar ve
//! Geri Dönüşüm Kutusu'na taşıma. Komut satırı (`raven disk`) ve bağımsız egui paneli
//! aynı çekirdeği kullanır.

pub mod kopya;
pub mod onbellek;
#[cfg(feature = "panel")]
pub mod panel;
pub mod sil;
pub mod surucu;
pub mod tarama;
#[cfg(feature = "panel")]
pub mod tema;
pub mod treemap;

#[cfg(test)]
mod test_veri;
