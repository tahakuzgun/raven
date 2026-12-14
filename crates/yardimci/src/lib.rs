//! Yapay zekânın programı kullandığı her şey: düzenleme komutları, sorun bulma, MCP sunucusu ve
//! Line-based editing commands, project checks, and the MCP server.
//!
//! PUBLIC İMZALAR SÖZLEŞMEDİR: `raven` programı bunları çağırıyor.

pub mod denetim;
pub mod depo;
pub mod kisa;
pub mod komut;
pub mod mcp;

pub use denetim::{Kucuk, Onem, Sorun};
pub use komut::{Komut, ozet, uygula};
