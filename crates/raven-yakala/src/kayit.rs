//! Ekran kaydı: ffmpeg ile `ddagrab` (DXGI) kaynağı. MP4 için önce `h264_amf` (AMD) denenir,
//! olmazsa `libx264`. GIF da desteklenir.
//!
//! Durdurma: kayıt çalışırken adı `Local\RavenYakala-KayitDur` olan bir olay oluşturulur.
//! Her süreç bu olayı imzalayabilir (`durdur_sinyali_gonder`). Kaydı başlatan süreç olayı bekler,
//! ffmpeg'in stdin'ine `q` yazar ve dosyayı düzgünce kapatır. Böylece MP4 bozulmaz.

use anyhow::{Context, Result, bail};
use std::fs::File;
use std::io::Write;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::core::BOOL;
use windows::Win32::System::Console::SetConsoleCtrlHandler;
use windows::Win32::System::Threading::{
    CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SYNCHRONIZATION_SYNCHRONIZE, SetEvent,
    WaitForMultipleObjects,
};
use windows::core::w;

use crate::ayar::Ayar;
use crate::yakalama;

const OLAY_ADI: windows::core::PCWSTR = w!("Local\\RavenYakala-KayitDur");
/// ffmpeg'i konsol penceresi açmadan başlatır.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Kaydın kaynağı: bir monitör (None ise etkin monitör) ya da sanal masaüstünde bölge.
#[derive(Debug, Clone, PartialEq)]
pub enum Kaynak {
    Monitor(Option<usize>),
    Bolge { x: i32, y: i32, genislik: u32, yukseklik: u32 },
}

/// Bir kaydın tüm seçenekleri.
#[derive(Debug, Clone, PartialEq)]
pub struct KayitAyar {
    pub kaynak: Kaynak,
    pub fps: u32,
    pub gif: bool,
    pub imlec: bool,
    pub mikrofon: Option<String>,
    pub sistem_sesi: Option<String>,
    pub cikti: PathBuf,
    /// Verilirse bu süre sonunda kendiliğinden durur (saniye).
    pub sure: Option<Duration>,
}

impl KayitAyar {
    /// Genel ayarlardan kayıt ayarı. Çıktı yolu `islem::kayit_yolu` ile seçilir.
    pub fn ayardan(ayar: &Ayar, kaynak: Kaynak, cikti: PathBuf) -> Self {
        KayitAyar {
            kaynak,
            fps: ayar.kayit_fps.clamp(1, 120),
            gif: ayar.kayit_gif,
            imlec: ayar.imlec,
            mikrofon: ayar.mikrofon.clone(),
            sistem_sesi: ayar.sistem_sesi.clone(),
            cikti,
            sure: None,
        }
    }
}

/// Bir kodlayıcı seçeneği. `Amf` GPU (AMD), `X264` yazılım.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kodlayici {
    Amf,
    X264,
    Gif,
}

/// Çalışan bir kayıt. `bekle` ile bitirilir. Bırakılırsa ffmpeg öldürülür.
pub struct Kayit {
    cocuk: Option<Child>,
    /// Durdurma olayının tutamacı (işaretçi olarak; iş parçacıkları arası taşınır).
    olay: usize,
    cikti: PathBuf,
    log: PathBuf,
    /// Süre sınırı: ffmpeg başladığı andan itibaren sayılır (başlatma beklemesi dahil).
    bitis: Option<Instant>,
}

// SAFETY: `olay` yalnız bir HANDLE sayısıdır; Child ve PathBuf zaten Send. Kayıt tek sahiplidir.
unsafe impl Send for Kayit {}

fn ffmpeg_yolu() -> PathBuf {
    std::env::var_os("RAVEN_FFMPEG").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("ffmpeg"))
}

fn olay_tutamaci(olay: usize) -> HANDLE {
    HANDLE(olay as *mut std::ffi::c_void)
}

/// Bu makinede bir kayıt çalışıyor mu (hangi süreçte olursa olsun)?
pub fn kayit_aktif_mi() -> bool {
    // SAFETY: Adlı olayı açar ve hemen kapatır.
    unsafe {
        match OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, OLAY_ADI) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            Err(_) => false,
        }
    }
}

/// Çalışan kaydı durdurmasını ister. Kayıt yoksa `false` döner.
pub fn durdur_sinyali_gonder() -> Result<bool> {
    // SAFETY: Adlı olayı açar, işaretler, kapatır.
    unsafe {
        match OpenEventW(EVENT_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE, false, OLAY_ADI) {
            Ok(h) => {
                let sonuc = SetEvent(h);
                let _ = CloseHandle(h);
                sonuc?;
                Ok(true)
            }
            Err(_) => Ok(false),
        }
    }
}

/// Konsol Ctrl+C'de kaydı düzgünce durdurur (CLI için). Kayıt yoksa bir şey yapmaz.
pub fn ctrl_c_ile_durdur() -> Result<()> {
    unsafe extern "system" fn isleyici(_olay: u32) -> BOOL {
        let _ = durdur_sinyali_gonder();
        BOOL(1)
    }
    // SAFETY: Geçerli bir konsol işleyicisi kaydeder.
    unsafe { SetConsoleCtrlHandler(Some(isleyici), true)? };
    Ok(())
}

/// dshow ses aygıtlarının adları (`ffmpeg -list_devices`).
pub fn ses_aygitlari() -> Result<Vec<String>> {
    let cikti = Command::new(ffmpeg_yolu())
        .args(["-hide_banner", "-list_devices", "true", "-f", "dshow", "-i", "dummy"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("ffmpeg çalıştırılamadı")?;
    let metin = String::from_utf8_lossy(&cikti.stderr).to_string();
    let mut liste = Vec::new();
    for satir in metin.lines() {
        if !satir.contains("(audio)") || satir.contains("Alternative name") {
            continue;
        }
        if let (Some(bas), Some(son)) = (satir.find('"'), satir.rfind('"')) {
            if son > bas {
                liste.push(satir[bas + 1..son].to_string());
            }
        }
    }
    Ok(liste)
}

/// `bolge` sanal masaüstünde hangi monitörün içinde ve monitörün sol üstüne göre nerede?
fn bolge_monitoru(x: i32, y: i32, genislik: u32, yukseklik: u32) -> Result<(usize, i32, i32)> {
    let liste = yakalama::monitor_bilgileri()?;
    let bilgi = liste
        .iter()
        .find(|b| {
            let s = b.sinir;
            x >= s.x
                && y >= s.y
                && x + genislik as i32 <= s.x + s.genislik as i32
                && y + yukseklik as i32 <= s.y + s.yukseklik as i32
        })
        .ok_or_else(|| anyhow::anyhow!("kayıt bölgesi tek bir monitöre sığmıyor"))?;
    Ok((bilgi.index, x - bilgi.sinir.x, y - bilgi.sinir.y))
}

fn ffmpeg_argumanlari(ayar: &KayitAyar, kodlayici: Kodlayici) -> Result<Vec<String>> {
    let (monitor, ox, oy, boyut) = match ayar.kaynak {
        Kaynak::Monitor(m) => (m.unwrap_or_else(yakalama::etkin_monitor_indeksi), None, None, None),
        Kaynak::Bolge { x, y, genislik, yukseklik } => {
            let (idx, dx, dy) = bolge_monitoru(x, y, genislik, yukseklik)?;
            (idx, Some(dx), Some(dy), Some((genislik, yukseklik)))
        }
    };
    let mut kaynak = format!(
        "ddagrab=output_idx={monitor}:framerate={}:draw_mouse={}",
        ayar.fps,
        if ayar.imlec { 1 } else { 0 }
    );
    if let (Some(x), Some(y), Some((w, h))) = (ox, oy, boyut) {
        kaynak.push_str(&format!(":offset_x={x}:offset_y={y}:video_size={w}x{h}"));
    }

    let mut a: Vec<String> = ["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    a.push(kaynak);

    let mut ses_girdileri = Vec::new();
    for dev in [&ayar.mikrofon, &ayar.sistem_sesi].into_iter().flatten() {
        if kodlayici == Kodlayici::Gif {
            break;
        }
        a.extend(["-thread_queue_size", "512", "-f", "dshow", "-i"].map(String::from));
        a.push(format!("audio={dev}"));
        ses_girdileri.push(ses_girdileri.len() + 1);
    }

    let mut filtre_parcalari = Vec::new();
    match kodlayici {
        // GIF çok büyür: en fazla 12 kare/sn ve 960 piksel genişlik.
        Kodlayici::Gif => filtre_parcalari.push(format!(
            "hwdownload,format=bgra,fps={},scale='min(960,iw)':-2",
            ayar.fps.min(12)
        )),
        Kodlayici::X264 => filtre_parcalari.push("hwdownload,format=bgra".to_string()),
        // Doğrudan D3D11 karesi h264_amf'e verilince "Unknown error" alınıyor (deneyle doğrulandı).
        // Kare önce sistem belleğine indirilip NV12'ye çevrilir, GPU kodlayıcıya öyle verilir.
        Kodlayici::Amf => filtre_parcalari.push("hwdownload,format=bgra,format=nv12".to_string()),
    }
    if !filtre_parcalari.is_empty() {
        a.extend(["-vf".to_string(), filtre_parcalari.join(",")]);
    }

    a.extend(["-map".to_string(), "0:v".to_string()]);
    match ses_girdileri.as_slice() {
        [] => {}
        [tek] => a.extend(["-map".to_string(), format!("{tek}:a")]),
        [bir, iki] => {
            a.extend([
                "-filter_complex".to_string(),
                format!("[{bir}:a][{iki}:a]amix=inputs=2:duration=longest:dropout_transition=0[ses]"),
                "-map".to_string(),
                "[ses]".to_string(),
            ]);
        }
        _ => {}
    }

    match kodlayici {
        Kodlayici::Amf => a.extend(["-c:v", "h264_amf", "-quality", "speed"].map(String::from)),
        Kodlayici::X264 => a.extend(
            ["-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p"].map(String::from),
        ),
        Kodlayici::Gif => a.extend(["-c:v", "gif", "-loop", "0"].map(String::from)),
    }
    if !ses_girdileri.is_empty() && kodlayici != Kodlayici::Gif {
        a.extend(["-c:a", "aac", "-b:a", "160k"].map(String::from));
    }
    // Ekran değişmeyince DXGI kare üretmez. Sabit kare hızı için çıkış karesi sayısı zorlanır.
    if kodlayici != Kodlayici::Gif {
        a.extend(["-r".to_string(), ayar.fps.to_string()]);
    }
    // Süreli kayıtta ffmpeg kendi zaman damgasıyla tam bu kadar yazar (başlatma gecikmesi etkilemez).
    if let Some(s) = ayar.sure {
        a.extend(["-t".to_string(), format!("{:.3}", s.as_secs_f64())]);
    }
    a.push(ayar.cikti.display().to_string());
    Ok(a)
}

fn ffmpeg_baslat(args: &[String], log: &Path) -> Result<Child> {
    let log_dosyasi = File::create(log).context("ffmpeg günlük dosyası açılamadı")?;
    Command::new(ffmpeg_yolu())
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::from(log_dosyasi))
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .context("ffmpeg başlatılamadı (kurulu mu? RAVEN_FFMPEG ile yol verilebilir)")
}

/// Kaydı başlatır. İlk 1,5 saniye içinde ffmpeg çökerse bir sonraki kodlayıcıya geçer.
pub fn baslat(ayar: &KayitAyar) -> Result<Kayit> {
    if kayit_aktif_mi() {
        bail!("zaten bir kayıt çalışıyor (kayit-dur ile durdurun)");
    }
    if let Some(k) = ayar.cikti.parent() {
        std::fs::create_dir_all(k)?;
    }
    let olay = unsafe { CreateEventW(None, false, false, OLAY_ADI)? };
    let log = std::env::temp_dir().join(format!("raven-yakala-ffmpeg-{}.log", std::process::id()));

    // RAVEN_YAKALA_KODLAYICI=x264 yazılmışsa GPU (AMF) denenmez.
    let yazilim_zorla = std::env::var("RAVEN_YAKALA_KODLAYICI").is_ok_and(|v| v.eq_ignore_ascii_case("x264"));
    let adaylar: Vec<Kodlayici> = if ayar.gif {
        vec![Kodlayici::Gif]
    } else if yazilim_zorla {
        vec![Kodlayici::X264]
    } else {
        vec![Kodlayici::Amf, Kodlayici::X264]
    };
    let mut son_hata = String::new();
    for kodlayici in adaylar {
        let args = ffmpeg_argumanlari(ayar, kodlayici)?;
        let baslangic = Instant::now();
        let mut cocuk = match ffmpeg_baslat(&args, &log) {
            Ok(c) => c,
            Err(e) => {
                son_hata = format!("{e:#}");
                continue;
            }
        };
        let bitis = Instant::now() + Duration::from_millis(1500);
        let mut coktu = false;
        while Instant::now() < bitis {
            if cocuk.try_wait()?.is_some() {
                coktu = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if !coktu {
            return Ok(Kayit {
                cocuk: Some(cocuk),
                olay: olay.0 as usize,
                cikti: ayar.cikti.clone(),
                log,
                // Güvenlik sınırı: ffmpeg -t ile kendiliğinden biter, bu yalnız takılmaya karşı.
                bitis: ayar.sure.map(|s| baslangic + s + Duration::from_secs(5)),
            });
        }
        son_hata = format!("{kodlayici:?} ile başlamadı: {}", son_günlük(&log));
    }
    // SAFETY: Bu olay bu fonksiyonda açıldı ve kullanılmayacak.
    unsafe {
        let _ = CloseHandle(olay);
    }
    bail!("ekran kaydı başlatılamadı. {son_hata}")
}

fn son_günlük(log: &Path) -> String {
    let metin = std::fs::read_to_string(log).unwrap_or_default();
    let satirlar: Vec<&str> = metin.lines().filter(|l| !l.trim().is_empty()).collect();
    let son = satirlar.iter().rev().take(3).rev().cloned().collect::<Vec<_>>().join(" | ");
    if son.is_empty() { "ffmpeg hata çıktısı yok".to_string() } else { son }
}

impl Kayit {
    pub fn cikti(&self) -> &Path {
        &self.cikti
    }

    /// Durdurma olayı, süre dolumu ya da ffmpeg'in kendi çıkışına kadar bekler.
    /// Sonra dosyayı düzgünce kapatır ve yolunu döner.
    pub fn bekle(mut self) -> Result<PathBuf> {
        let bitis = self.bitis;
        let olay = olay_tutamaci(self.olay);
        let surec = {
            let c = self.cocuk.as_ref().context("kayıt süreci yok")?;
            HANDLE(c.as_raw_handle())
        };
        let ffmpeg_kendi_kapandi = loop {
            let zaman_asimi = match bitis {
                Some(b) => b.saturating_duration_since(Instant::now()).as_millis().min(u32::MAX as u128 - 1) as u32,
                None => INFINITE,
            };
            // SAFETY: İki geçerli tutamaç; zaman aşımı milisaniye.
            let r = unsafe { WaitForMultipleObjects(&[olay, surec], false, zaman_asimi) };
            if r == WAIT_OBJECT_0 {
                break false; // durdurma istendi
            }
            if r.0 == WAIT_OBJECT_0.0 + 1 {
                break true; // ffmpeg kendiliğinden bitti (hata ya da disk dolu)
            }
            if bitis.is_some_and(|b| Instant::now() >= b) {
                break false; // süre doldu
            }
        };
        let cocuk = self.cocuk.as_mut().context("kayıt süreci yok")?;
        if ffmpeg_kendi_kapandi {
            let durum = cocuk.wait()?;
            if !durum.success() {
                bail!("ffmpeg hatayla kapandı: {}", son_günlük(&self.log));
            }
        } else {
            // ffmpeg stdin'deki 'q'yu görünce dosyayı kapatıp çıkar.
            if let Some(mut stdin) = cocuk.stdin.take() {
                let _ = stdin.write_all(b"q");
            }
            let bekleme_bitis = Instant::now() + Duration::from_secs(20);
            loop {
                if cocuk.try_wait()?.is_some() {
                    break;
                }
                if Instant::now() >= bekleme_bitis {
                    let _ = cocuk.kill();
                    let _ = cocuk.wait();
                    bail!("ffmpeg 20 saniyede kapanmadı, öldürüldü (dosya bozuk olabilir)");
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        let boyut = std::fs::metadata(&self.cikti).map(|m| m.len()).unwrap_or(0);
        if boyut == 0 {
            bail!("kayıt dosyası boş: {}", self.cikti.display());
        }
        Ok(self.cikti.clone())
    }
}

impl Drop for Kayit {
    fn drop(&mut self) {
        if let Some(mut c) = self.cocuk.take() {
            if matches!(c.try_wait(), Ok(None)) {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
        // SAFETY: Bu tutamaç `baslat` içinde açıldı ve yalnız burada kapatılır.
        unsafe {
            let _ = CloseHandle(olay_tutamaci(self.olay));
        }
    }
}

/// Kaydın kaynağının genişlik ve yüksekliği (geçmiş kaydı için).
pub fn kaynak_boyutu(kaynak: &Kaynak) -> (u32, u32) {
    match kaynak {
        Kaynak::Bolge { genislik, yukseklik, .. } => (*genislik, *yukseklik),
        Kaynak::Monitor(m) => {
            let idx = m.unwrap_or_else(yakalama::etkin_monitor_indeksi);
            yakalama::monitor_bilgileri()
                .ok()
                .and_then(|l| l.get(idx).map(|b| (b.sinir.genislik, b.sinir.yukseklik)))
                .unwrap_or((0, 0))
        }
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn ffmpeg_arguman_uretimi_dogru() {
        // Gerçek ffmpeg çıktısı olmadan yalnız argüman üretimi test edilir.
        let ayar = KayitAyar {
            kaynak: Kaynak::Monitor(Some(0)),
            fps: 30,
            gif: false,
            imlec: true,
            mikrofon: Some("Mikrofon (Test)".into()),
            sistem_sesi: None,
            cikti: PathBuf::from("C:/tmp/a.mp4"),
            sure: None,
        };
        let a = ffmpeg_argumanlari(&ayar, Kodlayici::X264).unwrap();
        assert!(a.iter().any(|s| s == "ddagrab=output_idx=0:framerate=30:draw_mouse=1"));
        assert!(a.iter().any(|s| s == "audio=Mikrofon (Test)"));
        assert!(a.iter().any(|s| s == "libx264"));
    }
}
