//! `raven yz <claude|codex|deepseek> "<mesaj>" [--klasor <yol>]` komut satırı denemesi:
//! akış terminale yazılır, olaylar ayrıştırıldıkça görünür.

use crate::olay::{Bitis, Olay};
use crate::oturum::Oturum;
use crate::saglayici::Saglayici;
use anyhow::{Context, Result, bail};
use std::io::Write;
use std::path::PathBuf;

pub const YARDIM: &str = "\
raven yz <claude|codex|deepseek> \"mesaj\" [--klasor <yol>] [--model <ad>] [--devam <gecmis.json>]
  Sağlayıcıyı alt süreç olarak çalıştırır, akışı ayrıştırıp terminale yazar.
  --klasor: çalışma klasörü (varsayılan: bulunduğun klasör)
  --model:  sağlayıcı modeli (boş/verilmezse sağlayıcının varsayılanı)
  --devam:  .raven/yz altındaki geçmiş oturum dosyasından devam ettirir";

pub fn bitis_yazi(b: &Bitis) -> String {
    if b.iptal {
        return "[bitti] durduruldu".into();
    }
    let mut p = vec![if b.basarili { "[bitti] tamam".to_string() } else { "[bitti] hata".to_string() }];
    let toplam = b.toplam_token.or_else(|| match (b.giris_token, b.cikis_token) {
        (Some(g), Some(c)) => Some(g.saturating_add(c)),
        (Some(g), None) => Some(g),
        (None, Some(c)) => Some(c),
        _ => None,
    });
    if let Some(t) = toplam {
        match (b.giris_token, b.cikis_token) {
            (Some(g), Some(c)) => p.push(format!("{t} token (giriş {g} / çıkış {c})")),
            _ => p.push(format!("{t} token")),
        }
    }
    if let Some(c) = b.maliyet {
        p.push(format!("{c:.4} $"));
    }
    if let Some(ms) = b.sure_ms {
        p.push(format!("{:.1} sn", ms as f64 / 1000.0));
    }
    p.join(" · ")
}

pub fn calistir(a: &[String]) -> Result<()> {
    if a.is_empty() || a[0] == "--yardim" || a[0] == "yardim" {
        println!("{YARDIM}");
        return Ok(());
    }
    let sag = Saglayici::coz(&a[0]).with_context(|| format!("bilinmeyen sağlayıcı: {} (claude, codex, deepseek)", a[0]))?;
    let mut klasor: Option<PathBuf> = None;
    let mut model: Option<String> = None;
    let mut devam: Option<PathBuf> = None;
    let mut parcalar: Vec<String> = Vec::new();
    let mut i = 1;
    while i < a.len() {
        match a[i].as_str() {
            "--klasor" => {
                let v = a.get(i + 1).context("--klasor bir yol ister")?;
                klasor = Some(PathBuf::from(v));
                i += 2;
            }
            "--model" => {
                let v = a.get(i + 1).context("--model bir ad ister")?;
                model = Some(v.clone());
                i += 2;
            }
            "--devam" => {
                let v = a.get(i + 1).context("--devam geçmiş dosyası ister")?;
                devam = Some(PathBuf::from(v));
                i += 2;
            }
            "--yardim" => {
                println!("{YARDIM}");
                return Ok(());
            }
            x if x.starts_with("--") => bail!("bilinmeyen seçenek: {x}"),
            x => {
                parcalar.push(x.to_string());
                i += 1;
            }
        }
    }
    let mesaj = parcalar.join(" ");
    if mesaj.trim().is_empty() {
        bail!("mesaj ver: raven yz <claude|codex|deepseek> \"mesaj\" [--klasor <yol>]");
    }
    let mut oturum = match devam.as_deref() {
        Some(yol) => {
            let mut o = Oturum::yukle(yol)?;
            if o.saglayici != sag {
                o.saglayici = sag;
                o.model = sag.varsayilan_model().to_string();
                o.saglayici_oturumu = None;
            }
            if let Some(k) = &klasor {
                o.klasor_ata(k);
            }
            o
        }
        None => {
            let k = klasor.unwrap_or(std::env::current_dir().context("çalışma klasörü okunamadı")?);
            Oturum::yeni(sag, k)
        }
    };
    if let Some(m) = model {
        oturum.model = m;
    }
    println!("# {} · {} · {}", sag.ad(), oturum.model, oturum.klasor.display());
    let akis = oturum.baslat(&mesaj, None)?;
    let mut satir_basi = true;
    let mut bitti = false;
    while let Some(o) = akis.bekle() {
        match o {
            Olay::Metin(t) => {
                print!("{t}");
                satir_basi = t.ends_with('\n');
                let _ = std::io::stdout().flush();
                oturum.uygula(Olay::Metin(t));
            }
            Olay::Arac(a) => {
                if !satir_basi {
                    println!();
                }
                println!("[araç] {}: {}", a.ad, if a.ozet.is_empty() { "(özet yok)" } else { &a.ozet });
                satir_basi = true;
                oturum.uygula(Olay::Arac(a));
            }
            Olay::AracSonuc(s) => {
                if !satir_basi {
                    println!();
                }
                println!(
                    "[sonuç]{} {}",
                    if s.hata { " (hata)" } else { "" },
                    if s.sonuc.is_empty() { "(boş)" } else { &s.sonuc }
                );
                satir_basi = true;
                oturum.uygula(Olay::AracSonuc(s));
            }
            Olay::Oturum(id) => {
                oturum.uygula(Olay::Oturum(id));
            }
            Olay::Hata(m) => {
                if !satir_basi {
                    println!();
                }
                println!("[hata] {m}");
                satir_basi = true;
                oturum.uygula(Olay::Hata(m));
            }
            Olay::Bitis(b) => {
                if !satir_basi {
                    println!();
                }
                println!("{}", bitis_yazi(&b));
                oturum.uygula(Olay::Bitis(b));
                bitti = true;
                break;
            }
        }
    }
    if !satir_basi {
        println!();
    }
    if !bitti {
        println!("[bitti] akış kapandı");
    }
    Ok(())
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn bitis_yazilari() {
        let b = Bitis {
            basarili: true,
            iptal: false,
            maliyet: Some(0.0015),
            giris_token: Some(100),
            cikis_token: Some(5),
            toplam_token: Some(105),
            sure_ms: Some(1500),
        };
        let s = bitis_yazi(&b);
        assert!(s.contains("tamam"));
        assert!(s.contains("105 token"));
        assert!(s.contains("0.0015 $"));
        assert!(s.contains("1.5 sn"));
        assert_eq!(bitis_yazi(&Bitis { iptal: true, ..Default::default() }), "[bitti] durduruldu");
    }
}
