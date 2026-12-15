//! Çizelge: üstte bütün videonun haritası (bölümler), altında büyük sahne kutuları (küçük resimle) ve ses
//! izleri. Uzun videoda varsayılan yakınlık sahneler okunacak kadardır; yalnız görünen kısım çizilir.

use super::duzenleyici::Duzenleyici;
use super::tema::{self, simge};
use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2};
use eframe::egui_wgpu::RenderState;
use raven_gpu::{Cizici, Hedef};
use raven_yardimci::Onem;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const ETIKET: f32 = 132.0;
const HARITA: f32 = 20.0;
const CETVEL: f32 = 22.0;
const SAHNE: f32 = 66.0;
const SES: f32 = 36.0;
const DALGA_HIZI: u32 = 20;
const RESIM_BOY: f32 = 54.0;

type Dalgalar = Arc<Mutex<HashMap<PathBuf, Option<Arc<Vec<f32>>>>>>;

#[derive(Clone, Copy)]
enum Tutulan {
    Harita,
    Oynatma,
    SahneSonu(usize),
    SesKlibi { iz: usize, klip: usize, fark: f64 },
}

#[derive(Default)]
pub struct Cizelge {
    /// Saniyede piksel; 0 ise otomatik.
    olcek: f32,
    bas: f64,
    ortala: bool,
    tutulan: Option<Tutulan>,
    dalgalar: Dalgalar,
    kuyruk: Option<std::sync::mpsc::Sender<PathBuf>>,
    istenen: Option<f64>,
    resimler: HashMap<String, egui::TextureHandle>,
    resim_hedefi: Option<Hedef>,
}

impl Cizelge {
    /// `t` görünsün (yapay zekâ ekranı bir yere götürünce).
    pub fn gorunur_yap(&mut self, t: f64) {
        self.istenen = Some(t);
    }

    /// Dalga biçimi tek bir arka iş parçacığında sırayla hesaplanır.
    fn dalga(&mut self, ctx: &egui::Context, yol: PathBuf) -> Option<Arc<Vec<f32>>> {
        let mut kayit = self.dalgalar.lock().ok()?;
        if let Some(d) = kayit.get(&yol) {
            return d.clone();
        }
        kayit.insert(yol.clone(), None);
        drop(kayit);
        let gonder = self.kuyruk.get_or_insert_with(|| {
            let (tx, rx) = std::sync::mpsc::channel::<PathBuf>();
            let (hedef, c) = (self.dalgalar.clone(), ctx.clone());
            std::thread::spawn(move || {
                for yol in rx {
                    if let Ok(v) = raven_ses::dalga(&yol, DALGA_HIZI)
                        && let Ok(mut k) = hedef.lock()
                    {
                        k.insert(yol, Some(Arc::new(v)));
                        c.request_repaint();
                    }
                }
            });
            tx
        });
        let _ = gonder.send(yol);
        None
    }
}

/// "3. bölüm, komp" -> (Some("3"), "komp").
fn ad_ayir(ad: &str) -> (Option<&str>, &str) {
    match ad.split_once(". bölüm, ") {
        Some((b, a)) if b.len() <= 3 => (Some(b), a),
        _ => (None, ad),
    }
}

fn ses_klibi_menusu(ui: &mut Ui, d: &mut Duzenleyici, secili: Option<(usize, usize)>) {
    let Some((iz, k)) = secili.filter(|(iz, k)| d.c.proje.ses.get(*iz).is_some_and(|i| *k < i.klipler.len())) else {
        ui.label("Right-click an audio clip for level and fades.");
        return;
    };
    let mut degisen = d.c.proje.ses[iz].klipler[k].clone();
    ui.label(egui::RichText::new(&degisen.kaynak).color(tema::SONUK));
    ui.add(egui::Slider::new(&mut degisen.seviye, 0.0..=2.0).text(super::english_label("seviye")));
    ui.add(egui::Slider::new(&mut degisen.giris, 0.0..=10.0).text(super::english_label("giriş (sn)")));
    ui.add(egui::Slider::new(&mut degisen.cikis, 0.0..=10.0).text(super::english_label("çıkış (sn)")));
    ui.checkbox(&mut degisen.dongu, "loop");
    let sil = ui.button("Delete clip").clicked();
    let eski = &d.c.proje.ses[iz].klipler[k];
    let farkli = degisen.seviye != eski.seviye || degisen.giris != eski.giris || degisen.cikis != eski.cikis || degisen.dongu != eski.dongu;
    if sil || farkli {
        d.degisecek();
        if sil {
            d.c.proje.ses[iz].klipler.remove(k);
            ui.close();
        } else {
            d.c.proje.ses[iz].klipler[k] = degisen;
        }
        d.ses_degisti();
    }
}

/// Bir sahnenin küçük resmini (hazırsa) çizer. Kare başına en çok bir tane, hiç beklemeden.
fn kucuk_resim(d: &mut Duzenleyici, ctx: &egui::Context, cizici: &mut Cizici, i: usize) {
    let (id, t) = {
        let s = &d.c.proje.sahneler[i];
        (s.id.clone(), s.bas + s.gecis.max(0.5).min(s.sure * 0.5))
    };
    let kare = raven_model::degerlendir(&d.c.proje, t, &mut d.betikler);
    let mut adlar = Vec::new();
    for c in &kare.cizimler {
        c.kaynaklar(&mut adlar);
    }
    if !cizici.hazir_mi(&kare.cizimler) {
        cizici.onceden(adlar);
        ctx.request_repaint_after(std::time::Duration::from_millis(150));
        return;
    }
    let (pw, ph) = (d.c.proje.genislik as f32, d.c.proje.yukseklik as f32);
    let h = 90u32;
    let w = ((h as f32 * pw / ph) as u32).max(2) & !1;
    if d.cizelge.resim_hedefi.as_ref().is_none_or(|x| x.w != w || x.h != h) {
        d.cizelge.resim_hedefi = Some(cizici.hedef(w, h));
    }
    let Some(hedef) = &d.cizelge.resim_hedefi else { return };
    let arka = raven_model::renk(if d.c.proje.arka.is_empty() { "#000000" } else { &d.c.proje.arka });
    cizici.ciz(&kare.cizimler, [pw, ph], hedef, arka);
    if let Ok(mut rgba) = cizici.oku(hedef) {
        rgba.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        let resim = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
        let doku = ctx.load_texture(format!("sahne-{id}"), resim, egui::TextureOptions::LINEAR);
        d.cizelge.resimler.insert(id, doku);
        ctx.request_repaint();
    }
}

pub fn ciz(d: &mut Duzenleyici, ui: &mut Ui, _rs: &RenderState, cizici: &mut Cizici) {
    let alan = ui.available_rect_before_wrap();
    let yanit = ui.allocate_rect(alan, Sense::click_and_drag());
    let sure = d.sure().max(0.1);
    let genislik = (alan.width() - ETIKET - 12.0).max(100.0);
    let sigdir = genislik / sure as f32;
    let sol = alan.left() + ETIKET;
    // Otomatik yakınlık: ortalama sahne kutusu en az 170 piksel olsun.
    let n = d.c.proje.sahneler.len().max(1) as f64;
    let otomatik = sigdir.max((170.0 / (sure / n).max(0.5)) as f32).min(120.0_f32.max(sigdir));
    let mut olcek = if d.cizelge.olcek <= 0.0 { otomatik } else { d.cizelge.olcek };

    // Sol üstte yakınlık düğmeleri.
    let mut carpan = 1.0;
    let mut sigdir_iste = false;
    ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_size(alan.min + Vec2::new(8.0, 2.0), Vec2::new(ETIKET - 12.0, HARITA + CETVEL - 4.0))), |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            if ui.button(" − ").on_hover_text("Zoom out (Ctrl + wheel)").clicked() {
                carpan = 0.6;
            }
            if ui.button(" + ").on_hover_text("Zoom in").clicked() {
                carpan = 1.6;
            }
            sigdir_iste = ui.button("Fit").on_hover_text("Show full timeline").clicked();
        });
    });
    let ortadaki = d.cizelge.bas + (genislik / olcek / 2.0) as f64;
    if carpan != 1.0 {
        let merkez = if d.t >= d.cizelge.bas && d.t <= d.cizelge.bas + (genislik / olcek) as f64 { d.t } else { ortadaki };
        let x = (merkez - d.cizelge.bas) as f32 * olcek;
        olcek = (olcek * carpan).clamp(sigdir, 400.0);
        d.cizelge.bas = merkez - (x / olcek) as f64;
        d.cizelge.olcek = olcek;
    }
    if sigdir_iste {
        olcek = sigdir;
        d.cizelge.olcek = sigdir;
    }
    // Ctrl + tekerlek yakınlaştırır, tekerlek kaydırır.
    if yanit.hovered() {
        let (yaklas, kaydir, fare) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta(), i.pointer.hover_pos()));
        if (yaklas - 1.0).abs() > 1e-3 {
            let x = fare.map_or(sol, |p| p.x).max(sol);
            let t = d.cizelge.bas + ((x - sol) / olcek) as f64;
            olcek = (olcek * yaklas).clamp(sigdir, 400.0);
            d.cizelge.bas = t - ((x - sol) / olcek) as f64;
            d.cizelge.olcek = olcek;
        }
        let k = kaydir.x + kaydir.y;
        if k.abs() > 0.5 {
            d.cizelge.bas -= (k / olcek) as f64;
        }
    }
    let gorunen = (genislik / olcek) as f64;
    if let Some(t) = d.cizelge.istenen.take()
        && (t < d.cizelge.bas || t > d.cizelge.bas + gorunen)
    {
        d.cizelge.bas = t - gorunen * 0.4;
    }
    if std::mem::take(&mut d.cizelge.ortala) {
        d.cizelge.bas = d.t - gorunen * 0.5;
    }
    if d.oynuyor && (d.t > d.cizelge.bas + gorunen * 0.96 || d.t < d.cizelge.bas) {
        d.cizelge.bas = d.t - gorunen * 0.1;
    }
    d.cizelge.bas = d.cizelge.bas.clamp(0.0, (sure - gorunen).max(0.0));
    let bas = d.cizelge.bas;
    let x_ = |t: f64| sol + ((t - bas) as f32) * olcek;
    let t_ = |x: f32| bas + ((x - sol) / olcek) as f64;

    let p = ui.painter().with_clip_rect(alan);
    let icerik = Rect::from_min_max(pos2(sol, alan.top()), pos2(alan.right(), alan.bottom()));
    let pc = ui.painter().with_clip_rect(icerik);
    let fare = ui.input(|i| i.pointer.hover_pos());

    // ── harita: bütün video ──
    let harita = Rect::from_min_size(pos2(sol, alan.top() + 3.0), Vec2::new(genislik, HARITA - 4.0));
    let hx = |t: f64| harita.left() + (t / sure) as f32 * harita.width();
    p.rect_filled(harita, CornerRadius::same(4), tema::KART);
    let mut bolumler: Vec<(Option<&str>, f64, f64)> = Vec::new();
    for s in &d.c.proje.sahneler {
        let b = ad_ayir(&s.ad).0;
        match bolumler.last_mut() {
            Some(x) if b.is_some() && x.0 == b => x.2 = s.bas + s.sure,
            _ => bolumler.push((b, s.bas, s.bas + s.sure)),
        }
    }
    for (i, (b, a, z)) in bolumler.iter().enumerate() {
        let r = Rect::from_x_y_ranges(hx(*a) + 0.5..=hx(*z) - 0.5, harita.y_range());
        if r.width() <= 0.5 {
            continue;
        }
        p.rect_filled(r, CornerRadius::same(3), if i % 2 == 0 { Color32::from_rgb(46, 40, 90) } else { Color32::from_rgb(28, 66, 70) });
        if let Some(b) = b
            && r.width() > 16.0
        {
            p.text(r.center(), Align2::CENTER_CENTER, b, tema::font(10.5), tema::YAZI);
        }
    }
    let pencere = Rect::from_x_y_ranges(hx(bas)..=hx(bas + gorunen).max(hx(bas) + 4.0), harita.y_range());
    p.rect_stroke(pencere.expand(1.5), CornerRadius::same(4), Stroke::new(1.5, tema::YAZI), egui::StrokeKind::Inside);
    p.line_segment([pos2(hx(d.t), harita.top() - 2.0), pos2(hx(d.t), harita.bottom() + 2.0)], Stroke::new(2.0, tema::KEHRIBAR));

    // ── cetvel ──
    let cy = alan.top() + HARITA;
    p.rect_filled(Rect::from_min_size(pos2(sol, cy), Vec2::new(alan.right() - sol, CETVEL)), CornerRadius::ZERO, tema::KART);
    let adim = [0.1, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1200.0].into_iter().find(|a| *a as f32 * olcek >= 80.0).unwrap_or(1800.0);
    let mut t = (bas / adim).floor() * adim;
    while t <= bas + gorunen + adim {
        let x = x_(t);
        pc.line_segment([pos2(x, cy + CETVEL - 7.0), pos2(x, cy + CETVEL)], Stroke::new(1.0, tema::SONUK));
        pc.line_segment([pos2(x, cy + CETVEL), pos2(x, alan.bottom())], Stroke::new(1.0, Color32::from_rgb(24, 27, 40)));
        let yazi = if adim < 1.0 { format!("{t:.1}") } else { tema::sure_yazi(t) };
        pc.text(pos2(x + 5.0, cy + 3.0), Align2::LEFT_TOP, yazi, tema::font(11.0), tema::SONUK);
        t += adim;
    }
    if let Some([a, b]) = d.aralik {
        pc.rect_filled(Rect::from_x_y_ranges(x_(a)..=x_(b), cy + CETVEL - 5.0..=cy + CETVEL), CornerRadius::same(2), tema::CAM);
    }

    // ── sahneler ──
    let sahne_y = cy + CETVEL + 5.0;
    p.text(pos2(alan.left() + 12.0, sahne_y + SAHNE / 2.0), Align2::LEFT_CENTER, "Scenes", tema::kalin(12.5), tema::SONUK);
    let mut kenar = None;
    let mut resimsiz = None;
    let oran = d.c.proje.genislik as f32 / d.c.proje.yukseklik.max(1) as f32;
    let resim_en = (RESIM_BOY * oran).min(110.0);
    for (i, s) in d.c.proje.sahneler.iter().enumerate() {
        let (x0, x1) = (x_(s.bas), x_(s.bas + s.sure));
        if x1 < sol || x0 > alan.right() {
            continue;
        }
        let r = Rect::from_x_y_ranges(x0 + 1.0..=(x1 - 1.0).max(x0 + 2.0), sahne_y..=sahne_y + SAHNE);
        let secili = i == d.secili_sahne;
        pc.rect_filled(r, CornerRadius::same(7), if secili { Color32::from_rgb(58, 50, 116) } else { tema::KART2 });
        let ic = pc.with_clip_rect(r.intersect(icerik));
        let mut yazi_x = r.left() + 9.0;
        if r.width() >= resim_en + 76.0 {
            let rr = Rect::from_min_size(r.min + Vec2::new(6.0, 6.0), Vec2::new(resim_en, RESIM_BOY));
            match d.cizelge.resimler.get(&s.id) {
                Some(t) => {
                    ic.image(t.id(), rr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                None => {
                    ic.rect_filled(rr, CornerRadius::same(4), tema::ZEMIN);
                    resimsiz = resimsiz.or(Some(i));
                }
            }
            yazi_x = rr.right() + 9.0;
        }
        if r.width() > 34.0 {
            let ad = ad_ayir(&s.ad).1.replace('_', " ");
            ic.text(pos2(yazi_x, r.top() + 14.0), Align2::LEFT_TOP, ad, tema::kalin(13.5), tema::YAZI);
            ic.text(pos2(yazi_x, r.top() + 37.0), Align2::LEFT_TOP, format!("{} · {:.0} sn", tema::sure_yazi(s.bas), s.sure), tema::font(11.5), tema::SONUK);
        }
        if secili {
            pc.rect_stroke(r, CornerRadius::same(7), Stroke::new(2.0, tema::MOR), egui::StrokeKind::Inside);
        }
        if let Some(f) = fare
            && (f.x - x1).abs() < 5.0
            && f.y > r.top()
            && f.y < r.bottom()
        {
            kenar = Some(i);
        }
    }

    // ── ses izleri ──
    let mut y = sahne_y + SAHNE + 6.0;
    let mut klip_altinda = None;
    let dizin = d.c.dizin.clone();
    for iz in 0..d.c.proje.ses.len() {
        let (ad, sessiz, n) = {
            let i = &d.c.proje.ses[iz];
            (i.ad.clone(), i.sessiz, i.klipler.len())
        };
        let dugme = Rect::from_min_size(pos2(alan.left() + 8.0, y + 4.0), Vec2::splat(24.0));
        let b = ui.interact(dugme, ui.scope_id().with(("sessiz", iz)), Sense::click()).on_hover_text("İzi sustur");
        p.text(dugme.center(), Align2::CENTER_CENTER, if sessiz { simge::SESSIZ } else { simge::SES }, tema::simge_font(13.0), if sessiz { tema::HATA } else { tema::SONUK });
        p.text(pos2(dugme.right() + 8.0, y + SES / 2.0 - 2.0), Align2::LEFT_CENTER, ad, tema::font(12.5), tema::YAZI);
        if b.clicked() {
            d.degisecek();
            d.c.proje.ses[iz].sessiz = !sessiz;
            d.ses_degisti();
        }
        for k in 0..n {
            let klip = d.c.proje.ses[iz].klipler[k].clone();
            let (x0, x1) = (x_(klip.bas), x_(klip.bas + klip.sure));
            if x1 < sol || x0 > alan.right() {
                continue;
            }
            let r = Rect::from_x_y_ranges(x0 + 1.0..=(x1 - 1.0).max(x0 + 2.0), y..=y + SES - 5.0);
            let renk = if sessiz { Color32::from_rgb(36, 36, 44) } else { Color32::from_rgb(30, 40, 66) };
            pc.rect_filled(r, CornerRadius::same(5), renk);
            match d.c.proje.bul(&dizin, &klip.kaynak) {
                Some(yol) => {
                    if let Some(v) = d.cizelge.dalga(ui.ctx(), yol)
                        && !v.is_empty()
                    {
                        let mut x = r.left().max(sol);
                        let orta = r.center().y;
                        while x < r.right().min(alan.right()) {
                            let mut i = ((t_(x) - klip.bas + klip.ofset).max(0.0) * DALGA_HIZI as f64) as usize;
                            if klip.dongu {
                                i %= v.len();
                            }
                            let a = v.get(i).copied().unwrap_or(0.0).min(1.0) * (r.height() / 2.0 - 2.0) * (klip.seviye * 0.9 + 0.1).min(1.2);
                            pc.line_segment([pos2(x, orta - a - 0.5), pos2(x, orta + a + 0.5)], Stroke::new(1.5, Color32::from_rgb(92, 150, 190)));
                            x += 3.0;
                        }
                    }
                }
                None => {
                    pc.text(r.center(), Align2::CENTER_CENTER, "dosya yok", tema::font(11.0), tema::HATA);
                }
            }
            if r.width() > 150.0 {
                let ad = klip.kaynak.rsplit('/').next().unwrap_or(&klip.kaynak);
                let yazi = pc.layout_no_wrap(ad.to_string(), tema::font(11.0), tema::YAZI);
                let arka = Rect::from_min_size(pos2(r.left().max(sol) + 4.0, r.top() + 3.0), yazi.size() + Vec2::new(8.0, 2.0));
                let kirp = pc.with_clip_rect(r.intersect(icerik));
                kirp.rect_filled(arka, CornerRadius::same(3), Color32::from_black_alpha(150));
                kirp.galley(arka.min + Vec2::new(4.0, 1.0), yazi, tema::YAZI);
            }
            if fare.is_some_and(|f| r.contains(f) && f.x > sol) {
                klip_altinda = Some((iz, k));
            }
        }
        y += SES;
    }

    // Not ve sorun işaretleri cetvelde.
    for n in d.yan.notlar.iter().filter(|n| !n.cozuldu) {
        pc.circle_filled(pos2(x_(n.t), cy + CETVEL - 4.0), 4.5, tema::KEHRIBAR);
    }
    for s in &d.yan.sorunlar {
        let renk = match s.onem {
            Onem::Hata => tema::HATA,
            Onem::Uyari => tema::UYARI,
            Onem::Bilgi => continue,
        };
        let x = x_(s.t);
        pc.add(Shape::convex_polygon(vec![pos2(x - 5.0, sahne_y - 4.0), pos2(x + 5.0, sahne_y - 4.0), pos2(x, sahne_y + 4.0)], renk, Stroke::NONE));
    }

    // Oynatma çizgisi.
    let x = x_(d.t);
    pc.line_segment([pos2(x, cy), pos2(x, alan.bottom())], Stroke::new(2.0, tema::KEHRIBAR));
    pc.add(Shape::convex_polygon(vec![pos2(x - 7.0, cy), pos2(x + 7.0, cy), pos2(x + 7.0, cy + 8.0), pos2(x, cy + 15.0), pos2(x - 7.0, cy + 8.0)], tema::KEHRIBAR, Stroke::NONE));

    // ── etkileşim ──
    if kenar.is_some() || matches!(d.cizelge.tutulan, Some(Tutulan::SahneSonu(_))) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    let basildi = yanit.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed());
    if basildi
        && let Some(f) = yanit.interact_pointer_pos()
        && f.x >= sol - 6.0
    {
        d.cizelge.tutulan = Some(if harita.expand(3.0).contains(f) {
            Tutulan::Harita
        } else if let Some(i) = kenar {
            Tutulan::SahneSonu(i)
        } else if let Some((iz, klip)) = klip_altinda {
            Tutulan::SesKlibi { iz, klip, fark: t_(f.x) - d.c.proje.ses[iz].klipler[klip].bas }
        } else {
            Tutulan::Oynatma
        });
    }
    if let Some(tutulan) = d.cizelge.tutulan
        && let Some(f) = ui.input(|i| i.pointer.interact_pos())
    {
        let t = t_(f.x).max(0.0);
        let suruklendi = ui.input(|i| i.pointer.is_decidedly_dragging());
        match tutulan {
            Tutulan::Harita => {
                d.git(((f.x - harita.left()) / harita.width()).clamp(0.0, 1.0) as f64 * sure);
                d.cizelge.ortala = true;
            }
            Tutulan::Oynatma => d.git(t),
            Tutulan::SahneSonu(i) if suruklendi => {
                let eski = d.c.proje.sahneler.get(i).map(|s| (s.bas, s.sure));
                if let Some((s_bas, s_sure)) = eski {
                    let yeni = (((t - s_bas) * 10.0).round() / 10.0).max(0.2);
                    let fark = yeni - s_sure;
                    if fark.abs() > 1e-6 {
                        d.degisecek();
                        d.c.proje.sahneler[i].sure = yeni;
                        // Sonraki sahneler birlikte kayar (Alt basılıysa yerinde kalır).
                        if !ui.input(|i| i.modifiers.alt) {
                            for s in d.c.proje.sahneler.iter_mut().skip(i + 1) {
                                s.bas += fark;
                            }
                        }
                    }
                }
            }
            Tutulan::SesKlibi { iz, klip, fark } if suruklendi => {
                let yeni = (((t - fark).max(0.0)) * 20.0).round() / 20.0;
                if d.c.proje.ses.get(iz).and_then(|i| i.klipler.get(klip)).is_some_and(|k| (k.bas - yeni).abs() > 1e-6) {
                    d.degisecek();
                    d.c.proje.ses[iz].klipler[klip].bas = yeni;
                }
            }
            _ => {}
        }
    }
    if !ui.input(|i| i.pointer.primary_down()) && matches!(d.cizelge.tutulan.take(), Some(Tutulan::SesKlibi { .. })) {
        d.ses_degisti();
    }
    if yanit.clicked()
        && klip_altinda.is_some()
        && let Some(f) = yanit.interact_pointer_pos()
    {
        d.git(t_(f.x));
    }
    if let Some(secim) = yanit.secondary_clicked().then_some(klip_altinda).flatten() {
        ui.data_mut(|v| v.insert_temp(ui.scope_id().with("secili_klip"), secim));
    }
    let secili_klip = ui.data(|v| v.get_temp::<(usize, usize)>(ui.scope_id().with("secili_klip")));
    yanit.context_menu(|ui| ses_klibi_menusu(ui, d, secili_klip));
    // Küçük resimler: yalnız boştayken, kare başına bir tane.
    if let Some(i) = resimsiz
        && !d.oynuyor
        && d.cizelge.tutulan.is_none()
        && d.hazir()
    {
        kucuk_resim(d, ui.ctx(), cizici, i);
    }
}
