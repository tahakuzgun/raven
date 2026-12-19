//! Raven'ın koyu teması: kuzgun tüyünden alınmış renkler. Zemin mavimsi siyah, vurgu mor, ikinci
//! vurgu camgöbeği (tüyün yanardönerliği), göz kehribar.
//!
//! Tema, craft tema dosyası biçiminde (`craft-design-theme`) bu modülün içinde durur ve
//! [`RootEnv::library_theme`] ile pencereye verilir. FilmCraft'ın varsayılan koyu görünümünün (Görünüm ▸
//! Görünüş ▸ En koyu, `craft.studio`) yerine geçer; kullanıcı başka bir tema seçtiyse o geçerli olur
//! ([`uygula`]).

use std::sync::{Arc, LazyLock};

use craft::theme::ThemeDef;
use craft::ui::runtime::env::RootEnv;

/// Kimliğin markası: tema dosyasının kimliği ve pencere adı bundan türetilir.
pub const TEMA_KIMLIGI: &str = "raven.koyu";

/// Kuzgunun gözü: açılışta ve vurgularda kullanılan kehribar.
pub const KEHRIBAR: egui::Color32 = egui::Color32::from_rgb(0xff, 0xb3, 0x47);
/// Tüyün mor yansıması (temanın vurgu tohumu ile aynı).
pub const MOR: egui::Color32 = egui::Color32::from_rgb(0x8b, 0x76, 0xee);
/// Tüyün camgöbeği yansıması.
pub const CAM: egui::Color32 = egui::Color32::from_rgb(0x35, 0xc9, 0xb4);
/// En koyu zemin: açılış katmanının kenarları.
pub const GECE: egui::Color32 = egui::Color32::from_rgb(0x07, 0x08, 0x0d);

/// Raven'ın kendi yerleşim ölçüleri (nokta). Yazı boyutları temanın yazı belirteçlerinden gelir; bunlar
/// yalnız Raven'ın eklediği yüzeyler için.
pub mod olcu {
    /// Üst sekme şeridinin yüksekliği.
    pub const SERIT: f32 = 38.0;
    /// Sekme düğmesinin iç yatay boşluğu.
    pub const SEKME_IC: f32 = 14.0;
    /// Sekmeler arası boşluk.
    pub const SEKME_ARA: f32 = 2.0;
    /// Sekme simgesinin boyu.
    pub const SIMGE: f32 = 15.0;
    /// Yapay zekâ panelinin varsayılan genişliği.
    pub const YZ_GENISLIK: f32 = 340.0;
    /// Yapay zekâ paneli pencerenin en fazla bu kadarını kaplar.
    pub const YZ_EN_FAZLA_ORAN: f32 = 0.42;
    /// Kart ve düğme köşe yarıçapı.
    pub const KOSE: u8 = 8;
    /// Büyük kartın köşe yarıçapı.
    pub const KOSE_BUYUK: u8 = 14;
}

/// Hareket süreleri (saniye).
pub mod sure {
    /// Sekme göstergesinin kayması.
    pub const SEKME_KAYMA: f32 = 0.16;
    /// Sekme içeriğinin belirmesi.
    pub const ICERIK_BELIRME: f64 = 0.18;
    /// Yapay zekâ panelinin açılıp kapanması.
    pub const YZ_PANEL: f32 = 0.24;
    /// Üzerine gelince aydınlanma.
    pub const USTUNE: f32 = 0.12;
}

/// Tema dosyası. Renk adları craft tema belirteçleri (`surface.panel`, `accent.solid` …).
const RAVEN_KOYU: &str = r##"{
  "schema": "craft-design-theme",
  "schema_version": 1,
  "id": "raven.koyu",
  "name": "Raven",
  "version": 1,
  "variants": "dark",
  "contrast_intent": "standard",
  "seeds": {
    "accent": "#8b76ee",
    "neutral": "#131521",
    "status": {
      "bad": "#ff5d73",
      "good": "#5bd68f",
      "info": "#35c9b4",
      "warn": "#f5c451"
    }
  },
  "shape": {
    "button_radius": 6.0
  },
  "dark": {
    "accent.border": "#8b76ee6e",
    "accent.soft": "#262046",
    "accent.solid": "#7c66e8",
    "accent.strong": "#8b76ee",
    "accent.text": "#b6aaff",
    "caption.close_hover": "#c42b3a",
    "caption.close_text": "#ffffff",
    "data.scope": "#08090e",
    "data.clip_neutral": "#2c3150",
    "line.border": "#232638",
    "line.control_edge": "#363a54",
    "line.divider": "#1e2132",
    "line.focus": "#a693ff",
    "overlay.caret": "#ffffff",
    "overlay.ghost": "#ffffff",
    "overlay.guide": "#35c9b4",
    "overlay.guide_drag": "#35c9b4",
    "state.hover": "#1f2234",
    "state.pressed": "#2b2f48",
    "state.selected": "#272b46",
    "state.selected_hover": "#2d3252",
    "state.stripe": "#161826",
    "state.text_selection": "#6a55d8",
    "state.text_selection_ink": "#ffffff",
    "status.bad.fg": "#ff6b7f",
    "status.warn.fg": "#f5c451",
    "surface.background": "#0b0c14",
    "surface.canvas": "#090a10",
    "surface.canvas_pattern": "#232638",
    "surface.chrome": "#0e1019",
    "surface.panel": "#131521",
    "surface.shadow": "#000000a0",
    "surface.sunken": "#1b1e2d",
    "text.faint": "#9197b4",
    "text.muted": "#b4b8cf",
    "text.normal": "#e8e9f4",
    "text.on_strong": "#0b0c14"
  }
}"##;

/// Ayrıştırılmış tema. Gömülü dosya bozuksa `None` (birim testi bunu yakalar) ve pencere FilmCraft'ın
/// varsayılan temasıyla açılır.
static TEMA: LazyLock<Option<Arc<ThemeDef>>> = LazyLock::new(|| match craft::theme::format::parse(RAVEN_KOYU.as_bytes()) {
    Ok(file) => Some(Arc::new(file.theme)),
    Err(errors) => {
        log::warn!("Raven teması okunamadı: {errors:?}");
        None
    }
});

/// Raven teması (gömülü dosyadan bir kez okunur).
pub fn tanim() -> Option<Arc<ThemeDef>> {
    TEMA.clone()
}

/// Raven teması bu temanın yerine geçer: FilmCraft'ın varsayılan koyu görünümü.
const YERINE_GECTIGI: &str = "craft.studio";

/// Kabuk açıkken (`kabuk`) ve pencere FilmCraft'ın varsayılan koyu temasını gösterecekken Raven temasını
/// verir. `RAVEN_TEMA=filmcraft` ortam değişkeni FilmCraft'ın kendi temasına döner (karşılaştırma için).
pub fn uygula(env: RootEnv, kabuk: bool) -> RootEnv {
    if !kabuk || env.theme_id().as_str() != YERINE_GECTIGI || std::env::var("RAVEN_TEMA").is_ok_and(|v| v.eq_ignore_ascii_case("filmcraft")) {
        return env;
    }
    match tanim() {
        Some(def) => env.library_theme(def),
        None => env,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft::theme::{AppId, Appearance, Contrast, Mode, Size, TextSize, ThemeId, contrast_ratio, resolve};

    fn belirtecler() -> craft::theme::Tokens {
        let def = tanim().expect("gömülü Raven teması ayrışmalı");
        let app = AppId::parse(crate::appearance::APP_ID).expect("uygulama kimliği");
        let appearance =
            Appearance { mode: Mode::Dark, contrast: Contrast::Standard, size: Size::Compact, text_size: TextSize::default(), reduced_motion: false };
        resolve(&def, appearance, Some(&app)).tokens
    }

    /// Gömülü tema dosyası craft'ın tam denetiminden geçer.
    #[test]
    fn tema_dosyasi_gecerli() {
        assert!(tanim().is_some_and(|d| d.id.as_str() == TEMA_KIMLIGI));
    }

    /// Yazılar zeminlerinde okunur kalır (4.5:1), soluk yazı da dahil.
    #[test]
    fn yazilar_zeminde_okunur() {
        let t = belirtecler();
        let c = &t.color;
        for (ad, zemin) in [("panel", c.surface.panel), ("chrome", c.surface.chrome), ("background", c.surface.background)] {
            for (yazi_ad, yazi) in [("normal", c.text.normal), ("muted", c.text.muted), ("faint", c.text.faint)] {
                assert!(contrast_ratio(yazi, zemin) >= 4.5, "{yazi_ad} yazı {ad} zeminde okunmuyor");
            }
        }
    }

    /// Raven yalnız kabuk açıkken ve varsayılan koyu temanın yerine geçer; başka bir temaya dokunmaz.
    #[test]
    fn yalniz_varsayilan_koyu_temanin_yerine() {
        let studio = || RootEnv::new().theme(ThemeId::parse(YERINE_GECTIGI).expect("kimlik"));
        let pro = || RootEnv::new().theme(ThemeId::parse("craft.pro").expect("kimlik"));
        assert_eq!(uygula(studio(), false).theme_id().as_str(), YERINE_GECTIGI);
        assert_eq!(uygula(pro(), true).theme_id().as_str(), "craft.pro");
        if std::env::var("RAVEN_TEMA").is_err() {
            assert_eq!(uygula(studio(), true).theme_id().as_str(), TEMA_KIMLIGI);
        }
    }
}
