//! Ses dosyası bilgisi (ffprobe) ve istenirse LUFS/tepe ölçümü.

use crate::ffmpeg;
use anyhow::{Result, bail};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AudioBilgi {
    pub yol: PathBuf,
    pub bicim: String,
    pub sure: f64,
    pub codec: Option<String>,
    pub ornek_hz: Option<u32>,
    pub kanal: Option<u32>,
    pub bit_hiz: Option<u64>,
    pub boyut: u64,
    pub video: Option<String>,
    pub lufs: Option<f64>,
    pub tepe_db: Option<f64>,
}

fn sayi(v: &serde_json::Value) -> Option<f64> {
    match v {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// ffprobe JSON'unu çözümler (test için ayrı).
pub fn json_coz(yol: &Path, deger: &serde_json::Value) -> Result<AudioBilgi> {
    let format = deger.get("format").cloned().unwrap_or_default();
    let akislar = deger.get("streams").and_then(|s| s.as_array()).cloned().unwrap_or_default();
    let ses = akislar.iter().find(|s| s.get("codec_type").and_then(|v| v.as_str()) == Some("audio"));
    let Some(ses) = ses else {
        bail!("ses akışı yok: {}", yol.display());
    };
    let video = akislar.iter().find(|s| s.get("codec_type").and_then(|v| v.as_str()) == Some("video")).map(|v| {
        let codec = v.get("codec_name").and_then(|x| x.as_str()).unwrap_or("?");
        let w = v.get("width").and_then(sayi).unwrap_or(0.0) as u32;
        let h = v.get("height").and_then(sayi).unwrap_or(0.0) as u32;
        format!("{codec} {w}x{h}")
    });
    let sure = format.get("duration").and_then(sayi).unwrap_or(0.0);
    let bit_hiz = format
        .get("bit_rate")
        .and_then(sayi)
        .or_else(|| ses.get("bit_rate").and_then(sayi))
        .map(|x| x as u64);
    let boyut = std::fs::metadata(yol).map(|m| m.len()).unwrap_or(0);
    Ok(AudioBilgi {
        yol: yol.to_path_buf(),
        bicim: format.get("format_name").and_then(|v| v.as_str()).unwrap_or("?").to_string(),
        sure,
        codec: ses.get("codec_name").and_then(|v| v.as_str()).map(String::from),
        ornek_hz: ses.get("sample_rate").and_then(sayi).map(|x| x as u32),
        kanal: ses.get("channels").and_then(sayi).map(|x| x as u32),
        bit_hiz,
        boyut,
        video,
        lufs: None,
        tepe_db: None,
    })
}

/// Dosyanın ses bilgisini okur; `lufs_hesapla` ise çözüp entegre LUFS ve tepe ölçer.
pub fn oku(yol: &Path, lufs_hesapla: bool) -> Result<AudioBilgi> {
    if !yol.is_file() {
        bail!("dosya yok: {}", yol.display());
    }
    let deger = ffmpeg::ffprobe_json(yol)?;
    let mut b = json_coz(yol, &deger)?;
    if lufs_hesapla {
        if let Ok(ornekler) = raven_ses::ornekler(yol) {
            b.lufs = crate::lufs::entegre_lufs(&ornekler).ok();
            b.tepe_db = Some(crate::lufs::tepe_db(&ornekler));
        }
    }
    Ok(b)
}

pub fn yaz(b: &AudioBilgi) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let _ = writeln!(s, "Dosya: {}", b.yol.display());
    let _ = writeln!(s, "Biçim: {} ({:.2} sn)", b.bicim, b.sure);
    let _ = writeln!(
        s,
        "Ses: {}, {} Hz, {} kanal{}",
        b.codec.as_deref().unwrap_or("?"),
        b.ornek_hz.map_or("?".to_string(), |x| x.to_string()),
        b.kanal.map_or("?".to_string(), |x| x.to_string()),
        b.bit_hiz.map_or(String::new(), |x| format!(", {} kb/sn", x / 1000))
    );
    if let Some(v) = &b.video {
        let _ = writeln!(s, "Video: {v}");
    }
    let _ = writeln!(s, "Boyut: {:.2} MB", b.boyut as f64 / (1024.0 * 1024.0));
    if let Some(l) = b.lufs {
        let t = b.tepe_db.map_or("?".to_string(), |x| format!("{x:.1} dBFS"));
        let _ = writeln!(s, "Ses yüksekliği: {l:.1} LUFS, tepe {t}");
    }
    s
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn json_cozme_ve_eksik_ses() {
        let json: serde_json::Value = serde_json::from_str(
            r#"{"format":{"format_name":"mp3","duration":"56.3","bit_rate":"32000"},
                "streams":[{"codec_type":"audio","codec_name":"mp3","sample_rate":"44100","channels":2}]}"#,
        )
        .unwrap();
        let b = json_coz(Path::new("x.mp3"), &json).unwrap();
        assert_eq!(b.bicim, "mp3");
        assert_eq!(b.sure, 56.3);
        assert_eq!(b.ornek_hz, Some(44_100));
        assert_eq!(b.kanal, Some(2));
        assert_eq!(b.bit_hiz, Some(32_000));
        let yazi = yaz(&b);
        assert!(yazi.contains("44100 Hz") && yazi.contains("2 kanal"));
        let bos: serde_json::Value = serde_json::from_str(r#"{"format":{},"streams":[{"codec_type":"video","codec_name":"h264"}]}"#).unwrap();
        assert!(json_coz(Path::new("x.mp4"), &bos).is_err());
    }
}
