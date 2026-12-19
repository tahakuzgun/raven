//! Raven penceresinin temasından alınan renkler ve küçük ortak parçalar; indirici/görsel panelleriyle aynı görünüm.

#[cfg(feature = "panel")]
use egui::{Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};
#[cfg(feature = "panel")]
use std::sync::Arc;

#[cfg(feature = "panel")]
pub type Renk = egui::Color32;
#[cfg(not(feature = "panel"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Renk(u8, u8, u8);
#[cfg(not(feature = "panel"))]
impl Renk {
    const fn rgb(r: u8, g: u8, b: u8) -> Renk {
        Renk(r, g, b)
    }
    pub const fn r(&self) -> u8 {
        self.0
    }
    pub const fn g(&self) -> u8 {
        self.1
    }
    pub const fn b(&self) -> u8 {
        self.2
    }
}

#[cfg(feature = "panel")]
macro_rules! renk {
    ($r:expr, $g:expr, $b:expr) => { egui::Color32::from_rgb($r, $g, $b) };
}
#[cfg(not(feature = "panel"))]
macro_rules! renk {
    ($r:expr, $g:expr, $b:expr) => { Renk::rgb($r, $g, $b) };
}

pub const ZEMIN: Renk = renk!(10, 11, 18);
pub const PANEL: Renk = renk!(17, 19, 29);
pub const KART: Renk = renk!(24, 27, 40);
pub const KART2: Renk = renk!(33, 37, 54);
pub const CIZGI: Renk = renk!(38, 43, 62);
pub const YAZI: Renk = renk!(232, 233, 244);
pub const SONUK: Renk = renk!(138, 144, 171);
pub const MOR: Renk = renk!(139, 118, 238);
pub const CAM: Renk = renk!(53, 201, 180);
pub const HATA: Renk = renk!(255, 93, 115);
pub const UYARI: Renk = renk!(245, 196, 81);
#[cfg(feature = "panel")]
pub const KEHRIBAR: Renk = renk!(255, 179, 71);

#[cfg(feature = "panel")]
/// Panelin renkleri ve bosluklari. Kabuk (FilmCraft) kendi tema belirteclerinden
/// [`PanelTema::tokens_den`] ile uretip panele verebilir; verilmezse `VARSAYILAN` kullanilir.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelTema {
    pub zemin: Color32,
    pub panel: Color32,
    pub kart: Color32,
    pub kart2: Color32,
    pub cizgi: Color32,
    pub yazi: Color32,
    pub sonuk: Color32,
    pub mor: Color32,
    pub cam: Color32,
    pub kehribar: Color32,
    pub hata: Color32,
    pub uyari: Color32,
    pub bosluk: f32,
    pub kart_bosluk: f32,
    pub oge_boslugu: f32,
    pub kose: u8,
}

#[cfg(feature = "panel")]
impl PanelTema {
    pub const VARSAYILAN: PanelTema = PanelTema {
        zemin: ZEMIN,
        panel: PANEL,
        kart: KART,
        kart2: KART2,
        cizgi: CIZGI,
        yazi: YAZI,
        sonuk: SONUK,
        mor: MOR,
        cam: CAM,
        kehribar: KEHRIBAR,
        hata: HATA,
        uyari: UYARI,
        bosluk: 10.0,
        kart_bosluk: 9.0,
        oge_boslugu: 4.0,
        kose: 8,
    };

    /// FilmCraft'in cozulmus tema belirteclerinden panel temasi uretir.
    pub fn tokens_den(t: &craft_theme::Tokens) -> PanelTema {
        let renk = |c: craft_theme::Rgba| egui::Color32::from_rgb(c.0[0], c.0[1], c.0[2]);
        let c = &t.color;
        PanelTema {
            zemin: renk(c.surface.background),
            panel: renk(c.surface.panel),
            kart: renk(c.surface.raised),
            kart2: renk(c.state.hover),
            cizgi: renk(c.line.border),
            yazi: renk(c.text.normal),
            sonuk: renk(c.text.muted),
            mor: renk(c.accent.solid),
            cam: renk(c.status.good.fg),
            kehribar: renk(c.data.yellow),
            hata: renk(c.status.bad.fg),
            uyari: renk(c.status.warn.fg),
            bosluk: t.space.pad.regular,
            kart_bosluk: t.space.pad.control,
            oge_boslugu: t.space.gap.stack,
            kose: t.shape.radius.control.round().clamp(0.0, 255.0) as u8,
        }
    }
}

#[cfg(feature = "panel")]
impl Default for PanelTema {
    fn default() -> Self {
        Self::VARSAYILAN
    }
}


#[cfg(feature = "panel")]
pub fn simge_font(boyut: f32) -> FontId {
    FontId::new(boyut, FontFamily::Name("simge".into()))
}
#[cfg(feature = "panel")]
pub fn font(boyut: f32) -> FontId {
    FontId::new(boyut, FontFamily::Proportional)
}
#[cfg(feature = "panel")]
pub fn kalin(boyut: f32) -> FontId {
    FontId::new(boyut, FontFamily::Name("kalin".into()))
}

#[cfg(feature = "panel")]
pub fn kur(ctx: &egui::Context) {
    kur_temali(ctx, &PanelTema::VARSAYILAN);
}

#[cfg(feature = "panel")]
pub fn kur_temali(ctx: &egui::Context, t: &PanelTema) {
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
        v.panel_fill = t.panel;
        v.window_fill = t.kart;
        v.extreme_bg_color = t.zemin;
        v.faint_bg_color = t.kart;
        v.override_text_color = Some(t.yazi);
        v.selection.bg_fill = karis(t.mor, t.zemin, 0.45);
        v.selection.stroke = Stroke::new(1.0, t.mor);
        v.window_stroke = Stroke::new(1.0, t.cizgi);
        v.window_corner_radius = CornerRadius::same(t.kose);
        for (w, dolgu) in [
            (&mut v.widgets.noninteractive, t.panel),
            (&mut v.widgets.inactive, t.kart),
            (&mut v.widgets.hovered, t.kart2),
            (&mut v.widgets.active, karis(t.mor, t.zemin, 0.55)),
            (&mut v.widgets.open, t.kart2),
        ] {
            w.bg_fill = dolgu;
            w.weak_bg_fill = dolgu;
            w.corner_radius = CornerRadius::same(7);
            w.bg_stroke = Stroke::new(1.0, t.cizgi);
            w.fg_stroke = Stroke::new(1.0, t.yazi);
        }
        st.spacing.item_spacing = Vec2::new(8.0, 6.0);
        st.spacing.button_padding = Vec2::new(10.0, 5.0);
        st.spacing.interact_size.y = 28.0;
        st.interaction.selectable_labels = false;
    });
}

#[cfg(feature = "panel")]
pub fn karis(a: Color32, b: Color32, u: f32) -> Color32 {
    let k = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * u.clamp(0.0, 1.0)) as u8;
    Color32::from_rgb(k(a.r(), b.r()), k(a.g(), b.g()), k(a.b(), b.b()))
}

/// Vurgulu ana düğme (simge + yazı).
#[cfg(feature = "panel")]
pub fn ana_dugme(ui: &mut Ui, s: &str, metin: &str, renk: Color32) -> Response {
    ana_dugme_temali(ui, s, metin, renk, &PanelTema::VARSAYILAN)
}

#[cfg(feature = "panel")]
pub fn ana_dugme_temali(ui: &mut Ui, _s: &str, metin: &str, renk: Color32, tema: &PanelTema) -> Response {
    let yazi = ui.painter().layout_no_wrap(metin.to_string(), kalin(13.5), tema.zemin);
    let en = yazi.size().x + 24.0;
    let (r, yanit) = ui.allocate_exact_size(Vec2::new(en, 30.0), Sense::click());
    let h = ui.ctx().animate_bool_with_time(yanit.id, yanit.hovered(), 0.12);
    let r2 = r.expand(h);
    ui.painter().rect_filled(r2, CornerRadius::same(tema.kose), karis(renk, tema.yazi, h * 0.18));
    let x = r.left() + 12.0;
    ui.painter().galley(Pos2::new(x, r.center().y - yazi.size().y / 2.0), yazi, tema.zemin);
    yanit
}

#[cfg(feature = "panel")]
pub fn cerceve(ui: &Ui, r: Rect, renk: Color32, kalinlik: f32, yuvarlak: u8) {
    ui.painter().rect_stroke(r, CornerRadius::same(yuvarlak), Stroke::new(kalinlik, renk), StrokeKind::Inside);
}
