//! ffmpeg yolu: symphonia'nın açamadığı dosyalar için yedek. Her dosya için ayrı bir süreç açılır,
//! ses boru üzerinden akar. Süreç düşürülünce öldürülür ve beklenir: arkada ffmpeg kalmaz.

use anyhow::{Context, Result, bail};
use std::io::Read;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};

/// Konsol penceresi açmadan süreç hazırlar.
fn komut(program: &str) -> Command {
    let mut c = Command::new(program);
    c.stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// ffmpeg'in `f32le` olarak verdiği örnekleri okuyan akış.
pub struct Akis {
    cocuk: Child,
    cikti: ChildStdout,
    kanal: usize,
    /// Okunmuş ama henüz örneğe çevrilmemiş bayt.
    ham: Vec<u8>,
}

impl Akis {
    /// `yol` dosyasının `saniye` anından başlayarak akar. Süreç açılamazsa None.
    pub fn ac(yol: &Path, saniye: f64, kanal: usize, hiz: u32) -> Option<Akis> {
        let mut c = komut("ffmpeg");
        c.args(["-v", "error", "-nostdin"]);
        if saniye > 0.0 {
            c.arg("-ss").arg(format!("{saniye:.6}"));
        }
        c.arg("-i")
            .arg(yol)
            .args(["-f", "f32le", "-ac"])
            .arg(kanal.to_string())
            .arg("-ar")
            .arg(hiz.to_string())
            .arg("pipe:1")
            .stdout(Stdio::piped());
        let mut cocuk = c.spawn().ok()?;
        let Some(cikti) = cocuk.stdout.take() else {
            let _ = cocuk.kill();
            let _ = cocuk.wait();
            return None;
        };
        Some(Akis { cocuk, cikti, kanal, ham: Vec::new() })
    }

    /// `hedef`i örneklerle doldurur (kanal katı kadar). Dönen: yazılan örnek sayısı. 0 ise dosya bitti.
    pub fn oku(&mut self, hedef: &mut [f32]) -> usize {
        let istek = hedef.len() * 4;
        while self.ham.len() < istek {
            let mut parca = [0u8; 16384];
            match self.cikti.read(&mut parca) {
                Ok(n) if n > 0 => self.ham.extend_from_slice(&parca[..n]),
                _ => break,
            }
        }
        let n = (self.ham.len() / 4 / self.kanal * self.kanal).min(hedef.len());
        for (h, c) in hedef[..n].iter_mut().zip(self.ham[..n * 4].chunks_exact(4)) {
            *h = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        }
        self.ham.drain(..n * 4);
        n
    }
}

impl Drop for Akis {
    fn drop(&mut self) {
        let _ = self.cocuk.kill();
        let _ = self.cocuk.wait();
    }
}

/// Dosyanın süresi (saniye), ffprobe ile.
pub fn ffprobe_sure(yol: &Path) -> Result<f64> {
    let cikti = komut("ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "default=noprint_wrappers=1:nokey=1"])
        .arg(yol)
        .output()
        .context("ffprobe çalıştırılamadı")?;
    if !cikti.status.success() {
        bail!("ffprobe süre okuyamadı: {}", yol.display());
    }
    let metin = String::from_utf8_lossy(&cikti.stdout);
    metin.trim().parse::<f64>().with_context(|| format!("süre biçimi bozuk: {}", yol.display()))
}
