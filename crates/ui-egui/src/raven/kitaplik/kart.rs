//! Kitaplık kartı ve küçük resimleri. Kart sırayla belirir, üstüne gelince kalkar; altında İzle, Düzenle ve
//! klasör düğmeleri durur.
//!
//! Küçük resimler tembel yüklenir: yalnız ekranda görünen kartın resmi istenir. Videolar ffmpeg ile (3.
//! saniyeden bir kare), Raven projeleri penceresiz çiziciyle (`Kareci`) arka plan iş parçacıklarında çizilir.
//! Sonuçlar bellekte ve diskte (`%LOCALAPPDATA%\RavenStudio\kucuk_resim`) saklanır; dosya değişmedikçe bir
//! daha üretilmez. İş parçacıkları ilk istekte kurulur, proje çizicisi bir süre boş kalınca bırakılır.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use egui::{Align2, Color32, CornerRadius, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use raven_calisma::kutuphane::{self, Kayit};

use super::renk::*;
use super::{DIK, Istek, Kitaplik, Pencere, RESIM, goster, kalin, karis, short_mu};

/// Kartın resim altındaki yüksekliği (ad, bilgi, düğmeler).
const ALT: f32 = 90.0;
/// Küçük resimlerin piksel ölçeği (yüksek çözünürlüklü ekranda da keskin kalsın).
const OLCEK: f32 = 2.0;
/// Proje çizicisi bu kadar boş kalınca bırakılır (ekran kartı belleği geri verilir).
const CIZICI_BEKLEME: Duration = Duration::from_secs(20);

/// Koddan çizilen küçük simgeler.
#[derive(Clone, Copy)]
pub(in crate::raven) enum Simge {
    Oynat,
    Kalem,
    Klasor,
    Goz,
    Arti,
    Asagi,
    Saga,
}

pub(in crate::raven) fn simge(p: &egui::Painter, s: Simge, r: Rect, renk: Color32) {
    let b = r.width().min(r.height());
    let k = |x: f32, y: f32| pos2(r.left() + x * b, r.top() + y * b);
    let kalem = Stroke::new((b / 9.0).clamp(1.1, 1.8), renk);
    match s {
        Simge::Oynat => {
            p.add(Shape::closed_line(vec![k(0.22, 0.1), k(0.9, 0.5), k(0.22, 0.9)], kalem));
        }
        Simge::Kalem => {
            p.add(Shape::closed_line(vec![k(0.68, 0.08), k(0.92, 0.32), k(0.34, 0.9), k(0.08, 0.92), k(0.1, 0.66)], kalem));
            p.line_segment([k(0.56, 0.2), k(0.8, 0.44)], kalem);
        }
        Simge::Klasor => {
            p.add(Shape::closed_line(vec![k(0.06, 0.2), k(0.4, 0.2), k(0.5, 0.32), k(0.94, 0.32), k(0.94, 0.84), k(0.06, 0.84)], kalem));
        }
        Simge::Goz => {
            let m = r.center();
            p.add(Shape::closed_line((0..24).map(|i| m + Vec2::angled(i as f32 / 24.0 * std::f32::consts::TAU) * vec2(0.46 * b, 0.26 * b)).collect(), kalem));
            p.circle_filled(m, b * 0.13, renk);
        }
        Simge::Arti => {
            p.line_segment([k(0.5, 0.08), k(0.5, 0.92)], kalem);
            p.line_segment([k(0.08, 0.5), k(0.92, 0.5)], kalem);
        }
        Simge::Asagi => {
            p.add(Shape::line(vec![k(0.12, 0.32), k(0.5, 0.7), k(0.88, 0.32)], kalem));
        }
        Simge::Saga => {
            p.add(Shape::line(vec![k(0.32, 0.12), k(0.7, 0.5), k(0.32, 0.88)], kalem));
        }
    }
}

/// Küçük resim isteği.
struct Is {
    /// Önbellekteki anahtar (kartın resim yolu).
    anahtar: PathBuf,
    proje: bool,
    en: u32,
    boy: u32,
}

type Sonuc = (PathBuf, Option<egui::ColorImage>);

/// Bir küçük resmin durumu.
enum Resim {
    Yukleniyor,
    /// Üretilemedi (bozuk dosya, ffmpeg yok): boş yer kalır, yeniden denenmez.
    Yok,
    Var(egui::TextureHandle),
}

/// Kartların hareket durumu ve küçük resimleri.
pub(super) struct Canli {
    /// Görünüm değişince kartlar yeniden sırayla belirir.
    pub gecis: Instant,
    pub sira: usize,
    resimler: HashMap<PathBuf, Resim>,
    resim_geldi: HashMap<PathBuf, Instant>,
    video_is: Option<Sender<Is>>,
    proje_is: Option<Sender<Is>>,
    sonuc: (Sender<Sonuc>, Receiver<Sonuc>),
}

/// Diskteki önbellek klasörü.
fn onbellek_klasoru() -> PathBuf {
    raven_model::oturum::veri_klasoru().join("kucuk_resim")
}

/// Dosyanın o anki hâline bağlı önbellek adı: dosya değişince ad da değişir (FNV-1a).
fn onbellek_yolu(kaynak: &Path, en: u32, boy: u32) -> Option<PathBuf> {
    let m = std::fs::metadata(kaynak).ok()?;
    let zaman = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let metin = format!("{}|{}|{}|{en}x{boy}", kaynak.to_string_lossy().to_lowercase(), zaman, m.len());
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in metin.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    Some(onbellek_klasoru().join(format!("{h:016x}.jpg")))
}

fn renkli(r: image::RgbaImage) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([r.width() as usize, r.height() as usize], &r)
}

fn diskten(yol: &Path) -> Option<egui::ColorImage> {
    image::open(yol).ok().map(|r| renkli(r.into_rgba8()))
}

fn diske(yol: &Path, r: &image::RgbaImage) {
    let _ = std::fs::create_dir_all(onbellek_klasoru());
    let _ = image::DynamicImage::ImageRgba8(r.clone()).into_rgb8().save(yol);
}

/// Videonun 3. saniyesinden küçük resim (resim dosyasıysa doğrudan küçültülür). Kenar dolgusu yoktur.
fn video_karesi(yol: &Path, en: u32, boy: u32) -> Option<image::RgbaImage> {
    let uzanti = yol.extension().and_then(|u| u.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    if matches!(uzanti.as_str(), "jpg" | "jpeg" | "png" | "webp") {
        return Some(image::open(yol).ok()?.thumbnail(en, boy).into_rgba8());
    }
    let (vw, vh) = raven_model::dizin::video_boyutu(yol).unwrap_or((16, 9));
    let k = (en as f32 / vw as f32).min(boy as f32 / vh as f32);
    let (w, h) = (((vw as f32 * k) as u32).max(2) & !1, ((vh as f32 * k) as u32).max(2) & !1);
    let c = raven_gpu::pencresiz(&mut std::process::Command::new("ffmpeg"))
        .args(["-v", "error", "-nostdin", "-ss", "3", "-i"])
        .arg(yol)
        .args(["-frames:v", "1", "-vf", &format!("scale={w}:{h}"), "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
        .output()
        .ok()?;
    image::RgbaImage::from_raw(w, h, c.stdout)
}

/// Raven projesinden küçük resim: sürenin beşte biri (kısa videoda dörtte biri) anındaki kare.
fn proje_karesi(kareci: &mut Option<raven_calisma::calisma::Kareci>, yol: &Path, en: u32) -> Option<image::RgbaImage> {
    if kareci.is_none() {
        *kareci = raven_calisma::calisma::Kareci::yeni().ok();
    }
    let k = kareci.as_mut()?;
    let sure = raven_model::Proje::oku(yol).ok()?.sure();
    let t = (sure * if sure > 30.0 { 0.2 } else { 0.25 }).min((sure - 0.1).max(0.0));
    let sonuc = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| k.rgba(yol, t, en))).ok()?.ok();
    // Büyük dokular küçük resim için yüklendi: hemen bırak.
    k.cizici.unut();
    let (w, h, rgba) = sonuc?;
    image::RgbaImage::from_raw(w, h, rgba)
}

/// Küçük resim iş parçacığı: istekleri sırayla yapar, sonucu gönderir, pencereyi uyandırır.
fn isci(ctx: egui::Context, proje: bool, sonuc: Sender<Sonuc>) -> Sender<Is> {
    let (tx, rx) = channel::<Is>();
    let ad = if proje { "raven-kitaplik-proje" } else { "raven-kitaplik-video" };
    std::thread::Builder::new()
        .name(ad.into())
        .spawn(move || {
            let mut kareci = None;
            loop {
                let is = match rx.recv_timeout(CIZICI_BEKLEME) {
                    Ok(is) => is,
                    Err(RecvTimeoutError::Timeout) => {
                        // Uzun süre iş gelmedi: ekran kartı aygıtı bırakılır, sonraki isteğe kadar uyunur.
                        kareci = None;
                        match rx.recv() {
                            Ok(is) => is,
                            Err(_) => break,
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                let onbellek = onbellek_yolu(&is.anahtar, is.en, is.boy);
                let resim = match onbellek.as_deref().and_then(diskten) {
                    Some(r) => Some(r),
                    None => {
                        let r = if is.proje { proje_karesi(&mut kareci, &is.anahtar, is.en) } else { video_karesi(&is.anahtar, is.en, is.boy) };
                        if let (Some(r), Some(y)) = (&r, &onbellek) {
                            diske(y, r);
                        }
                        r.map(renkli)
                    }
                };
                if sonuc.send((is.anahtar, resim)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        })
        .ok();
    tx
}

impl Canli {
    pub fn yeni() -> Canli {
        Canli { gecis: Instant::now(), sira: 0, resimler: HashMap::new(), resim_geldi: HashMap::new(), video_is: None, proje_is: None, sonuc: channel() }
    }

    /// Gelen küçük resimleri dokuya çevirir.
    pub fn topla(&mut self, ctx: &egui::Context) {
        while let Ok((yol, resim)) = self.sonuc.1.try_recv() {
            let durum = match resim {
                Some(r) => Resim::Var(ctx.load_texture(format!("raven.kitaplik.{}", yol.display()), r, egui::TextureOptions::LINEAR)),
                None => Resim::Yok,
            };
            self.resimler.insert(yol, durum);
        }
    }

    pub fn unut(&mut self, yol: &Path) {
        self.resimler.remove(yol);
        self.resim_geldi.remove(yol);
    }

    pub fn hepsini_unut(&mut self) {
        self.resimler.clear();
        self.resim_geldi.clear();
    }

    /// Resim daha önce istenmediyse ister.
    fn iste(&mut self, ctx: &egui::Context, anahtar: &Path, proje: bool, alan: Vec2) {
        if self.resimler.contains_key(anahtar) {
            return;
        }
        self.resimler.insert(anahtar.to_path_buf(), Resim::Yukleniyor);
        let (en, boy) = ((alan.x * OLCEK) as u32, (if proje { alan.y } else { DIK.y } * OLCEK) as u32);
        let gonder = self.sonuc.0.clone();
        let kanal = if proje { &mut self.proje_is } else { &mut self.video_is };
        let tx = kanal.get_or_insert_with(|| isci(ctx.clone(), proje, gonder));
        let _ = tx.send(Is { anahtar: anahtar.to_path_buf(), proje, en, boy });
    }

    /// `i`. öğenin belirme oranı (0..1): sırayla, aşağıdan yükselerek.
    pub fn belirme(&self, i: usize) -> f32 {
        let u = ((self.gecis.elapsed().as_secs_f32() - i.min(24) as f32 * 0.022) / 0.3).clamp(0.0, 1.0);
        1.0 - (1.0 - u).powi(3)
    }
}

/// "9 Ara 2026" (Türkiye saati); bugünse "Bugün 07:05".
pub(super) fn tarih(t: SystemTime) -> String {
    fn aylar() -> [&'static str; 12] {
        [tl!("Jan"), tl!("Feb"), tl!("Mar"), tl!("Apr"), tl!("May"), tl!("Jun"), tl!("Jul"), tl!("Aug"), tl!("Sep"), tl!("Oct"), tl!("Nov"), tl!("Dec")]
    }
    let sn = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + 3 * 3600;
    let simdi = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + 3 * 3600;
    if sn.div_euclid(86400) == simdi.div_euclid(86400) {
        return tlf!("Today {time}", time = format!("{:02}:{:02}", sn.rem_euclid(86400) / 3600, sn.rem_euclid(3600) / 60));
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
    format!("{gun} {} {yil}", aylar()[(ay - 1).clamp(0, 11) as usize])
}

fn sure_yazi(t: f64) -> String {
    let s = t.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// Karttaki düğme: simge (varsa) + yazı. `renk` `None` ise sönük.
fn dugme(ui: &Ui, p: &egui::Painter, id: egui::Id, r: Rect, isaret: Option<Simge>, metin: &str, renk: Option<Color32>) -> egui::Response {
    let y = ui.interact(r, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = ui.ctx().animate_bool_with_time(y.id, y.hovered(), 0.1);
    let dolu = match renk {
        Some(c) => karis(c.gamma_multiply(0.22), c, h),
        None => karis(KART2, CIZGI, h),
    };
    let ic = if renk.is_some() && h > 0.5 { ZEMIN } else { YAZI };
    p.rect_filled(r.shrink(if y.is_pointer_button_down_on() { 1.5 } else { 0.0 }), CornerRadius::same(8), dolu);
    let yazi = p.layout_no_wrap(metin.to_string(), kalin(ui.ctx(), 12.0), ic);
    let simgeli = isaret.is_some() && !metin.is_empty();
    let en = yazi.size().x + if simgeli { 18.0 } else { 0.0 };
    let sol = r.center().x - en / 2.0;
    if let Some(s) = isaret {
        let x = if simgeli { sol + 5.0 } else { r.center().x };
        simge(p, s, Rect::from_center_size(pos2(x, r.center().y), Vec2::splat(10.0)), ic);
    }
    if !metin.is_empty() {
        p.galley(pos2(sol + if simgeli { 18.0 } else { 0.0 }, r.center().y - yazi.size().y / 2.0), yazi, ic);
    }
    y
}

/// Basılamayan düğme: soluk çerçeve, soluk yazı. Tıklanırsa çağıran nedenini söyler.
fn dugme_pasif(ui: &Ui, p: &egui::Painter, id: egui::Id, r: Rect, isaret: Option<Simge>, metin: &str) -> egui::Response {
    let y = ui.interact(r, id, Sense::click()).on_hover_cursor(egui::CursorIcon::NotAllowed);
    p.rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, CIZGI), StrokeKind::Inside);
    let renk = SONUK.gamma_multiply(0.7);
    let yazi = p.layout_no_wrap(metin.to_string(), kalin(ui.ctx(), 12.0), renk);
    let en = yazi.size().x + if isaret.is_some() { 18.0 } else { 0.0 };
    let sol = r.center().x - en / 2.0;
    if let Some(s) = isaret {
        simge(p, s, Rect::from_center_size(pos2(sol + 5.0, r.center().y), Vec2::splat(10.0)), renk);
    }
    p.galley(pos2(sol + if isaret.is_some() { 18.0 } else { 0.0 }, r.center().y - yazi.size().y / 2.0), yazi, renk);
    y
}

/// Projenin kendi MP4'ü yokken İzle'nin söylediği.
fn mp4_yok() -> &'static str {
    tl!("This project has no MP4. Go to Edit first, then export, or extract one with \"Get MP4\" in the old editor.")
}

fn cip(ui: &Ui, p: &egui::Painter, sol_ust: egui::Pos2, yazi: &str, zemin: Color32, renk: Color32, sagdan: bool) {
    let g = p.layout_no_wrap(yazi.to_string(), kalin(ui.ctx(), 10.5), renk);
    let boy = g.size() + vec2(11.0, 5.0);
    let r = Rect::from_min_size(if sagdan { sol_ust - vec2(boy.x, 0.0) } else { sol_ust }, boy);
    p.rect_filled(r, CornerRadius::same(5), zemin);
    p.galley(r.min + vec2(5.5, 2.5), g, renk);
}

impl Kitaplik {
    fn kapagi_ac(&mut self, ui: &Ui, k: &Kayit, istekler: &mut Vec<Istek>) {
        match k.kapak.as_ref().and_then(|y| image::open(y).ok()) {
            Some(r) => {
                let doku = ui.ctx().load_texture("raven.kitaplik.buyuk_kapak", renkli(r.into_rgba8()), egui::TextureOptions::LINEAR);
                self.pencere = Some(Pencere::Kapak(k.ad.clone(), doku));
            }
            None => istekler.push(Istek::Bildir(tl!("This old video has no MP4 or cover.").into())),
        }
    }

    /// Resme tıklama: izlenebiliyorsa izle, yoksa projeyi aç ya da kapağı göster.
    fn asil_is(&mut self, ui: &Ui, k: &Kayit, istekler: &mut Vec<Istek>) {
        if let Some(y) = &k.izle {
            izle(y, &k.ad, istekler);
        } else if k.proje.is_some() {
            istekler.push(Istek::Duzenle(k.yol.clone()));
        } else {
            self.kapagi_ac(ui, k, istekler);
        }
    }

    pub(super) fn kart(&mut self, ui: &mut Ui, k: &Kayit, istekler: &mut Vec<Istek>) {
        let alan = if short_mu(k) { DIK } else { RESIM };
        let (r0, y) = ui.allocate_exact_size(vec2(alan.x, alan.y + ALT), Sense::click_and_drag());
        let sira = self.canli.sira;
        self.canli.sira += 1;
        if !ui.is_rect_visible(r0) {
            return;
        }
        let ctx = ui.ctx().clone();
        let gorsel = k.kapak.clone().unwrap_or_else(|| k.yol.clone());
        self.canli.iste(&ctx, &gorsel, k.proje.is_some() && k.kapak.is_none(), alan);
        let belir = self.canli.belirme(sira);
        let ustunde = ui.rect_contains_pointer(r0) && self.pencere.is_none() && self.suruklenen.is_none();
        let h = ctx.animate_bool_with_time(y.id.with("ust"), ustunde, 0.16);
        let r = r0.translate(vec2(0.0, (1.0 - belir) * 18.0 - 4.0 * h));
        let mut p = ui.painter().clone();
        p.multiply_opacity(belir);
        if belir < 1.0 {
            ctx.request_repaint();
        }
        if h > 0.0 {
            let golge = egui::epaint::Shadow { offset: [0, 10], blur: 22, spread: 1, color: Color32::from_black_alpha((150.0 * h) as u8) };
            p.add(golge.as_shape(r, CornerRadius::same(11)));
        }
        p.rect_filled(r, CornerRadius::same(11), karis(KART, KART2, h));
        let resim = Rect::from_min_size(r.min, alan);
        p.rect_filled(resim, CornerRadius::same(11), Color32::from_rgb(6, 7, 12));
        let resim_p = p.with_clip_rect(resim.intersect(ui.clip_rect()));
        match self.canli.resimler.get(&gorsel) {
            Some(Resim::Var(d)) => {
                let gelis = *self.canli.resim_geldi.entry(gorsel.clone()).or_insert_with(Instant::now);
                let a = (gelis.elapsed().as_secs_f32() / 0.35).min(1.0);
                if a < 1.0 {
                    ctx.request_repaint();
                }
                let boy = d.size_vec2();
                // Üstüne gelince resim hafifçe yaklaşır.
                let o = (alan.x / boy.x).min(alan.y / boy.y) * (1.0 + 0.055 * h);
                resim_p.image(d.id(), Rect::from_center_size(resim.center(), boy * o), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(a));
            }
            Some(Resim::Yukleniyor) => {
                // Yüklenirken üstünden ışık geçen boş yer.
                let t = ui.input(|i| i.time) as f32;
                let x = resim.left() - 90.0 + (t * 0.8).fract() * (resim.width() + 180.0);
                for (kayma, alfa) in [(0.0, 10u8), (18.0, 18), (36.0, 10)] {
                    resim_p.rect_filled(Rect::from_min_size(pos2(x + kayma, resim.top()), vec2(18.0, resim.height())), CornerRadius::ZERO, Color32::from_white_alpha(alfa));
                }
                ctx.request_repaint_after(Duration::from_millis(40));
            }
            _ => {}
        }

        if k.izle.is_none() {
            cip(ui, &p, resim.min + vec2(7.0, 7.0), tl!("NO MP4"), Color32::from_black_alpha(190), SONUK, false);
        }
        if let Some(s) = k.sure.or(k.proje).filter(|s| *s >= 1.0) {
            cip(ui, &p, pos2(resim.right() - 7.0, resim.bottom() - 25.0), &sure_yazi(s), Color32::from_black_alpha(185), YAZI, true);
        }

        let sigan = if short_mu(k) { 19 } else { 29 };
        let ad: String = if k.ad.chars().count() > sigan { k.ad.chars().take(sigan - 1).chain(['…']).collect() } else { k.ad.clone() };
        let yazi_p = p.with_clip_rect(r.intersect(ui.clip_rect()));
        yazi_p.text(r.min + vec2(10.0, alan.y + 8.0), Align2::LEFT_TOP, ad, kalin(&ctx, 13.0), YAZI);
        let bilgi = if k.izle.is_none() { tarih(k.degisme) } else { format!("{:.0} MB · {}", k.mb, tarih(k.degisme)) };
        yazi_p.text(r.min + vec2(10.0, alan.y + 28.0), Align2::LEFT_TOP, bilgi, super::font(11.0), SONUK);

        // Her videoda aynı iki düğme: İzle ve Düzenle. Dar (Shorts) kartta klasör sağ tıkta kalır.
        let ust = r.min.y + alan.y + 51.0;
        let izlenir = k.izle.is_some();
        // Projenin kendi MP4'ü yoksa İzle yerinde durur ama basılamaz (başka bir video asla açılmaz).
        let izle_pasif = !izlenir && k.proje.is_some();
        let duzenlenir = k.proje.is_some() || izlenir;
        let ikili = (izlenir || izle_pasif) && duzenlenir;
        let klasorlu = !(ikili && short_mu(k));
        let en = alan.x - 16.0 - if klasorlu { 36.0 } else { 0.0 };
        let tek = vec2(if ikili { (en - 6.0) / 2.0 } else { en }, 30.0);
        let mut x = r.left() + 8.0;
        let mut yer = || {
            let r = Rect::from_min_size(pos2(x, ust), tek);
            x += tek.x + 6.0;
            r
        };
        let simgeli = !(ikili && short_mu(k));
        let s = |s: Simge| simgeli.then_some(s);
        let izle_y = izlenir.then(|| dugme(ui, &p, y.id.with("izle"), yer(), s(Simge::Oynat), tl!("Watch"), Some(CAM)));
        let pasif_y = izle_pasif.then(|| dugme_pasif(ui, &p, y.id.with("izle"), yer(), s(Simge::Oynat), tl!("Watch")).on_hover_text(mp4_yok()));
        let duzen_y = duzenlenir.then(|| dugme(ui, &p, y.id.with("duzen"), yer(), s(Simge::Kalem), tl!("Edit"), Some(MOR)));
        let kapak_y = (!izlenir && !duzenlenir).then(|| dugme(ui, &p, y.id.with("kapak"), yer(), Some(Simge::Goz), tl!("View cover"), None));
        let klasor_y = klasorlu.then(|| {
            let yer = Rect::from_min_size(pos2(r.left() + alan.x - 38.0, ust), Vec2::splat(30.0));
            dugme(ui, &p, y.id.with("klasor"), yer, Some(Simge::Klasor), "", None).on_hover_text(tl!("Show in folder"))
        });
        // Otomasyon kimlikleri: `raven.library.card.<sıra>.edit` gibi.
        let kimlik = |ek: &str| format!("raven.library.card.{sira}.{ek}");
        super::super::kabuk::erisim(ui, &y, &kimlik("open"), &k.ad, egui::accesskit::Role::Button, None);
        if let Some(d) = &duzen_y {
            super::super::kabuk::erisim(ui, d, &kimlik("edit"), &tlf!("Edit {name}", name = k.ad), egui::accesskit::Role::Button, None);
        }
        if let Some(d) = &izle_y {
            super::super::kabuk::erisim(ui, d, &kimlik("watch"), &format!("{} izle", k.ad), egui::accesskit::Role::Button, None);
        }
        let vurgu = if duzenlenir || k.mp4_var { CAM } else { SONUK };
        p.rect_stroke(r, CornerRadius::same(11), Stroke::new(1.0 + 0.3 * h, karis(CIZGI, vurgu, h)), StrokeKind::Inside);

        if y.drag_started() {
            self.suruklenen = Some(k.anahtar.clone());
        }
        y.dnd_set_drag_payload(k.anahtar.clone());
        let tiklandi = |r: &Option<egui::Response>| r.as_ref().is_some_and(egui::Response::clicked);
        let izlenen = k.izle.clone().unwrap_or_else(|| k.yol.clone());
        if tiklandi(&klasor_y) {
            goster(&izlenen);
        } else if tiklandi(&pasif_y) {
            istekler.push(Istek::Bildir(mp4_yok().into()));
        } else if tiklandi(&duzen_y) {
            match (&k.proje, &k.izle) {
                (Some(_), _) => istekler.push(Istek::Duzenle(k.yol.clone())),
                (None, Some(v)) => istekler.push(Istek::VideoDuzenle(v.clone(), k.ad.clone())),
                (None, None) => {}
            }
        } else if tiklandi(&izle_y) || tiklandi(&kapak_y) || y.clicked() {
            self.asil_is(ui, k, istekler);
        }
        y.context_menu(|ui| {
            if k.proje.is_some() {
                if ui.button(tl!("Open in new editor")).clicked() {
                    istekler.push(Istek::Duzenle(k.yol.clone()));
                    ui.close();
                }
                if ui.button(tl!("Open in old editor")).on_hover_text(tl!("Scene editing is in the old Raven Video Editor")).clicked() {
                    istekler.push(Istek::EskiEditor(k.yol.clone()));
                    ui.close();
                }
                ui.separator();
            }
            ui.menu_button(tl!("Move"), |ui| {
                let kategoriler: Vec<String> = self.agac_verisi().into_keys().collect();
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    for c in kategoriler {
                        if ui.button(c.replace('/', " › ")).clicked() {
                            let r = kutuphane::tasi(&k.anahtar, &c);
                            self.uygula(ui.ctx(), r, istekler);
                            ui.close();
                        }
                    }
                });
            });
            if ui.button(tl!("Hide from list")).clicked() {
                let r = kutuphane::gizle(&k.anahtar, true);
                self.uygula(ui.ctx(), r, istekler);
                istekler.push(Istek::Bildir(tl!("Hidden. To bring it back, tell the AI.").into()));
                ui.close();
            }
            if ui.button(tl!("Show in folder")).clicked() {
                goster(&k.yol);
                ui.close();
            }
        });
    }
}

/// MP4'ü sistemin varsayılan oynatıcısında açar.
fn izle(yol: &Path, ad: &str, istekler: &mut Vec<Istek>) {
    match std::process::Command::new("explorer").arg(yol).spawn() {
        Ok(_) => istekler.push(Istek::Bildir(tlf!("Opening {ad}", ad))),
        Err(e) => istekler.push(Istek::Bildir(tlf!("Could not open {ad}: {e}", ad, e))),
    }
}
