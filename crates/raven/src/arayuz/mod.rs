//! Raven Video Editor penceresi: açılış, kütüphane ve düzenleyici.

mod baslik;
mod cizelge;
mod duzenleyici;
mod ekran;
pub mod goruntu;
mod kitaplik;
mod ozellikler;
pub mod tema;
mod yan;

use duzenleyici::Duzenleyici;
use eframe::egui::{self, Color32, CornerRadius, Rect, Vec2, pos2};
use eframe::egui_wgpu::RenderState;
use kitaplik::Kitaplik;
use raven_gpu::Cizici;
use raven_sahne::{Boya, Cizim, Hiza, Karisim, Mat};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

/// UI strings are English by default; set RAVEN_LANG=tr to use Turkish labels.
pub(crate) fn metin(anahtar: &'static str) -> &'static str {
    let tr = std::env::var("RAVEN_LANG").is_ok_and(|v| v.eq_ignore_ascii_case("tr"));
    match (tr, anahtar) {
        (true, "back") => "Kütüphaneye dön",
        (true, "export") => "MP4 al",
        (true, "project_folder") => "Proje klasörünü aç",
        (true, "drop_note") => "Bu ana not bırak (N)",
        (true, "undo") => "Geri al (Ctrl+Z)",
        (true, "play") => "Oynat (Boşluk)",
        (true, "pause") => "Duraklat (Boşluk)",
        (true, "all") => "Hepsi",
        (true, "new_category") => "Yeni kanal ya da kategori",
        (true, "add_subcategory") => "Alt kategori ekle",
        (true, "rename") => "Yeniden adlandır",
        (true, "remove_category") => "Kategoriyi kaldır",
        (true, "search") => "Ara",
        (true, "refresh") => "Yenile",
        (true, "new_project") => "+ Yeni proje",
        (true, "scanning") => "taranıyor",
        (true, "no_issues") => "Sorun bulunmadı.",
        (true, "export_done") => "Bitti",
        (true, "show_file") => "Dosyayı göster",
        (true, "close") => "Kapat",
        (true, "stop") => "Durdur",
        (true, "export_failed") => "Olmadı",
        (true, "frames") => "kare",
        (true, "seconds") => "sn",
        (true, "mixing_audio") => "Ses karıştırılıyor…",
        (true, "scan_videos") => "Videolar taranıyor…",
        (true, "empty_library") => "Burada henüz bir şey yok. Kartları soldaki bir kategorinin üstüne sürükleyebilirsin.",
        (false, "back") => "Back to library",
        (false, "export") => "Export MP4",
        (false, "project_folder") => "Open project folder",
        (false, "drop_note") => "Add note here (N)",
        (false, "undo") => "Undo (Ctrl+Z)",
        (false, "play") => "Play (Space)",
        (false, "pause") => "Pause (Space)",
        (false, "all") => "All projects",
        (false, "new_category") => "New category",
        (false, "add_subcategory") => "Add subcategory",
        (false, "rename") => "Rename",
        (false, "remove_category") => "Remove category",
        (false, "search") => "Search",
        (false, "refresh") => "Refresh",
        (false, "new_project") => "+ New project",
        (false, "scanning") => "Scanning",
        (false, "no_issues") => "No issues found.",
        (false, "export_done") => "Done",
        (false, "show_file") => "Show file",
        (false, "close") => "Close",
        (false, "stop") => "Stop",
        (false, "export_failed") => "Failed",
        (false, "frames") => "frames",
        (false, "seconds") => "s",
        (false, "mixing_audio") => "Mixing audio…",
        (false, "scan_videos") => "Scanning videos…",
        (false, "empty_library") => "Nothing here yet. Drag cards onto a category on the left.",
        (_, "language") => "Language",
        _ => anahtar,
    }
}

/// Inspector labels have Turkish source names; keep the default UI in English.
pub(crate) fn english_label(s: &str) -> String {
    if std::env::var("RAVEN_LANG").is_ok_and(|v| v.eq_ignore_ascii_case("tr")) {
        return s.to_string();
    }
    match s {
        "yatay" => "X", "dikey" => "Y", "en ölçeği" => "Scale X", "boy ölçeği" => "Scale Y",
        "dönme" => "Rotation", "saydamlık" => "Opacity", "merkez" => "Anchor", "karışım" => "Blend mode",
        "kamera" => "Camera", "koyu kenarlık" => "Outline", "yazı" => "Text", "yazı tipi" => "Font", "parilti" => "Glow",
        "kalın" | "kalin" => "Bold", "ince" => "Light", "georgia-egik" => "Georgia Italic", "renk / hiza" => "Color / alignment",
        "sol" => "Left", "orta" => "Center", "sağ" => "Right", "renk" => "Color", "boyut" => "Size",
        "güç" => "Strength", "eşik" => "Threshold", "yayılma" => "Spread", "efekt adı" => "Effect",
        "seviye" => "Volume", "giriş (sn)" => "Fade-in (s)", "çıkış (sn)" => "Fade-out (s)",
        "genişlik (0 = tam)" => "Width (0 = full)", "yükseklik (0 = tam)" => "Height (0 = full)",
        "ekran (ışık)" => "Screen", "çarp (gölge)" => "Multiply", "ekle (parlak)" => "Add",
        _ => s,
    }.to_string()
}

/// Pencere açmadan görüntü alınırken açık pencerenin durum dosyalarına dokunulmaz.
pub static SESSIZ: AtomicBool = AtomicBool::new(false);

/// Açılışın süresi; `HAZIR`dan sonra program arkada çizilmeye başlar, `PERDE`de ekran aralanır (sn).
const ACILIS_SURESI: f64 = 4.25;
const ACILIS_HAZIR: f64 = 2.6;
const ACILIS_PERDE: f64 = 3.2;

/// Açılış görüntüsünü tüyün sapı boyunca ikiye ayırır: uçtan dibe doğru, fermuar açılır gibi.
fn fermuar(p: &egui::Painter, id: egui::TextureId, ekran: Rect, t: f64) {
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
            let u = ((t - ACILIS_PERDE - gecikme) / 0.66).clamp(0.0, 1.0) as f32;
            let e = u * u * (3.0 - 2.0 * u);
            // Lif uçları gibi tırtıklı kenar.
            let dis = (if i % 2 == 0 { 1.0 } else { -1.0 }) * (1.5 + 3.5 * raven_sahne::rastgele(&format!("dis{i}")) as f32);
            (x, sap_y(x) + dis * (e * 8.0).min(1.0), e * e.sqrt() * boy * 1.1)
        })
        .collect();
    for ust in [true, false] {
        let mut ag = egui::Mesh::with_texture(id);
        let yon = if ust { -1.0 } else { 1.0 };
        let dis_kenar = if ust { ekran.top() } else { ekran.bottom() };
        for (x, y, ara) in &sutun {
            for kose in [dis_kenar, *y] {
                let uv = pos2((x - ekran.left()) / en, (kose - ekran.top()) / boy);
                ag.vertices.push(egui::epaint::Vertex { pos: pos2(*x, kose + yon * ara), uv, color: Color32::WHITE });
            }
        }
        for i in 0..N as u32 {
            let a = i * 2;
            ag.indices.extend([a, a + 1, a + 2, a + 2, a + 1, a + 3]);
        }
        p.add(egui::Shape::mesh(ag));
        let acik = sutun.iter().map(|s| s.2).fold(0.0f32, f32::max);
        if acik > 1.0 {
            // Aralanan kenarda tüyün rengi parlar.
            let renk = if ust { Color32::from_rgb(70, 214, 224) } else { Color32::from_rgb(160, 120, 255) };
            for w in sutun.windows(2) {
                let g = (w[0].2 / 40.0).min(1.0) * (1.0 - w[0].2 / boy).clamp(0.0, 1.0);
                if g > 0.01 {
                    p.line_segment([pos2(w[0].0, w[0].1 + yon * w[0].2), pos2(w[1].0, w[1].1 + yon * w[1].2)], egui::Stroke::new(1.4, renk.gamma_multiply(g * 0.85)));
                }
            }
        }
    }
}

/// Pencerenin son hâli: bir sonraki açılışta aynı yerde ve boyda açılır.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, PartialEq)]
struct PencereHali {
    x: f32,
    y: f32,
    en: f32,
    boy: f32,
    buyuk: bool,
    /// Tam ekran yapıldığı ekranın sol üstü: iki ekranda doğru olanında açılsın.
    #[serde(default)]
    ekran: Option<[f32; 2]>,
}

fn pencere_dosyasi() -> PathBuf {
    raven_model::oturum::veri_klasoru().join("pencere.json")
}

fn pencere_oku() -> Option<PencereHali> {
    serde_json::from_str(&std::fs::read_to_string(pencere_dosyasi()).ok()?).ok()
}

#[derive(Default)]
struct Acilis {
    t: f64,
    onceki: Option<Instant>,
    yuzey: ekran::Yuzey,
}

/// Ekran kartı aygıtı: az bellek ayıran ayar.
fn aygit_tanimi() -> eframe::wgpu::DeviceDescriptor<'static> {
    eframe::wgpu::DeviceDescriptor { label: Some("raven"), memory_hints: eframe::wgpu::MemoryHints::MemoryUsage, ..Default::default() }
}

pub struct Raven {
    rs: RenderState,
    /// Önizleme ve küçük resimler için çizici (pencereyle aynı ekran kartı aygıtı).
    cizici: Cizici,
    acilis: Option<Acilis>,
    kitaplik: Kitaplik,
    duzenleyici: Option<Duzenleyici>,
    bildirim: Option<(String, Instant, bool)>,
    ikon: Option<egui::TextureHandle>,
    pencere: Option<PencereHali>,
    /// Pencere değişti ama henüz dosyaya yazılmadı (sürüklerken her karede yazılmasın).
    pencere_yazilacak: Option<Instant>,
    shot_baslangic: Instant,
    shot_yapildi: bool,
}

/// Ekranlardan programa istekler.
pub enum Istek {
    Ac(PathBuf),
    Kapat,
    Bildir(String),
    Hata(String),
}

impl Raven {
    fn kur(ctx: &egui::Context, rs: RenderState, proje: Option<PathBuf>) -> Raven {
        tema::kur(ctx);
        let mut cizici = Cizici::yeni(rs.device.clone(), rs.queue.clone());
        cizici.butce = 360 << 20;
        let c = ctx.clone();
        cizici.uyandirici(Box::new(move || c.request_repaint()));
        let mut r = Raven { rs, cizici, acilis: Some(Acilis::default()), kitaplik: Kitaplik::yeni(ctx), duzenleyici: None, bildirim: None, ikon: baslik::ikon_dokusu(ctx), pencere: pencere_oku(), pencere_yazilacak: None, shot_baslangic: Instant::now(), shot_yapildi: false };
        if let Some(p) = proje {
            r.istek(ctx, Istek::Ac(p));
        }
        r
    }

    fn istek(&mut self, ctx: &egui::Context, istek: Istek) {
        match istek {
            Istek::Ac(yol) => match Duzenleyici::ac(ctx, &yol, &mut self.cizici) {
                Ok(d) => {
                    if let Some(mut eski) = self.duzenleyici.replace(d) {
                        eski.kapat(&self.rs);
                    }
                }
                Err(e) => self.bildirim = Some((format!("{e:#}"), Instant::now(), true)),
            },
            Istek::Kapat => {
                if let Some(mut d) = self.duzenleyici.take() {
                    d.kapat(&self.rs);
                }
                self.cizici.unut();
                self.kitaplik.yenile(ctx);
                ctx.send_viewport_cmd(egui::ViewportCommand::Title("Raven Video Editor".into()));
            }
            Istek::Bildir(m) => self.bildirim = Some((m, Instant::now(), false)),
            Istek::Hata(m) => self.bildirim = Some((m, Instant::now(), true)),
        }
    }

    /// Açılış: şeritlerden kurulan kuzgun, sonunda sağdan sola silinip programı gösterir.
    fn acilis_karesi(&mut self, t: f64, w: u32, h: u32) {
        let Some(a) = &mut self.acilis else { return };
        let (gw, gh) = (940.0 * w as f32 / h as f32, 940.0);
        let u = ((t - 2.0) / 0.8).clamp(0.0, 1.0) as f32;
        let cizimler = [
            // Tüy ve ışığı bütünüyle ekran kartında hesaplanır (gpu/src/tuy.wgsl).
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
        let hedef = a.yuzey.hedef(&self.rs, &mut self.cizici, w, h);
        self.cizici.ciz(&cizimler, [gw, gh], hedef, [0.0, 0.0, 0.0, 1.0]);
    }

    fn acilis_ciz(&mut self, ctx: &egui::Context) {
        let Some(a) = &mut self.acilis else { return };
        // Saat kare kare ilerler: bir kare geç kalırsa animasyon atlamaz, o an bekler.
        let dt = a.onceki.map_or(0.0, |o| o.elapsed().as_secs_f64()).min(1.0 / 40.0);
        let ilk = a.onceki.is_none();
        a.t += dt;
        let tikla = ctx.input(|i| i.pointer.any_pressed() || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. })));
        // Tıklayınca kesilmez, doğrudan açılma anına geçer.
        if tikla && a.t > 0.4 && a.t < ACILIS_PERDE {
            a.t = ACILIS_PERDE;
        }
        let t = a.t;
        if t >= ACILIS_SURESI {
            a.yuzey.birak(&self.rs);
            self.acilis = None;
            ctx.request_repaint();
            return;
        }
        let ekran = ctx.content_rect();
        let ppp = ctx.pixels_per_point();
        let (w, h) = (((ekran.width() * ppp) as u32).clamp(16, 3840), ((ekran.height() * ppp) as u32).clamp(16, 2160));
        if ilk {
            // Gölgelendirici ve yazı tipi ilk karede hazırlanır; ortada takılma olmasın.
            self.acilis_karesi(2.4, w, h);
        }
        self.acilis_karesi(t, w, h);
        let Some(a) = &mut self.acilis else { return };
        a.onceki = Some(Instant::now());
        if let Some(id) = a.yuzey.kimlik {
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("acilis")));
            fermuar(&p, id, ekran, t);
        }
        ctx.request_repaint();
    }

    fn bildirim_ciz(&mut self, ctx: &egui::Context) {
        let Some((m, bas, hata)) = &self.bildirim else { return };
        let yas = bas.elapsed().as_secs_f32();
        let sure = if *hata { 9.0 } else { 4.0 };
        if yas > sure {
            self.bildirim = None;
            return;
        }
        // Aşağıdan kayarak girer, sonunda kayarak çıkar.
        let gir = (yas / 0.25).min(1.0).min((sure - yas) / 0.3);
        let yumusak = 1.0 - (1.0 - gir) * (1.0 - gir);
        let ekran = ctx.content_rect();
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("bildirim")));
        let yazi = p.layout(m.clone(), tema::font(13.5), tema::YAZI, 520.0);
        let boy = yazi.size() + Vec2::new(34.0, 22.0);
        let sol_ust = pos2(ekran.center().x - boy.x / 2.0, ekran.bottom() - (boy.y + 24.0) * yumusak);
        let r = Rect::from_min_size(sol_ust, boy);
        p.rect_filled(r, CornerRadius::same(9), tema::KART2);
        p.rect_filled(Rect::from_min_size(r.min, Vec2::new(4.0, r.height())), CornerRadius::same(2), if *hata { tema::HATA } else { tema::CAM });
        p.galley(r.min + Vec2::new(18.0, 11.0), yazi, tema::YAZI);
        ctx.request_repaint();
    }
}

impl Raven {
    fn pencereyi_hatirla(&mut self, ctx: &egui::Context) {
        if SESSIZ.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let (dis, ic, buyuk, kucuk, kapaniyor) = ctx.input(|i| {
            let v = i.viewport();
            (v.outer_rect, v.inner_rect, v.maximized.unwrap_or(false), v.minimized.unwrap_or(false), v.close_requested())
        });
        if !kucuk {
            let mut h = self.pencere.unwrap_or(PencereHali { x: 80.0, y: 60.0, en: 1600.0, boy: 940.0, buyuk, ekran: None });
            h.buyuk = buyuk;
            if buyuk && let Some(dis) = dis {
                h.ekran = Some([dis.min.x, dis.min.y]);
            }
            // Tam ekranken normal hâlin yeri ve boyu korunur.
            if !buyuk && let (Some(dis), Some(ic)) = (dis, ic) {
                (h.x, h.y, h.en, h.boy) = (dis.min.x, dis.min.y, ic.width(), ic.height());
            }
            if self.pencere != Some(h) {
                self.pencere = Some(h);
                self.pencere_yazilacak.get_or_insert_with(Instant::now);
            }
        }
        if let Some(ne_zaman) = self.pencere_yazilacak {
            if kapaniyor || ne_zaman.elapsed().as_millis() > 400 {
                if let Ok(m) = serde_json::to_string(&self.pencere) {
                    let _ = std::fs::write(pencere_dosyasi(), m);
                }
                self.pencere_yazilacak = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(450));
            }
        }
    }

    /// `raven git` başka bir projeyi gösteriyorsa pencere o projeyi açar.
    fn istenen_projeyi_ac(&mut self, ctx: &egui::Context) {
        if SESSIZ.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let Some(g) = raven_model::oturum::git_bak() else { return };
        let istenen = std::path::absolute(&g.proje).unwrap_or(g.proje);
        if self.duzenleyici.as_ref().is_none_or(|d| d.c.yol != istenen) && istenen.exists() {
            self.istek(ctx, Istek::Ac(istenen.clone()));
            // Açılamadıysa her karede yeniden denenmesin.
            if self.duzenleyici.as_ref().is_none_or(|d| d.c.yol != istenen) {
                let _ = raven_model::oturum::git_al();
            }
        }
    }

    fn kare(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.pencereyi_hatirla(&ctx);
        // Açılış oynarken program çizilmez: animasyon akıcı kalsın.
        if self.acilis.as_ref().is_some_and(|a| a.t < ACILIS_HAZIR) {
            self.acilis_ciz(&ctx);
            return;
        }
        self.istenen_projeyi_ac(&ctx);
        let mut ust = Vec::new();
        baslik::ciz(ui, self.ikon.as_ref(), self.duzenleyici.as_mut(), &mut ust);
        for i in ust {
            self.istek(&ctx, i);
        }
        let istekler = match &mut self.duzenleyici {
            Some(d) => d.ciz(ui, &self.rs, &mut self.cizici),
            None => {
                self.kitaplik.beklet = self.acilis.is_some();
                self.kitaplik.ciz(ui, &self.rs, &mut self.cizici)
            }
        };
        for i in istekler {
            self.istek(&ctx, i);
        }
        let birakilan = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect::<Vec<_>>());
        if !birakilan.is_empty() {
            if let Some(d) = &mut self.duzenleyici {
                for yol in birakilan {
                    d.dosya_birak(&yol);
                }
            } else if let Some(yol) = birakilan.into_iter().next() {
                let ad = yol.to_string_lossy().to_lowercase();
                if ad.ends_with(raven_model::UZANTI) {
                    self.istek(&ctx, Istek::Ac(yol));
                } else if ad.ends_with(".mp4") || ad.ends_with(".mov") || ad.ends_with(".mkv") || ad.ends_with(".webm") {
                    match crate::kutuphane::videodan(&yol) {
                        Ok(p) => self.istek(&ctx, Istek::Ac(p)),
                        Err(e) => self.istek(&ctx, Istek::Hata(format!("{e:#}"))),
                    }
                }
            }
        }
        self.bildirim_ciz(&ctx);
        self.acilis_ciz(&ctx);
        baslik::kenardan_boyutla(&ctx);
    }
}

impl eframe::App for Raven {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.kare(ui);
        if std::env::var_os("RAVEN_SHOT").is_some() && !self.shot_yapildi
            && self.duzenleyici.is_some() && self.acilis.is_none()
            && self.shot_baslangic.elapsed() < std::time::Duration::from_secs(6)
        {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        if !self.shot_yapildi && self.duzenleyici.is_some() && self.acilis.is_none()
            && self.shot_baslangic.elapsed() >= std::time::Duration::from_secs(6)
            && let Some(path) = std::env::var_os("RAVEN_SHOT")
        {
            self.shot_yapildi = true;
            let path = PathBuf::from(path);
            let ctx = ui.ctx().clone();
            ctx.clone().request_screenshot(move |image| {
                let size = image.resolution();
                let mut rgba = Vec::with_capacity(size[0] * size[1] * 4);
                for pixel in image.pixels() { rgba.extend_from_slice(&pixel.to_srgba_unmultiplied()); }
                let Some(bitmap) = image::RgbaImage::from_raw(size[0] as u32, size[1] as u32, rgba) else { return };
                let _ = bitmap.save(path);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            });
        }
    }

    fn on_exit(&mut self) {
        if let Some(d) = &mut self.duzenleyici {
            d.kaydet_simdi();
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [10.0 / 255.0, 11.0 / 255.0, 18.0 / 255.0, 1.0]
    }
}

fn ikon() -> egui::IconData {
    egui::IconData::default()
}

pub fn calistir(proje: Option<PathBuf>) -> anyhow::Result<()> {
    let mut kurulum = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    kurulum.device_descriptor = std::sync::Arc::new(|_| aygit_tanimi());
    // Windows'un kendi başlık çubuğu yok: başlık programın parçası (baslik.rs).
    let mut pencere = egui::ViewportBuilder::default().with_title("Raven Video Editor").with_min_inner_size([1100.0, 700.0]).with_decorations(false).with_icon(ikon());
    // Screenshot mode renders a normal editor window outside the desktop and never takes focus.
    let offscreen = std::env::var("RAVEN_WINDOW").is_ok_and(|v| v.eq_ignore_ascii_case("offscreen"));
    if offscreen {
        pencere = pencere.with_inner_size([1920.0, 1080.0]).with_position([-10000.0, -10000.0]).with_maximized(false).with_active(false);
    } else { pencere = match pencere_oku() {
        Some(h) => {
            pencere = pencere.with_inner_size([h.en.max(1100.0), h.boy.max(700.0)]).with_maximized(h.buyuk);
            // Ekran sökülmüşse pencere görünmeyen yere açılmasın.
            let [x, y] = match h.ekran.filter(|_| h.buyuk) {
                // Önce o ekrana konur, sonra büyür.
                Some([ex, ey]) => [ex + 120.0, ey + 80.0],
                None => [h.x, h.y],
            };
            if (-4000.0..8000.0).contains(&x) && (-50.0..4000.0).contains(&y) {
                pencere = pencere.with_position([x, y]);
            }
            pencere
        }
        None => pencere.with_inner_size([1600.0, 940.0]).with_maximized(true),
    }; }
    let mut secenekler = eframe::NativeOptions { viewport: pencere, ..Default::default() };
    secenekler.wgpu_options.wgpu_setup = eframe::egui_wgpu::WgpuSetup::CreateNew(kurulum);
    eframe::run_native(
        "Raven Video Editor",
        secenekler,
        Box::new(move |cc| {
            let rs = cc.wgpu_render_state.clone().ok_or("ekran kartı açılamadı")?;
            Ok(Box::new(Raven::kur(&cc.egui_ctx, rs, proje)) as Box<dyn eframe::App>)
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
