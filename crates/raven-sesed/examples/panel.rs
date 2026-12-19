//! Ses editörü panelini tek başına denemek için küçük eframe programı:
//! `cargo run -p raven-sesed --example panel`

use eframe::egui;
use raven_sesed::panel::{SesDurumu, panel};

struct Ornek {
    durum: SesDurumu,
}

impl eframe::App for Ornek {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            panel(ui, &mut self.durum);
        });
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let c = raven_sesed::tema::ZEMIN;
        [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, 1.0]
    }
}

fn main() -> eframe::Result {
    let secenekler = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Raven Ses Editörü").with_inner_size([980.0, 900.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Raven Ses Editörü",
        secenekler,
        Box::new(|cc| {
            raven_sesed::tema::kur(&cc.egui_ctx);
            Ok(Box::new(Ornek { durum: SesDurumu::yeni() }))
        }),
    )
}
