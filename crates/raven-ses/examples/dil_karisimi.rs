//! Ikinci dil ses parcasi: projenin karisimini, anlatim izindeki dosyayi degistirerek WAV yazar.
//! Kullanim: cargo run --release -p raven-ses --example dil_karisimi -- <proje.raven.json> <anlatim.mp3> <cikti.wav>
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let a: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [proje, anlatim, cikti] = a.as_slice() else { anyhow::bail!("3 arguman gerekir") };
    let p = raven_model::Proje::oku(proje)?;
    let dizin = proje.parent().unwrap().to_path_buf();
    let mut izler = p.ses.clone();
    let iz = izler.iter_mut().find(|i| i.ad == "anlatim").ok_or_else(|| anyhow::anyhow!("anlatim izi yok"))?;
    iz.klipler[0].kaynak = anlatim.to_string_lossy().into_owned();
    let sure = p.sure();
    let bilgi = raven_ses::karisim_yaz(&izler, &|ad| p.bul(&dizin, ad), 0.0, sure, cikti)?;
    println!("sure {sure:.2} tepe {:.3} rms {:.4} kirpilan {}", bilgi.tepe, bilgi.rms, bilgi.kirpilan);
    Ok(())
}
