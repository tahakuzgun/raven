//! `raven ses` komut satırı: bilgi, kes, normallestir, donustur, konusma, dalga.

use crate::bilgi;
use crate::dalga::TepeOnbellek;
use crate::donustur::{self, Bicim, DonusturAyar, Kanal};
use crate::ffmpeg;
use crate::kes::{self, KesAyar, KesSonuc};
use crate::lufs;
use crate::png::{self, Gorunum};
use crate::spiker::{self, AlgilamaAyar};
use anyhow::{Context, Result, bail};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::str::FromStr;

pub const YARDIM: &str = "raven ses <islem> ...
  bilgi <dosya> [--lufs]                 süre, biçim, codec, örnekleme hızı, kanal, bit hızı (--lufs: LUFS ve tepe)
  kes <dosya> <a> <b> [--cikti x.wav] [--fade 0.05] [--sessizlik-kirp] [--esik -40]
                                        a-b saniye arasını keser (video olabilir), kısa fade ve WAV yazar
  normallestir <dosya> --lufs -14 [--cikti x] [--kalite 192]
                                        EBU R128 entegre yüksekliği hedefe getirir (-14 / -16 / -23)
  donustur <dosya|klasör>... --bicim wav|mp3|m4a|ogg|flac [--kalite 192] [--ornek-hz N] [--kanal mono|stereo] [--cikti klasör]
                                        ses biçimi dönüştürür; klasördeki bütün ses dosyalarını toplu çevirir
  konusma <dosya> [--esik -40] [--min-sessiz 0.3] [--min-konusma 0.1] [--json]
                                        sessizlik algılama ile konuşma bölgelerini listeler
  dalga <dosya> [--cikti dalga.png] [--bas sn] [--son sn] [--genislik 1200] [--yukseklik 320] [--secim a:b] [--imlec sn]
                                        panelin dalga biçimi görüntüsünü PNG'ye çizer";

fn secenek(a: &mut Vec<String>, ad: &str) -> Option<String> {
    let i = a.iter().position(|x| x == ad)?;
    let v = a.get(i + 1).cloned();
    a.drain(i..(i + 2).min(a.len()));
    v
}

fn bayrak(a: &mut Vec<String>, ad: &str) -> bool {
    let n = a.len();
    a.retain(|x| x != ad);
    n != a.len()
}

fn sayi(s: &str, ad: &str) -> Result<f64> {
    s.parse::<f64>().with_context(|| format!("{ad} sayı değil: {s}"))
}

/// `raven ses` alt komutları. `args` "ses"den sonraki argümanlardır.
pub fn komut(args: &[String]) -> Result<String> {
    let mut a: Vec<String> = args.to_vec();
    let Some(islem) = a.first().cloned() else {
        return Ok(format!("{YARDIM}\n"));
    };
    a.remove(0);
    match islem.as_str() {
        "bilgi" => bilgi_komut(&mut a),
        "kes" => kes_komut(&mut a),
        "normallestir" => normallestir_komut(&mut a),
        "donustur" => donustur_komut(&mut a),
        "konusma" => konusma_komut(&mut a),
        "dalga" => dalga_komut(&mut a),
        "yardim" | "--yardim" | "-h" | "help" => Ok(format!("{YARDIM}\n")),
        x => bail!("bilinmeyen ses işlemi: {x}\n{YARDIM}"),
    }
}

fn bilgi_komut(a: &mut Vec<String>) -> Result<String> {
    let lufs_hesapla = bayrak(a, "--lufs");
    let yol = a.first().context("dosya ver: raven ses bilgi <dosya>")?;
    let b = bilgi::oku(Path::new(yol), lufs_hesapla)?;
    Ok(bilgi::yaz(&b))
}

fn kes_komut(a: &mut Vec<String>) -> Result<String> {
    let cikti = secenek(a, "--cikti").map(PathBuf::from);
    let fade = match secenek(a, "--fade") {
        Some(s) => sayi(&s, "fade")?,
        None => 0.02,
    };
    let sessizlik_kirp = bayrak(a, "--sessizlik-kirp");
    let esik = match secenek(a, "--esik") {
        Some(s) => sayi(&s, "eşik")? as f32,
        None => -40.0,
    };
    if a.len() < 3 {
        bail!("kullanım: raven ses kes <dosya> <a> <b> [--cikti x.wav] [--fade 0.05] [--sessizlik-kirp]");
    }
    let kaynak = PathBuf::from(&a[0]);
    let bas = sayi(&a[1], "başlangıç")?;
    let son = sayi(&a[2], "bitiş")?;
    let cikti = cikti.unwrap_or_else(|| {
        let stem = kaynak.file_stem().and_then(|s| s.to_str()).unwrap_or("kesit");
        kaynak.with_file_name(format!("{stem}_kes.wav"))
    });
    if cikti == kaynak {
        bail!("çıktı kaynağın üstüne yazılamaz: {}", cikti.display());
    }
    let ayar = KesAyar { bas, son, fade_sn: fade, sessizlik_kirp, esik_db: esik, ..Default::default() };
    let sonuc = kes::kes_ve_yaz(&kaynak, &ayar, &cikti)?;
    Ok(kes_yazi(&cikti, &sonuc, sessizlik_kirp))
}

fn kes_yazi(cikti: &Path, s: &KesSonuc, kirpma: bool) -> String {
    let mut y = format!(
        "{}: {:.2}-{:.2} sn -> {:.3} sn, {} örnek, tepe {:.1} dBFS",
        cikti.display(),
        s.bas,
        s.son,
        s.sure,
        s.ornek_sayisi,
        s.tepe_db
    );
    if let Some(l) = s.lufs {
        let _ = write!(y, ", {l:.1} LUFS");
    }
    if kirpma && (s.kirpilan_bas > 0.0 || s.kirpilan_son > 0.0) {
        let _ = write!(y, " (sessizlik kırpıldı: baş {:.3} sn, son {:.3} sn)", s.kirpilan_bas, s.kirpilan_son);
    }
    y.push('\n');
    y
}

fn normallestir_komut(a: &mut Vec<String>) -> Result<String> {
    let hedef = match secenek(a, "--lufs") {
        Some(s) => sayi(&s, "--lufs")?,
        None => bail!("hedef ver: --lufs -14 (ya da -16, -23)"),
    };
    let cikti = secenek(a, "--cikti").map(PathBuf::from);
    let kalite = match secenek(a, "--kalite") {
        Some(s) => s.parse::<u32>().with_context(|| format!("kalite sayı değil: {s}"))?,
        None => 192,
    };
    let kaynak = PathBuf::from(a.first().context("dosya ver: raven ses normallestir <dosya> --lufs -14")?);
    if !kaynak.is_file() {
        bail!("dosya yok: {}", kaynak.display());
    }
    let cikti = cikti.unwrap_or_else(|| {
        let stem = kaynak.file_stem().and_then(|s| s.to_str()).unwrap_or("ses");
        let uz = kaynak.extension().and_then(|s| s.to_str()).map(|s| s.to_lowercase()).unwrap_or_default();
        let uz = if Bicim::from_str(&uz).is_ok() { uz } else { "wav".into() };
        kaynak.with_file_name(format!("{stem}_norm.{uz}"))
    });
    if cikti == kaynak {
        bail!("çıktı kaynağın üstüne yazılamaz: {}", cikti.display());
    }
    let mut ornekler = raven_ses::ornekler(&kaynak)?;
    let bilgi = lufs::normalize_et(&mut ornekler, hedef)?;
    yaz_normallestirilmis(&ornekler, &cikti, kalite)?;
    let mut y = format!(
        "{}: {:.2} LUFS -> {:.2} LUFS (hedef {:.0}, kazanç {:+.2} dB), tepe {:.1} dBFS -> {}\n",
        kaynak.display(),
        bilgi.once_lufs,
        bilgi.sonra_lufs,
        hedef,
        bilgi.kazanc_db,
        bilgi.tepe_db,
        cikti.display()
    );
    if bilgi.tepe_db > 0.0 {
        let _ = writeln!(y, "uyarı: tepe 0 dBFS üstünde; kırpmamak için tepe sınırlama uygula");
    }
    Ok(y)
}

/// Normalleştirilmiş örnekleri hedef uzantıya göre yazar (wav doğrudan, diğerleri ffmpeg ile).
fn yaz_normallestirilmis(ornekler: &[f32], cikti: &Path, kalite: u32) -> Result<()> {
    let uz = cikti.extension().and_then(|s| s.to_str()).unwrap_or("wav").to_lowercase();
    let bicim = Bicim::from_str(&uz).unwrap_or(Bicim::Wav);
    if bicim == Bicim::Wav {
        ffmpeg::wav_yaz(cikti, ornekler, crate::HIZ)?;
        return Ok(());
    }
    let gecici = ffmpeg::gecici_yol("norm.wav");
    ffmpeg::wav_yaz(&gecici, ornekler, crate::HIZ)?;
    let ayar = DonusturAyar { bicim, kalite, ornek_hz: None, kanal: None };
    let s = donustur::donustur_dosya(&gecici, cikti, &ayar);
    let _ = std::fs::remove_file(&gecici);
    s?;
    Ok(())
}

fn donustur_komut(a: &mut Vec<String>) -> Result<String> {
    let bicim = match secenek(a, "--bicim") {
        Some(s) => Bicim::from_str(&s)?,
        None => bail!("biçim ver: --bicim wav|mp3|m4a|ogg|flac"),
    };
    let kalite = match secenek(a, "--kalite") {
        Some(s) => s.parse::<u32>().with_context(|| format!("kalite sayı değil: {s}"))?,
        None => 192,
    };
    let ornek_hz = match secenek(a, "--ornek-hz") {
        Some(s) => Some(s.parse::<u32>().with_context(|| format!("örnekleme hızı sayı değil: {s}"))?),
        None => None,
    };
    let kanal = match secenek(a, "--kanal") {
        Some(s) => Some(Kanal::from_str(&s)?),
        None => None,
    };
    let cikti = secenek(a, "--cikti").map(PathBuf::from);
    let girdiler = a.clone();
    let ayar = DonusturAyar { bicim, kalite, ornek_hz, kanal };
    let dosyalar = donustur::yollari_topla(&girdiler)?;
    if dosyalar.is_empty() {
        bail!("dönüştürülecek ses dosyası yok");
    }
    let mut s = String::new();
    let (mut basarili, mut hata, mut toplam_bayt) = (0usize, 0usize, 0u64);
    for kaynak in &dosyalar {
        let ad = format!("{}.{}", donustur::kok(kaynak), bicim.uzanti());
        let ham_hedef = match &cikti {
            Some(d) => d.join(&ad),
            None => kaynak.with_file_name(&ad),
        };
        let hedef = donustur::cakismayan_yol(ham_hedef, kaynak);
        match donustur::donustur_dosya(kaynak, &hedef, &ayar) {
            Ok(x) => {
                basarili += 1;
                toplam_bayt += x.bayt;
                let _ = writeln!(s, "{} -> {} ({} bayt)", kaynak.display(), x.cikti.display(), x.bayt);
            }
            Err(e) => {
                hata += 1;
                let _ = writeln!(s, "{}: hata: {e:#}", kaynak.display());
            }
        }
    }
    let _ = writeln!(
        s,
        "{basarili} dosya {} biçimine dönüştürüldü ({} kb/sn, {}), {} MB{}",
        bicim.ad(),
        kalite,
        bicim.uzanti(),
        toplam_bayt as f64 / 1_048_576.0,
        if hata > 0 { format!(", {hata} hata") } else { String::new() }
    );
    Ok(s)
}

fn konusma_komut(a: &mut Vec<String>) -> Result<String> {
    let esik = match secenek(a, "--esik") {
        Some(s) => sayi(&s, "eşik")? as f32,
        None => -40.0,
    };
    let min_sessiz = match secenek(a, "--min-sessiz") {
        Some(s) => sayi(&s, "min sessizlik")?,
        None => 0.3,
    };
    let min_konusma = match secenek(a, "--min-konusma") {
        Some(s) => sayi(&s, "min konuşma")?,
        None => 0.1,
    };
    let json = bayrak(a, "--json");
    let yol = PathBuf::from(a.first().context("dosya ver: raven ses konusma <dosya>")?);
    let ornekler = raven_ses::ornekler(&yol)?;
    let sure = (ornekler.len() / 2) as f64 / crate::HIZ as f64;
    let ayar = AlgilamaAyar { esik_db: esik, min_sessiz_sn: min_sessiz, min_konusma_sn: min_konusma };
    let bolgeler = spiker::konusma_bolgeleri(&ornekler, ayar);
    let toplam: f64 = bolgeler.iter().map(|b| b.sure()).sum();
    if json {
        let deger = serde_json::json!({
            "dosya": yol.display().to_string(),
            "sure": sure,
            "esik_db": esik,
            "bolgeler": bolgeler.iter().map(|b| serde_json::json!({"bas": b.bas, "son": b.son, "sure": b.sure()})).collect::<Vec<_>>(),
            "toplam_konusma": toplam,
        });
        return Ok(format!("{}\n", serde_json::to_string(&deger)?));
    }
    let mut s = String::new();
    for (i, b) in bolgeler.iter().enumerate() {
        let _ = writeln!(s, "{:>3}. {:.2} - {:.2} sn ({:.2} sn)", i + 1, b.bas, b.son, b.sure());
    }
    let _ = writeln!(
        s,
        "{}: {:.2} sn, {} konuşma bölgesi, toplam konuşma {:.2} sn (eşik {:.0} dBFS)",
        yol.display(),
        sure,
        bolgeler.len(),
        toplam,
        esik
    );
    Ok(s)
}

fn dalga_komut(a: &mut Vec<String>) -> Result<String> {
    let cikti = secenek(a, "--cikti").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("dalga.png"));
    let bas = match secenek(a, "--bas") {
        Some(s) => Some(sayi(&s, "başlangıç")?),
        None => None,
    };
    let son = match secenek(a, "--son") {
        Some(s) => Some(sayi(&s, "bitiş")?),
        None => None,
    };
    let genislik = match secenek(a, "--genislik") {
        Some(s) => s.parse::<u32>().with_context(|| format!("genişlik sayı değil: {s}"))?,
        None => 1200,
    };
    let yukseklik = match secenek(a, "--yukseklik") {
        Some(s) => s.parse::<u32>().with_context(|| format!("yükseklik sayı değil: {s}"))?,
        None => 320,
    };
    let secim = match secenek(a, "--secim") {
        Some(s) => {
            let (x, y) = s.split_once(':').context("--secim a:b biçiminde olmalı")?;
            Some((sayi(x, "seçim başı")?, sayi(y, "seçim sonu")?))
        }
        None => None,
    };
    let imlec = match secenek(a, "--imlec") {
        Some(s) => Some(sayi(&s, "imleç")?),
        None => None,
    };
    let yol = PathBuf::from(a.first().context("dosya ver: raven ses dalga <dosya> --cikti x.png")?);
    let onb = TepeOnbellek::ac(&yol)?;
    let gorunum = Gorunum {
        bas_sn: bas.unwrap_or(0.0),
        son_sn: son.unwrap_or(onb.sure),
        secim,
        imlec,
    };
    png::png_yaz(&onb, &gorunum, genislik, yukseklik, &cikti)?;
    Ok(format!(
        "{}: {:.2} sn, {} düzey, {:.2}-{:.2} sn görünüm -> {} ({}x{})\n",
        yol.display(),
        onb.sure,
        onb.seviye_sayisi(),
        gorunum.bas_sn,
        gorunum.son_sn,
        cikti.display(),
        genislik,
        yukseklik
    ))
}
