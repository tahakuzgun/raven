//! Sekme şeridi, sekme yer tutucuları ve sağdaki yapay zekâ paneli.
//!
//! Yalnız görünen sekme çizilir. Hareketler (sekme göstergesinin kayması, içeriğin belirmesi, panelin
//! açılıp kapanması) kısa sürer; egui'nin `animate_*` işlevleri hareket bitince yeniden çizim istemeyi
//! bırakır, içerik belirmesi de kendi süresi dolunca durur. Boşta ek bir yeniden çizim yoktur.

use egui::{Color32, CornerRadius, FontFamily, FontId, Id, Mesh, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, UiBuilder, pos2, vec2};

use super::tema::{olcu, sure};
use super::{Sekme, ikon, sekme_sec};
use crate::FilmcraftApp;
use std::path::{Path, PathBuf};

/// Temadan alınan, kabuğun kullandığı renkler (bir karede bir kez okunur).
#[derive(Clone, Copy)]
struct Renk {
    zemin: Color32,
    serit: Color32,
    panel: Color32,
    ayirici: Color32,
    kenar: Color32,
    ustune: Color32,
    yazi: Color32,
    sonuk: Color32,
    vurgu: Color32,
    vurgu_yumusak: Color32,
    vurgu_yazi: Color32,
    vurgu_kenar: Color32,
    odak: Color32,
}

impl Renk {
    fn of(ui: &egui::Ui) -> Self {
        let env = craft::ui::runtime::env::Env::of(ui);
        let c = &env.tokens.color;
        let r = craft::ui::style::rgba_color;
        Self {
            zemin: r(c.surface.background),
            serit: r(c.surface.chrome),
            panel: r(c.surface.panel),
            ayirici: r(c.line.divider),
            kenar: r(c.line.border),
            ustune: r(c.state.hover),
            yazi: r(c.text.normal),
            sonuk: r(c.text.muted),
            vurgu: r(c.accent.solid),
            vurgu_yumusak: r(c.accent.soft),
            vurgu_yazi: r(c.accent.text),
            vurgu_kenar: r(c.accent.border),
            odak: r(c.line.focus),
        }
    }
}

/// Temanın yazı boyutları.
fn yazi_boyu(ui: &egui::Ui) -> (f32, f32, f32) {
    let env = craft::ui::runtime::env::Env::of(ui);
    let t = &env.tokens.typography;
    (t.label.size, t.body.size, t.heading.size)
}

fn aile(ctx: &egui::Context, ad: &str) -> FontFamily {
    let istenen = FontFamily::Name(ad.into());
    if ctx.fonts(|f| f.definitions().families.contains_key(&istenen)) { istenen } else { FontFamily::Proportional }
}

fn karis(a: Color32, b: Color32, u: f32) -> Color32 {
    let u = u.clamp(0.0, 1.0);
    let k = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * u).round() as u8;
    Color32::from_rgba_unmultiplied(k(a.r(), b.r()), k(a.g(), b.g()), k(a.b(), b.b()), k(a.a(), b.a()))
}

fn yumusak(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Bir denetimi erişilebilirlik ağacına ve otomasyon kimliğine bağlar (`ui.click {id}` bulur).
pub(super) fn erisim(ui: &egui::Ui, yanit: &egui::Response, kimlik: &str, ad: &str, rol: egui::accesskit::Role, secili: Option<bool>) {
    yanit.widget_info(|| {
        let mut bilgi = egui::WidgetInfo::labeled(egui::Role::Button, true, ad);
        bilgi.selected = secili;
        bilgi
    });
    ui.ctx().accesskit_node_builder(yanit.id, |b| {
        b.set_role(rol);
        b.set_author_id(kimlik.to_owned());
        b.set_label(ad.to_owned());
        if let Some(s) = secili {
            b.set_selected(s);
        }
    });
}

// ------------------------------------------------------------------ gövde

/// Pencere gövdesi. Kabuk kapalıysa yalnız `icerik` (FilmCraft'ın gövdesi) çizilir. Açıksa üstte sekme
/// şeridi, sağda yapay zekâ paneli; ortada Video sekmesinde `icerik`, diğerlerinde yer tutucu.
pub fn govde(app: &mut FilmcraftApp, ui: &mut egui::Ui, icerik: impl FnOnce(&mut FilmcraftApp, &mut egui::Ui)) {
    if !app.raven.acik {
        icerik(app, ui);
        return;
    }
    // Ölçüm: RAVEN_KARE_DOSYA=<yol> verilirse her karenin gövde süresi yazılır; RAVEN_SEKME_DONGU=1 sekmeleri
    // 1,5 sn'de bir sırayla değiştirir (gizli test penceresinde geçiş takılmasını ölçmek için).
    #[cfg(not(target_arch = "wasm32"))]
    let olc = olcum::basla(app, ui.ctx());
    govde_ic(app, ui, icerik);
    #[cfg(not(target_arch = "wasm32"))]
    olcum::bitir(olc, app, ui.ctx());
}

#[cfg(not(target_arch = "wasm32"))]
mod olcum {
    use super::*;
    use std::io::Write as _;
    use std::sync::OnceLock;

    fn dosya() -> Option<&'static std::sync::Mutex<std::fs::File>> {
        static D: OnceLock<Option<std::sync::Mutex<std::fs::File>>> = OnceLock::new();
        D.get_or_init(|| std::env::var("RAVEN_KARE_DOSYA").ok().and_then(|y| std::fs::File::create(y).ok()).map(std::sync::Mutex::new)).as_ref()
    }

    pub(super) fn basla(app: &mut FilmcraftApp, ctx: &egui::Context) -> Option<std::time::Instant> {
        if std::env::var("RAVEN_SEKME_DONGU").is_ok_and(|v| v == "1") {
            let simdi = app.now();
            let n = ((simdi / 1.5) as usize) % Sekme::HEPSI.len();
            let s = Sekme::HEPSI[n];
            if app.raven.sekme != s {
                sekme_sec(app, s, simdi);
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        dosya().map(|_| std::time::Instant::now())
    }

    pub(super) fn bitir(bas: Option<std::time::Instant>, app: &FilmcraftApp, ctx: &egui::Context) {
        if let (Some(b), Some(d)) = (bas, dosya())
            && let Ok(mut f) = d.lock()
        {
            // Üçüncü sütun gövdenin süresi, dördüncüsü bir önceki kareden bu yana geçen süre (çizim dahil).
            static ONCEKI: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
            let arada = ONCEKI.lock().ok().and_then(|mut o| o.replace(b)).map(|o| b.duration_since(o).as_secs_f64() * 1000.0).unwrap_or(0.0);
            let sebep: Vec<String> = ctx.repaint_causes().iter().map(|c| c.to_string()).collect();
            let _ = writeln!(f, "{:.3}\t{}\t{:.2}\t{:.2}\t{}", app.now(), app.raven.sekme.anahtar(), b.elapsed().as_secs_f64() * 1000.0, arada, sebep.join(" | "));
        }
    }
}

/// Görünmeyen sekmelerin durumu silinir (bellek geri verilir); süren işi olan sekme iş bitince silinir.
/// Sekmeye dönülünce durum yeniden kurulur (soğuk açılış). Her karede yalnız birkaç alan okunur.
fn gorunmeyenleri_bosalt(app: &mut FilmcraftApp) {
    let r = &mut app.raven;
    let s = r.sekme;
    if s != Sekme::Ses && r.ses_paneli.as_ref().is_some_and(|d| d.bosaltilabilir()) {
        r.ses_paneli = None;
    }
    if s != Sekme::Indirici && r.indirici_paneli.as_ref().is_some_and(|d| d.bosaltilabilir()) {
        r.indirici_paneli = None;
    }
    if s != Sekme::Gorsel && r.gorsel_paneli.as_ref().is_some_and(|d| d.bosaltilabilir()) {
        r.gorsel_paneli = None;
    }
    if s != Sekme::Disk && r.disk_paneli.as_ref().is_some_and(|d| d.bosaltilabilir()) {
        r.disk_paneli = None;
    }
    // Kitaplığın küçük resimleri ve taraması da bırakılır; dönünce yeniden taranır.
    #[cfg(not(target_arch = "wasm32"))]
    if s != Sekme::Kitaplik {
        r.kitaplik = None;
    }
}

fn govde_ic(app: &mut FilmcraftApp, ui: &mut egui::Ui, icerik: impl FnOnce(&mut FilmcraftApp, &mut egui::Ui)) {
    raven_dil::set_turkish(crate::i18n::code(crate::i18n::lang()) == "tr");
    raven_yazi_tipleri(ui.ctx());
    #[cfg(not(target_arch = "wasm32"))]
    super::hizli_aktar::denetle(app, ui.ctx());
    gorunmeyenleri_bosalt(app);
    // Deneme için: RAVEN_PROJE=<.raven.json> verilirse ilk karede o proje Video sekmesinde açılır.
    #[cfg(not(target_arch = "wasm32"))]
    {
        let id = Id::new("raven.proje_ortam");
        if !ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
            ui.ctx().data_mut(|d| d.insert_temp(id, true));
            if let Ok(yol) = std::env::var("RAVEN_PROJE")
                && let Err(e) = super::kitaplik::projeyi_ac(app, std::path::Path::new(&yol))
            {
                app.status(e);
            }
        }
    }
    // Kısayollar: Alt+1..6 sekme (Ctrl+1..6 düzenleyicide çoklu kameraya ayrılmış), Ctrl+J yardımcı paneli.
    let (sekme_tusu, yardimci_tusu) = ui.ctx().input_mut(|i| {
        let rakamlar = [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5, egui::Key::Num6];
        let s = rakamlar.iter().position(|k| i.consume_key(egui::Modifiers::ALT, *k));
        (s, i.consume_key(egui::Modifiers::COMMAND, egui::Key::J))
    });
    if let Some(n) = sekme_tusu
        && let Some(s) = Sekme::HEPSI.get(n).copied()
    {
        let simdi = app.now();
        sekme_sec(app, s, simdi);
    }
    if yardimci_tusu {
        app.raven.yz_acik = !app.raven.yz_acik;
    }
    let renk = Renk::of(ui);
    let ctx = ui.ctx().clone();
    let tum = ui.max_rect();
    // Sekmeler başlık çubuğunda. İkinci satır yalnız Video sekmesinde: düzenleyicinin kipleri ve menüleri.
    let serit_boy = if app.raven.sekme == Sekme::Video { olcu::SERIT } else { 0.0 };
    let serit = Rect::from_min_size(tum.min, vec2(tum.width(), serit_boy));
    let alt = Rect::from_min_max(pos2(tum.left(), serit.bottom()), tum.max);
    if serit_boy > 0.0 {
        let painter = ui.painter_at(serit);
        painter.rect_filled(serit, 0.0, renk.serit);
        painter.hline(serit.x_range(), serit.bottom() - 0.5, Stroke::new(1.0, renk.ayirici));
        ui.scope_builder(UiBuilder::new().max_rect(serit.shrink2(vec2(8.0, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)).id_salt("raven.editor_serit"), |ui| {
            ui.set_clip_rect(serit.intersect(ui.clip_rect()));
            crate::header::editor_controls(app, ui);
        });
    }

    // Yapay zekâ paneli: genişliği açılıp kapanırken yumuşakça değişir.
    let acik = yumusak(ctx.animate_bool_with_time(Id::unique("raven.yz.acik"), app.raven.yz_acik, sure::YZ_PANEL));
    let tam = olcu::YZ_GENISLIK.min(alt.width() * olcu::YZ_EN_FAZLA_ORAN).max(0.0);
    let genislik_simdi = (tam * acik).round();
    let icerik_r = Rect::from_min_max(alt.min, pos2(alt.right() - genislik_simdi, alt.bottom()));
    if genislik_simdi >= 1.0 {
        yz_panel(app, ui, Rect::from_min_max(pos2(alt.right() - genislik_simdi, alt.top()), alt.max), tam, acik, &renk);
    }

    match app.raven.sekme {
        Sekme::Video => {
            ui.scope_builder(UiBuilder::new().max_rect(icerik_r).id_salt("raven.video"), |ui| {
                ui.set_clip_rect(icerik_r.intersect(ui.clip_rect()));
                icerik(app, ui);
            });
        }
        sekme => sekme_paneli(app, ui, icerik_r, sekme, &renk),
    }

    // Sekme değişimi anında: içerik karartmadan gelir (karartma geçişi takılma gibi hissettiriyordu).
    app.raven.gecis_basi = None;
}

// ------------------------------------------------------------------ başlık çubuğu

/// Başlık çubuğunun başındaki kimlik: küçük kuzgun işareti ve "Raven" adı.
pub fn baslik_isareti(ui: &mut egui::Ui) {
    let renk = Renk::of(ui);
    let (etiket_boyu, _, _) = yazi_boyu(ui);
    let yazi = FontId::new(etiket_boyu + 2.0, aile(ui.ctx(), craft::ui::fonts::SEMIBOLD));
    let galeri = ui.painter().layout_no_wrap("Raven".to_owned(), yazi, renk.yazi);
    let yukseklik = ui.available_height().clamp(20.0, 40.0);
    let isaret = 20.0;
    let (r, yanit) = ui.allocate_exact_size(vec2(6.0 + isaret + 7.0 + galeri.size().x + 10.0, yukseklik), Sense::hover());
    let kutu = Rect::from_center_size(pos2(r.left() + 6.0 + isaret / 2.0, r.center().y), vec2(isaret, isaret));
    ikon::ciz(ui.painter(), kutu, 1.0);
    ui.painter().galley_with_override_text_color(pos2(kutu.right() + 7.0, r.center().y - galeri.size().y / 2.0), galeri, renk.yazi);
    yanit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, "Raven"));
}

// ------------------------------------------------------------------ sekme şeridi

/// Başlık çubuğundaki sekmeler: simge ve ad. Seçili sekmenin zemini bir sekmeden ötekine kayar, simge
/// üzerine gelince hafifçe büyür, seçilince bir kez "zıplar". Hareketler bitince yeniden çizim durur.
pub fn baslik_sekmeleri(app: &mut FilmcraftApp, ui: &mut egui::Ui) {
    let renk = Renk::of(ui);
    let ctx = ui.ctx().clone();
    let (etiket_boyu, _, _) = yazi_boyu(ui);
    let yazi = FontId::new((etiket_boyu + 1.0).max(12.5), aile(&ctx, "medium"));
    let satir = ui.available_height().max(24.0);
    let boy = (satir - 10.0).clamp(24.0, 30.0);
    ui.add_space(6.0);
    let mut secili_r = None;
    let mut tiklanan = None;
    let mut cizilecek = Vec::new();
    for sekme in Sekme::HEPSI {
        let galeri = ui.painter().layout_no_wrap(sekme.etiket().to_owned(), yazi.clone(), renk.yazi);
        let w = 11.0 * 2.0 + olcu::SIMGE + 7.0 + galeri.size().x;
        let (tam, _) = ui.allocate_exact_size(vec2(w, satir), Sense::hover());
        let r = Rect::from_center_size(tam.center(), vec2(w, boy));
        let yanit = ui.interact(r, Id::new("raven.baslik.sekme").with(sekme.anahtar()), Sense::click());
        let secili = app.raven.sekme == sekme;
        erisim(ui, &yanit, &format!("raven.tab.{}", sekme.anahtar()), sekme.etiket(), egui::accesskit::Role::Tab, Some(secili));
        let yanit = yanit.on_hover_text(format!("{}  (Alt+{})", sekme.etiket(), Sekme::HEPSI.iter().position(|s| *s == sekme).unwrap_or(0) + 1));
        if yanit.clicked() {
            tiklanan = Some(sekme);
        }
        if secili {
            secili_r = Some(r);
        }
        let ustune = ctx.animate_bool_with_time(yanit.id.with("h"), yanit.hovered() && !secili, sure::USTUNE);
        let sec = ctx.animate_bool_with_time(yanit.id.with("s"), secili, 0.32);
        cizilecek.push((sekme, r, galeri, secili, ustune, sec, yanit.has_focus()));
        ui.add_space(olcu::SEKME_ARA);
    }
    let painter = ui.painter().clone();
    if let Some(sr) = secili_r {
        let gx = ctx.animate_value_with_time(Id::unique("raven.tab.gosterge.x"), sr.left(), sure::SEKME_KAYMA);
        let gw = ctx.animate_value_with_time(Id::unique("raven.tab.gosterge.w"), sr.width(), sure::SEKME_KAYMA);
        let hap = Rect::from_min_size(pos2(gx, sr.top()), vec2(gw, sr.height()));
        painter.rect_filled(hap, CornerRadius::same(olcu::KOSE), renk.vurgu_yumusak);
        painter.rect_stroke(hap, CornerRadius::same(olcu::KOSE), Stroke::new(1.0, renk.vurgu_kenar.gamma_multiply(0.6)), StrokeKind::Inside);
    }
    for (sekme, r, galeri, secili, ustune, sec, odakta) in cizilecek {
        if ustune > 0.0 {
            painter.rect_filled(r, CornerRadius::same(olcu::KOSE), renk.ustune.gamma_multiply(ustune));
        }
        let yazi_rengi = if secili { renk.yazi } else { karis(renk.sonuk, renk.yazi, ustune) };
        let simge_rengi = if secili { renk.vurgu_yazi } else { yazi_rengi };
        // Seçilirken bir kez büyüyüp yerine oturur (0..1 arası tek tepe), üzerine gelince %12 büyür.
        let zipla = if secili && sec < 1.0 { (sec * std::f32::consts::PI).sin() * 0.28 } else { 0.0 };
        let olcek = 1.0 + ustune * 0.12 + zipla;
        let merkez = pos2(r.left() + 11.0 + olcu::SIMGE / 2.0, r.center().y - ustune * 1.0);
        let simge = Rect::from_center_size(merkez, vec2(olcu::SIMGE, olcu::SIMGE) * olcek);
        let hareket = if ustune > 0.0 || (secili && sec < 1.0) { ustune.max(if secili { 1.0 - sec } else { 0.0 }) } else { 0.0 };
        if hareket > 0.0 {
            sekme_simgesi(&painter, sekme, simge, simge_rengi, hareket, ctx.input(|i| i.time));
            ctx.request_repaint();
        } else {
            glif(&painter, Glif::Sekme(sekme), simge, simge_rengi);
        }
        let gy = r.center().y - galeri.size().y / 2.0;
        painter.galley_with_override_text_color(pos2(r.left() + 11.0 + olcu::SIMGE + 7.0, gy), galeri, yazi_rengi);
        if odakta {
            painter.rect_stroke(r.shrink(1.0), CornerRadius::same(olcu::KOSE), Stroke::new(1.5, renk.odak), StrokeKind::Inside);
        }
    }
    if let Some(s) = tiklanan {
        let simdi = app.now();
        sekme_sec(app, s, simdi);
    }
}

/// Başlık çubuğunun sağındaki "Yardımcı" düğmesi: yapay zekâ panelini açar ve kapatır (Ctrl+J).
pub fn yardimci_dugmesi(app: &mut FilmcraftApp, ui: &mut egui::Ui) {
    let renk = Renk::of(ui);
    let ctx = ui.ctx().clone();
    let (etiket_boyu, _, _) = yazi_boyu(ui);
    let yazi = FontId::new((etiket_boyu + 1.0).max(12.5), aile(&ctx, "medium"));
    let etiket = tl!("Assistant");
    let galeri = ui.painter().layout_no_wrap(etiket.to_owned(), yazi, renk.yazi);
    let satir = ui.available_height().max(24.0);
    let boy = (satir - 12.0).clamp(24.0, 28.0);
    let w = 11.0 * 2.0 + olcu::SIMGE + 7.0 + galeri.size().x;
    let (tam, _) = ui.allocate_exact_size(vec2(w, satir), Sense::hover());
    let r = Rect::from_center_size(tam.center(), vec2(w, boy));
    let yanit = ui.interact(r, Id::new("raven.baslik.yardimci"), Sense::click());
    let ad = if app.raven.yz_acik { tl!("Hide AI assistant") } else { tl!("Show AI assistant") };
    erisim(ui, &yanit, "raven.assistant.toggle", ad, egui::accesskit::Role::Button, Some(app.raven.yz_acik));
    let yanit = yanit.on_hover_text(format!("{ad}  (Ctrl+J)"));
    let acik = app.raven.yz_acik;
    let ustune = ctx.animate_bool_with_time(yanit.id.with("h"), yanit.hovered(), sure::USTUNE);
    let painter = ui.painter();
    let zemin = if acik { karis(renk.vurgu_yumusak, renk.ustune, ustune * 0.4) } else { renk.ustune.gamma_multiply(ustune) };
    painter.rect_filled(r, CornerRadius::same(olcu::KOSE), zemin);
    painter.rect_stroke(r, CornerRadius::same(olcu::KOSE), Stroke::new(1.0, if acik { renk.vurgu_kenar } else { renk.kenar }), StrokeKind::Inside);
    let simge = Rect::from_center_size(pos2(r.left() + 11.0 + olcu::SIMGE / 2.0, r.center().y), vec2(olcu::SIMGE, olcu::SIMGE) * (1.0 + ustune * 0.12));
    if ustune > 0.0 {
        // Üzerine gelince küçük yıldız parlayıp söner, büyüğü hafifçe döner gibi nabız atar.
        let z = ctx.input(|i| i.time) as f32;
        let nabiz = 1.0 + (z * 5.0).sin() * 0.06 * ustune;
        glif(painter, Glif::Kivilcim, Rect::from_center_size(simge.center(), simge.size() * nabiz), karis(renk.sonuk, renk.vurgu_yazi, ustune));
        let parilti = ((z * 3.0).sin() * 0.5 + 0.5) * ustune;
        painter.circle_filled(simge.right_top() + vec2(1.0, -1.0), 1.6 * parilti, renk.vurgu_yazi.gamma_multiply(parilti));
        ctx.request_repaint();
    } else {
        glif(painter, Glif::Kivilcim, simge, if acik { renk.vurgu_yazi } else { renk.sonuk });
    }
    painter.galley_with_override_text_color(
        pos2(r.left() + 11.0 + olcu::SIMGE + 7.0, r.center().y - galeri.size().y / 2.0),
        galeri,
        if acik { renk.yazi } else { karis(renk.sonuk, renk.yazi, ustune) },
    );
    if yanit.has_focus() {
        painter.rect_stroke(r.shrink(1.0), CornerRadius::same(olcu::KOSE), Stroke::new(1.5, renk.odak), StrokeKind::Inside);
    }
    if yanit.clicked() {
        app.raven.yz_acik = !app.raven.yz_acik;
    }
    ui.add_space(4.0);
}

// ------------------------------------------------------------------ araç sekmeleri

/// Başka bir sekmenin paneli. Durum yalnız bu sekme ilk kez görüldüğünde kurulur; görünmeyen sekme
/// hiç çizilmez. Renkler o anki craft tema belirteçlerinden çözülür.
fn sekme_paneli(app: &mut FilmcraftApp, ui: &mut egui::Ui, r: Rect, sekme: Sekme, renk: &Renk) {
    if !raven_yazi_tipleri(ui.ctx()) {
        return;
    }
    ui.scope_builder(UiBuilder::new().max_rect(r).id_salt(("raven.panel", sekme.anahtar())), |ui| {
        ui.set_clip_rect(r.intersect(ui.clip_rect()));
        ui.painter().rect_filled(r, 0.0, renk.panel);
        match sekme {
            Sekme::Video => {}
            #[cfg(not(target_arch = "wasm32"))]
            Sekme::Kitaplik => super::kitaplik::ciz(app, ui, r, renk.zemin, renk.panel),
            #[cfg(target_arch = "wasm32")]
            Sekme::Kitaplik => {}
            Sekme::Ses => {
                let durum = app.raven.ses_paneli.get_or_insert_with(raven_sesed::panel::SesDurumu::yeni);
                raven_sesed::panel::panel(ui, durum);
            }
            Sekme::Indirici => {
                let durum = app.raven.indirici_paneli.get_or_insert_with(raven_indirici::panel::IndiriciDurumu::yeni);
                raven_indirici::panel::panel(ui, durum);
            }
            Sekme::Gorsel => {
                let durum = app.raven.gorsel_paneli.get_or_insert_with(raven_gorsel::panel::GorselDurumu::yeni);
                raven_gorsel::panel::panel(ui, durum);
            }
            Sekme::Disk => {
                let durum = app.raven.disk_paneli.get_or_insert_with(raven_disk::panel::DiskDurumu::yeni);
                raven_disk::panel::panel(ui, durum);
            }
            // Altyazı sekmesi gösterilmiyor.
            Sekme::Altyazi => {}
        }
        crate::automation::access_region(ui, &format!("raven.panel.{}", sekme.anahtar()), r, sekme.etiket());
    });
}

// ------------------------------------------------------------------ yapay zekâ paneli

/// Sağdaki panel. `r` şu anki (açılırken daralan) alanı, `tam` panelin tam genişliği: içerik tam genişlikte
/// dizilir ve panel kenardan kayarak girer.
fn yz_panel(app: &mut FilmcraftApp, ui: &mut egui::Ui, r: Rect, tam: f32, _acik: f32, renk: &Renk) {
    let painter = ui.painter_at(r);
    let ic = Rect::from_min_size(r.min, vec2(tam, r.height()));
    painter.rect_filled(r, 0.0, renk.panel);
    // Panelin solunda ince bir ayırıcı ve hafif bir gölge.
    painter.vline(r.left() + 0.5, r.y_range(), Stroke::new(1.0, renk.ayirici));

    let baglam = ajan_baglami(app);
    let izin = ajan_izni(app);
    let klasor = calisma_klasoru(app);
    if !raven_yazi_tipleri(ui.ctx()) {
        return;
    }
    let durum = app.raven.yz_paneli.get_or_insert_with(|| raven_yz::panel::YzDurumu::yeni_klasorle(klasor.clone()));
    if durum.oturum.klasor != klasor {
        durum.klasor_ata(klasor);
    }
    let mut kapat = false;
    let mut ayarlar = false;
    ui.scope_builder(UiBuilder::new().max_rect(ic).id_salt("raven.assistant.icerik"), |ui| {
        ui.set_clip_rect(r.intersect(ui.clip_rect()));
        if !izin {
            egui::Frame::new().fill(raven_yz::tema::KART).corner_radius(CornerRadius::same(10)).inner_margin(10).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(tl!("AI agent access is off")).font(egui::FontId::new(10.5, FontFamily::Proportional)).color(raven_yz::tema::UYARI),
                        )
                        .wrap(),
                    )
                    .on_hover_text(tl!("Turn on \"Let AI agents use this window\" in Settings > AI Integrations"));
                    let yanit = ui.add(egui::Button::new(tl!("Open AI settings")));
                    erisim(ui, &yanit, "raven.assistant.settings", tl!("Open AI settings"), egui::accesskit::Role::Button, None);
                    if yanit.clicked() {
                        ayarlar = true;
                    }
                });
            });
        }
        if durum.oturum.baglam != baglam {
            durum.baglam_ayarla(baglam.clone());
        }
        raven_yz::panel::panel_ek(ui, durum, |ui| kapat_dugmesi(ui, &mut kapat));
        crate::automation::access_region(ui, "raven.assistant", r, tl!("AI assistant"));
    });
    if kapat {
        app.raven.yz_acik = false;
    }
    if ayarlar && let Err(e) = crate::panels::settings::open(app, "integrations") {
        app.ui.status = e;
    }
}

/// Raven panellerinin yazı tipi aileleri ("kalin", "simge") FilmCraft'ın yazı tiplerinin yanına bir kez eklenir.
/// Yazı tipleri eklendiği karede daha kullanılamaz (egui bir sonraki karede kurar): `true` dönünce hazırdır.
fn raven_yazi_tipleri(ctx: &egui::Context) -> bool {
    let id = egui::Id::new("raven.yazi_tipleri");
    let simdi = ctx.cumulative_pass_nr();
    if let Some(kayit) = ctx.data(|d| d.get_temp::<u64>(id)) {
        if simdi > kayit {
            return true;
        }
        ctx.request_repaint();
        return false;
    }
    ctx.data_mut(|d| d.insert_temp(id, simdi));
    ctx.request_repaint();
    use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
    let ekle = |ad: &str, dosya: &str, aileler: Vec<InsertFontFamily>| {
        if let Ok(b) = std::fs::read(format!("C:/Windows/Fonts/{dosya}")) {
            ctx.add_font(FontInsert::new(ad, egui::FontData::from_owned(b), aileler));
        }
    };
    let aile = |ad: &str, oncelik: FontPriority| InsertFontFamily { family: FontFamily::Name(ad.into()), priority: oncelik };
    // Kalın: Segoe UI Semibold önde, ardından normal yazı tipleri (Türkçe harfler için yedek).
    ekle("raven_segoeui", "segoeui.ttf", vec![aile("kalin", FontPriority::Lowest), aile("simge", FontPriority::Lowest)]);
    ekle("raven_seguisb", "seguisb.ttf", vec![aile("kalin", FontPriority::Highest)]);
    ekle("raven_mdl2", "segmdl2.ttf", vec![aile("simge", FontPriority::Highest)]);
    ekle("raven_fluent", "SegoeIcons.ttf", vec![aile("simge", FontPriority::Highest)]);
    false
}

fn kapat_dugmesi(ui: &mut egui::Ui, kapat: &mut bool) {
    let pt = Ptema { kart2: Color32::from_rgb(33, 37, 54), sonuk: raven_yz::tema::SONUK, yazi: raven_yz::tema::YAZI, mor: raven_yz::tema::MOR };
    let pt = &pt;
    let (r, yanit) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    erisim(ui, &yanit, "raven.assistant.close", tl!("Hide AI assistant"), egui::accesskit::Role::Button, None);
    let yanit = yanit.on_hover_text(tl!("Hide AI assistant"));
    let h = ui.ctx().animate_bool_with_time(yanit.id.with("h"), yanit.hovered(), sure::USTUNE);
    ui.painter().rect_filled(r, CornerRadius::same(6), pt.kart2.gamma_multiply(h));
    glif(ui.painter(), Glif::Kapat, r.shrink(8.0), karis(pt.sonuk, pt.yazi, h));
    if yanit.has_focus() {
        ui.painter().rect_stroke(r, CornerRadius::same(6), Stroke::new(1.5, pt.mor), StrokeKind::Inside);
    }
    if yanit.clicked() {
        *kapat = true;
    }
}

/// Sağ panelin ve sistem mesajının bağlamı: açık sekme, Video'da açık proje ve seçili klipler,
/// öteki sekmelerde panelin seçili dosyası.
fn ajan_baglami(app: &FilmcraftApp) -> raven_yz::baglam::Baglam {
    let sekme = app.raven.sekme;
    let mut b = raven_yz::baglam::Baglam::yeni(sekme.etiket(), None, Vec::new());
    match sekme {
        Sekme::Video => {
            if app.project_open() {
                b.proje = app.session.path.as_ref().map(PathBuf::from);
                let seq = app.session.active_sequence();
                for c in &app.session.state.selection {
                    let ad = seq
                        .and_then(|s| s.find_item(*c))
                        .map(|(_, it)| it.name.clone())
                        .unwrap_or_else(|| format!("klip {}", c.0));
                    b.secili.push(ad);
                }
            }
        }
        Sekme::Ses => {
            if let Some(d) = &app.raven.ses_paneli {
                let yol = d.yol_metni.trim();
                if !yol.is_empty() {
                    b.secili.push(yol.to_string());
                }
            }
        }
        Sekme::Kitaplik | Sekme::Indirici => {}
        Sekme::Gorsel => {
            if let Some(d) = &app.raven.gorsel_paneli {
                for p in &d.dosyalar {
                    b.secili.push(p.display().to_string());
                }
            }
        }
        Sekme::Disk => {
            if let Some(d) = &app.raven.disk_paneli
                && let Some(t) = &d.tarama
            {
                b.secili.push(t.dugum(&d.agac_indeksi).yol.display().to_string());
            }
        }
        Sekme::Altyazi => {
            if let Some(d) = &app.raven.altyazi_paneli {
                let yol = d.dosya_metni.trim();
                if !yol.is_empty() {
                    b.secili.push(yol.to_string());
                }
            }
        }
    }
    b
}

fn ajan_izni(app: &FilmcraftApp) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        app.agents.allowed(&app.session.prefs.integrations)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = app;
        false
    }
}

fn mutlak(p: PathBuf) -> PathBuf {
    std::path::absolute(&p).unwrap_or(p)
}

fn proje_klasoru(proje: Option<&Path>) -> Option<PathBuf> {
    proje.and_then(Path::parent).filter(|p| !p.as_os_str().is_empty()).map(|p| mutlak(p.to_path_buf()))
}

/// Kanallar kökü: `RAVEN_KOK`, yoksa kullanıcı klasörü.
fn kanallar_koku() -> PathBuf {
    if let Some(k) = std::env::var_os("RAVEN_KOK") {
        return mutlak(PathBuf::from(k));
    }
    ["USERPROFILE", "HOME"]
        .iter()
        .find_map(|v| std::env::var_os(v))
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .map(mutlak)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn calisma_klasoru(app: &FilmcraftApp) -> PathBuf {
    let proje = app.project_open().then_some(app.session.path.as_deref()).flatten();
    proje_klasoru(proje.map(Path::new)).unwrap_or_else(kanallar_koku)
}

// ------------------------------------------------------------------ simgeler

/// Koddan çizilen çizgi simgeleri.
#[derive(Clone, Copy)]
enum Glif {
    Sekme(Sekme),
    Kivilcim,
    Kapat,
}

/// Üzerine gelince (ya da seçilirken) oynayan sekme simgesi. `h` 0..1 hareketin gücü, `zaman` saniye.
/// Yalnız fare üstündeyken çizilir; o sırada kare istenir, fare ayrılınca durur.
fn sekme_simgesi(painter: &egui::Painter, sekme: Sekme, r: Rect, renk: Color32, h: f32, zaman: f64) {
    let z = zaman as f32;
    let s = r.width().min(r.height());
    let w = (s / 10.0).clamp(1.2, 3.0);
    let kalem = Stroke::new(w, renk);
    let p = |x: f32, y: f32| pos2(r.left() + x * s, r.top() + y * s);
    let kose = CornerRadius::same((s * 0.18) as u8);
    match sekme {
        Sekme::Kitaplik => {
            // Kartlar dışa doğru açılır, sağ üstteki bir adım havalanır.
            let a = 0.05 * h;
            for (i, (x, y, dx, dy)) in [(0.06, 0.10, -1.0, -1.0), (0.54, 0.10, 1.0, -1.0), (0.06, 0.56, -1.0, 1.0), (0.54, 0.56, 1.0, 1.0)].into_iter().enumerate() {
                let kalk = if i == 1 { ((z * 4.0).sin() * 0.5 + 0.5) * 0.06 * h } else { 0.0 };
                let (x, y) = (x + dx * a, y + dy * a - kalk);
                painter.rect_stroke(Rect::from_min_max(p(x, y), p(x + 0.40, y + 0.34)), CornerRadius::same((s * 0.08) as u8), kalem, StrokeKind::Middle);
            }
        }
        Sekme::Video => {
            let kutu = Rect::from_min_max(p(0.04, 0.18), p(0.96, 0.82));
            painter.rect_stroke(kutu, kose, kalem, StrokeKind::Middle);
            // Oynat üçgeni nabız atar ve hafifçe ileri itilir.
            let b = 1.0 + (z * 6.0).sin().max(0.0) * 0.22 * h;
            let m = p(0.53 + 0.03 * h, 0.50);
            let u = vec2(0.15, 0.16) * s * b;
            painter.add(Shape::convex_polygon(vec![m + vec2(-u.x, -u.y), m + vec2(u.x * 1.0, 0.0), m + vec2(-u.x, u.y)], renk, Stroke::NONE));
        }
        Sekme::Ses => {
            // Ekolayzer: çubuklar müziğe uyar gibi iner kalkar.
            for (i, taban) in [0.22f32, 0.52, 0.80, 0.44, 0.64].iter().enumerate() {
                let x = 0.10 + i as f32 * 0.20;
                let oyna = ((z * 9.0 + i as f32 * 1.7).sin() * 0.5 + 0.5) * 0.55;
                let boy = (taban * (1.0 - h) + (0.25 + oyna) * h).clamp(0.12, 0.92);
                painter.line_segment([p(x, 0.5 - boy / 2.0), p(x, 0.5 + boy / 2.0)], Stroke::new(w * 1.1, renk));
            }
        }
        Sekme::Indirici => {
            // Ok tepsiye doğru tekrar tekrar iner, inerken solar.
            let d = (z * 1.6).fract();
            let kay = d * 0.16 * h;
            let a = 1.0 - d * 0.6 * h;
            let ok = Stroke::new(w, renk.gamma_multiply(a));
            painter.line_segment([p(0.5, 0.08 + kay), p(0.5, 0.66 + kay * 0.5)], ok);
            painter.add(Shape::line(vec![p(0.26, 0.44 + kay * 0.5), p(0.5, 0.68 + kay * 0.5), p(0.74, 0.44 + kay * 0.5)], ok));
            painter.add(Shape::line(vec![p(0.10, 0.70), p(0.10, 0.90), p(0.90, 0.90), p(0.90, 0.70)], kalem));
        }
        Sekme::Gorsel => {
            let kutu = Rect::from_min_max(p(0.04, 0.12), p(0.96, 0.88));
            painter.rect_stroke(kutu, kose, kalem, StrokeKind::Middle);
            // Güneş yükselip iner, dağlar hafifçe kayar.
            let g = ((z * 2.5).sin() * 0.5 + 0.5) * 0.12 * h;
            let k = (z * 2.0).sin() * 0.03 * h;
            painter.add(Shape::line(vec![p(0.12, 0.78), p(0.40 + k, 0.46), p(0.58 + k, 0.64), p(0.70 - k, 0.52), p(0.90, 0.76)], kalem));
            painter.circle_filled(p(0.70, 0.32 + 0.06 - g), s * (0.08 + 0.02 * h), renk);
        }
        Sekme::Disk => {
            // Plak gibi döner: okuma kolu yerinde, iz çizgisi dönüyor.
            painter.circle_stroke(p(0.5, 0.5), s * 0.44, kalem);
            painter.circle_stroke(p(0.5, 0.5), s * 0.12, kalem);
            let aci = -0.45 + z * 5.0 * h;
            let m = p(0.5, 0.5);
            let (sn, cs) = aci.sin_cos();
            painter.line_segment([m + vec2(cs, sn) * s * 0.20, m + vec2(cs, sn) * s * 0.34], Stroke::new(w * 0.9, renk));
        }
        _ => glif(painter, Glif::Sekme(sekme), r, renk),
    }
}

fn glif(painter: &egui::Painter, g: Glif, r: Rect, renk: Color32) {
    let s = r.width().min(r.height());
    let w = (s / 10.0).clamp(1.2, 3.0);
    let kalem = Stroke::new(w, renk);
    let p = |x: f32, y: f32| pos2(r.left() + x * s, r.top() + y * s);
    let kose = CornerRadius::same((s * 0.18) as u8);
    match g {
        Glif::Sekme(Sekme::Kitaplik) => {
            // Yan yana dört kart.
            for (x, y) in [(0.06, 0.10), (0.54, 0.10), (0.06, 0.56), (0.54, 0.56)] {
                painter.rect_stroke(Rect::from_min_max(p(x, y), p(x + 0.40, y + 0.34)), CornerRadius::same((s * 0.08) as u8), kalem, StrokeKind::Middle);
            }
        }
        Glif::Sekme(Sekme::Video) => {
            let kutu = Rect::from_min_max(p(0.04, 0.18), p(0.96, 0.82));
            painter.rect_stroke(kutu, kose, kalem, StrokeKind::Middle);
            painter.add(Shape::convex_polygon(vec![p(0.40, 0.34), p(0.68, 0.50), p(0.40, 0.66)], renk, Stroke::NONE));
        }
        Glif::Sekme(Sekme::Ses) => {
            for (i, h) in [0.22, 0.52, 0.80, 0.44, 0.64].iter().enumerate() {
                let x = 0.10 + i as f32 * 0.20;
                painter.line_segment([p(x, 0.5 - h / 2.0), p(x, 0.5 + h / 2.0)], Stroke::new(w * 1.1, renk));
            }
        }
        Glif::Sekme(Sekme::Indirici) => {
            painter.line_segment([p(0.5, 0.08), p(0.5, 0.66)], kalem);
            painter.add(Shape::line(vec![p(0.26, 0.44), p(0.5, 0.68), p(0.74, 0.44)], kalem));
            painter.add(Shape::line(vec![p(0.10, 0.70), p(0.10, 0.90), p(0.90, 0.90), p(0.90, 0.70)], kalem));
        }
        Glif::Sekme(Sekme::Gorsel) => {
            let kutu = Rect::from_min_max(p(0.04, 0.12), p(0.96, 0.88));
            painter.rect_stroke(kutu, kose, kalem, StrokeKind::Middle);
            painter.add(Shape::line(vec![p(0.12, 0.78), p(0.40, 0.46), p(0.58, 0.64), p(0.70, 0.52), p(0.90, 0.76)], kalem));
            painter.circle_filled(p(0.70, 0.32), s * 0.08, renk);
        }
        Glif::Sekme(Sekme::Disk) => {
            painter.circle_stroke(p(0.5, 0.5), s * 0.44, kalem);
            painter.circle_stroke(p(0.5, 0.5), s * 0.12, kalem);
            painter.line_segment([p(0.62, 0.30), p(0.78, 0.22)], Stroke::new(w * 0.9, renk));
        }
        Glif::Sekme(Sekme::Altyazi) => {
            let kutu = Rect::from_min_max(p(0.04, 0.16), p(0.96, 0.84));
            painter.rect_stroke(kutu, kose, kalem, StrokeKind::Middle);
            painter.line_segment([p(0.20, 0.56), p(0.48, 0.56)], kalem);
            painter.line_segment([p(0.58, 0.56), p(0.80, 0.56)], kalem);
            painter.line_segment([p(0.20, 0.70), p(0.66, 0.70)], kalem);
        }
        Glif::Kivilcim => {
            // Dört köşeli yıldız ve yanında küçük bir ikincisi.
            let yildiz = |m: Pos2, b: f32| {
                let i = b * 0.28;
                vec![
                    m + vec2(0.0, -b),
                    m + vec2(i, -i),
                    m + vec2(b, 0.0),
                    m + vec2(i, i),
                    m + vec2(0.0, b),
                    m + vec2(-i, i),
                    m + vec2(-b, 0.0),
                    m + vec2(-i, -i),
                ]
            };
            let buyuk = yildiz(p(0.42, 0.56), s * 0.42);
            let mut mesh = Mesh::default();
            let m = p(0.42, 0.56);
            mesh.colored_vertex(m, renk);
            for q in &buyuk {
                mesh.colored_vertex(*q, renk);
            }
            for i in 0..8u32 {
                mesh.add_triangle(0, 1 + i, 1 + (i + 1) % 8);
            }
            painter.add(Shape::mesh(mesh));
            let kucuk = yildiz(p(0.82, 0.18), s * 0.17);
            let mut mesh = Mesh::default();
            let m = p(0.82, 0.18);
            mesh.colored_vertex(m, renk);
            for q in &kucuk {
                mesh.colored_vertex(*q, renk);
            }
            for i in 0..8u32 {
                mesh.add_triangle(0, 1 + i, 1 + (i + 1) % 8);
            }
            painter.add(Shape::mesh(mesh));
        }
        Glif::Kapat => {
            painter.line_segment([p(0.0, 0.0), p(1.0, 1.0)], kalem);
            painter.line_segment([p(1.0, 0.0), p(0.0, 1.0)], kalem);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::sync::Arc;

    use egui_kittest::kittest::Queryable as _;

    use super::*;
    use crate::raven::Raven;

    type Kabuk<'a> = egui_kittest::Harness<'a, FilmcraftApp>;

    /// Yalnız Raven gövdesini çizen bir koşum; editör içeriği her çizildiğinde `sayac` artar.
    fn kabuk<'a>(sayac: Rc<Cell<usize>>) -> Kabuk<'a> {
        let mut app = FilmcraftApp::new(filmcraft_engine::Session::default(), &egui::Context::default());
        app.raven = Raven::kabuk(false);
        app.set_now_for_test(10.0);
        let mut harness = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 700.0)).build_ui_state(
            move |ui, app: &mut FilmcraftApp| {
                let sayac = sayac.clone();
                govde(app, ui, move |_, _| sayac.set(sayac.get() + 1));
            },
            app,
        );
        crate::framework::install_headless_with(&harness.ctx, Arc::new(craft::window::system::NoWindows), crate::framework::HostServices::headless());
        harness.ctx.global_style_mut(|style| style.animation_time = 0.0);
        // Testte Windows yazı tipi olmayabilir: simge eksikse kutu çizilsin, test çökmesin.
        harness.ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
        harness.step();
        harness.step();
        harness
    }

    fn var_mi(h: &Kabuk<'_>, kimlik: &str) -> bool {
        let kimlik = kimlik.to_owned();
        h.query_by(move |n| n.author_id() == Some(kimlik.as_str())).is_some()
    }

    /// Sekme değişince o sekme gösterilir; Video dışındaki sekmede editör hiç çizilmez. (Sekmeler başlık
    /// çubuğunda, `header.rs`; bu koşum yalnız gövdeyi çizer, sekme komutla seçilir.)
    #[test]
    fn gorunmeyen_sekme_cizilmez() {
        let sayac = Rc::new(Cell::new(0));
        let mut h = kabuk(sayac.clone());
        assert!(sayac.get() > 0, "Video sekmesinde editör çizilir");
        crate::raven::sekme_sec(h.state_mut(), Sekme::Ses, 10.0);
        h.step();
        h.step();
        assert_eq!(h.state().raven.sekme, Sekme::Ses);
        let once = sayac.get();
        for _ in 0..3 {
            h.step();
        }
        assert_eq!(sayac.get(), once, "Ses sekmesindeyken editör çizilmedi");
        assert!(var_mi(&h, "raven.panel.audio"), "ses paneli gösterilir");
        assert!(h.state().raven.ses_paneli.is_some(), "ses paneli durumu ilk açılışta kuruldu");
        assert!(h.state().raven.disk_paneli.is_none(), "görülmeyen sekmenin durumu henüz kurulmadı");
    }

    /// Sekmelerin hepsi kendi panelini açar. Durum sekme açılınca kurulur, sekmeden çıkınca (süren iş yoksa)
    /// silinir: görünmeyen sekme bellek tutmaz.
    #[test]
    fn butun_sekmeler_kendi_panelini_acar() {
        let mut h = kabuk(Rc::new(Cell::new(0)));
        let r = &h.state().raven;
        assert!(r.ses_paneli.is_none() && r.indirici_paneli.is_none() && r.gorsel_paneli.is_none() && r.disk_paneli.is_none());
        for sekme in [Sekme::Ses, Sekme::Indirici, Sekme::Gorsel, Sekme::Disk] {
            assert!(crate::raven::route(h.state_mut(), &format!("window.raven.tab.{}", sekme.anahtar()), &serde_json::Value::Null).is_some_and(|r| r.is_ok()));
            h.step();
            h.step();
            assert!(var_mi(&h, &format!("raven.panel.{}", sekme.anahtar())), "{} paneli çizilir", sekme.anahtar());
        }
        let r = &h.state().raven;
        assert!(r.disk_paneli.is_some(), "açık sekmenin durumu var");
        assert!(r.ses_paneli.is_none() && r.indirici_paneli.is_none() && r.gorsel_paneli.is_none(), "çıkılan sekmelerin durumu silindi");
        crate::raven::sekme_sec(h.state_mut(), Sekme::Video, 10.0);
        h.step();
        assert!(h.state().raven.disk_paneli.is_none(), "disk sekmesinden çıkınca durumu silindi");
    }

    /// Yapay zekâ paneli izni kapalıyken bunu söyler; düğme ayarları açar, izni kendisi açmaz.
    #[test]
    fn yz_panel_ayar_uyarisi_gosterir() {
        let mut h = kabuk(Rc::new(Cell::new(0)));
        assert!(!h.state().agents.allowed(&h.state().session.prefs.integrations));
        let sonuc = crate::raven::route(h.state_mut(), "window.raven.assistant.toggle", &serde_json::json!({"open": true}));
        assert!(sonuc.is_some_and(|r| r.is_ok()));
        h.step();
        h.step();
        assert!(var_mi(&h, "raven.assistant.settings"), "ayar sayfası düğmesi görünür");
        h.query_by(|n| n.author_id() == Some("raven.assistant.settings")).expect("ayar düğmesi").click();
        h.step();
        h.step();
        assert_eq!(h.state().dialog, Some(crate::Dialog::Preferences));
        assert_eq!(h.state().ui.settings.as_ref().map(|s| s.page.as_str()), Some("integrations"));
        assert!(!h.state().session.prefs.integrations.connect_agents, "panel ayarı kendisi açmaz");
    }

    /// Sağ panelin bağlamı açık sekmeye göre kurulur; çalışma klasörü açık projenin klasörüdür.
    #[test]
    fn ajan_baglami_sekme_ve_projeye_gore_kurulur() {
        let mut app = FilmcraftApp::new(filmcraft_engine::Session::default(), &egui::Context::default());
        app.raven = Raven::kabuk(false);
        app.session.path = Some("C:/isler/Proje.fcproj".into());
        app.session.state.selection = vec![filmcraft_project::ClipId(7)];
        let b = ajan_baglami(&app);
        assert_eq!(b.sekme, Sekme::Video.etiket());
        assert_eq!(b.proje.as_deref(), Some(std::path::Path::new("C:/isler/Proje.fcproj")));
        assert_eq!(b.secili, vec!["klip 7".to_string()]);
        assert_eq!(calisma_klasoru(&app), mutlak(PathBuf::from("C:/isler")));
        app.raven.sekme = Sekme::Ses;
        let mut ses = raven_sesed::panel::SesDurumu::yeni();
        ses.yol_metni = "C:/x/ses.wav".into();
        app.raven.ses_paneli = Some(ses);
        let b = ajan_baglami(&app);
        assert!(b.proje.is_none());
        assert_eq!(b.secili, vec!["C:/x/ses.wav".to_string()]);
    }

    #[test]
    fn proje_klasoru_yoksa_kullanici_klasoru() {
        assert_eq!(proje_klasoru(Some(Path::new("C:/x/P.fcproj"))), Some(mutlak(PathBuf::from("C:/x"))));
        assert_eq!(proje_klasoru(Some(Path::new("P.fcproj"))), None);
        assert_eq!(proje_klasoru(None), None);
    }

    /// Sekme değişimi anında (karartma geçişi yok) ve boşta kabuk yeniden çizim istemez.
    #[test]
    fn gecis_bitince_yeniden_cizim_durur() {
        let mut h = kabuk(Rc::new(Cell::new(0)));
        crate::raven::sekme_sec(h.state_mut(), Sekme::Gorsel, 10.0);
        h.step();
        assert!(h.state().raven.gecis_basi.is_none(), "geçiş beklemeden biter");
        h.state_mut().set_now_for_test(11.0);
        h.step();
        h.step();
        assert!(!h.ctx.has_requested_repaint(), "boşta kabuk yeniden çizim istemez");
    }

    /// Yapay zekâ paneli şeritteki düğmeyle ve komutla açılıp kapanır.
    #[test]
    fn yz_paneli_acilir_kapanir() {
        let mut h = kabuk(Rc::new(Cell::new(0)));
        assert!(!var_mi(&h, "raven.assistant"));
        // Aç/kapa düğmesi başlık çubuğunda (`yardimci_dugmesi`); burada komutla açılır.
        let sonuc = crate::raven::route(h.state_mut(), "window.raven.assistant.toggle", &serde_json::json!({"open": true}));
        assert!(sonuc.is_some_and(|r| r.is_ok()));
        h.step();
        h.step();
        assert!(h.state().raven.yz_acik);
        assert!(var_mi(&h, "raven.assistant"), "panel çizilir");
        let sonuc = crate::raven::route(h.state_mut(), "window.raven.assistant.toggle", &serde_json::json!({"open": false}));
        assert_eq!(sonuc.and_then(Result::ok).and_then(|v| v["assistantOpen"].as_bool()), Some(false));
        h.step();
        h.step();
        assert!(!var_mi(&h, "raven.assistant"), "kapalı panel çizilmez");
    }

    /// Sekme komutları sekmeyi değiştirir; bilinmeyen sekme hata döner.
    #[test]
    fn sekme_komutlari() {
        let mut app = FilmcraftApp::new(filmcraft_engine::Session::default(), &egui::Context::default());
        app.raven = Raven::kabuk(false);
        for s in Sekme::HEPSI {
            let id = format!("window.raven.tab.{}", s.anahtar());
            assert!(crate::raven::KOMUTLAR.iter().any(|k| k.id == id), "{id} kayıtlı");
            assert!(crate::raven::route(&mut app, &id, &serde_json::Value::Null).is_some_and(|r| r.is_ok()));
            assert_eq!(app.raven.sekme, s);
        }
        assert!(crate::raven::route(&mut app, "window.raven.tab.yok", &serde_json::Value::Null).is_some_and(|r| r.is_err()));
        assert!(crate::raven::route(&mut app, "window.panel.Timeline", &serde_json::Value::Null).is_none());
    }
}

/// Kapat düğmesinin renkleri (eski PanelTema yerine).
struct Ptema {
    kart2: Color32,
    sonuk: Color32,
    yazi: Color32,
    mor: Color32,
}
