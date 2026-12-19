//! Gömülü Python betiğini (`stt.py`) alt süreç olarak çalıştırır, satır satır JSON olaylarını okur.
//! `python -I` kullanılmaz: faster-whisper'ın site paketlerini görmesi gerekir.

use crate::model::{Ayar, Kelime, Olay, Sonuc};
use anyhow::{Context, Result, bail};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

const BETIK: &str = include_str!("stt.py");
static SAYAC: AtomicU64 = AtomicU64::new(0);

/// Python betiğinin ve ayar dosyasının yazıldığı geçici klasör. `RAVEN_ALTYAZI_GECICI` varsa o kullanılır.
pub fn gecici_klasor() -> PathBuf {
    match std::env::var_os("RAVEN_ALTYAZI_GECICI") {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => std::env::temp_dir(),
    }
}

/// Tek satır JSON olayını ayrıştırır. Boş satır `None` döner.
pub fn olay_ayristir(satir: &str) -> Result<Option<Olay>> {
    let s = satir.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let v: serde_json::Value = serde_json::from_str(s).with_context(|| format!("Python betiğinin JSON satırı okunamadı: {s}"))?;
    let ad = v["olay"].as_str().context("olay alanı yok")?;
    let f = |k: &str| v[k].as_f64();
    let metin = |k: &str| v[k].as_str().map(str::to_string);
    let olay = match ad {
        "hazir" => Olay::Hazir {
            model: metin("model").unwrap_or_default(),
            dil: metin("dil"),
            sure: f("sure").unwrap_or(0.0),
        },
        "ilerleme" => Olay::Ilerleme(f("yuzde").context("ilerleme yuzdesi yok")?),
        "segment" => Olay::Segment {
            bas: f("bas").unwrap_or(0.0),
            son: f("son").unwrap_or(0.0),
            metin: metin("metin").unwrap_or_default(),
        },
        "kelime" => Olay::Kelime(Kelime {
            w: metin("w").unwrap_or_default(),
            bas: f("bas").unwrap_or(0.0),
            bitis: f("bitis").unwrap_or(0.0),
        }),
        "bitti" => Olay::Bitti { sure: f("sure").unwrap_or(0.0), dil: metin("dil") },
        "hata" => Olay::Hata { kod: metin("kod").unwrap_or_default(), mesaj: metin("mesaj").unwrap_or_default() },
        baska => bail!("bilinmeyen olay: {baska}"),
    };
    Ok(Some(olay))
}

fn kurulum_ipucu(mesaj: &str) -> String {
    format!("faster-whisper kurulu değil. Kurulum: pip install faster-whisper ({mesaj})")
}

/// Dosyayı yazıya çevirir; her ilerleme yüzdesinde `ilerleme` çağrılır. Sonuçta kelimeler ve süre döner.
pub fn calistir<F: FnMut(f64)>(dosya: &Path, ayar: &Ayar, mut ilerleme: F) -> Result<Sonuc> {
    if !dosya.is_file() {
        bail!("dosya yok: {}", dosya.display());
    }
    if !ayar.model_gecerli() {
        bail!("bilinmeyen model: {}. Seçenekler: {}", ayar.model, crate::model::MODELLER.join(", "));
    }
    let klasor = gecici_klasor();
    std::fs::create_dir_all(&klasor).with_context(|| format!("geçici klasör açılamadı: {}", klasor.display()))?;
    let n = SAYAC.fetch_add(1, Ordering::Relaxed);
    let betik_yolu = klasor.join(format!("raven_altyazi_{}_{n}.py", std::process::id()));
    let ayar_yolu = klasor.join(format!("raven_altyazi_{}_{n}.json", std::process::id()));
    let temizle = |b: &Path, a: &Path| {
        let _ = std::fs::remove_file(b);
        let _ = std::fs::remove_file(a);
    };
    std::fs::write(&betik_yolu, BETIK).with_context(|| format!("betik yazılamadı: {}", betik_yolu.display()))?;
    let ayar_json = serde_json::json!({
        "dosya": dosya.to_string_lossy(),
        "model": ayar.model,
        "dil": ayar.dil_secimi(),
        "ipucu": if ayar.ipucu.trim().is_empty() { serde_json::Value::Null } else { serde_json::Value::String(ayar.ipucu.trim().to_string()) },
    });
    let yazma = std::fs::File::create(&ayar_yolu)
        .and_then(|mut f| f.write_all(ayar_json.to_string().as_bytes()))
        .with_context(|| format!("ayar dosyası yazılamadı: {}", ayar_yolu.display()));
    if let Err(e) = yazma {
        temizle(&betik_yolu, &ayar_yolu);
        return Err(e);
    }

    let mut c = Command::new("python");
    c.arg("-u").arg(&betik_yolu).arg(&ayar_yolu).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let mut cocuk = match c.spawn() {
        Ok(x) => x,
        Err(e) => {
            temizle(&betik_yolu, &ayar_yolu);
            bail!("python çalıştırılamadı: {e}. Python 3 kurulu mu? faster-whisper için: pip install faster-whisper");
        }
    };

    // stderr'i ayrı iş parçacığında topla; boru dolarsa süreç tıkanmasın.
    let stderr_boru = cocuk.stderr.take();
    let stderr_is = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(b) = stderr_boru {
            use std::io::Read;
            let _ = BufReader::new(b).read_to_string(&mut s);
        }
        s
    });

    let mut sonuc = Sonuc { model: ayar.model.clone(), ..Default::default() };
    let mut hata: Option<String> = None;
    if let Some(stdout) = cocuk.stdout.take() {
        for satir in BufReader::new(stdout).lines() {
            let satir = satir.context("Python betiğinin çıktısı okunamadı")?;
            let olay = match olay_ayristir(&satir) {
                Ok(Some(o)) => o,
                Ok(None) => continue,
                Err(e) => {
                    hata = Some(format!("{e:#}"));
                    break;
                }
            };
            match olay {
                Olay::Hazir { model, dil, sure } => {
                    if !model.is_empty() {
                        sonuc.model = model;
                    }
                    if sure > 0.0 {
                        sonuc.sure = sure;
                    }
                    if dil.is_some() {
                        sonuc.dil = dil;
                    }
                }
                Olay::Ilerleme(y) => ilerleme(y.clamp(0.0, 100.0)),
                Olay::Segment { .. } => {}
                Olay::Kelime(k) => {
                    let w = k.w.trim();
                    if !w.is_empty() {
                        sonuc.kelimeler.push(Kelime {
                            w: w.to_string(),
                            bas: k.bas.max(0.0),
                            bitis: k.bitis.max(k.bas.max(0.0)),
                        });
                    }
                }
                Olay::Bitti { sure, dil } => {
                    if sure > 0.0 {
                        sonuc.sure = sure;
                    }
                    if dil.is_some() {
                        sonuc.dil = dil;
                    }
                }
                Olay::Hata { kod, mesaj } => {
                    hata = Some(if kod == "faster_whisper_yok" {
                        kurulum_ipucu(&mesaj)
                    } else if mesaj.is_empty() {
                        format!("Python betiği hata verdi ({kod})")
                    } else {
                        format!("{mesaj} ({kod})")
                    });
                    break;
                }
            }
        }
    }
    let durum = cocuk.wait().context("Python betiği beklenemedi")?;
    let stderr = stderr_is.join().unwrap_or_default();
    temizle(&betik_yolu, &ayar_yolu);

    if let Some(h) = hata {
        bail!("{h}");
    }
    if !durum.success() {
        let alt = stderr.lines().rev().find(|s| !s.trim().is_empty()).unwrap_or("bilinmeyen hata").trim().to_string();
        let kucuk = stderr.to_lowercase();
        if kucuk.contains("no module named") && kucuk.contains("faster_whisper") {
            bail!("{}", kurulum_ipucu(&alt));
        }
        bail!("Python betiği başarısız oldu: {alt}");
    }
    Ok(sonuc)
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn ilerleme_satiri_ayristirilir() {
        let o = olay_ayristir(r#"{"olay":"ilerleme","yuzde":42.5}"#).unwrap().unwrap();
        assert_eq!(o, Olay::Ilerleme(42.5));
    }

    #[test]
    fn kelime_satiri_ayristirilir() {
        let o = olay_ayristir(r#"{"olay":"kelime","w":"Gianniotis","bas":0.5,"bitis":1.25}"#).unwrap().unwrap();
        assert_eq!(o, Olay::Kelime(Kelime { w: "Gianniotis".into(), bas: 0.5, bitis: 1.25 }));
    }

    #[test]
    fn hata_satiri_ayristirilir() {
        let o = olay_ayristir(r#"{"olay":"hata","kod":"faster_whisper_yok","mesaj":"yok"}"#).unwrap().unwrap();
        assert_eq!(o, Olay::Hata { kod: "faster_whisper_yok".into(), mesaj: "yok".into() });
    }

    #[test]
    fn bos_satir_atlanir() {
        assert_eq!(olay_ayristir("   ").unwrap(), None);
    }

    #[test]
    fn bozuk_json_hata_verir() {
        assert!(olay_ayristir("{bozuk").is_err());
    }

    #[test]
    fn bitti_ve_hazir_ayristirilir() {
        let h = olay_ayristir(r#"{"olay":"hazir","model":"small","dil":"tr","sure":12.5}"#).unwrap().unwrap();
        assert_eq!(h, Olay::Hazir { model: "small".into(), dil: Some("tr".into()), sure: 12.5 });
        let b = olay_ayristir(r#"{"olay":"bitti","sure":12.5,"dil":"tr"}"#).unwrap().unwrap();
        assert_eq!(b, Olay::Bitti { sure: 12.5, dil: Some("tr".into()) });
    }

    #[test]
    fn olmayan_dosya_hata_verir() {
        let e = calistir(Path::new("boyle_bir_dosya_yok.wav"), &Ayar::default(), |_| {}).unwrap_err();
        assert!(format!("{e}").contains("dosya yok"));
    }

    #[test]
    fn bilinmeyen_model_hata_verir() {
        let e = calistir(Path::new("Cargo.toml"), &Ayar { model: "dev".into(), ..Default::default() }, |_| {}).unwrap_err();
        assert!(format!("{e}").contains("bilinmeyen model"));
    }
}
