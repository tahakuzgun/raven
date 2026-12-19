//! Yapay zekânın programı kullandığı her şey: düzenleme komutları, sorun bulma, MCP sunucusu ve
//! Claude / ChatGPT ile program içi sohbet.
//!
//! PUBLIC İMZALAR SÖZLEŞMEDİR: `raven` programı bunları çağırıyor.

pub mod denetim;
pub mod harita;
pub mod kale_sablon;
pub mod kur;
pub mod poz;
pub mod depo;
pub mod ornek;
pub mod kisa;
mod koy;
pub mod komut;
pub mod mcp;
pub mod sohbet;

pub use denetim::{Kucuk, Onem, Sorun};
pub use komut::{Komut, ozet, uygula};
