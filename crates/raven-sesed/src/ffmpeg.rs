//! ffmpeg/ffprobe sarmalayıcısı: konsol penceresi açmadan çalıştırır, WAV yazar, atempo uygular.

use raven_dil::{t, tf};
use anyhow::{Context, Result, bail};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static SAYAC: AtomicU64 = AtomicU64::new(0);

/// Konsol penceresi açmadan süreç hazırlar.
pub fn komut(program: &str) -> Command {
    let mut c = Command::new(program);
    c.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// ffmpeg/ffprobe çalıştırır; başarısızsa stderr'in son satırıyla hata döner.
pub fn calistir(program: &str, args: &[String]) -> Result<std::process::Output> {
    let cikti = komut(program)
        .args(args)
        .output()
        .with_context(|| tf!("{program} could not run; is it installed?", "{program} çalıştırılamadı; kurulu mu?"))?;
    if !cikti.status.success() {
        let hata = String::from_utf8_lossy(&cikti.stderr);
        let satir = hata.lines().rev().find(|s| !s.trim().is_empty()).unwrap_or("bilinmeyen hata");
        bail!("{program} hata verdi: {}", satir.trim());
    }
    Ok(cikti)
}

/// ffmpeg'i sessiz ve onaylı kipte çalıştırır.
pub fn ffmpeg(args: &[String]) -> Result<std::process::Output> {
    let mut tam = vec!["-hide_banner".into(), "-nostats".into(), "-y".into(), "-v".into(), "error".into(), "-nostdin".into()];
    tam.extend_from_slice(args);
    calistir("ffmpeg", &tam)
}

/// ffprobe JSON çıktısı (format ve akışlar).
pub fn ffprobe_json(yol: &Path) -> Result<serde_json::Value> {
    let args = vec![
        "-v".into(),
        "error".into(),
        "-show_format".into(),
        "-show_streams".into(),
        "-of".into(),
        "json".into(),
        yol.to_string_lossy().into_owned(),
    ];
    let cikti = calistir("ffprobe", &args)?;
    serde_json::from_slice(&cikti.stdout).context(t!("could not read ffprobe JSON", "ffprobe JSON okunamadı"))
}

/// Benzersiz geçici dosya yolu.
pub fn gecici_yol(ad: &str) -> PathBuf {
    let n = SAYAC.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("raven_sesed_{}_{n}_{ad}", std::process::id()))
}

/// 16 bit PCM stereo WAV yazar (48 kHz ya da verilen hız). Örnekler [-1, 1] dışına kırpılır.
pub fn wav_yaz(yol: &Path, ornekler: &[f32], hiz: u32) -> Result<()> {
    let kare = (ornekler.len() / 2) as u32;
    let veri = kare * 4;
    if veri > u32::MAX - 36 {
        bail!(t!("WAV exceeds the 4 GB limit", "WAV 4 GB sınırını aşıyor"));
    }
    if let Some(d) = yol.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(d).with_context(|| t!("could not open folder: {}", "klasör açılamadı: {}", d.display()))?;
    }
    let dosya = File::create(yol).with_context(|| t!("could not write WAV: {}", "WAV yazılamadı: {}", yol.display()))?;
    let mut w = BufWriter::new(dosya);
    let mut bas = |b: &[u8]| -> std::io::Result<()> { w.write_all(b) };
    bas(b"RIFF")?;
    bas(&(36 + veri).to_le_bytes())?;
    bas(b"WAVEfmt ")?;
    bas(&16u32.to_le_bytes())?;
    bas(&1u16.to_le_bytes())?;
    bas(&2u16.to_le_bytes())?;
    bas(&hiz.to_le_bytes())?;
    bas(&(hiz * 4).to_le_bytes())?;
    bas(&4u16.to_le_bytes())?;
    bas(&16u16.to_le_bytes())?;
    bas(b"data")?;
    bas(&veri.to_le_bytes())?;
    let mut tampon = Vec::with_capacity(8192);
    for o in ornekler.chunks_exact(2) {
        for x in o {
            let x = x.clamp(-1.0, 1.0);
            let v = (x * 32_767.0).round() as i16;
            tampon.extend_from_slice(&v.to_le_bytes());
        }
        if tampon.len() >= 8192 {
            w.write_all(&tampon)?;
            tampon.clear();
        }
    }
    if !tampon.is_empty() {
        w.write_all(&tampon)?;
    }
    w.flush()?;
    Ok(())
}

/// `ornekler`i ffmpeg `atempo` süzgeciyle hızlandırır/yavaşlatır (perde korunur).
pub fn atempo(ornekler: &[f32], oran: f32) -> Result<Vec<f32>> {
    if !(oran > 0.0) || !oran.is_finite() {
        bail!(tf!("speed ratio must be greater than zero: {oran}", "hız oranı sıfırdan büyük olmalı: {oran}"));
    }
    if (oran - 1.0).abs() < 1e-6 || ornekler.is_empty() {
        return Ok(ornekler.to_vec());
    }
    let mut kalan = oran as f64;
    let mut adimlar: Vec<f64> = Vec::new();
    while kalan > 2.0 {
        adimlar.push(2.0);
        kalan /= 2.0;
    }
    while kalan < 0.5 {
        adimlar.push(0.5);
        kalan /= 0.5;
    }
    adimlar.push(kalan);
    let suzgec: String = adimlar.iter().map(|a| format!("atempo={a:.6}")).collect::<Vec<_>>().join(",");
    let girdi = gecici_yol("atempo_girdi.wav");
    wav_yaz(&girdi, ornekler, crate::HIZ)?;
    let args = vec![
        "-i".into(),
        girdi.to_string_lossy().into_owned(),
        "-vn".into(),
        "-af".into(),
        suzgec,
        "-f".into(),
        "f32le".into(),
        "-ac".into(),
        "2".into(),
        "-ar".into(),
        crate::HIZ.to_string(),
        "pipe:1".into(),
    ];
    let cikti = ffmpeg(&args);
    let _ = std::fs::remove_file(&girdi);
    let cikti = cikti?;
    let ham = cikti.stdout;
    let ornek: Vec<f32> = ham.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    if ornek.is_empty() {
        bail!(t!("could not change speed: ffmpeg returned no audio", "hız değiştirilemedi: ffmpeg ses döndürmedi"));
    }
    Ok(ornek)
}

/// `ornekler`e ffmpeg ses süzgeci (`-af`) uygular; sonuç 48 kHz stereo f32. Süre değişebilir (perde, ters, sessizlik).
pub fn suzgec(ornekler: &[f32], af: &str) -> Result<Vec<f32>> {
    if ornekler.is_empty() {
        return Ok(Vec::new());
    }
    let girdi = gecici_yol("suzgec_girdi.wav");
    wav_yaz(&girdi, ornekler, crate::HIZ)?;
    let args = vec![
        "-i".into(),
        girdi.to_string_lossy().into_owned(),
        "-vn".into(),
        "-af".into(),
        af.to_string(),
        "-f".into(),
        "f32le".into(),
        "-ac".into(),
        "2".into(),
        "-ar".into(),
        crate::HIZ.to_string(),
        "pipe:1".into(),
    ];
    let cikti = ffmpeg(&args);
    let _ = std::fs::remove_file(&girdi);
    let ham = cikti?.stdout;
    let ornek: Vec<f32> = ham.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    if ornek.is_empty() {
        bail!(tf!("could not apply filter ({af}): ffmpeg returned no audio", "süzgeç uygulanamadı ({af}): ffmpeg ses döndürmedi"));
    }
    Ok(ornek)
}

/// Başka bir dosyanın sesini 48 kHz stereo f32 örnekleriyle çözer (ffmpeg, borudan).
pub fn coz_ffmpeg(yol: &Path) -> Result<Vec<f32>> {
    if !yol.is_file() {
        bail!("dosya yok: {}", yol.display());
    }
    let args = vec![
        "-i".into(),
        yol.to_string_lossy().into_owned(),
        "-vn".into(),
        "-f".into(),
        "f32le".into(),
        "-ac".into(),
        "2".into(),
        "-ar".into(),
        crate::HIZ.to_string(),
        "pipe:1".into(),
    ];
    let cikti = ffmpeg(&args)?;
    let ornek: Vec<f32> = cikti.stdout.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    if ornek.is_empty() {
        bail!(t!("could not decode audio: {}", "ses çözülemedi: {}", yol.display()));
    }
    Ok(ornek)
}
