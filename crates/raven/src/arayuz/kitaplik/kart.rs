//! Kütüphane kartı: sırayla belirir, üstüne gelince kalkar, fareyi resmin üstünde gezdirince video içinde
//! dolaşılır (açmadan). Altında açık bir düğme: İzle, Aç ya da Kapağı gör.

use super::{DIK, Kitaplik, Pencere, RESIM, goster, short_mu};
use crate::arayuz::Istek;
use crate::arayuz::tema::{self, simge};
use crate::kutuphane::{self, Kayit};
use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui, Vec2, pos2};
use raven_gpu::pencresiz;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Kartın resim altındaki yüksekliği (ad, bilgi, düğmeler).
const ALT: f32 = 90.0;
/// Gezinme şeridindeki kare sayısı.
const KARE: usize = 8;

struct SeritIstegi {
    yol: PathBuf,
    sure: f64,
    en: usize,
    boy: usize,
}

/// Kartların hareket durumu.
pub(super) struct Canli {
    /// Görünüm değişince kartlar yeniden sırayla belirir.
    pub gecis: Instant,
    pub sira: usize,
    pub resim_geldi: HashMap<PathBuf, Instant>,
    serit: HashMap<PathBuf, Option<egui::TextureHandle>>,
    serit_sirasi: VecDeque<PathBuf>,
    istek: Sender<SeritIstegi>,
    gelen: Receiver<(PathBuf, Option<egui::ColorImage>)>,
    uzerinde: Option<(PathBuf, Instant)>,
}

/// Videodan eşit aralıklı `KARE` kareyi yan yana tek resim olarak alır (tek ffmpeg, her kare için atlayarak).
fn serit_ciz(i: &SeritIstegi) -> Option<egui::ColorImage> {
    let mut k = std::process::Command::new("ffmpeg");
    k.args(["-v", "error", "-nostdin"]);
    for n in 0..KARE {
        let t = i.sure.max(1.0) * (n as f64 + 0.5) / KARE as f64;
        k.arg("-ss").arg(format!("{t:.2}")).arg("-i").arg(&i.yol);
    }
    let mut suzgec: String = (0..KARE).map(|n| format!("[{n}:v]scale={}:{},setsar=1[a{n}];", i.en, i.boy)).collect();
    suzgec += &(0..KARE).map(|n| format!("[a{n}]")).collect::<String>();
    suzgec += &format!("hstack=inputs={KARE}");
    k.args(["-filter_complex", &suzgec, "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"]);
    let c = pencresiz(&mut k).output().ok()?;
    let en = i.en * KARE;
    (c.stdout.len() == en * i.boy * 4).then(|| egui::ColorImage::from_rgba_unmultiplied([en, i.boy], &c.stdout))
}

impl Canli {
    pub fn yeni(ctx: &egui::Context) -> Canli {
        let (istek, rx) = channel::<SeritIstegi>();
        let (tx, gelen) = channel();
        let c = ctx.clone();
        std::thread::spawn(move || {
            for i in rx {
                let r = serit_ciz(&i);
                if tx.send((i.yol, r)).is_err() {
                    break;
                }
                c.request_repaint();
            }
        });
        Canli { gecis: Instant::now(), sira: 0, resim_geldi: HashMap::new(), serit: HashMap::new(), serit_sirasi: VecDeque::new(), istek, gelen, uzerinde: None }
    }

    pub fn topla(&mut self, ctx: &egui::Context) {
        while let Ok((yol, resim)) = self.gelen.try_recv() {
            let doku = resim.map(|r| ctx.load_texture(format!("serit-{}", yol.display()), r, egui::TextureOptions::LINEAR));
            self.serit.insert(yol.clone(), doku);
            self.serit_sirasi.push_back(yol);
            // En çok 24 şerit bellekte kalır.
            if self.serit_sirasi.len() > 24
                && let Some(eski) = self.serit_sirasi.pop_front()
            {
                self.serit.remove(&eski);
            }
        }
    }

    /// `i`. öğenin belirme oranı (0..1): sırayla, aşağıdan yükselerek.
    pub fn belirme(&self, i: usize) -> f32 {
        let u = ((self.gecis.elapsed().as_secs_f32() - i.min(24) as f32 * 0.022) / 0.3).clamp(0.0, 1.0);
        1.0 - (1.0 - u).powi(3)
    }
}

/// "9 Ara 2026" (Türkiye saati).
pub(super) fn tarih(t: SystemTime) -> String {
    const AYLAR: [&str; 12] = ["Oca", "Şub", "Mar", "Nis", "May", "Haz", "Tem", "Ağu", "Eyl", "Eki", "Kas", "Ara"];
    let sn = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + 3 * 3600;
    let simdi = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + 3 * 3600;
    if sn.div_euclid(86400) == simdi.div_euclid(86400) {
        return format!("Bugün {:02}:{:02}", sn.rem_euclid(86400) / 3600, sn.rem_euclid(3600) / 60);
    }
    // Gün sayısından takvim tarihi.
    let z = sn.div_euclid(86400) + 719_468;
    let cag = z.div_euclid(146_097);
    let gc = z - cag * 146_097;
    let yc = (gc - gc / 1460 + gc / 36524 - gc / 146_096) / 365;
    let gy = gc - (365 * yc + yc / 4 - yc / 100);
    let ay5 = (5 * gy + 2) / 153;
    let gun = gy - (153 * ay5 + 2) / 5 + 1;
    let ay = if ay5 < 10 { ay5 + 3 } else { ay5 - 9 };
    let yil = yc + cag * 400 + i64::from(ay <= 2);
    format!("{gun} {} {yil}", AYLAR[(ay - 1).clamp(0, 11) as usize])
}

/// Karttaki düğme: simge (boşsa yalnız yazı) + yazı. `renk` None ise sönük.
fn dugme(ui: &Ui, p: &egui::Painter, id: egui::Id, r: Rect, isaret: &str, metin: &str, renk: Option<Color32>) -> egui::Response {
    let y = ui.interact(r, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = ui.ctx().animate_bool_with_time(y.id, y.hovered(), 0.1);
    let dolu = match renk {
        Some(c) => tema::karis(c.gamma_multiply(0.22), c, h),
        None => tema::karis(tema::KART2, tema::CIZGI, h),
    };
    let ic = if renk.is_some() && h > 0.5 { tema::ZEMIN } else { tema::YAZI };
    p.rect_filled(r.shrink(if y.is_pointer_button_down_on() { 1.5 } else { 0.0 }), CornerRadius::same(8), dolu);
    let yazi = p.layout_no_wrap(metin.to_string(), tema::kalin(12.0), ic);
    let simgeli = !isaret.is_empty() && !metin.is_empty();
    let en = yazi.size().x + if simgeli { 18.0 } else { 0.0 };
    let sol = r.center().x - en / 2.0;
    if !isaret.is_empty() {
        let x = if simgeli { sol + 5.0 } else { r.center().x };
        p.text(pos2(x, r.center().y), Align2::CENTER_CENTER, isaret, tema::simge_font(11.0), ic);
    }
    if !metin.is_empty() {
        p.galley(pos2(sol + if simgeli { 18.0 } else { 0.0 }, r.center().y - yazi.size().y / 2.0), yazi, ic);
    }
    y
}

/// Basılamayan düğme: soluk zemin, soluk yazı, üstüne gelince değişmez. Tıklanırsa çağıran neden olmadığını söyler.
fn dugme_pasif(ui: &Ui, p: &egui::Painter, id: egui::Id, r: Rect, isaret: &str, metin: &str) -> egui::Response {
    let y = ui.interact(r, id, Sense::click()).on_hover_cursor(egui::CursorIcon::NotAllowed);
    p.rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, tema::CIZGI), egui::StrokeKind::Inside);
    let renk = tema::SONUK.gamma_multiply(0.7);
    let yazi = p.layout_no_wrap(metin.to_string(), tema::kalin(12.0), renk);
    let simgeli = !isaret.is_empty();
    let en = yazi.size().x + if simgeli { 18.0 } else { 0.0 };
    let sol = r.center().x - en / 2.0;
    if simgeli {
        p.text(pos2(sol + 5.0, r.center().y), Align2::CENTER_CENTER, isaret, tema::simge_font(11.0), renk);
    }
    p.galley(pos2(sol + if simgeli { 18.0 } else { 0.0 }, r.center().y - yazi.size().y / 2.0), yazi, renk);
    y
}

/// Projenin kendi MP4'ü yokken İzle'nin söylediği.
const MP4_YOK: &str = "Bu projenin MP4'ü yok. Önce Düzenle'ye gir, \"MP4 al\" ile çıkar.";

fn cip(p: &egui::Painter, sol_ust: egui::Pos2, yazi: &str, zemin: Color32, renk: Color32, sagdan: bool) {
    let g = p.layout_no_wrap(yazi.to_string(), tema::kalin(10.5), renk);
    let boy = g.size() + Vec2::new(11.0, 5.0);
    let r = Rect::from_min_size(if sagdan { sol_ust - Vec2::new(boy.x, 0.0) } else { sol_ust }, boy);
    p.rect_filled(r, CornerRadius::same(5), zemin);
    p.galley(r.min + Vec2::new(5.5, 2.5), g, renk);
}

impl Kitaplik {
    fn kapagi_ac(&mut self, ui: &Ui, k: &Kayit, istekler: &mut Vec<Istek>) {
        match k.kapak.as_ref().and_then(|y| image::open(y).ok()) {
            Some(r) => {
                let r = r.into_rgba8();
                let doku = ui.ctx().load_texture("buyuk_kapak", egui::ColorImage::from_rgba_unmultiplied([r.width() as usize, r.height() as usize], &r), egui::TextureOptions::LINEAR);
                self.pencere = Some(Pencere::Kapak(k.ad.clone(), doku));
            }
            None => istekler.push(Istek::Bildir("Bu eski videonun MP4'ü ve kapağı yok.".into())),
        }
    }

    fn duzenle(&mut self, ctx: &egui::Context, k: &Kayit) {
        if self.hazirlanan.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let (c, ad, kategori) = (ctx.clone(), k.ad.clone(), k.kategori.clone());
        let video = k.izle.clone().unwrap_or_else(|| k.yol.clone());
        std::thread::spawn(move || {
            let _ = tx.send(kutuphane::duzenlemeye_ac(&video, &ad, &kategori));
            c.request_repaint();
        });
        self.hazirlanan = Some(rx);
        self.hazirlanan_is = Some((k.anahtar.clone(), Instant::now()));
    }

    /// Resme tıklama: izlenebiliyorsa izle, yoksa projeyi aç ya da kapağı göster.
    fn asil_is(&mut self, ui: &Ui, k: &Kayit, istekler: &mut Vec<Istek>) {
        if let Some(y) = &k.izle {
            let _ = std::process::Command::new("explorer").arg(y).spawn();
            istekler.push(Istek::Bildir(format!("{} açılıyor", k.ad)));
        } else if k.proje.is_some() {
            istekler.push(Istek::Ac(k.yol.clone()));
        } else {
            self.kapagi_ac(ui, k, istekler);
        }
    }

    pub(super) fn kart(&mut self, ui: &mut Ui, k: &Kayit, resimsiz: &mut Option<PathBuf>, istekler: &mut Vec<Istek>) {
        let alan = if short_mu(k) { DIK } else { RESIM };
        let (r0, y) = ui.allocate_exact_size(Vec2::new(alan.x, alan.y + ALT), Sense::click_and_drag());
        let sira = self.canli.sira;
        self.canli.sira += 1;
        if !ui.is_rect_visible(r0) {
            return;
        }
        let gorsel = k.kapak.clone().unwrap_or_else(|| k.yol.clone());
        if !self.beklet && !self.resimler.contains_key(&gorsel) {
            if k.proje.is_some() {
                *resimsiz = resimsiz.take().or_else(|| Some(k.yol.clone()));
            } else {
                self.resimler.insert(gorsel.clone(), None);
                let _ = self.video_istek.send(gorsel.clone());
            }
        }
        let belir = self.canli.belirme(sira);
        let ustunde = ui.rect_contains_pointer(r0) && self.pencere.is_none() && self.suruklenen.is_none();
        let h = ui.ctx().animate_bool_with_time(y.id.with("ust"), ustunde, 0.16);
        let r = r0.translate(Vec2::new(0.0, (1.0 - belir) * 18.0 - 4.0 * h));
        let mut p = ui.painter().clone();
        p.multiply_opacity(belir);
        if belir < 1.0 {
            ui.ctx().request_repaint();
        }
        let vurgu = if k.proje.is_some() || k.mp4_var { tema::CAM } else { tema::SONUK };
        if h > 0.0 {
            let golge = egui::epaint::Shadow { offset: [0, 10], blur: 22, spread: 1, color: Color32::from_black_alpha((150.0 * h) as u8) };
            p.add(golge.as_shape(r, CornerRadius::same(11)));
        }
        p.rect_filled(r, CornerRadius::same(11), tema::karis(tema::KART, tema::KART2, h));
        let resim = Rect::from_min_size(r.min, alan);
        p.rect_filled(resim, CornerRadius::same(11), Color32::from_rgb(6, 7, 12));

        // Fare resmin üstünde biraz durunca gezinme şeridi istenir.
        let fare = ui.input(|i| i.pointer.hover_pos()).filter(|f| ustunde && resim.contains(*f));
        let izlenen = k.izle.clone().unwrap_or_else(|| k.yol.clone());
        if fare.is_some() && k.izle.is_some() && k.sure.or(k.proje).is_some_and(|s| s >= 1.0) && !self.canli.serit.contains_key(&izlenen) {
            match &self.canli.uzerinde {
                Some((yol, an)) if *yol == izlenen => {
                    if an.elapsed().as_millis() > 220 {
                        let (vw, vh) = k.boyut.unwrap_or((16, 9));
                        let o = (alan.x / vw as f32).min(alan.y / vh as f32);
                        let (en, boy) = (((vw as f32 * o) as usize).max(2) & !1, ((vh as f32 * o) as usize).max(2) & !1);
                        self.canli.serit.insert(izlenen.clone(), None);
                        let _ = self.canli.istek.send(SeritIstegi { yol: izlenen.clone(), sure: k.sure.or(k.proje).unwrap_or(30.0), en, boy });
                    }
                    ui.ctx().request_repaint();
                }
                _ => {
                    self.canli.uzerinde = Some((izlenen.clone(), Instant::now()));
                    ui.ctx().request_repaint();
                }
            }
        }

        let serit = self.canli.serit.get(&izlenen).and_then(|d| d.as_ref());
        let resim_p = p.with_clip_rect(resim.intersect(ui.clip_rect()));
        match (fare, serit) {
            (Some(f), Some(s)) => {
                let oran = ((f.x - resim.left()) / resim.width()).clamp(0.0, 0.999);
                let n = (oran * KARE as f32).floor();
                let kare_en = s.resolution_vec2().x / KARE as f32;
                let o = (alan.x / kare_en).min(alan.y / s.resolution_vec2().y);
                let yer = Rect::from_center_size(resim.center(), Vec2::new(kare_en, s.resolution_vec2().y) * o);
                resim_p.image(s.id(), yer, Rect::from_min_max(pos2(n / KARE as f32, 0.0), pos2((n + 1.0) / KARE as f32, 1.0)), Color32::WHITE);
                let cizgi = Rect::from_min_size(pos2(resim.left(), resim.bottom() - 3.0), Vec2::new(resim.width() * oran, 3.0));
                p.rect_filled(cizgi, CornerRadius::ZERO, tema::KEHRIBAR);
            }
            _ => match self.resimler.get(&gorsel).and_then(|d| d.as_ref()) {
                Some(d) => {
                    let gelis = *self.canli.resim_geldi.entry(gorsel.clone()).or_insert_with(Instant::now);
                    let a = (gelis.elapsed().as_secs_f32() / 0.35).min(1.0);
                    if a < 1.0 {
                        ui.ctx().request_repaint();
                    }
                    let boy = d.resolution_vec2();
                    // Üstüne gelince resim hafifçe yaklaşır.
                    let o = (alan.x / boy.x).min(alan.y / boy.y) * (1.0 + 0.055 * h);
                    resim_p.image(d.id(), Rect::from_center_size(resim.center(), boy * o), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(a));
                }
                None => {
                    // Yüklenirken üstünden ışık geçen boş yer.
                    let t = ui.input(|i| i.time) as f32;
                    let x = resim.left() - 90.0 + (t * 0.8).fract() * (resim.width() + 180.0);
                    for (kayma, alfa) in [(0.0, 10u8), (18.0, 18), (36.0, 10)] {
                        resim_p.rect_filled(Rect::from_min_size(pos2(x + kayma, resim.top()), Vec2::new(18.0, resim.height())), CornerRadius::ZERO, Color32::from_white_alpha(alfa));
                    }
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
                }
            },
        }

        if k.izle.is_none() {
            cip(&p, resim.min + Vec2::new(7.0, 7.0), "MP4 YOK", Color32::from_black_alpha(190), tema::SONUK, false);
        }
        if let Some(s) = k.sure.or(k.proje).filter(|s| *s >= 1.0) {
            cip(&p, pos2(resim.right() - 7.0, resim.bottom() - 25.0), &tema::sure_yazi(s), Color32::from_black_alpha(185), tema::YAZI, true);
        }

        if let Some((anahtar, an)) = &self.hazirlanan_is
            && *anahtar == k.anahtar
        {
            p.rect_filled(resim, CornerRadius::same(11), Color32::from_black_alpha(175));
            let t = ui.input(|i| i.time) as f32;
            let orta = resim.center() - Vec2::new(0.0, 14.0);
            let yay: Vec<egui::Pos2> = (0..=20).map(|n| orta + Vec2::angled(t * 4.0 + n as f32 * 0.23) * 17.0).collect();
            p.add(egui::Shape::line(yay, Stroke::new(3.0, tema::KEHRIBAR)));
            let gecen = an.elapsed().as_secs();
            p.text(resim.center() + Vec2::new(0.0, 22.0), Align2::CENTER_CENTER, format!("Hazırlanıyor {}:{:02}", gecen / 60, gecen % 60), tema::kalin(12.0), tema::YAZI);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }

        let sigan = if short_mu(k) { 19 } else { 29 };
        let ad: String = if k.ad.chars().count() > sigan { k.ad.chars().take(sigan - 1).chain(['…']).collect() } else { k.ad.clone() };
        let yazi_p = p.with_clip_rect(r.intersect(ui.clip_rect()));
        yazi_p.text(r.min + Vec2::new(10.0, alan.y + 8.0), Align2::LEFT_TOP, ad, tema::kalin(13.0), tema::YAZI);
        let bilgi = if k.izle.is_none() { tarih(k.degisme) } else { format!("{:.0} MB · {}", k.mb, tarih(k.degisme)) };
        yazi_p.text(r.min + Vec2::new(10.0, alan.y + 28.0), Align2::LEFT_TOP, bilgi, tema::font(11.0), tema::SONUK);

        // Her videoda aynı iki düğme: İzle ve Düzenle. Dar (Shorts) kartta klasör sağ tıkta kalır.
        let ust = r.min.y + alan.y + 51.0;
        let izlenir = k.izle.is_some();
        // Projenin kendi MP4'ü yoksa İzle yerinde durur ama basılamaz (başka bir video asla açılmaz).
        let izle_pasif = !izlenir && k.proje.is_some();
        let duzenlenir = k.proje.is_some() || izlenir;
        let ikili = (izlenir || izle_pasif) && duzenlenir;
        let klasorlu = !(ikili && short_mu(k));
        let en = alan.x - 16.0 - if klasorlu { 36.0 } else { 0.0 };
        let tek = Vec2::new(if ikili { (en - 6.0) / 2.0 } else { en }, 30.0);
        let mut x = r.left() + 8.0;
        let mut yer = || {
            let r = Rect::from_min_size(pos2(x, ust), tek);
            x += tek.x + 6.0;
            r
        };
        let simgeli = !(ikili && short_mu(k));
        let izle_y = izlenir.then(|| dugme(ui, &p, y.id.with("izle"), yer(), if simgeli { simge::OYNAT } else { "" }, "İzle", Some(tema::CAM)));
        let pasif_y = izle_pasif.then(|| dugme_pasif(ui, &p, y.id.with("izle"), yer(), if simgeli { simge::OYNAT } else { "" }, "İzle").on_hover_text(MP4_YOK));
        let duzen_y = duzenlenir.then(|| dugme(ui, &p, y.id.with("duzen"), yer(), if simgeli { "\u{E70F}" } else { "" }, "Düzenle", Some(tema::MOR)));
        let kapak_y = (!izlenir && !duzenlenir).then(|| dugme(ui, &p, y.id.with("kapak"), yer(), "\u{E8B9}", "Kapağı gör", None));
        let klasor_y = klasorlu.then(|| {
            let yer = Rect::from_min_size(pos2(r.left() + alan.x - 38.0, ust), Vec2::splat(30.0));
            dugme(ui, &p, y.id.with("klasor"), yer, "\u{E838}", "", None).on_hover_text("Klasörde göster")
        });
        let vurgu = if duzenlenir { tema::CAM } else { vurgu };
        p.rect_stroke(r, CornerRadius::same(11), Stroke::new(1.0 + 0.3 * h, tema::karis(tema::CIZGI, vurgu, h)), egui::StrokeKind::Inside);

        if y.drag_started() {
            self.suruklenen = Some(k.anahtar.clone());
        }
        y.dnd_set_drag_payload(k.anahtar.clone());
        let tiklandi = |r: &Option<egui::Response>| r.as_ref().is_some_and(egui::Response::clicked);
        if tiklandi(&klasor_y) {
            goster(&izlenen);
        } else if tiklandi(&pasif_y) {
            istekler.push(Istek::Bildir(MP4_YOK.into()));
        } else if tiklandi(&duzen_y) {
            if k.proje.is_some() {
                istekler.push(Istek::Ac(k.yol.clone()));
            } else {
                self.duzenle(ui.ctx(), k);
            }
        } else if tiklandi(&izle_y) || tiklandi(&kapak_y) || y.clicked() {
            self.asil_is(ui, k, istekler);
        }
        y.context_menu(|ui| {

            if k.proje.is_some() && ui.button("Kopyasını oluştur").clicked() {
                self.pencere = Some(Pencere::Kopya(k.yol.clone(), format!("{} kopya", k.ad)));
                ui.close();
            }
            ui.menu_button("Taşı", |ui| {
                let kategoriler: Vec<String> = self.agac_verisi().into_keys().collect();
                for c in kategoriler {
                    if ui.button(c.replace('/', " › ")).clicked() {
                        let r = kutuphane::tasi(&k.anahtar, &c);
                        self.uygula(ui.ctx(), r, istekler);
                        ui.close();
                    }
                }
            });
            if ui.button("Listeden gizle").clicked() {
                let r = kutuphane::gizle(&k.anahtar, true);
                self.uygula(ui.ctx(), r, istekler);
                istekler.push(Istek::Bildir("Gizlendi. Geri getirmek istersen bana söyle.".into()));
                ui.close();
            }
            if ui.button("Klasörde göster").clicked() {
                goster(&k.yol);
                ui.close();
            }
        });
    }
}
