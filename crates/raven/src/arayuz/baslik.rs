//! Programın kendi başlık çubuğu (Windows çerçevesi yok): sürükleme, küçült/büyüt/kapat, kenardan boyutlandırma.
//! Düzenleyici açıkken proje adı ve düğmeleri de aynı çubuktadır.

use super::Istek;
use super::duzenleyici::Duzenleyici;
use super::tema;
use eframe::egui::{self, Align2, Color32, CornerRadius, CursorIcon, ResizeDirection, Sense, Ui, Vec2, ViewportCommand};

pub const BOY: f32 = 44.0;

pub fn ikon_dokusu(_ctx: &egui::Context) -> Option<egui::TextureHandle> {
    None
}

fn buyuk_mu(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false))
}

/// Pencere düğmesi (küçült, büyüt, kapat).
fn pencere_dugmesi(ui: &mut Ui, simge: &str, kapat: bool) -> bool {
    let (r, y) = ui.allocate_exact_size(Vec2::new(46.0, BOY), Sense::click());
    let h = ui.ctx().animate_bool_with_time(y.id, y.hovered(), 0.08);
    let zemin = if kapat { Color32::from_rgb(196, 43, 58) } else { tema::KART2 };
    ui.painter().rect_filled(r, CornerRadius::ZERO, zemin.gamma_multiply(h));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, simge, tema::simge_font(10.0), tema::karis(tema::SONUK, tema::YAZI, h));
    y.clicked()
}

pub fn ciz(ui: &mut Ui, ikon: Option<&egui::TextureHandle>, duzenleyici: Option<&mut Duzenleyici>, istekler: &mut Vec<Istek>) {
    let ctx = ui.ctx().clone();
    egui::Panel::top("baslik").exact_size(BOY).frame(egui::Frame::new().fill(tema::PANEL)).show(ui, |ui| {
        let alan = ui.max_rect();
        // Boş yerden tutup sürükleme (düğmeler sonradan eklendiği için önceliklidir).
        let surukle = ui.interact(alan, ui.scope_id().with("surukle"), Sense::click_and_drag());
        if surukle.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if surukle.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!buyuk_mu(&ctx)));
        }
        ui.horizontal(|ui| {
            ui.set_height(BOY);
            ui.add_space(10.0);
            if let Some(i) = ikon {
                ui.add(egui::Image::new((i.id(), Vec2::splat(24.0))));
            }
            let mut duzenleyici = duzenleyici;
            match &mut duzenleyici {
                Some(d) => d.baslik_sol(ui, istekler),
                None => {
                    ui.label(egui::RichText::new("Raven Video Editor").font(tema::kalin(14.0)));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if pencere_dugmesi(ui, "\u{E8BB}", true) {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                let buyuk = buyuk_mu(&ctx);
                if pencere_dugmesi(ui, if buyuk { "\u{E923}" } else { "\u{E922}" }, false) {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!buyuk));
                }
                if pencere_dugmesi(ui, "\u{E921}", false) {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add_space(14.0);
                if let Some(d) = duzenleyici {
                    d.baslik_sag(ui, istekler);
                }
            });
        });
    });
}

/// Çerçevesiz pencerede kenarlardan boyutlandırma.
pub fn kenardan_boyutla(ctx: &egui::Context) {
    if buyuk_mu(ctx) {
        return;
    }
    let Some(p) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let r = ctx.content_rect();
    const K: f32 = 6.0;
    let (sol, sag, ust, alt) = (p.x < r.left() + K, p.x > r.right() - K, p.y < r.top() + K, p.y > r.bottom() - K);
    use ResizeDirection::*;
    let (yon, imlec) = match (sol, sag, ust, alt) {
        (true, _, true, _) => (NorthWest, CursorIcon::ResizeNorthWest),
        (_, true, true, _) => (NorthEast, CursorIcon::ResizeNorthEast),
        (true, _, _, true) => (SouthWest, CursorIcon::ResizeSouthWest),
        (_, true, _, true) => (SouthEast, CursorIcon::ResizeSouthEast),
        (true, ..) => (West, CursorIcon::ResizeWest),
        (_, true, ..) => (East, CursorIcon::ResizeEast),
        (_, _, true, _) => (North, CursorIcon::ResizeNorth),
        (_, _, _, true) => (South, CursorIcon::ResizeSouth),
        _ => return,
    };
    ctx.set_cursor_icon(imlec);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(yon));
    }
}
