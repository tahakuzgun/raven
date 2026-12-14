//! Karışımı WAV olarak yazar (render). Karışım çekirdeğini tek iş parçacığında, bloklar hâlinde çalıştırır;
//! dosya bellekte tutulmaz, bloklar geldikçe diske yazılır.

use crate::karistir::Karisici;
use crate::{HIZ, KarisimBilgi};
use anyhow::{Context, Result, bail};
use raven_model::SesIzi;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

/// Bir seferde işlenen kare (100 ms).
const PARCA: usize = 4_800;
/// Bu genlik altındaki örnek 16 bitte sıfıra yuvarlanır: dosyada "tam sessiz" demektir.
const SESSIZ_ESIK: f32 = 0.5 / 32_767.0;
/// Sessizliğin raporlanması için en az süre (kare): 2 sn.
const SESSIZ_MIN: u64 = 2 * HIZ as u64;

pub fn karisim_yaz(izler: &[SesIzi], coz: &dyn Fn(&str) -> Option<PathBuf>, bas: f64, sure: f64, cikti: &Path) -> Result<KarisimBilgi> {
    let f0 = (bas.max(0.0) * HIZ as f64).round() as u64;
    let toplam = (sure.max(0.0) * HIZ as f64).round() as u64;
    let veri = toplam * 4;
    // RIFF başlığı 32 bitlik boyut taşır: 4 GB'ı aşan kayıt tek WAV olamaz.
    if veri > u32::MAX as u64 - 36 {
        bail!("kayıt WAV sınırını (4 GB) aşıyor");
    }
    let dosya = File::create(cikti).with_context(|| format!("WAV yazılamadı: {}", cikti.display()))?;
    let mut yaz = BufWriter::new(dosya);
    baslik(&mut yaz, veri as u32)?;

    let mut kar = Karisici::kur(izler, coz, &mut HashMap::new());
    let mut bilgi = KarisimBilgi::default();
    let mut tampon = vec![0f32; 2 * PARCA];
    let mut bayt = Vec::with_capacity(4 * PARCA);
    let mut kare_toplam = 0f64;
    let mut sessiz_bas: Option<u64> = None;
    let mut i = 0u64;
    while i < toplam {
        let n = ((toplam - i) as usize).min(PARCA);
        let blok = &mut tampon[..2 * n];
        bilgi.kirpilan += kar.blok_uret(f0 + i, blok);
        bayt.clear();
        for (j, ornek) in blok.chunks_exact(2).enumerate() {
            let (l, r) = (ornek[0], ornek[1]);
            let f = f0 + i + j as u64;
            bilgi.tepe = bilgi.tepe.max(l.abs()).max(r.abs());
            kare_toplam += (l * l + r * r) as f64;
            if l.abs() < SESSIZ_ESIK && r.abs() < SESSIZ_ESIK {
                if sessiz_bas.is_none() {
                    sessiz_bas = Some(f);
                }
            } else if let Some(b) = sessiz_bas.take() {
                sessizlik_ekle(&mut bilgi, b, f);
            }
            for x in [l, r] {
                bayt.extend_from_slice(&((x * 32_767.0).round() as i16).to_le_bytes());
            }
        }
        yaz.write_all(&bayt)?;
        i += n as u64;
    }
    if let Some(b) = sessiz_bas {
        sessizlik_ekle(&mut bilgi, b, f0 + toplam);
    }
    yaz.flush()?;
    if toplam > 0 {
        bilgi.rms = (kare_toplam / (2 * toplam) as f64).sqrt() as f32;
    }
    Ok(bilgi)
}

/// `b..f` karelik sessizlik 2 sn'den uzunsa proje saniyesi olarak kaydeder.
fn sessizlik_ekle(bilgi: &mut KarisimBilgi, b: u64, f: u64) {
    if f - b > SESSIZ_MIN {
        bilgi.sessizlikler.push((b as f64 / HIZ as f64, f as f64 / HIZ as f64));
    }
}

/// 48 kHz, stereo, 16 bit PCM WAV başlığı. `veri` veri bölümünün bayt sayısı.
fn baslik(w: &mut impl Write, veri: u32) -> std::io::Result<()> {
    w.write_all(b"RIFF")?;
    w.write_all(&(36 + veri).to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&1u16.to_le_bytes())?;
    w.write_all(&2u16.to_le_bytes())?;
    w.write_all(&HIZ.to_le_bytes())?;
    w.write_all(&(HIZ * 4).to_le_bytes())?;
    w.write_all(&4u16.to_le_bytes())?;
    w.write_all(&16u16.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&veri.to_le_bytes())
}
