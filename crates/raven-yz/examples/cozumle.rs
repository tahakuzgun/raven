//! Kayıtlı bir akış dosyasını ayrıştırıp olayları yazar:
//! `cargo run -q -p raven-yz --example cozumle -- claude crates/yz/tests/veri/claude.jsonl`

use raven_yz::ayristir::AkisAyristirici;
use raven_yz::komut::bitis_yazi;
use raven_yz::olay::Olay;
use raven_yz::saglayici::Saglayici;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let sag = a.first().and_then(|x| Saglayici::coz(x)).ok_or_else(|| anyhow::anyhow!("kullanım: cozumle <claude|codex|deepseek> <dosya.jsonl>"))?;
    let yol = a.get(1).ok_or_else(|| anyhow::anyhow!("dosya ver"))?;
    let metin = std::fs::read_to_string(yol)?;
    let mut a = AkisAyristirici::yeni(sag);
    for satir in metin.lines() {
        for o in a.satir(satir) {
            match o {
                Olay::Metin(t) => println!("[metin] {}", t.escape_debug()),
                Olay::Arac(c) => println!("[araç] {}: {}", c.ad, c.ozet),
                Olay::AracSonuc(s) => println!("[sonuç]{} {}", if s.hata { " (hata)" } else { "" }, s.sonuc),
                Olay::Oturum(id) => println!("[oturum] {id}"),
                Olay::Hata(m) => println!("[hata] {m}"),
                Olay::Bitis(b) => println!("{}", bitis_yazi(&b)),
            }
        }
    }
    for o in a.kapanis(false, false) {
        if let Olay::Bitis(b) = o {
            println!("{}", bitis_yazi(&b));
        }
    }
    Ok(())
}
