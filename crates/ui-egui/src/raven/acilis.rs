//! Açılış: eski Raven Video Editor'ün tüyü. Yakın plandan geri çekilen kamerayla kuzgun tüyü, üstünden
//! geçen mavi-mor-camgöbeği ışık ve "R A V E N   S T U D I O" yazısı; sonunda görüntü tüyün sapı boyunca
//! fermuar gibi ikiye ayrılır ve ana ekranı açar. Toplam [`SURE`] saniye.
//!
//! Tüy ve ışık bütünüyle ekran kartında hesaplanır (`raven-gpu/src/tuy.wgsl`, eski programdakiyle aynı
//! dosya). Çizici pencerenin wgpu aygıtında ekran dışı bir dokuya çizer, egui o dokuyu gösterir.
//! Zamanlama, kamera, fermuar ve yazı eski `arayuz/mod.rs` ile birebir aynıdır.
//!
//! Boşta işlemci kuralı: katman yalnız sürerken `request_repaint` ister. Bitince doku ve çizici bırakılır,
//! [`Acilis`] silinir ve bu dosyadaki hiçbir şey bir daha çalışmaz.

use eframe::egui_wgpu::RenderState;
#[cfg(not(target_arch = "wasm32"))]
use eframe::wgpu;
use egui::epaint::Vertex;
use egui::{Color32, LayerId, Mesh, Order, Rect, Shape, Stroke, TextureId, pos2};
#[cfg(not(target_arch = "wasm32"))]
use raven_gpu::{Cizici, Hedef};
#[cfg(not(target_arch = "wasm32"))]
use raven_sahne::{Boya, Cizim, Hiza, Karisim, Mat};

/// Ana ekranın açılışın arkasında çizilmeye başladığı an (saniye).
pub const HAZIR: f64 = 2.6;
/// Fermuarın açılmaya başladığı an (saniye).
pub const PERDE: f64 = 3.2;
/// Açılışın toplam süresi (saniye).
pub const SURE: f64 = 4.25;
/// Atlama bu andan sonra kabul edilir: pencere açılırken gelen başıboş bir tıklama açılışı yutmasın.
const ATLAMA_ESIGI: f64 = 0.4;
/// Bir karede ilerlenebilecek en uzun süre: geç kalan kare animasyonu atlatmaz, o an bekler.
const EN_UZUN_ADIM: f64 = 1.0 / 40.0;
#[cfg(not(target_arch = "wasm32"))]
/// Tüy sahnesinin yüksekliği (sahne birimi); genişlik ekran oranından gelir.
const SAHNE_BOY: f32 = 940.0;

/// Açılışın o anki durumu ve ekran kartı kaynakları.
pub struct Acilis {
    /// Animasyonun kendi saati (saniye); duvar saatinden değil, kare kare ilerler.
    pub t: f64,
    /// Önceki karenin egui zamanı.
    son: Option<f64>,
    /// Çizici, hedef doku ve egui'deki kimliği. İlk karede kurulur, bitince bırakılır.
    #[cfg(not(target_arch = "wasm32"))]
    gpu: Option<Gpu>,
}

#[cfg(not(target_arch = "wasm32"))]
struct Gpu {
    rs: RenderState,
    cizici: Cizici,
    hedef: Option<Hedef>,
    kimlik: Option<TextureId>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Gpu {
    fn yeni(rs: RenderState, ctx: &egui::Context) -> Self {
        let mut cizici = Cizici::yeni(rs.device.clone(), rs.queue.clone());
        cizici.butce = 96 << 20;
        let c = ctx.clone();
        // Yazı dokusu arka planda hazırlanınca pencere uyanır.
        cizici.uyandirici(Box::new(move || c.request_repaint()));
        Self { rs, cizici, hedef: None, kimlik: None }
    }

    /// `t` anını `w`x`h` piksellik dokuya çizer; doku boyu değiştiyse yeniden kurulup egui'ye bağlanır.
    fn kare(&mut self, t: f64, w: u32, h: u32) {
        if self.hedef.as_ref().is_none_or(|x| x.w != w || x.h != h) {
            let hedef = self.cizici.hedef(w, h);
            let mut r = self.rs.renderer.write();
            match self.kimlik {
                Some(id) => r.update_egui_texture_from_wgpu_texture(&self.rs.device, &hedef.view, wgpu::FilterMode::Linear, id),
                None => self.kimlik = Some(r.register_native_texture(&self.rs.device, &hedef.view, wgpu::FilterMode::Linear)),
            }
            self.hedef = Some(hedef);
        }
        let (gw, gh) = (SAHNE_BOY * w as f32 / h as f32, SAHNE_BOY);
        let u = ((t - 2.0) / 0.8).clamp(0.0, 1.0) as f32;
        let cizimler = [
            // Tüy ve ışığı bütünüyle ekran kartında hesaplanır (raven-gpu/src/tuy.wgsl).
            Cizim::Golge { ad: "tuy".into(), mat: Mat::BIRIM, boyut: [gw, gh], deger: vec![], t: t as f32, resim: None, opaklik: 1.0, karisim: Karisim::Normal },
            Cizim::Yazi {
                mat: Mat::otele(gw / 2.0, 728.0 + 10.0 * (1.0 - u) * (1.0 - u)),
                metin: "R A V E N   S T U D I O".into(),
                font: "bahnschrift".into(),
                boyut: 44.0,
                boya: Boya::Renk([0.91, 0.915, 0.955, 1.0]),
                hiza: Hiza::Orta,
                opaklik: u * u * (3.0 - 2.0 * u),
                karisim: Karisim::Normal,
            },
        ];
        if let Some(hedef) = &self.hedef {
            self.cizici.ciz(&cizimler, [gw, gh], hedef, [0.0, 0.0, 0.0, 1.0]);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Gpu {
    fn drop(&mut self) {
        if let Some(id) = self.kimlik.take() {
            self.rs.renderer.write().free_texture(&id);
        }
    }
}

/// Bu karede ne çizilecek.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evre {
    /// Yalnız açılış çizilir, ana ekran çizilmez.
    Yalniz,
    /// Ana ekran açılışın altında çizilir; fermuar açıldıkça görünür.
    Gecis,
}

impl Default for Acilis {
    fn default() -> Self {
        Self::yeni()
    }
}

impl std::fmt::Debug for Acilis {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Acilis").field("t", &self.t).finish()
    }
}

impl Acilis {
    pub fn yeni() -> Self {
        Self {
            t: 0.0,
            son: None,
            #[cfg(not(target_arch = "wasm32"))]
            gpu: None,
        }
    }

    /// `RAVEN_ACILIS=0` (ya da `kapali`, `false`) açılışı kapatır.
    pub fn ortamdan_acik() -> bool {
        !std::env::var("RAVEN_ACILIS").is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "kapali" | "false" | "off"))
    }

    fn evre(t: f64) -> Evre {
        if t < HAZIR { Evre::Yalniz } else { Evre::Gecis }
    }

    /// Saati ilerletir; tıklama ya da tuş açılışı fermuar anına atlatır. Açılış bittiyse `None`.
    pub fn ilerlet(&mut self, ctx: &egui::Context) -> Option<Evre> {
        // `RAVEN_ACILIS_KARE=<saniye>`: açılış o anda donar (ekran görüntüsü almak için). Donmuş kare yeniden
        // çizim istemez.
        if let Some(t) = donmus_an() {
            self.t = t;
            return Some(Self::evre(t));
        }
        let simdi = ctx.input(|i| i.time);
        let dt = self.son.map_or(0.0, |s| (simdi - s).clamp(0.0, EN_UZUN_ADIM));
        self.son = Some(simdi);
        self.t += dt;
        let atla = ctx.input(|i| i.pointer.any_pressed() || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. })));
        // Tıklayınca kesilmez, doğrudan açılma anına geçer.
        if atla && self.t > ATLAMA_ESIGI && self.t < PERDE {
            self.t = PERDE;
            // Atlatan basış bu karede ana ekrandaki bir düğmeye gitmesin.
            return Some(Evre::Yalniz);
        }
        if self.t >= SURE {
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.gpu = None;
            }
            return None;
        }
        Some(Self::evre(self.t))
    }

    /// Bir komutla atlama (kontrol kanalı, testler): doğrudan fermuar anına geçer.
    pub fn atla(&mut self) {
        self.t = self.t.max(PERDE);
    }

    /// Tarayıcı sürümünde tüy çizicisi yok: açılış gösterilmez.
    #[cfg(target_arch = "wasm32")]
    pub fn ciz(&mut self, _ctx: &egui::Context, _rs: Option<&RenderState>) -> bool {
        false
    }

    /// Açılışın `t` anını tüm pencereye çizer. Ekran kartı yoksa `false` döner (açılış gösterilemez).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn ciz(&mut self, ctx: &egui::Context, rs: Option<&RenderState>) -> bool {
        if self.gpu.is_none() {
            let Some(rs) = rs else { return false };
            let mut gpu = Gpu::yeni(rs.clone(), ctx);
            // Gölgelendirici ve yazı tipi ilk karede hazırlanır; ortada takılma olmasın.
            let (w, h) = piksel(ctx);
            gpu.kare(2.4, w, h);
            self.gpu = Some(gpu);
        }
        let Some(gpu) = self.gpu.as_mut() else { return false };
        let (w, h) = piksel(ctx);
        gpu.kare(self.t, w, h);
        if let Some(id) = gpu.kimlik {
            let p = ctx.layer_painter(LayerId::new(Order::Tooltip, egui::Id::new("raven.acilis")));
            fermuar(&p, id, ctx.content_rect(), self.t);
        }
        true
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// Pencerenin piksel boyu (doku sınırına kenetli).
fn piksel(ctx: &egui::Context) -> (u32, u32) {
    let ekran = ctx.content_rect();
    let ppp = ctx.pixels_per_point();
    (((ekran.width() * ppp) as u32).clamp(16, 3840), ((ekran.height() * ppp) as u32).clamp(16, 2160))
}

/// `RAVEN_ACILIS_KARE` ile dondurulmuş an, varsa.
pub fn donmus_an() -> Option<f64> {
    std::env::var("RAVEN_ACILIS_KARE").ok()?.trim().parse::<f64>().ok().filter(|t| t.is_finite()).map(|t| t.clamp(0.0, SURE - 0.01))
}

#[cfg(not(target_arch = "wasm32"))]
/// Açılış görüntüsünü tüyün sapı boyunca ikiye ayırır: uçtan dibe doğru, fermuar açılır gibi.
fn fermuar(p: &egui::Painter, id: TextureId, ekran: Rect, t: f64) {
    const N: usize = 240;
    let (en, boy) = (ekran.width(), ekran.height());
    // Sapın ekrandaki yeri (tuy.wgsl'deki eğri ve kamera ile aynı).
    let (s, c) = (-0.085f32).sin_cos();
    let z = 1.0 - 0.012 * (t - 2.45).clamp(0.0, 2.0) as f32;
    let sap: Vec<(f32, f32)> = (0..=80)
        .map(|i| {
            let qx = -1.8 + 3.6 * i as f32 / 80.0;
            let u = ((qx + 0.66) / 1.42).clamp(0.0, 1.0);
            let qy = -0.045 + 0.13 * (u - 0.46) * (u - 0.46);
            (ekran.center().x + (c * qx + s * qy) * z * boy, ekran.center().y + (-s * qx + c * qy) * z * boy)
        })
        .collect();
    let sap_y = |x: f32| match sap.windows(2).find(|w| x <= w[1].0) {
        Some(w) => w[0].1 + (w[1].1 - w[0].1) * ((x - w[0].0) / (w[1].0 - w[0].0).max(0.001)).clamp(0.0, 1.0),
        None => sap[sap.len() - 1].1,
    };
    let sutun: Vec<(f32, f32, f32)> = (0..=N)
        .map(|i| {
            let x = ekran.left() + en * i as f32 / N as f32;
            let gecikme = (1.0 - i as f64 / N as f64) * 0.36;
            let u = ((t - PERDE - gecikme) / 0.66).clamp(0.0, 1.0) as f32;
            let e = u * u * (3.0 - 2.0 * u);
            // Lif uçları gibi tırtıklı kenar.
            let dis = (if i % 2 == 0 { 1.0 } else { -1.0 }) * (1.5 + 3.5 * raven_sahne::rastgele(&format!("dis{i}")) as f32);
            (x, sap_y(x) + dis * (e * 8.0).min(1.0), e * e.sqrt() * boy * 1.1)
        })
        .collect();
    for ust in [true, false] {
        let mut ag = Mesh::with_texture(id);
        let yon = if ust { -1.0 } else { 1.0 };
        let dis_kenar = if ust { ekran.top() } else { ekran.bottom() };
        for (x, y, ara) in &sutun {
            for kose in [dis_kenar, *y] {
                let uv = pos2((x - ekran.left()) / en, (kose - ekran.top()) / boy);
                ag.vertices.push(Vertex { pos: pos2(*x, kose + yon * ara), uv, color: Color32::WHITE });
            }
        }
        for i in 0..N as u32 {
            let a = i * 2;
            ag.indices.extend([a, a + 1, a + 2, a + 2, a + 1, a + 3]);
        }
        p.add(Shape::mesh(ag));
        let acik = sutun.iter().map(|s| s.2).fold(0.0f32, f32::max);
        if acik > 1.0 {
            // Aralanan kenarda tüyün rengi parlar.
            let renk = if ust { Color32::from_rgb(70, 214, 224) } else { Color32::from_rgb(160, 120, 255) };
            for w in sutun.windows(2) {
                let g = (w[0].2 / 40.0).min(1.0) * (1.0 - w[0].2 / boy).clamp(0.0, 1.0);
                if g > 0.01 {
                    p.line_segment([pos2(w[0].0, w[0].1 + yon * w[0].2), pos2(w[1].0, w[1].1 + yon * w[1].2)], Stroke::new(1.4, renk.gamma_multiply(g * 0.85)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kare(acilis: &mut Acilis, ctx: &egui::Context, zaman: f64, olaylar: Vec<egui::Event>) -> Option<Evre> {
        let girdi = egui::RawInput { time: Some(zaman), events: olaylar, ..Default::default() };
        let mut evre = None;
        let _ = ctx.run_ui(girdi, |_| evre = acilis.ilerlet(ctx));
        evre
    }

    /// Açılış önce yalnız kendini, sonra ana ekranla birlikte çizer ve süresi dolunca biter.
    #[test]
    fn evreler_sirayla_gelir_ve_biter() {
        let ctx = egui::Context::default();
        let mut a = Acilis::yeni();
        let mut evreler = Vec::new();
        let mut zaman = 0.0;
        for _ in 0..600 {
            let e = kare(&mut a, &ctx, zaman, vec![]);
            evreler.push(e);
            if e.is_none() {
                break;
            }
            zaman += 1.0 / 60.0;
        }
        assert_eq!(evreler.first(), Some(&Some(Evre::Yalniz)));
        assert!(evreler.contains(&Some(Evre::Gecis)));
        assert_eq!(evreler.last(), Some(&None), "açılış bitmeli");
        // Eski programla aynı süre: 60 kare/sn'de yaklaşık 4,25 sn.
        assert!((250..=260).contains(&evreler.len()), "{} kare", evreler.len());
    }

    /// Takılan bir kare animasyonu atlatmaz: tek karede en fazla kırkta bir saniye ilerler.
    #[test]
    fn uzun_kare_animasyonu_atlatmaz() {
        let ctx = egui::Context::default();
        let mut a = Acilis::yeni();
        kare(&mut a, &ctx, 0.0, vec![]);
        kare(&mut a, &ctx, 5.0, vec![]);
        assert!(a.t <= EN_UZUN_ADIM + 1e-9, "{}", a.t);
    }

    /// Bir tuş açılışı fermuar anına atlatır; atlatan karede ana ekran henüz çizilmez.
    #[test]
    fn tus_atlatir() {
        let ctx = egui::Context::default();
        let mut a = Acilis::yeni();
        let mut zaman = 0.0;
        while a.t <= ATLAMA_ESIGI {
            kare(&mut a, &ctx, zaman, vec![]);
            zaman += 1.0 / 60.0;
        }
        let tus = egui::Event::Key { key: egui::Key::Space, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        assert_eq!(kare(&mut a, &ctx, zaman, vec![tus]), Some(Evre::Yalniz));
        assert!(a.t >= PERDE);
        assert_eq!(kare(&mut a, &ctx, zaman + 1.0 / 60.0, vec![]), Some(Evre::Gecis));
    }
}
