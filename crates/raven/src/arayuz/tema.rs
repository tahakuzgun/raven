//! Renkler, yazı tipleri, simgeler ve küçük ortak parçalar. Renkler kuzgun tüyünden: mavi siyah zemin,
//! mor ve camgöbeği yanardöner, oynatma çizgisi kehribar (kuzgunun gözü).

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::sync::Arc;

pub const ZEMIN: Color32 = Color32::from_rgb(10, 11, 18);
pub const PANEL: Color32 = Color32::from_rgb(17, 19, 29);
pub const KART: Color32 = Color32::from_rgb(24, 27, 40);
pub const KART2: Color32 = Color32::from_rgb(33, 37, 54);
pub const CIZGI: Color32 = Color32::from_rgb(38, 43, 62);
pub const YAZI: Color32 = Color32::from_rgb(232, 233, 244);
pub const SONUK: Color32 = Color32::from_rgb(138, 144, 171);
pub const MOR: Color32 = Color32::from_rgb(139, 118, 238);
pub const CAM: Color32 = Color32::from_rgb(53, 201, 180);
pub const KEHRIBAR: Color32 = Color32::from_rgb(255, 179, 71);
pub const HATA: Color32 = Color32::from_rgb(255, 93, 115);
pub const UYARI: Color32 = Color32::from_rgb(245, 196, 81);

/// Segoe MDL2 simge kodları.
pub mod simge {
    pub const OYNAT: &str = "\u{E768}";
    pub const DURAKLAT: &str = "\u{E769}";
    pub const BASA: &str = "\u{E892}";
    pub const SONA: &str = "\u{E893}";
    pub const ARTI: &str = "\u{E710}";
    pub const SIL: &str = "\u{E74D}";
    pub const GOZ: &str = "\u{E7B3}";
    pub const KILIT: &str = "\u{E72E}";
    pub const ACIK: &str = "\u{E785}";
    pub const KOPYA: &str = "\u{E8C8}";
    pub const GERI: &str = "\u{E72B}";
    pub const GERIAL: &str = "\u{E7A7}";
    pub const UYARI: &str = "\u{E7BA}";
    pub const TAMAM: &str = "\u{E73E}";
    pub const SES: &str = "\u{E767}";
    pub const SESSIZ: &str = "\u{E74F}";
    pub const NOT: &str = "\u{E70B}";
    pub const FIKIR: &str = "\u{EA80}";
    pub const AKTAR: &str = "\u{EDE1}";
    pub const YUKARI: &str = "\u{E70E}";
    pub const ASAGI: &str = "\u{E70D}";
    pub const GONDER: &str = "\u{E724}";
    pub const ARA: &str = "\u{E721}";
    pub const KLASOR: &str = "\u{E8B7}";
    pub const VIDEO: &str = "\u{E714}";
    pub const DUR: &str = "\u{E71A}";
}

pub fn simge_font(boyut: f32) -> FontId {
    FontId::new(boyut, FontFamily::Name("simge".into()))
}
pub fn font(boyut: f32) -> FontId {
    FontId::new(boyut, FontFamily::Proportional)
}
pub fn kalin(boyut: f32) -> FontId {
    FontId::new(boyut, FontFamily::Name("kalin".into()))
}

pub fn kur(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    let mut ekle = |ad: &str, dosya: &str| -> bool {
        match std::fs::read(format!("C:/Windows/Fonts/{dosya}")) {
            Ok(b) => {
                f.font_data.insert(ad.to_string(), Arc::new(egui::FontData::from_owned(b)));
                true
            }
            Err(_) => false,
        }
    };
    let segoe = ekle("segoe", "segoeui.ttf");
    let kalin_ = ekle("segoeb", "seguisb.ttf");
    let simge_ = ekle("mdl2", "segmdl2.ttf");
    let mut varsayilan = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if segoe {
        varsayilan.insert(0, "segoe".into());
    }
    f.families.insert(FontFamily::Proportional, varsayilan.clone());
    let mut k = varsayilan.clone();
    if kalin_ {
        k.insert(0, "segoeb".into());
    }
    f.families.insert(FontFamily::Name("kalin".into()), k);
    let mut s = varsayilan;
    if simge_ {
        s.insert(0, "mdl2".into());
    }
    f.families.insert(FontFamily::Name("simge".into()), s);
    ctx.set_fonts(f);

    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|st| {
        let v = &mut st.visuals;
        v.panel_fill = PANEL;
        v.window_fill = KART;
        v.extreme_bg_color = ZEMIN;
        v.faint_bg_color = KART;
        v.override_text_color = Some(YAZI);
        v.selection.bg_fill = Color32::from_rgb(70, 58, 140);
        v.selection.stroke = Stroke::new(1.0, MOR);
        v.window_stroke = Stroke::new(1.0, CIZGI);
        v.window_corner_radius = CornerRadius::same(10);
        for (w, dolgu) in [
            (&mut v.widgets.noninteractive, PANEL),
            (&mut v.widgets.inactive, KART),
            (&mut v.widgets.hovered, KART2),
            (&mut v.widgets.active, Color32::from_rgb(55, 48, 105)),
            (&mut v.widgets.open, KART2),
        ] {
            w.bg_fill = dolgu;
            w.weak_bg_fill = dolgu;
            w.corner_radius = CornerRadius::same(7);
            w.bg_stroke = Stroke::new(1.0, CIZGI);
            w.fg_stroke = Stroke::new(1.0, YAZI);
        }
        st.spacing.item_spacing = Vec2::new(8.0, 6.0);
        st.spacing.button_padding = Vec2::new(10.0, 5.0);
        st.spacing.interact_size.y = 28.0;
        st.interaction.selectable_labels = false;
    });
}

/// Üzerine gelince yumuşakça aydınlanan simge düğmesi.
pub fn simge_dugme(ui: &mut Ui, s: &str, ipucu: &str, secili: bool) -> Response {
    let (r, yanit) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let h = ui.ctx().animate_bool_with_time(yanit.id, yanit.hovered(), 0.12);
    let zemin = if secili { Color32::from_rgb(58, 50, 112) } else { KART2.gamma_multiply(h) };
    ui.painter().rect_filled(r, CornerRadius::same(7), zemin);
    let renk = if secili { YAZI } else { karis(SONUK, YAZI, h) };
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, s, simge_font(14.0), renk);
    yanit.on_hover_text(ipucu)
}

pub fn karis(a: Color32, b: Color32, u: f32) -> Color32 {
    let k = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * u.clamp(0.0, 1.0)) as u8;
    Color32::from_rgb(k(a.r(), b.r()), k(a.g(), b.g()), k(a.b(), b.b()))
}

/// Vurgulu ana düğme (simge + yazı).
pub fn ana_dugme(ui: &mut Ui, s: &str, metin: &str, renk: Color32) -> Response {
    let yazi = ui.painter().layout_no_wrap(metin.to_string(), kalin(13.5), ZEMIN);
    let en = yazi.size().x + if s.is_empty() { 24.0 } else { 44.0 };
    let (r, yanit) = ui.allocate_exact_size(Vec2::new(en, 30.0), Sense::click());
    let h = ui.ctx().animate_bool_with_time(yanit.id, yanit.hovered(), 0.12);
    let r2 = r.expand(h);
    ui.painter().rect_filled(r2, CornerRadius::same(8), karis(renk, YAZI, h * 0.18));
    let mut x = r.left() + 12.0;
    if !s.is_empty() {
        ui.painter().text(Pos2::new(x, r.center().y), egui::Align2::LEFT_CENTER, s, simge_font(13.0), ZEMIN);
        x += 20.0;
    }
    ui.painter().galley(Pos2::new(x, r.center().y - yazi.size().y / 2.0), yazi, ZEMIN);
    yanit
}

pub fn cerceve(ui: &Ui, r: Rect, renk: Color32, kalinlik: f32, yuvarlak: u8) {
    ui.painter().rect_stroke(r, CornerRadius::same(yuvarlak), Stroke::new(kalinlik, renk), StrokeKind::Inside);
}

pub fn sure_yazi(t: f64) -> String {
    let t = t.max(0.0);
    let s = t as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub fn zaman_yazi(t: f64) -> String {
    format!("{}.{:02}", sure_yazi(t), ((t.max(0.0) * 100.0) as u64) % 100)
}

pub fn baslik(ui: &mut Ui, metin: &str) {
    ui.add(egui::Label::new(egui::RichText::new(metin).font(kalin(12.0)).color(SONUK)));
}
