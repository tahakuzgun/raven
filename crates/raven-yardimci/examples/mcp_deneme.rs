//! Gerçek CLI denemesi. `mcp_deneme mcp` sahte ortamla MCP sunucusu olarak çalışır (CLI bunu başlatır).
//! `mcp_deneme claude` ya da `mcp_deneme codex` ise sohbet katmanıyla gerçek CLI'yi sürer: iki tur, ikincisi
//! birincinin oturumunu sürer. Kullanım: `cargo run -p raven-yardimci --example mcp_deneme -- codex`

use anyhow::{Result, bail};
use raven_yardimci::denetim::Kucuk;
use raven_yardimci::mcp::{Ortam, sun};
use raven_yardimci::sohbet::{Istek, Olay, Yapay, gonder};
use std::path::{Path, PathBuf};
use std::time::Duration;

struct Sahte;

impl Ortam for Sahte {
    fn projeler(&mut self) -> Result<Vec<(String, String, PathBuf)>> {
        Ok(vec![("Deneme Projesi".into(), "Test".into(), PathBuf::from("C:/yok/Deneme.raven.json"))])
    }
    fn kare_png(&mut self, _proje: &Path, _t: f64, _genislik: u32) -> Result<Vec<u8>> {
        bail!("deneme ortamında kare yok")
    }
    fn kare_kucuk(&mut self, _proje: &Path, _t: f64) -> Result<Kucuk> {
        bail!("deneme ortamında kare yok")
    }
    fn betik_yaz(&mut self, _proje: &Path, _ad: &str, _kaynak: &str) -> Result<String> {
        bail!("deneme ortamında betik yok")
    }
    fn aktar(&mut self, _proje: &Path, _bas: f64, _son: Option<f64>, _cikti: Option<PathBuf>) -> Result<String> {
        bail!("deneme ortamında render yok")
    }
}

fn main() -> Result<()> {
    let arg = std::env::args().nth(1).unwrap_or_default();
    if arg == "mcp" {
        return sun(&mut Sahte);
    }
    let yapay = match arg.as_str() {
        "claude" => Yapay::Claude,
        "codex" => Yapay::ChatGpt,
        _ => bail!("kullanım: mcp_deneme claude | codex | mcp"),
    };
    let dizin = std::env::temp_dir().join("raven_cli_deneme");
    std::fs::create_dir_all(&dizin)?;
    let exe = std::env::current_exe()?;
    let turlar = [
        "Raven MCP araçlarından raven_projeler aracını bir kez çağır. Başka hiçbir araç kullanma. Dönen proje adını tek satırda yaz.",
        "Az önce bulduğun proje adını tek kelimeyle yaz. Araç çağırma.",
    ];
    // "tek" ikinci argümanıyla yalnız ilk tur (kota tasarrufu).
    let tek = std::env::args().nth(2).as_deref() == Some("tek");
    let turlar = if tek { &turlar[..1] } else { &turlar[..] };
    let mut oturum: Option<String> = None;
    for mesaj in turlar {
        println!("=== TUR: {mesaj}");
        let s = gonder(Istek {
            yapay,
            mesaj: mesaj.to_string(),
            oturum: oturum.clone(),
            calisma_dizini: dizin.clone(),
            raven_exe: exe.clone(),
            ek_talimat: String::new(),
        })?;
        loop {
            match s.olaylar.recv_timeout(Duration::from_secs(240)) {
                Ok(o) => {
                    println!("{o:?}");
                    if let Olay::Oturum(id) = &o {
                        oturum = Some(id.clone());
                    }
                    if matches!(o, Olay::Bitti) {
                        break;
                    }
                }
                Err(e) => {
                    println!("KANAL HATASI: {e}");
                    break;
                }
            }
        }
    }
    Ok(())
}
