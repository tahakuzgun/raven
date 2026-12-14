//! MP4: kareler ekran kartında çizilir, ekran kartının video kodlayıcısına (AMD AMF) boruyla verilir.
//! Diske ara kare yazılmaz.

use crate::betik::Betikler;
use crate::calisma::Calisma;
use anyhow::{Context, Result, bail};
use raven_gpu::{Aktarici, Cizici, pencresiz};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::sync_channel;
use std::time::Instant;

#[derive(Clone, Debug)]
pub struct Ayar {
    pub bas: f64,
    pub son: Option<f64>,
    pub cikti: PathBuf,
    /// Küçük sayı daha iyi ve daha büyük dosya (16..32).
    pub kalite: u32,
    pub hevc: bool,
    /// Telefon sürümü: H.264, hedef boyut 30 MB altı (video hızı süreye göre), ses 96 kb/sn.
    pub telefon: bool,
}

/// Telefon sürümünün hedef boyutu (bayt). Kullanıcı kuralı: 30 MB altı.
const TELEFON_BAYT: f64 = 29e6;

pub struct Bilgi {
    pub kare: u64,
    pub saniye: f64,
    pub mb: f64,
    pub ses_uyarisi: String,
}

fn kodlayici_var(ad: &str) -> bool {
    pencresiz(&mut Command::new("ffmpeg"))
        .args(["-v", "error", "-f", "lavfi", "-i", "color=black:s=256x256:d=0.1", "-c:v", ad, "-f", "null", "-"])
        .output()
        .is_ok_and(|c| c.status.success())
}

pub fn varsayilan_cikti(yol: &Path) -> PathBuf {
    let ad = yol.file_name().and_then(|a| a.to_str()).unwrap_or("video").trim_end_matches(raven_model::UZANTI).to_string();
    yol.with_file_name(format!("{ad}.mp4"))
}

/// Telefon sürümünün varsayılan adı: `<ad>_telefon.mp4`.
pub fn telefon_cikti(yol: &Path) -> PathBuf {
    let ad = yol.file_name().and_then(|a| a.to_str()).unwrap_or("video").trim_end_matches(raven_model::UZANTI).to_string();
    yol.with_file_name(format!("{ad}_telefon.mp4"))
}

/// `ilerleme(kare, toplam)` false dönerse iş bırakılır.
pub fn aktar(yol: &Path, ayar: &Ayar, ilerleme: &mut dyn FnMut(u64, u64) -> bool) -> Result<Bilgi> {
    let c = Calisma::ac(yol)?;
    let p = &c.proje;
    let fps = p.fps;
    let son = ayar.son.unwrap_or(p.sure()).min(p.sure());
    let k0 = (ayar.bas.max(0.0) * fps).round() as u64;
    let k1 = (son * fps).round() as u64;
    if k1 <= k0 {
        bail!("aralık boş: {:.2} - {:.2} sn", ayar.bas, son);
    }
    let n = k1 - k0;
    let (w, h) = (p.genislik & !1, p.yukseklik & !1);
    let t0 = Instant::now();

    // Önce ses: hızlıdır, sorun varsa render başlamadan çıkar.
    let wav = std::env::temp_dir().join(format!("raven_ses_{}.wav", std::process::id()));
    let mut ses_uyarisi = String::new();
    let sesli = p.ses.iter().any(|i| !i.sessiz && !i.klipler.is_empty());
    if sesli {
        let coz = c.cozucu();
        let b = raven_ses::karisim_yaz(&p.ses, &|a| coz(a), k0 as f64 / fps, n as f64 / fps, &wav)?;
        if b.kirpilan > 100 {
            ses_uyarisi = format!("ses {} örnekte kırpıldı (seviye yüksek)", b.kirpilan);
        }
    }

    let mut cizici = Cizici::basli()?;
    cizici.kaynak_ayarla(c.cozucu());
    let mut betikler = Betikler::yeni(true);
    betikler.proje_ayarla(&c.dizin);
    let hedef = cizici.hedef(w, h);
    let mut aktarici = Aktarici::yeni(&cizici, &hedef);

    // Kısa videoda yazı ve çizgi net kalsın diye işlemci kodlayıcısı; saatlik videoda ekran kartı.
    // Telefon sürümü her zaman H.264 (yaygın oynatılır); hevc bayrağı burada yok sayılır.
    let kodlayici = if ayar.telefon {
        "libx264"
    } else if ayar.hevc && kodlayici_var("hevc_amf") {
        "hevc_amf"
    } else {
        "libx264"
    };
    let mut komut = Command::new("ffmpeg");
    pencresiz(&mut komut).args(["-hide_banner", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "nv12", "-s", &format!("{w}x{h}"), "-r", &fps.to_string(), "-i", "-"]);
    if sesli {
        let ses_bit = if ayar.telefon { "96k" } else { "256k" };
        komut.arg("-i").arg(&wav).args(["-c:a", "aac", "-b:a", ses_bit, "-shortest"]);
    }
    // setparams yalnız etiketler: etiketsiz bırakılırsa ffmpeg rengi BT.601 sanıp kızartır.
    komut.args(["-vf", "setparams=range=tv:colorspace=bt709:color_primaries=bt709:color_trc=bt709", "-c:v", kodlayici]);
    let q = ayar.kalite.clamp(10, 40);
    if ayar.telefon {
        // Süre boyunca 30 MB'a sığacak hız; ses payı düşülür, en çok 3,4 Mb/sn.
        let sure = (k1 - k0) as f64 / fps;
        let video = ((TELEFON_BAYT * 8.0 - 96_000.0 * sure) / sure).clamp(0.3e6, 3.4e6) as u64;
        // Sabit hız (CBR): durağan sahnede de hedef hız tutulur, boyut süreyle orantılı ve öngörülebilir olur.
        komut.args([
            "-preset", "medium", "-pix_fmt", "yuv420p", "-b:v", &video.to_string(), "-minrate", &video.to_string(), "-maxrate", &video.to_string(), "-bufsize", &(video * 2).to_string(),
            "-x264-params", "nal-hrd=cbr",
        ]);
    } else if kodlayici.ends_with("_amf") {
        komut.args(["-quality", "quality", "-rc", "cqp", "-qp_i", &(q + 4).to_string(), "-qp_p", &(q + 6).to_string()]);
    } else {
        komut.args(["-preset", "medium", "-crf", &q.to_string()]);
    }
    komut.args(["-g", &((fps * 2.0) as u32).to_string()]);
    if kodlayici.starts_with("hevc") {
        komut.args(["-tag:v", "hvc1"]);
    }
    let gecici = ayar.cikti.with_extension("yarim.mp4");
    let mut ff = komut.args(["-movflags", "+faststart"]).arg(&gecici).stdin(Stdio::piped()).stderr(Stdio::piped()).spawn().context("ffmpeg başlatılamadı")?;
    let mut giris = ff.stdin.take().context("boru yok")?;
    let (tx, rx) = sync_channel::<Vec<u8>>(12);
    let yazici = std::thread::spawn(move || -> std::io::Result<()> {
        for veri in rx {
            giris.write_all(&veri)?;
        }
        Ok(())
    });

    let mut birakildi = false;
    for k in k0..k1 {
        let t = k as f64 / fps;
        if (k - k0) % (fps as u64).max(1) == 0 {
            c.onceden(&mut cizici, &mut betikler, t + 3.0);
        }
        c.ciz(&mut cizici, &mut betikler, t, &hedef);
        if let Some(veri) = aktarici.kare(&cizici)?
            && tx.send(veri).is_err()
        {
            break;
        }
        if !ilerleme(k - k0 + 1, n) {
            birakildi = true;
            break;
        }
    }
    while !birakildi && let Some(veri) = aktarici.al(&cizici)? {
        if tx.send(veri).is_err() {
            break;
        }
    }
    drop(tx);
    let yazma = yazici.join().map_err(|_| anyhow::anyhow!("yazıcı çöktü"))?;
    if birakildi {
        let _ = ff.kill();
    }
    let cikis = ff.wait_with_output()?;
    let _ = std::fs::remove_file(&wav);
    if birakildi {
        let _ = std::fs::remove_file(&gecici);
        bail!("render durduruldu");
    }
    if !cikis.status.success() || yazma.is_err() {
        let _ = std::fs::remove_file(&gecici);
        bail!("kodlayıcı durdu: {}", String::from_utf8_lossy(&cikis.stderr).trim());
    }
    std::fs::rename(&gecici, &ayar.cikti)?;
    let mb = std::fs::metadata(&ayar.cikti)?.len() as f64 / 1e6;
    // Videonun tamamı alındıysa kütüphane projeyle bu dosyayı tek kartta gösterir.
    if k0 == 0 && ayar.son.is_none_or(|s| s >= p.sure() - 0.1) {
        let kok = crate::calisma::kok();
        let mut d = raven_model::dizin::Dizin::oku(&kok);
        let anahtar = |y: &std::path::Path| raven_model::dizin::anahtar(&kok, &std::path::absolute(y).unwrap_or_else(|_| y.to_path_buf()));
        d.ciktilar.insert(anahtar(yol), anahtar(&ayar.cikti));
        let _ = d.yaz(&kok);
    }
    Ok(Bilgi { kare: n, saniye: t0.elapsed().as_secs_f64(), mb, ses_uyarisi })
}
