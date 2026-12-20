//! Raven'ın hızlı dışa aktarması: dizi yalnız bir Raven sahnesinden oluşuyor ve düzenlenmemişse (kesilmemiş,
//! kaydırılmamış, geçişsiz, efektsiz) dışa aktarma FilmCraft'ın kare kare yolu yerine Raven'ın kendi
//! motoruyla (`raven aktar`) yapılır. Ölçüm (60 sn, 1080p, H.265 QP 23): Raven motoru 182 kare/sn, FilmCraft
//! yolu 75 kare/sn; dosya boyutu ikisinde aynı.
//!
//! Düzenlenmiş dizide (geçiş, efekt, kesme, başka klip) FilmCraft'ın dışa aktarması kullanılır.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use filmcraft_media::Generator;
use filmcraft_project::{EffectInstance, MediaRef};

use crate::FilmcraftApp;

/// Bir saniyedeki tick sayısı (filmcraft-time).
const TIK: f64 = 254_016_000_000.0;

/// Süren bir hızlı dışa aktarma.
pub struct HizliIs {
    cocuk: Child,
    pub cikti: PathBuf,
    baslangic: std::time::Instant,
}

/// Dizi saf bir Raven sahnesiyse sahne dosyası ve dizinin süresi (sn).
pub fn saf_raven(app: &FilmcraftApp) -> Option<(PathBuf, f64)> {
    let q = app.session.active_sequence()?;
    let izler: Vec<_> = q.video_tracks.iter().chain(&q.audio_tracks).collect();
    if izler.iter().any(|t| !t.transitions.is_empty()) {
        return None;
    }
    let klipler: Vec<_> = izler.iter().flat_map(|t| t.items.iter()).collect();
    let ilk = klipler.first()?;
    let item = ilk.item;
    let yol = match app.session.project.item(item)?.as_media().map(|m| &m.media) {
        Some(MediaRef::Generator(Generator::RavenScene { path })) => path.clone(),
        _ => return None,
    };
    let video_ilk = filmcraft_project::effect::intrinsic_video();
    let ses_ilk = filmcraft_project::effect::intrinsic_audio();
    for (i, t) in izler.iter().enumerate() {
        let video = i < q.video_tracks.len();
        if !t.enabled || t.muted && !t.items.is_empty() {
            return None;
        }
        let mut sirali: Vec<_> = t.items.iter().collect();
        sirali.sort_by_key(|c| c.start.0);
        let mut bekle = 0i64;
        for c in sirali {
            let duz = c.item == item && c.enabled && !c.reverse && (c.speed - 1.0).abs() < 1e-9 && c.frame_hold.is_none() && c.source_in == c.start && c.gain_db == 0.0;
            // Klipler boşluksuz art arda gelmeli: silinen bir parça Raven motorunda yine çizilirdi.
            if !duz || c.start.0 != bekle {
                return None;
            }
            bekle = c.start.0 + c.duration.0;
            let dogal = if video { video_dogal(&c.effects, &video_ilk) } else { c.effects == ses_ilk };
            if !dogal {
                return None;
            }
        }
    }
    let sure = q.video_tracks.iter().chain(&q.audio_tracks).flat_map(|t| t.items.iter()).map(|c| (c.start.0 + c.duration.0) as f64 / TIK).fold(0.0, f64::max);
    let mut yol = PathBuf::from(yol);
    if yol.is_relative()
        && let Some(klasor) = app.session.path.as_deref().map(Path::new).and_then(Path::parent)
    {
        yol = klasor.join(yol);
    }
    Some((yol, sure))
}

/// Video klibinin efektleri yalnız dokunulmamış doğal efektler mi (Hareket, Opaklık, Zaman). Hareket'in
/// konumu ve tutturma noktası karenin ortasına göre kurulur: ikisi eşit ve anahtarsızsa dokunulmamıştır.
fn video_dogal(efektler: &[EffectInstance], ilk: &[EffectInstance]) -> bool {
    if efektler.len() != ilk.len() {
        return false;
    }
    efektler.iter().zip(ilk).all(|(e, d)| {
        if e.effect != d.effect || !e.enabled || !e.masks.is_empty() {
            return false;
        }
        if e.effect == "motion" {
            let (Some(k), Some(t)) = (e.params.get("position"), e.params.get("anchor")) else { return false };
            if !k.keyframes.is_empty() || !t.keyframes.is_empty() || k.value != t.value {
                return false;
            }
            return e.params.iter().filter(|(ad, _)| *ad != "position" && *ad != "anchor").all(|(ad, p)| d.params.get(ad) == Some(p));
        }
        e.params == d.params
    })
}

/// Raven'ın komut satırı aracı: kurulu programın yanındaki `raven.exe`, yoksa PATH.
fn raven_exe() -> PathBuf {
    std::env::current_exe().ok().and_then(|e| e.parent().map(|k| k.join("raven.exe"))).filter(|p| p.is_file()).unwrap_or_else(|| PathBuf::from("raven"))
}

/// Raven motoruyla dışa aktarmayı başlatır. `hevc`: ekran kartında H.265 (Raven – Hızlı), değilse işlemcide
/// H.264 CRF 17 (Raven – En net).
pub fn baslat(app: &mut FilmcraftApp, sahne: &Path, bas: f64, son: f64, cikti: &Path, hevc: bool) -> Result<(), String> {
    if app.raven.hizli_is.is_some() {
        return Err(tl!("The Raven engine is already exporting").into());
    }
    let mut k = Command::new(raven_exe());
    k.arg("aktar").arg(sahne).args(["--bas", &format!("{bas:.3}"), "--son", &format!("{son:.3}")]).arg("--cikti").arg(cikti);
    if hevc {
        k.arg("--hevc");
    }
    k.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Pencere açmadan, düşük öncelikte (bilgisayar kullanılabilir kalsın).
        k.creation_flags(0x0800_0000 | 0x0000_4000);
    }
    let cocuk = k.spawn().map_err(|e| tlf!("Could not start the Raven engine: {e}", e))?;
    app.raven.hizli_is = Some(HizliIs { cocuk, cikti: cikti.to_path_buf(), baslangic: std::time::Instant::now() });
    Ok(())
}

/// Her karede çağrılır: süren iş bittiyse durumu yazar.
pub fn denetle(app: &mut FilmcraftApp, ctx: &egui::Context) {
    let Some(is) = app.raven.hizli_is.as_mut() else { return };
    match is.cocuk.try_wait() {
        Ok(None) => {
            let sn = is.baslangic.elapsed().as_secs();
            let ad = is.cikti.file_name().map(|a| a.to_string_lossy().into_owned()).unwrap_or_default();
            app.ui.status = tlf!("Exporting with the Raven engine: {ad} ({sn} s)", ad, sn);
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        Ok(Some(durum)) => {
            let sn = is.baslangic.elapsed().as_secs_f64();
            let cikti = is.cikti.clone();
            app.raven.hizli_is = None;
            app.ui.status = match std::fs::metadata(&cikti) {
                Ok(m) if durum.success() => tlf!("Exported: {file} ({mb} MB, {sn} s)", file = cikti.display(), mb = format!("{:.0}", m.len() as f64 / 1e6), sn = format!("{:.0}", sn)),
                _ => tlf!("The Raven engine could not export (exit code {durum}): {file}", durum, file = cikti.display()),
            };
        }
        Err(e) => {
            app.raven.hizli_is = None;
            app.ui.status = format!("Raven motoru izlenemedi: {e}");
        }
    }
}

/// Dışa Aktar düğmesi: Raven ayarı seçili ve dizi saf Raven ise hızlı yolu başlatır ve `true` döner.
pub fn dene(app: &mut FilmcraftApp, hazir_ayar: &str, cikti: &str, aralik: Option<(f64, f64)>) -> bool {
    use filmcraft_engine::export::presets::{RAVEN_HIZLI, RAVEN_NET};
    let hevc = if hazir_ayar == RAVEN_HIZLI {
        true
    } else if hazir_ayar == RAVEN_NET {
        false
    } else {
        return false;
    };
    let Some((sahne, sure)) = saf_raven(app) else { return false };
    let (bas, son) = aralik.unwrap_or((0.0, sure));
    let mut cikti = PathBuf::from(cikti);
    if cikti.extension().is_none_or(|u| !u.eq_ignore_ascii_case("mp4")) {
        cikti.set_extension("mp4");
    }
    match baslat(app, &sahne, bas, son.min(sure), &cikti, hevc) {
        Ok(()) => {
            app.ui.status = tlf!("Exporting with the Raven engine: {file}", file = cikti.display());
            true
        }
        Err(e) => {
            app.ui.status = e;
            true
        }
    }
}
