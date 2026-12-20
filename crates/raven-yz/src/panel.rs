//! Sağ panel: yapay zekâ sohbeti, sohbet uygulaması düzeninde. Üstte model seçici ve yeni sohbet, ortada
//! balonlar (senin mesajın sağda mor, yardımcının cevabı solda), araç çağrıları katlanabilir çip; altta yuvarlak
//! yazı kutusu. Boş sohbette açık sekmeye göre öneri çipleri çıkar.
//!
//! Panel görünmezken hiçbir şey çizmez; akış gelince alt süreç `request_repaint()` ile pencereyi uyandırır.
//! Kurulu yapay zekâ programlarının tespiti arka planda yapılır, açılışta pencere donmaz.

use raven_dil::{t, tf};
use crate::baglam::Baglam;
use crate::olay::Olay;
use crate::oturum::{Akis, Icerik, Oturum};
use crate::saglayici::{self, Kurulum, Saglayici};
use crate::tema::{self, CAM, HATA, KEHRIBAR, MOR, PANEL, SONUK, YAZI};
use egui::{Align2, Color32, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

const KART: Color32 = Color32::from_rgb(24, 27, 40);
const KART2: Color32 = Color32::from_rgb(33, 37, 54);
const CIZGI: Color32 = Color32::from_rgb(38, 43, 62);

mod s {
    pub const YENI: &str = "\u{E710}";
    pub const GONDER: &str = "\u{E724}";
    pub const DUR: &str = "\u{E71A}";
    pub const YILDIZ: &str = "\u{E735}";
    pub const ARAC: &str = "\u{E90F}";
    pub const TAMAM: &str = "\u{E73E}";
    pub const HATA: &str = "\u{E783}";
    pub const ASAGI: &str = "\u{E70D}";
    pub const SAG: &str = "\u{E76C}";
}

pub struct YzDurumu {
    pub oturum: Oturum,
    pub kurulumlar: Vec<Kurulum>,
    pub girdi: String,
    pub akis: Option<Akis>,
    pub durum_yazi: Option<String>,
    tespit: Option<Receiver<Vec<Kurulum>>>,
}

impl YzDurumu {
    pub fn yeni() -> Self {
        Self::yeni_klasorle(std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
    }

    pub fn yeni_klasorle(klasor: PathBuf) -> Self {
        // Kurulum tespiti (`--version` çağrıları) birkaç saniye sürebilir: arka planda.
        let (gonder, al) = channel();
        std::thread::spawn(move || {
            let _ = gonder.send(saglayici::hepsini_tespit_et());
        });
        YzDurumu { oturum: Oturum::yeni(Saglayici::Claude, klasor), kurulumlar: Vec::new(), girdi: String::new(), akis: None, durum_yazi: None, tespit: Some(al) }
    }

    fn tespit_topla(&mut self, ctx: &egui::Context) {
        let Some(al) = &self.tespit else { return };
        match al.try_recv() {
            Ok(k) => {
                self.kurulumlar = k;
                self.tespit = None;
                // Claude kurulu değilse kurulu ilk sağlayıcıya geç.
                if !self.kurulu(self.oturum.saglayici)
                    && self.oturum.ogeler.is_empty()
                    && let Some(s) = self.kurulumlar.iter().find(|k| k.kurulu).map(|k| k.saglayici)
                {
                    self.saglayici_degistir(s);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
            Err(_) => self.tespit = None,
        }
    }

    pub fn kurulum(&self, s: Saglayici) -> Option<&Kurulum> {
        self.kurulumlar.iter().find(|k| k.saglayici == s)
    }

    pub fn kurulu(&self, s: Saglayici) -> bool {
        self.kurulum(s).is_some_and(|k| k.kurulu)
    }

    pub fn klasor_ata(&mut self, klasor: impl AsRef<Path>) {
        self.oturum.klasor_ata(klasor);
    }

    pub fn baglam_ayarla(&mut self, baglam: Baglam) {
        self.oturum.baglam = baglam;
    }

    pub fn yeni_oturum(&mut self) {
        if self.akis.is_some() {
            return;
        }
        let sag = self.oturum.saglayici;
        let model = self.oturum.model.clone();
        let klasor = self.oturum.klasor.clone();
        let baglam = self.oturum.baglam.clone();
        let mut o = Oturum::yeni(sag, klasor);
        o.model = model;
        o.baglam = baglam;
        self.oturum = o;
        self.girdi.clear();
        self.durum_yazi = None;
    }

    pub fn saglayici_degistir(&mut self, s: Saglayici) {
        if self.akis.is_some() || self.oturum.saglayici == s {
            return;
        }
        let klasor = self.oturum.klasor.clone();
        let baglam = self.oturum.baglam.clone();
        let mut o = Oturum::yeni(s, klasor);
        o.baglam = baglam;
        self.oturum = o;
        self.durum_yazi = None;
    }

    /// Girdiyi gönderir. Boş mesaj ya da süren tur varsa false döner.
    pub fn gonder(&mut self, ctx: egui::Context) -> bool {
        if self.akis.is_some() {
            return false;
        }
        let mesaj = self.girdi.trim().to_string();
        if mesaj.is_empty() {
            return false;
        }
        if self.tespit.is_some() {
            self.durum_yazi = Some(t!("checking the AI programs, try again shortly", "yapay zekâ programları kontrol ediliyor, birazdan tekrar dene").into());
            return false;
        }
        if !self.kurulu(self.oturum.saglayici) {
            let m = t!("{} is not installed on this computer", "{} bu bilgisayarda kurulu değil", self.oturum.saglayici.ad());
            self.durum_yazi = Some(m.clone());
            self.oturum.ogeler.push(Icerik::Hata(m));
            return false;
        }
        match self.oturum.baslat(&mesaj, Some(ctx)) {
            Ok(a) => {
                self.akis = Some(a);
                self.girdi.clear();
                self.durum_yazi = None;
                true
            }
            Err(e) => {
                let m = format!("{e:#}");
                self.durum_yazi = Some(m.clone());
                self.oturum.ogeler.push(Icerik::Hata(m));
                false
            }
        }
    }

    /// Deneme ve ekran görüntüsü için örnek sohbet.
    pub fn ornek_doldur(&mut self) {
        self.oturum.ogeler = vec![
            Icerik::Kullanici(t!("Check the scenes in the Kasımpaşa project. Is any player cut off or floating?", "Kasımpaşa projesindeki sahneleri denetle, kesik ya da havada duran oyuncu var mı?").into()),
            Icerik::Arac { kimlik: Some("1".into()), ad: "Bash".into(), ozet: "raven denetle --yerlesim Kasimpasa.raven.json".into(), sonuc: Some("12 sahne, 0 sorun".into()), hata: false, acik: false },
            Icerik::AjanMetin(t!("I checked all 12 scenes. No cut drawings, floating or overlapping players. The font file is also in the project.\n\nWant me to pull out the frame of the castle scene at second 43?", "12 sahnenin hepsine baktım. Kesik çizim, havada duran ya da üst üste binen oyuncu yok. Font dosyası da projede duruyor.\n\nİstersen 43. saniyedeki kale sahnesinin karesini çıkarıp gösterebilirim.").into()),
            Icerik::Kullanici(t!("Yes, show it.", "Evet, göster.").into()),
            Icerik::Arac { kimlik: Some("2".into()), ad: "Bash".into(), ozet: "raven kare 43.8 Kasimpasa.raven.json".into(), sonuc: None, hata: false, acik: false },
        ];
    }
}

/// Basit Markdown: **kalın** ve satır başı "- " madde. Geri kalanı düz yazı.
fn zengin_yazi(metin: &str, boyut: f32, renk: Color32, en: f32) -> egui::text::LayoutJob {
    let mut is = egui::text::LayoutJob { wrap: egui::text::TextWrapping { max_width: en, ..Default::default() }, ..Default::default() };
    let duz = egui::TextFormat { font_id: tema::font(boyut), color: renk, line_height: Some(boyut * 1.45), ..Default::default() };
    let kalin = egui::TextFormat { font_id: tema::kalin(boyut), ..duz.clone() };
    for (si, satir) in metin.split('\n').enumerate() {
        if si > 0 {
            is.append("\n", 0.0, duz.clone());
        }
        let (on, govde) = if let Some(g) = satir.strip_prefix("- ").or_else(|| satir.strip_prefix("* ")) { ("•  ", g) } else { ("", satir) };
        if !on.is_empty() {
            is.append(on, 0.0, duz.clone());
        }
        for (pi, parca) in govde.split("**").enumerate() {
            if !parca.is_empty() {
                is.append(parca, 0.0, if pi % 2 == 1 { kalin.clone() } else { duz.clone() });
            }
        }
    }
    is
}

fn oneriler(sekme: &str) -> Vec<&'static str> {
    match sekme.to_lowercase().as_str() {
        s if s.contains("ses") => vec![t!("Normalize this audio to -14 LUFS", "Bu sesi -14 LUFS'a normalleştir"), t!("Split the speaker parts into separate files", "Spiker konuşmalarını ayrı dosyalara kes"), t!("Trim the silence at the start and end", "Baştaki ve sondaki sessizliği kırp")],
        s if s.contains("indir") => vec![t!("Download this link as MP3", "Bu bağlantıyı MP3 olarak indir"), t!("Download the match highlights in 1080p", "Maç özetini 1080p indir"), t!("Download the playlist in order", "Oynatma listesini sırayla indir")],
        s if s.contains("görsel") || s.contains("gorsel") => vec![t!("Convert the PNGs in this folder to WEBP", "Bu klasördeki PNG'leri WEBP yap"), t!("Cut the figures from the drawing page", "Çizim sayfasındaki figürleri kes"), "Magenta zemini temizle"],
        s if s.contains("disk") => vec![t!("What takes up the most space on the C: drive?", "C: diskinde en çok yer kaplayanlar ne?"), t!("Find caches that are safe to delete", "Güvenle silinebilecek önbellekleri bul"), t!("Find duplicate videos", "Kopya videoları bul")],
        _ => vec![t!("Build the highlights video for this match", "Bu maçın özet videosunu kur"), t!("Check the scenes in the project", "Projedeki sahneleri denetle"), t!("Show the frame at second 43", "43. saniyenin karesini göster")],
    }
}

fn model_secici(ui: &mut Ui, d: &mut YzDurumu, calisiyor: bool) {
    let sag = d.oturum.saglayici;
    let model = d.oturum.saglayici.model_yazi(&d.oturum.model);
    let yazi = format!("{}  ·  {}", sag.ad(), model);
    let g = ui.painter().layout_no_wrap(yazi.clone(), tema::kalin(12.5), YAZI);
    let (r, y) = ui.allocate_exact_size(vec2(g.size().x + 44.0, 30.0), Sense::click());
    let h = ui.ctx().animate_bool_with_time(y.id, y.hovered(), 0.08);
    ui.painter().rect_filled(r, CornerRadius::same(15), tema::karis(KART, KART2, h));
    let renk = if d.tespit.is_some() { SONUK } else if d.kurulu(sag) { CAM } else { HATA };
    ui.painter().circle_filled(pos2(r.left() + 14.0, r.center().y), 4.0, renk);
    ui.painter().galley(pos2(r.left() + 24.0, r.center().y - g.size().y / 2.0), g, YAZI);
    ui.painter().text(pos2(r.right() - 12.0, r.center().y), Align2::CENTER_CENTER, s::ASAGI, tema::simge_font(9.0), SONUK);
    let durum_ipucu = if d.tespit.is_some() { t!("checking", "kontrol ediliyor").to_string() } else { d.kurulum(sag).and_then(|k| k.surum.clone()).unwrap_or_else(|| t!("not installed", "kurulu değil").into()) };
    let y = y.on_hover_text(format!("{} ({durum_ipucu})", sag.ad()));
    if calisiyor {
        return;
    }
    egui::Popup::menu(&y).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_min_width(220.0);
        let mut sec: Option<(Saglayici, String)> = None;
        for sg in Saglayici::hepsi() {
            let kurulu = d.kurulu(sg);
            ui.label(RichText::new(if kurulu || d.tespit.is_some() { sg.ad().to_string() } else { t!("{}  (not installed)", "{}  (kurulu değil)", sg.ad()) }).font(tema::kalin(12.0)).color(if kurulu { SONUK } else { SONUK.gamma_multiply(0.5) }));
            for m in sg.modeller() {
                let ad = if m.is_empty() { t!("default", "varsayılan").to_string() } else { (*m).to_string() };
                let secili = d.oturum.saglayici == sg && d.oturum.model == *m;
                if ui.add_enabled(kurulu, egui::Button::selectable(secili, format!("    {ad}"))).clicked() {
                    sec = Some((sg, (*m).to_string()));
                }
            }
            ui.add_space(4.0);
        }
        if let Some((sg, m)) = sec {
            d.saglayici_degistir(sg);
            d.oturum.model = m;
            ui.close();
        }
    });
}

fn kullanici_balonu(ui: &mut Ui, metin: &str) {
    let en = ui.available_width();
    let max = (en * 0.82).max(120.0);
    let is = zengin_yazi(metin, 13.0, Color32::WHITE, max - 24.0);
    let g = ui.painter().layout_job(is);
    let boy = g.size() + vec2(24.0, 18.0);
    let (r, _) = ui.allocate_exact_size(vec2(en, boy.y), Sense::hover());
    let balon = Rect::from_min_size(pos2(r.right() - boy.x, r.top()), boy);
    ui.painter().rect_filled(balon, CornerRadius { nw: 14, ne: 14, sw: 14, se: 4 }, Color32::from_rgb(92, 76, 190));
    ui.painter().galley(balon.min + vec2(12.0, 9.0), g, Color32::WHITE);
}

fn ajan_mesaji(ui: &mut Ui, metin: &str) {
    let en = ui.available_width();
    let is = zengin_yazi(metin, 13.0, YAZI, en - 34.0);
    let g = ui.painter().layout_job(is);
    let (r, _) = ui.allocate_exact_size(vec2(en, g.size().y + 4.0), Sense::hover());
    let avatar = pos2(r.left() + 11.0, r.top() + 10.0);
    ui.painter().circle_filled(avatar, 11.0, tema::karis(KART2, MOR, 0.45));
    ui.painter().text(avatar, Align2::CENTER_CENTER, s::YILDIZ, tema::simge_font(10.0), Color32::WHITE);
    ui.painter().galley(pos2(r.left() + 32.0, r.top() + 1.0), g, YAZI);
}

/// Araç çağrısı: tek satırlık çip; tıklayınca sonucu açılır.
fn arac_cipi(ui: &mut Ui, ad: &str, ozet: &str, sonuc: Option<&str>, hata: bool, acik: &mut bool) {
    let en = ui.available_width();
    let (r, y) = ui.allocate_exact_size(vec2(en, 30.0), Sense::click());
    let h = ui.ctx().animate_bool_with_time(y.id, y.hovered(), 0.08);
    let kutu = Rect::from_min_max(pos2(r.left() + 32.0, r.top()), r.max);
    ui.painter().rect_filled(kutu, CornerRadius::same(8), tema::karis(KART, KART2, h));
    let (simge, renk) = match (sonuc, hata) {
        (None, _) => (s::ARAC, KEHRIBAR),
        (Some(_), true) => (s::HATA, HATA),
        (Some(_), false) => (s::TAMAM, CAM),
    };
    let sx = kutu.left() + 14.0;
    if sonuc.is_none() {
        // Dönen nokta: araç sürüyor.
        let t = ui.ctx().input(|i| i.time) as f32 * 5.0;
        let c = pos2(sx, kutu.center().y);
        ui.painter().circle_stroke(c, 6.0, Stroke::new(1.5, KART2));
        ui.painter().circle_filled(c + vec2(t.cos(), t.sin()) * 6.0, 2.2, renk);
        ui.ctx().request_repaint();
    } else {
        ui.painter().text(pos2(sx, kutu.center().y), Align2::CENTER_CENTER, simge, tema::simge_font(10.0), renk);
    }
    let yazi = if ozet.is_empty() { ad.to_string() } else { format!("{ad}  ·  {ozet}") };
    let g = ui.painter().layout_no_wrap(yazi, egui::FontId::monospace(11.5), tema::karis(SONUK, YAZI, h));
    ui.painter().with_clip_rect(Rect::from_min_max(kutu.min, pos2(kutu.right() - 26.0, kutu.bottom()))).galley(pos2(kutu.left() + 28.0, kutu.center().y - g.size().y / 2.0), g, SONUK);
    if sonuc.is_some() {
        ui.painter().text(pos2(kutu.right() - 13.0, kutu.center().y), Align2::CENTER_CENTER, if *acik { s::ASAGI } else { s::SAG }, tema::simge_font(9.0), SONUK);
    }
    if y.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && sonuc.is_some() {
        *acik = !*acik;
    }
    if *acik && let Some(son) = sonuc {
        egui::Frame::new().fill(Color32::from_rgb(12, 13, 21)).corner_radius(8).inner_margin(egui::Margin { left: 10, right: 10, top: 8, bottom: 8 }).outer_margin(egui::Margin { left: 32, right: 0, top: 4, bottom: 0 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let kisa: String = son.chars().take(4000).collect();
            ui.label(RichText::new(kisa).font(egui::FontId::monospace(11.0)).color(if hata { HATA } else { SONUK }));
        });
    }
}

fn dusunuyor(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    let avatar = pos2(r.left() + 11.0, r.center().y);
    ui.painter().circle_filled(avatar, 11.0, tema::karis(KART2, MOR, 0.45));
    ui.painter().text(avatar, Align2::CENTER_CENTER, s::YILDIZ, tema::simge_font(10.0), Color32::WHITE);
    let t = ui.ctx().input(|i| i.time) as f32;
    for k in 0..3 {
        let a = ((t * 5.0 - k as f32 * 0.7).sin() * 0.5 + 0.5).powf(1.5);
        ui.painter().circle_filled(pos2(r.left() + 36.0 + k as f32 * 11.0, r.center().y - a * 3.0), 3.2, tema::karis(SONUK, YAZI, a));
    }
    ui.ctx().request_repaint();
}

/// Sağ panel. Panel görünmezse hemen döner ve hiçbir şey çizmez.
pub fn panel(ui: &mut Ui, d: &mut YzDurumu) {
    panel_ek(ui, d, |_| {});
}

/// Başlığın en sağına `ek` ile düğme (ör. kapat) eklenebilen panel.
pub fn panel_ek(ui: &mut Ui, d: &mut YzDurumu, ek: impl FnOnce(&mut Ui)) {
    if !ui.is_visible() {
        return;
    }
    let ctx = ui.ctx().clone();
    d.tespit_topla(&ctx);
    if let Some(akis) = &d.akis {
        let olaylar = akis.denenen();
        let calisiyor = akis.calisiyor();
        let mut bitis_geldi = false;
        for o in olaylar {
            if matches!(o, Olay::Bitis(_)) {
                bitis_geldi = true;
            }
            d.oturum.uygula(o);
        }
        if bitis_geldi || !calisiyor {
            d.akis = None;
        }
    }
    let calisiyor = d.akis.is_some();
    let alan = ui.max_rect();
    ui.painter().rect_filled(alan, CornerRadius::ZERO, PANEL);

    // ---- Başlık ----
    egui::Panel::top("yz_baslik").exact_size(52.0).frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(14, 0))).show_inside(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.label(RichText::new(t!("Assistant", "Yardımcı")).font(tema::kalin(15.0)).color(YAZI));
            ui.add_space(4.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ek(ui);
                let (r, y) = ui.allocate_exact_size(vec2(30.0, 30.0), if calisiyor { Sense::hover() } else { Sense::click() });
                let h = ui.ctx().animate_bool_with_time(y.id, y.hovered(), 0.08);
                ui.painter().rect_filled(r, CornerRadius::same(8), KART2.gamma_multiply(h));
                ui.painter().text(r.center(), Align2::CENTER_CENTER, s::YENI, tema::simge_font(13.0), tema::karis(SONUK, YAZI, h));
                if y.on_hover_text(t!("New chat", "Yeni sohbet")).clicked() {
                    d.yeni_oturum();
                }
                ui.add_space(4.0);
                model_secici(ui, d, calisiyor);
            });
        });
        let r = ui.max_rect();
        ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, CIZGI));
    });

    // ---- Yazı kutusu ----
    egui::Panel::bottom("yz_girdi").frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin { left: 12, right: 12, top: 8, bottom: 12 })).show_inside(ui, |ui| {
        if let Some(m) = &d.durum_yazi
            && !calisiyor
        {
            ui.label(RichText::new(m).font(tema::font(11.5)).color(HATA));
            ui.add_space(4.0);
        }
        let kutu_id = egui::Id::new("yz_girdi_kutu");
        let odak = ui.memory(|m| m.has_focus(kutu_id));
        let cerceve = egui::Frame::new().fill(KART).corner_radius(14).inner_margin(egui::Margin { left: 12, right: 8, top: 8, bottom: 8 }).stroke(Stroke::new(1.0, if odak { MOR.gamma_multiply(0.8) } else { CIZGI }));
        let mut gonder = false;
        cerceve.show(ui, |ui| {
            ui.horizontal(|ui| {
                let en = ui.available_width() - 42.0;
                let y = ui.add_sized(
                    vec2(en, 40.0),
                    egui::TextEdit::multiline(&mut d.girdi).id(kutu_id).hint_text(t!("Ask or request something…", "Bir şey sor ya da iste…")).font(tema::font(13.0)).frame(egui::Frame::NONE).desired_rows(2).interactive(!calisiyor),
                );
                if y.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift) {
                    while d.girdi.ends_with('\n') {
                        d.girdi.pop();
                    }
                    gonder = true;
                }
                let (r, b) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                let hazir = !d.girdi.trim().is_empty() || calisiyor;
                let h = ui.ctx().animate_bool_with_time(b.id, b.hovered() && hazir, 0.08);
                let renk = if calisiyor { HATA } else if hazir { tema::karis(MOR, Color32::from_rgb(166, 148, 255), h) } else { KART2 };
                ui.painter().circle_filled(r.center(), 16.0, renk);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, if calisiyor { s::DUR } else { s::GONDER }, tema::simge_font(13.0), if hazir { Color32::WHITE } else { SONUK });
                let b = b.on_hover_text(if calisiyor { t!("Stop", "Durdur") } else { t!("Send (Enter)", "Gönder (Enter)") });
                if b.clicked() {
                    if calisiyor {
                        if let Some(a) = &d.akis {
                            a.iptal();
                        }
                        d.durum_yazi = Some("durduruluyor…".into());
                    } else {
                        gonder = true;
                    }
                }
            });
        });
        if gonder && !calisiyor {
            d.gonder(ctx.clone());
        }
        let (giris, cikis, toplam) = d.oturum.token_ozeti();
        let mut bilgi = Vec::new();
        if let Some(t) = toplam {
            bilgi.push(match (giris, cikis) {
                (Some(g), Some(c)) => tf!("{t} tokens (in {g}, out {c})", "{t} token (giriş {g}, çıkış {c})"),
                _ => format!("{t} token"),
            });
        }
        if let Some(m) = d.oturum.maliyet {
            bilgi.push(format!("{m:.3} $"));
        }
        if !bilgi.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(bilgi.join("  ·  ")).font(tema::font(10.5)).color(SONUK.gamma_multiply(0.8)));
        }
    });

    // ---- Sohbet ----
    egui::CentralPanel::default().frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin { left: 12, right: 12, top: 12, bottom: 4 })).show_inside(ui, |ui| {
        if d.oturum.ogeler.is_empty() && !calisiyor {
            let r = ui.available_rect_before_wrap();
            ui.add_space((r.height() * 0.22).max(20.0));
            ui.vertical_centered(|ui| {
                let (c, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
                ui.painter().circle_filled(c.center(), 26.0, tema::karis(KART2, MOR, 0.35));
                ui.painter().text(c.center(), Align2::CENTER_CENTER, s::YILDIZ, tema::simge_font(22.0), Color32::WHITE);
                ui.add_space(10.0);
                ui.label(RichText::new(t!("What should we do?", "Ne yapalım?")).font(tema::kalin(16.0)).color(YAZI));
                ui.add_space(2.0);
                ui.label(RichText::new(t!("Knows Raven's commands and sees your project.", "Raven'ın komutlarını bilir, projeni görür.")).font(tema::font(12.0)).color(SONUK));
            });
            ui.add_space(18.0);
            let sekme = d.oturum.baglam.sekme.clone();
            for o in oneriler(&sekme) {
                let (r, y) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
                let h = ui.ctx().animate_bool_with_time(y.id, y.hovered(), 0.08);
                ui.painter().rect_filled(r, CornerRadius::same(10), tema::karis(KART, KART2, h));
                ui.painter().rect_stroke(r, CornerRadius::same(10), Stroke::new(1.0, CIZGI.gamma_multiply(1.0 - h)), StrokeKind::Inside);
                ui.painter().text(pos2(r.left() + 14.0, r.center().y), Align2::LEFT_CENTER, o, tema::font(12.5), tema::karis(SONUK, YAZI, 0.5 + h * 0.5));
                if y.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    d.girdi = (*o).to_string();
                    ui.memory_mut(|m| m.request_focus(egui::Id::new("yz_girdi_kutu")));
                }
                ui.add_space(6.0);
            }
            return;
        }
        egui::ScrollArea::vertical().id_salt("yz_sohbet").auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            let n = d.oturum.ogeler.len();
            for i in 0..n {
                match &mut d.oturum.ogeler[i] {
                    Icerik::Kullanici(m) => {
                        let m = m.clone();
                        kullanici_balonu(ui, &m);
                    }
                    Icerik::AjanMetin(m) => {
                        let m = m.clone();
                        ajan_mesaji(ui, &m);
                    }
                    Icerik::Arac { ad, ozet, sonuc, hata, acik, .. } => {
                        let (ad, ozet, sonuc, hata) = (ad.clone(), ozet.clone(), sonuc.clone(), *hata);
                        arac_cipi(ui, &ad, &ozet, sonuc.as_deref(), hata, acik);
                    }
                    Icerik::Hata(m) => {
                        let m = m.clone();
                        egui::Frame::new().fill(tema::karis(KART, HATA, 0.12)).corner_radius(10).inner_margin(10).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(m).font(tema::font(12.5)).color(HATA));
                        });
                    }
                }
            }
            let son_arac_suruyor = matches!(d.oturum.ogeler.last(), Some(Icerik::Arac { sonuc: None, .. }));
            if calisiyor && !son_arac_suruyor {
                dusunuyor(ui);
            }
        });
    });
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn zengin_yazi_kalin_ve_madde() {
        let is = zengin_yazi("**kalın** düz\n- madde", 13.0, YAZI, 200.0);
        let metin: String = is.text.clone();
        assert!(metin.contains("kalın düz"));
        assert!(metin.contains("•  madde"));
        assert!(!metin.contains("**"));
    }

    #[test]
    fn panel_bas_tan_cizilebilir() {
        let mut d = YzDurumu {
            oturum: Oturum::yeni(Saglayici::Claude, std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test_veri/gecici")),
            kurulumlar: Vec::new(),
            girdi: "merhaba".into(),
            akis: None,
            durum_yazi: None,
            tespit: None,
        };
        d.ornek_doldur();
        let ctx = egui::Context::default();
        let girdi = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(420.0, 820.0))), ..Default::default() };
        let mut cikan = ctx.run_ui(girdi, |ui| panel(ui, &mut d));
        assert!(!cikan.shapes.is_empty());
        cikan.textures_delta.clear();
    }

    #[test]
    fn oneriler_sekmeye_gore() {
        assert!(oneriler("Ses")[0].contains("LUFS"));
        assert!(oneriler("Disk")[0].contains("drive"));
        assert!(!oneriler("Video").is_empty());
    }
}
