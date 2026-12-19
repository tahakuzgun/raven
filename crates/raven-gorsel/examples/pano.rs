//! Denetim panosu üretir: `cargo run -p raven-gorsel --example pano -- <cikti.png> [--sut 4] [--hucre 300] <resim...>`
//! Zemin varsayılan gri-yeşil (96, 110, 96).

use raven_gorsel::pano::pano_yap;
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let al = |a: &mut Vec<String>, ad: &str| -> Option<String> {
        let i = a.iter().position(|x| x == ad)?;
        let v = a.get(i + 1).cloned();
        a.drain(i..(i + 2).min(a.len()));
        v
    };
    let sut = al(&mut a, "--sut").map(|s| s.parse::<usize>()).transpose()?.unwrap_or(4);
    let hucre = al(&mut a, "--hucre").map(|s| s.parse::<u32>()).transpose()?.unwrap_or(300);
    let cikti = a.first().map(PathBuf::from).ok_or_else(|| anyhow::anyhow!("çıktı yolu ver"))?;
    let parcalar: Vec<PathBuf> = a[1..].iter().map(PathBuf::from).collect();
    let boyut = pano_yap(&parcalar, &cikti, sut, hucre, [96, 110, 96])?;
    println!("{}: {} resim, {}x{} -> {}", cikti.display(), parcalar.len(), boyut[0], boyut[1], cikti.display());
    Ok(())
}
