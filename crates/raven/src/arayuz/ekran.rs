//! Ekran kartı dokusunu pencereye bağlar: çizici hedefe çizer, egui o hedefi gösterir.

use eframe::egui::TextureId;
use eframe::egui_wgpu::RenderState;
use eframe::wgpu;
use raven_gpu::{Cizici, Hedef};

#[derive(Default)]
pub struct Yuzey {
    hedef: Option<Hedef>,
    pub kimlik: Option<TextureId>,
}

impl Yuzey {
    /// İstenen boyutta hedef; boyut değiştiyse yeniden kurulur ve egui'ye yeniden bağlanır.
    pub fn hedef(&mut self, rs: &RenderState, cizici: &mut Cizici, w: u32, h: u32) -> &Hedef {
        if self.hedef.as_ref().is_none_or(|x| x.w != w || x.h != h) {
            let hedef = cizici.hedef(w, h);
            let mut r = rs.renderer.write();
            match self.kimlik {
                Some(id) => r.update_egui_texture_from_wgpu_texture(&rs.device, &hedef.view, wgpu::FilterMode::Linear, id),
                None => self.kimlik = Some(r.register_native_texture(&rs.device, &hedef.view, wgpu::FilterMode::Linear)),
            }
            self.hedef = Some(hedef);
        }
        self.hedef.as_ref().expect("az önce kuruldu")
    }

    pub fn birak(&mut self, rs: &RenderState) {
        if let Some(id) = self.kimlik.take() {
            rs.renderer.write().free_texture(&id);
        }
        self.hedef = None;
    }
}
