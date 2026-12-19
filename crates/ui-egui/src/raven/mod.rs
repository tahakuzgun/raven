//! Raven kabuğu: FilmCraft düzenleyicisinin üstüne gelen kimlik, açılış animasyonu, üst sekme şeridi
//! ve sağdaki yapay zekâ paneli.
//!
//! FilmCraft'ın kendi dosyalarına yalnız küçük bağlantı noktaları eklendi:
//! - `appearance::root_env` → [`tema::uygula`] (Raven teması),
//! - `app.rs` `ui_inner` → [`acilis_once`] (açılış katmanı),
//! - `app/frame.rs` gövde → [`kabuk::govde`] (sekme şeridi, yer tutucular, yapay zekâ paneli),
//! - `header.rs` → [`video_gorunur`] (Video dışındaki sekmelerde düzenleyici menüleri gizlenir),
//! - `menus.rs` → [`KOMUTLAR`] ve [`route`] (`window.raven.*` komutları).
//!
//! Kabuk varsayılan olarak kapalıdır ([`Raven::default`]); masaüstü uygulaması [`Raven::kabuk`] ile
//! açar. Böylece FilmCraft'ın mevcut arayüz testleri eski yerleşimle çalışmaya devam eder.

pub mod acilis;
#[cfg(not(target_arch = "wasm32"))]
pub mod hizli_aktar;
pub mod ikon;
pub mod kabuk;
#[cfg(not(target_arch = "wasm32"))]
pub mod kitaplik;
pub mod tema;

use serde_json::{Value, json};

use crate::FilmcraftApp;
use crate::menus::UiCommand;

/// Üst şeritteki araç sekmeleri, şerit sırasıyla.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sekme {
    /// Proje kitaplığı (eski Raven Video Editor'ün açılış ekranı). Masaüstünde program bununla açılır.
    Kitaplik,
    /// FilmCraft'ın video düzenleyicisi.
    #[default]
    Video,
    Ses,
    Indirici,
    Gorsel,
    Disk,
    Altyazi,
}

impl Sekme {
    /// Altyazı sekmesi Taha'nın isteğiyle gösterilmiyor (enum geri uyum için duruyor).
    pub const HEPSI: [Sekme; 6] = [Sekme::Kitaplik, Sekme::Video, Sekme::Ses, Sekme::Indirici, Sekme::Gorsel, Sekme::Disk];

    /// Komut ve otomasyon anahtarındaki adı (`window.raven.tab.<ad>`, `raven.tab.<ad>`).
    pub fn anahtar(self) -> &'static str {
        match self {
            Sekme::Kitaplik => "library",
            Sekme::Video => "video",
            Sekme::Ses => "audio",
            Sekme::Indirici => "downloader",
            Sekme::Gorsel => "images",
            Sekme::Disk => "disk",
            Sekme::Altyazi => "subtitles",
        }
    }

    pub fn anahtardan(ad: &str) -> Option<Sekme> {
        Self::HEPSI.into_iter().find(|s| s.anahtar() == ad)
    }

    /// Şeritteki adı, arayüz dilinde.
    pub fn etiket(self) -> &'static str {
        match self {
            Sekme::Kitaplik => tl!("Library"),
            Sekme::Video => tl!("Video"),
            Sekme::Ses => tl!("Audio"),
            Sekme::Indirici => tl!("Downloader"),
            Sekme::Gorsel => tl!("Images"),
            Sekme::Disk => tl!("Disk"),
            Sekme::Altyazi => tl!("Subtitles"),
        }
    }
}

/// Raven kabuğunun sunum durumu. Proje verisi değil; komutlar ve şerit değiştirir.
#[derive(Default)]
pub struct Raven {
    /// Kabuk açık mı (sekme şeridi, yapay zekâ paneli, Raven başlığı). Kapalıyken FilmCraft eskisi gibi.
    pub acik: bool,
    /// Gösterilen sekme. Yalnız bu sekme çizilir.
    pub sekme: Sekme,
    /// Sağdaki yapay zekâ paneli açık mı.
    pub yz_acik: bool,
    /// Son sekme değişiminin UI saati: içerik kısa bir süre belirerek gelir, sonra yeniden çizim durur.
    pub(crate) gecis_basi: Option<f64>,
    /// Sürmekte olan açılış; bitince `None` olur ve bir daha çalışmaz.
    pub acilis: Option<acilis::Acilis>,
    /// Araç paneli durumları: sekme ilk açıldığında tembel kurulur, görünmeyen sekme çizilmez.
    pub(crate) ses_paneli: Option<raven_sesed::panel::SesDurumu>,
    pub(crate) indirici_paneli: Option<raven_indirici::panel::IndiriciDurumu>,
    pub(crate) gorsel_paneli: Option<raven_gorsel::panel::GorselDurumu>,
    pub(crate) disk_paneli: Option<raven_disk::panel::DiskDurumu>,
    pub(crate) altyazi_paneli: Option<raven_altyazi::panel::AltyaziDurumu>,
    /// Sağ sütundaki yapay zekâ oturumu; panel ilk açıldığında kurulur.
    pub(crate) yz_paneli: Option<raven_yz::panel::YzDurumu>,
    /// Kitaplık sekmesi; ilk görüldüğünde kurulur (tarama ve küçük resimler o zaman başlar).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) kitaplik: Option<kitaplik::Kitaplik>,
    /// Raven motoruyla süren hızlı dışa aktarma (saf Raven dizisi + Raven hazır ayarı).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) hizli_is: Option<hizli_aktar::HizliIs>,
}

impl Raven {
    /// Kabuğu açar; `acilis_ile` doğruysa ve `RAVEN_ACILIS=0` verilmemişse açılış animasyonu da başlar.
    pub fn kabuk(acilis_ile: bool) -> Self {
        Self { acik: true, acilis: (acilis_ile && acilis::Acilis::ortamdan_acik()).then(acilis::Acilis::yeni), ..Self::default() }
    }

    /// Masaüstü uygulamasının kabuğu: açılış ve seçili gelen Kitaplık sekmesi (eski program gibi).
    pub fn masaustu() -> Self {
        let mut r = Self::kabuk(true);
        if cfg!(not(target_arch = "wasm32")) {
            r.sekme = Sekme::Kitaplik;
        }
        // Deneme için: RAVEN_SEKME=library|video|audio|downloader|images|disk (Türkçe adlar da olur).
        if let Ok(ad) = std::env::var("RAVEN_SEKME") {
            let ad = match ad.as_str() {
                "kitaplik" => "library",
                "ses" => "audio",
                "indirici" => "downloader",
                "gorsel" => "images",
                x => x,
            };
            if let Some(s) = Sekme::anahtardan(ad) {
                r.sekme = s;
            }
        }
        r
    }
}

/// Video sekmesi (FilmCraft düzenleyicisi) görünüyor mu. Kabuk kapalıyken hep doğru.
pub fn video_gorunur(app: &FilmcraftApp) -> bool {
    !app.raven.acik || app.raven.sekme == Sekme::Video
}

/// Sekmeyi değiştirir. Video'dan çıkarken oynatma durur: görünmeyen düzenleyici iş yapmasın.
pub fn sekme_sec(app: &mut FilmcraftApp, sekme: Sekme, simdi: f64) {
    if app.raven.sekme == sekme {
        return;
    }
    if app.raven.sekme == Sekme::Video && app.playback.playing {
        app.stop();
    }
    app.raven.sekme = sekme;
    app.raven.gecis_basi = Some(simdi);
}

// ------------------------------------------------------------------ açılış bağlantısı

/// UI geçişinin başında çağrılır. Açılış sürüyorsa o karesini ilerletir ve çizer; dönüş değeri doğruysa
/// bu karede ana ekran çizilmez.
pub fn acilis_once(app: &mut FilmcraftApp, ctx: &egui::Context) -> bool {
    let rs = app.gpu.as_ref().map(|g| g.render_state.clone());
    let Some(a) = app.raven.acilis.as_mut() else { return false };
    match a.ilerlet(ctx) {
        Some(evre) => {
            // Ekran kartı yoksa tüy çizilemez: açılış hiç gösterilmez.
            if !a.ciz(ctx, rs.as_ref()) {
                app.raven.acilis = None;
                return false;
            }
            // Animasyon sürerken bir sonraki kare istenir; bittiğinde bu satır bir daha çalışmaz.
            if acilis::donmus_an().is_none() {
                ctx.request_repaint();
            }
            evre == acilis::Evre::Yalniz
        }
        None => {
            app.raven.acilis = None;
            ctx.request_repaint();
            false
        }
    }
}

// ------------------------------------------------------------------ komutlar

macro_rules! raven_komut {
    ($id:literal, $label:literal) => {
        UiCommand { id: $id, label: $label, menu: &[], shortcut: None }
    };
}

/// Raven'ın arayüz komutları: menülerde görünmezler, kontrol kanalı ve MCP ile çağrılırlar.
pub const KOMUTLAR: &[UiCommand] = &[
    raven_komut!("window.raven.tab.library", "Library"),
    raven_komut!("window.raven.tab.video", "Video"),
    raven_komut!("window.raven.tab.audio", "Audio"),
    raven_komut!("window.raven.tab.downloader", "Downloader"),
    raven_komut!("window.raven.tab.images", "Images"),
    raven_komut!("window.raven.tab.disk", "Disk"),
    raven_komut!("window.raven.tab.subtitles", "Subtitles"),
    raven_komut!("window.raven.assistant.toggle", "AI assistant"),
    raven_komut!("window.raven.splash.skip", "Skip intro"),
    raven_komut!("window.raven.state", "Raven state"),
];

/// `window.raven.*` komutlarını yürütür; başka bir komutsa `None`.
pub fn route(app: &mut FilmcraftApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    let rest = id.strip_prefix("window.raven.")?;
    let simdi = app.now();
    let sonuc = if let Some(ad) = rest.strip_prefix("tab.") {
        match Sekme::anahtardan(ad) {
            Some(s) => {
                sekme_sec(app, s, simdi);
                Ok(durum(app))
            }
            None => Err(format!("unknown Raven tab `{ad}`")),
        }
    } else {
        match rest {
            "assistant.toggle" => {
                // `{"open": bool}` verilirse o duruma getirir, verilmezse tersine çevirir.
                app.raven.yz_acik = params.get("open").and_then(Value::as_bool).unwrap_or(!app.raven.yz_acik);
                Ok(durum(app))
            }
            "splash.skip" => {
                if let Some(a) = app.raven.acilis.as_mut() {
                    a.atla();
                }
                Ok(durum(app))
            }
            "state" => Ok(durum(app)),
            _ => Err(format!("unknown Raven command `{id}`")),
        }
    };
    Some(sonuc)
}

/// Komutların döndürdüğü durum.
pub fn durum(app: &FilmcraftApp) -> Value {
    json!({
        "shell": app.raven.acik,
        "tab": app.raven.sekme.anahtar(),
        "assistantOpen": app.raven.yz_acik,
        "splash": app.raven.acilis.as_ref().map(|a| a.t),
    })
}
