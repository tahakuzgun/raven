//! yt-dlp'yi çalıştırır: bilgi alır, tek videoyu (ve istenirse oynatma listesini) indirir,
//! ilerleme satırlarını ve son dosya yolunu olay olarak dışarı verir.

use raven_dil::{t, tf};
use crate::ad::AdBilgisi;
use crate::ayar::{self, IndirmeAyar};
use crate::bilgi::{self, VideoBilgi};
use crate::hata;
use crate::ilerleme::{self, Ilerleme};
use anyhow::{Context, Result, anyhow, bail};
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Alt süreç için konsol penceresi açılmaz.
pub fn pencresiz(mut k: Command) -> Command {
    #[cfg(windows)]
    {
        k.creation_flags(CREATE_NO_WINDOW);
    }
    k
}

#[derive(Clone, Debug, PartialEq)]
pub enum Olay {
    Baslik(String),
    Ilerleme(Ilerleme),
    Dosya(PathBuf),
}

/// yt-dlp'yi günceller. pip ile kurulduysa (Scripts klasöründe) pip, değilse `yt-dlp -U` kullanılır.
/// Sonucun kısa metnini döndürür.
pub fn ytdlp_guncelle() -> Result<String> {
    let yol = std::env::var_os("PATH")
        .and_then(|p| std::env::split_paths(&p).map(|d| d.join("yt-dlp.exe")).find(|p| p.is_file()))
        .ok_or_else(|| anyhow!(t!("yt-dlp not found (not on PATH)", "yt-dlp bulunamadı (PATH'te yok)")))?;
    let python = yol.parent().filter(|d| d.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Scripts"))).and_then(|d| d.parent()).map(|d| d.join("python.exe")).filter(|p| p.is_file());
    let cikti = match python {
        Some(py) => pencresiz(Command::new(py)).args(["-m", "pip", "install", "-U", "--quiet", "yt-dlp[default]"]).output(),
        None => pencresiz(Command::new(&yol)).arg("-U").output(),
    }
    .context(t!("could not start the update", "güncelleme başlatılamadı"))?;
    if !cikti.status.success() {
        bail!(t!("update failed: {}", "güncelleme başarısız: {}", String::from_utf8_lossy(&cikti.stderr).lines().last().unwrap_or("")));
    }
    let surum = pencresiz(Command::new(&yol)).arg("--version").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    Ok(tf!("yt-dlp is up to date: {surum}", "yt-dlp güncel: {surum}"))
}

/// Günde en fazla bir kez, arka planda yt-dlp'yi günceller (YouTube sık değiştiği için eski sürüm 403 alır).
pub fn gunluk_guncelleme() {
    let damga = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()).join("Raven").join("ytdlp_guncelleme");
    let taze = std::fs::metadata(&damga).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e < Duration::from_secs(20 * 3600));
    if taze {
        return;
    }
    let _ = std::fs::create_dir_all(damga.parent().unwrap_or(std::path::Path::new(".")));
    let _ = std::fs::write(&damga, b"");
    std::thread::spawn(|| {
        let _ = ytdlp_guncelle();
    });
}

/// Verilen URL'nin bilgisini `yt-dlp -J` ile alır.
pub fn bilgi_al(url: &str) -> Result<VideoBilgi> {
    let c = pencresiz(Command::new("yt-dlp"))
        .args(["--ignore-config", "-J", "--flat-playlist", "--no-warnings", "--no-color", "--skip-download"])
        .arg(url)
        .output()
        .context(t!("could not run yt-dlp: make sure it is installed and on PATH", "yt-dlp çalıştırılamadı: kurulu ve PATH'te olduğundan emin ol"))?;
    if !c.status.success() {
        let e = String::from_utf8_lossy(&c.stderr);
        bail!("{}", hata::cevir(&e));
    }
    let cikti = String::from_utf8_lossy(&c.stdout);
    bilgi::coz(&cikti).map_err(|e| anyhow!(e))
}

/// İndirir; her ilerleme ve dosya olayını `olay` geri çağrısına verirken iptal bayrağını izler.
/// Oynatma listesi istenmişse her öğe sırayla indirilir.
pub fn indir(ayar: &IndirmeAyar, iptal: &AtomicBool, olay: &mut dyn FnMut(Olay)) -> Result<Vec<PathBuf>> {
    if iptal.load(Ordering::Relaxed) {
        bail!("iptal edildi");
    }
    let bilgi = bilgi_al(&ayar.url)?;
    if ayar.oynatma_listesi && bilgi.oynatma_listesi_mi {
        if bilgi.oynatma_listesi.is_empty() {
            bail!(t!("playlist is empty", "oynatma listesi boş"));
        }
        let mut hepsi = Vec::new();
        for oge in &bilgi.oynatma_listesi {
            if iptal.load(Ordering::Relaxed) {
                bail!("iptal edildi");
            }
            let url = oge.url.trim();
            if url.is_empty() {
                continue;
            }
            let mut alt = ayar.clone();
            alt.url = url.to_string();
            alt.oynatma_listesi = false;
            let alt_bilgi = VideoBilgi {
                id: if oge.id.is_empty() { oge.url.clone() } else { oge.id.clone() },
                baslik: oge.baslik.clone(),
                sure: oge.sure,
                ..Default::default()
            };
            let dosyalar = tek_indir(&alt, Some(&alt_bilgi), iptal, olay)?;
            hepsi.extend(dosyalar);
        }
        Ok(hepsi)
    } else {
        tek_indir(ayar, Some(&bilgi), iptal, olay)
    }
}

fn tek_indir(ayar: &IndirmeAyar, bilgi: Option<&VideoBilgi>, iptal: &AtomicBool, olay: &mut dyn FnMut(Olay)) -> Result<Vec<PathBuf>> {
    let sahip;
    let bilgi = match bilgi {
        Some(b) if !b.baslik.is_empty() || !b.id.is_empty() => b,
        _ => {
            sahip = bilgi_al(&ayar.url)?;
            &sahip
        }
    };
    olay(Olay::Baslik(if bilgi.baslik.is_empty() { bilgi.id.clone() } else { bilgi.baslik.clone() }));
    std::fs::create_dir_all(&ayar.hedef_klasor)
        .with_context(|| t!("could not open target folder: {}", "hedef klasör açılamadı: {}", ayar.hedef_klasor.display()))?;
    let adbilgi = AdBilgisi::from(bilgi);
    let args = ayar::argumanlar(ayar, &adbilgi);
    let mut child = pencresiz(Command::new("yt-dlp"))
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context(t!("could not start yt-dlp: make sure it is installed and on PATH", "yt-dlp başlatılamadı: kurulu ve PATH'te olduğundan emin ol"))?;
    let pid = child.id();
    let (tx, rx) = channel::<String>();
    let cikti = child.stdout.take().context(t!("could not open the yt-dlp output pipe", "yt-dlp çıktı borusu açılamadı"))?;
    std::thread::spawn(move || {
        for satir in BufReader::new(cikti).lines().map_while(std::result::Result::ok) {
            if tx.send(satir).is_err() {
                break;
            }
        }
    });
    let mut hata_boru = child.stderr.take().context(t!("could not open the yt-dlp error pipe", "yt-dlp hata borusu açılamadı"))?;
    let hata_thread = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = hata_boru.read_to_string(&mut s);
        s
    });

    let mut dosyalar: Vec<PathBuf> = Vec::new();
    let mut son_yol: Option<PathBuf> = None;
    let mut iptal_oldu = false;
    loop {
        match rx.recv_timeout(Duration::from_millis(150)) {
            Ok(satir) => satiri_isle(&satir, olay, &mut dosyalar, &mut son_yol),
            Err(RecvTimeoutError::Timeout) => {
                if iptal.load(Ordering::Relaxed) {
                    iptal_oldu = true;
                    oldur(pid);
                    let _ = child.kill();
                    break;
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                // Tamponda kalan satırlar olabilir.
                while let Ok(satir) = rx.try_recv() {
                    satiri_isle(&satir, olay, &mut dosyalar, &mut son_yol);
                }
                break;
            }
        }
    }
    let durum = child.wait().context("yt-dlp beklenemedi")?;
    let hata_metni = hata_thread.join().unwrap_or_default();
    if iptal_oldu || iptal.load(Ordering::Relaxed) {
        bail!("iptal edildi");
    }
    if !durum.success() {
        // Bazı hatalar yalnızca çıktıya düşer; ham çıktı da yedeğe katılır.
        if hata_metni.trim().is_empty() {
            bail!(t!("Download failed: yt-dlp reported an error (exit code {:?})", "İndirme başarısız: yt-dlp hata verdi (çıkış kodu {:?})", durum.code()));
        }
        bail!("{}", hata::cevir(&hata_metni));
    }
    if dosyalar.is_empty() {
        if let Some(y) = son_yol {
            dosyalar.push(y);
        }
    }
    for d in &dosyalar {
        olay(Olay::Dosya(d.clone()));
    }
    Ok(dosyalar)
}

fn satiri_isle(satir: &str, olay: &mut dyn FnMut(Olay), dosyalar: &mut Vec<PathBuf>, son_yol: &mut Option<PathBuf>) {
    if let Some(i) = ilerleme::ayristir(satir) {
        olay(Olay::Ilerleme(i));
        return;
    }
    if let Some(rest) = satir.strip_prefix("RAVEN_DOSYA=") {
        let yol = rest.trim().trim_matches('"');
        if !yol.is_empty() {
            let p = PathBuf::from(yol);
            if !dosyalar.contains(&p) {
                dosyalar.push(p);
            }
        }
        return;
    }
    let satir = satir.trim();
    if let Some(rest) = satir.strip_prefix("[download] Destination: ") {
        *son_yol = Some(PathBuf::from(rest.trim().trim_matches('"')));
    } else if let Some(rest) = satir.strip_prefix("[ExtractAudio] Destination: ") {
        *son_yol = Some(PathBuf::from(rest.trim().trim_matches('"')));
    } else if let Some(rest) = satir.strip_prefix("[Merger] Merging formats into \"") {
        if let Some(son) = rest.strip_suffix('"') {
            *son_yol = Some(PathBuf::from(son));
        }
    } else if let Some(rest) = satir.strip_prefix("[download] ") {
        // Eski sürüm uyumu: "12.3% of 10.00MiB at 1.00MiB/s ETA 00:05" gibi satırlar.
        if let Some(i) = eski_ilerleme(rest) {
            olay(Olay::Ilerleme(i));
        }
    }
}

/// eski yt-dlp / ilerleme satırını kaba ayrıştırma (yedek).
fn eski_ilerleme(s: &str) -> Option<Ilerleme> {
    let yuzde = s.split('%').next()?.trim().parse::<f32>().ok()?;
    Some(Ilerleme { durum: "downloading".into(), yuzde: yuzde.clamp(0.0, 100.0), indirilen: 0, toplam: 0, hiz: None, kalan: None })
}

#[cfg(windows)]
fn oldur(pid: u32) {
    let _ = pencresiz(Command::new("taskkill"))
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(not(windows))]
fn oldur(pid: u32) {
    let _ = pid;
}

#[allow(dead_code)]
fn _child_kontrol(_: &mut Child) {}
