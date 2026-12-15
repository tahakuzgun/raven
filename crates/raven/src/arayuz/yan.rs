//! Sağ panel: özellikler, sorunlar ve notlar. Agent control is available through MCP;
//! oradaki değişiklikler burada anında görünür.

use super::Istek;
use super::duzenleyici::Duzenleyici;
use super::tema::{self, simge};
use crate::calisma::{Kareci, degisme_zamani};
use eframe::egui::{self, CornerRadius, Key, Rect, Sense, Ui, Vec2, pos2};
use raven_model::Not;
use raven_model::oturum;
use raven_yardimci::{Kucuk, Onem, Sorun, denetim};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::SystemTime;

#[derive(Clone, Copy, PartialEq)]
enum Sekme {
    Ozellik,
    Sorunlar,
    Notlar,
}

struct Derin {
    gelen: Receiver<Vec<Sorun>>,
    ilerleme: Arc<AtomicU32>,
    dur: Arc<AtomicBool>,
}

pub struct Yan {
    sekme: Sekme,
    pub sorunlar: Vec<Sorun>,
    denetlendi: bool,
    derin: Option<Derin>,
    pub notlar: Vec<Not>,
    not_damga: Option<SystemTime>,
    /// Yazılmakta olan not: (an, x, y, metin, odak istendi mi).
    yeni_not: Option<(f64, f32, f32, String, bool)>,
    yol: PathBuf,
}

impl Yan {
    pub fn yeni(proje: &Path) -> Yan {
        Yan {
            sekme: Sekme::Ozellik,
            sorunlar: vec![],
            denetlendi: false,
            derin: None,
            notlar: oturum::notlar_oku(proje),
            not_damga: degisme_zamani(&oturum::notlar_yolu(proje)),
            yeni_not: None,
            yol: proje.to_path_buf(),
        }
    }

    pub fn ozellik_sekmesi(&mut self) {
        self.sekme = Sekme::Ozellik;
    }

    pub fn not_basla(&mut self, t: f64, x: f32, y: f32) {
        self.yeni_not = Some((t, x, y, String::new(), true));
        self.sekme = Sekme::Notlar;
    }

    pub fn iptal(&mut self) {
        if let Some(d) = &self.derin {
            d.dur.store(true, Ordering::Relaxed);
        }
    }

    fn yokla(&mut self) {
        let damga = degisme_zamani(&oturum::notlar_yolu(&self.yol));
        if damga != self.not_damga {
            self.not_damga = damga;
            self.notlar = oturum::notlar_oku(&self.yol);
        }
        if let Some(d) = &self.derin
            && let Ok(v) = d.gelen.try_recv()
        {
            self.sorunlar.extend(v);
            self.sorunlar.sort_by(|a, b| a.onem.cmp(&b.onem).then(a.t.total_cmp(&b.t)));
            self.derin = None;
        }
    }
}

fn sekmeler(d: &mut Duzenleyici, ui: &mut Ui) {
    let acik_not = d.yan.notlar.iter().filter(|n| !n.cozuldu).count();
    let hata = d.yan.sorunlar.iter().filter(|s| s.onem != Onem::Bilgi).count() + d.betikler.hatalar.len();
    let adlar = [
        (Sekme::Ozellik, "Inspector".to_string()),
        (Sekme::Sorunlar, if hata > 0 { format!("Issues {hata}") } else { "Issues".into() }),
        (Sekme::Notlar, if acik_not > 0 { format!("Notes {acik_not}") } else { "Notes".into() }),
    ];
    let (satir, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
    let en = satir.width() / adlar.len() as f32;
    let mut secili_x = 0.0;
    for (i, (s, ad)) in adlar.iter().enumerate() {
        let r = Rect::from_min_size(satir.min + Vec2::new(en * i as f32, 0.0), Vec2::new(en, 28.0));
        let y = ui.interact(r, ui.scope_id().with(("sekme", i)), Sense::click());
        if y.clicked() {
            d.yan.sekme = *s;
        }
        let secili = d.yan.sekme == *s;
        if secili {
            secili_x = en * i as f32;
        }
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, ad, tema::kalin(12.5), if secili || y.hovered() { tema::YAZI } else { tema::SONUK });
    }
    // Alt çizgi seçili sekmeye kayarak gider.
    let x = ui.ctx().animate_value_with_time(ui.scope_id().with("sekme_cizgisi"), secili_x, 0.18);
    ui.painter().rect_filled(Rect::from_min_size(pos2(satir.left() + x + 8.0, satir.bottom() - 2.0), Vec2::new(en - 16.0, 2.0)), CornerRadius::same(1), tema::MOR);
}

pub fn ciz(d: &mut Duzenleyici, ui: &mut Ui, istekler: &mut Vec<Istek>) {
    d.yan.yokla();
    sekmeler(d, ui);
    ui.add_space(4.0);
    match d.yan.sekme {
        Sekme::Ozellik => {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| super::ozellikler::ozellik_paneli(d, ui));
        }
        Sekme::Sorunlar => sorunlar(d, ui),
        Sekme::Notlar => notlar(d, ui, istekler),
    }
    if d.yan.derin.is_some() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
    }
}

fn derin_baslat(d: &mut Duzenleyici, ctx: egui::Context) {
    d.kaydet_simdi();
    let (tx, gelen) = channel();
    let ilerleme = Arc::new(AtomicU32::new(0));
    let dur = Arc::new(AtomicBool::new(false));
    let (i2, d2, yol, proje) = (ilerleme.clone(), dur.clone(), d.c.yol.clone(), d.c.proje.clone());
    std::thread::spawn(move || {
        let sonuc = match Kareci::yeni() {
            Ok(mut k) => denetim::kareli(
                &proje,
                &mut |t| k.rgba(&yol, t, 320).map(|(w, h, rgba)| Kucuk { w, h, rgba }),
                &mut |p| {
                    i2.store((p * 1000.0) as u32, Ordering::Relaxed);
                    ctx.request_repaint();
                    !d2.load(Ordering::Relaxed)
                },
            ),
            Err(e) => vec![Sorun { onem: Onem::Hata, tur: "cizim-hatasi".into(), t: 0.0, sahne: None, katman: None, mesaj: format!("{e:#}") }],
        };
        let _ = tx.send(sonuc);
        ctx.request_repaint();
    });
    d.yan.derin = Some(Derin { gelen, ilerleme, dur });
}

fn sorunlar(d: &mut Duzenleyici, ui: &mut Ui) {
    ui.horizontal(|ui| {
        if tema::ana_dugme(ui, simge::ARA, "Check project", tema::CAM).clicked() {
            d.yan.sorunlar = denetim::hizli(&d.c.proje, &d.c.dizin);
            d.yan.denetlendi = true;
            derin_baslat(d, ui.ctx().clone());
        }
        if let Some(x) = &d.yan.derin {
            let oran = x.ilerleme.load(Ordering::Relaxed) as f32 / 1000.0;
            ui.add(egui::ProgressBar::new(oran).desired_width(110.0).text("frames"));
            if ui.small_button("Stop").clicked() {
                x.dur.store(true, Ordering::Relaxed);
            }
        }
    });
    ui.label(egui::RichText::new("Missing files, black frames, magenta artifacts, text overflow, audio gaps.").color(tema::SONUK).size(11.5));
    let mut git = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        if let Some(h) = d.efekt_hatasi() {
            ui.colored_label(tema::HATA, "Effect failed to compile:");
            ui.add(egui::Label::new(egui::RichText::new(h).monospace().size(11.0)).selectable(true).wrap());
        }
        for (ad, h) in &d.betikler.hatalar {
            ui.colored_label(tema::HATA, format!("Rust sahnesi '{ad}' derlenemedi:"));
            ui.add(egui::Label::new(egui::RichText::new(h).monospace().size(11.0)).selectable(true).wrap());
        }
        if d.yan.denetlendi && d.yan.sorunlar.is_empty() && d.yan.derin.is_none() {
            ui.add_space(10.0);
            ui.colored_label(tema::CAM, super::metin("no_issues"));
        }
        for s in &d.yan.sorunlar {
            let renk = match s.onem {
                Onem::Hata => tema::HATA,
                Onem::Uyari => tema::UYARI,
                Onem::Bilgi => tema::SONUK,
            };
            let y = egui::Frame::new()
                .fill(tema::KART)
                .corner_radius(7)
                .inner_margin(8)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(simge::UYARI).font(tema::simge_font(12.0)).color(renk));
                        ui.label(egui::RichText::new(tema::zaman_yazi(s.t)).color(tema::KEHRIBAR).size(11.5));
                        ui.label(egui::RichText::new(&s.tur).color(renk).size(11.5));
                    });
                    ui.add(egui::Label::new(&s.mesaj).wrap());
                })
                .response
                .interact(Sense::click());
            if y.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                git = Some((s.t, s.katman.clone()));
            }
        }
    });
    if let Some((t, k)) = git {
        d.durdur();
        d.git(t);
        d.secili = k;
        d.cizelge.gorunur_yap(t);
    }
}

fn notlar(d: &mut Duzenleyici, ui: &mut Ui, istekler: &mut Vec<Istek>) {
    if d.yan.yeni_not.is_none() && ui.button("Bu ana not yaz").clicked() {
        d.durdur();
        d.yan.yeni_not = Some((d.t, -1.0, -1.0, String::new(), true));
    }
    let mut kaydet = None;
    let mut vazgec = false;
    if let Some((t, x, y, m, odak)) = &mut d.yan.yeni_not {
        ui.label(egui::RichText::new(format!("{} anına not", tema::zaman_yazi(*t))).color(tema::KEHRIBAR));
        let k = ui.add(egui::TextEdit::multiline(m).desired_rows(2).desired_width(f32::INFINITY));
        if std::mem::take(odak) {
            k.request_focus();
        }
        ui.horizontal(|ui| {
            if ui.button("Kaydet").clicked() || k.has_focus() && ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift) {
                kaydet = Some((*t, m.trim().to_string(), *x, *y));
            }
            vazgec = ui.button("Vazgeç").clicked();
        });
    }
    if let Some((t, m, x, y)) = kaydet
        && !m.is_empty()
    {
        if let Err(e) = oturum::not_ekle(&d.yan.yol, t, &m, x, y) {
            istekler.push(Istek::Hata(format!("{e:#}")));
        }
        d.yan.notlar = oturum::notlar_oku(&d.yan.yol);
        d.yan.yeni_not = None;
    } else if vazgec {
        d.yan.yeni_not = None;
    }
    ui.add_space(6.0);
    let mut git = None;
    let mut degisen = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let mut sirali: Vec<&Not> = d.yan.notlar.iter().collect();
        sirali.sort_by(|a, b| a.cozuldu.cmp(&b.cozuldu).then(a.t.total_cmp(&b.t)));
        for n in sirali {
            egui::Frame::new().fill(tema::KART).corner_radius(7).inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if ui.link(format!("{}  {}", n.id, tema::zaman_yazi(n.t))).clicked() {
                        git = Some(n.t);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("sil").clicked() {
                            degisen = Some((n.id, true));
                        }
                        let mut c = n.cozuldu;
                        if ui.checkbox(&mut c, "çözüldü").changed() {
                            degisen = Some((n.id, false));
                        }
                    });
                });
                ui.add(egui::Label::new(egui::RichText::new(&n.metin).color(if n.cozuldu { tema::SONUK } else { tema::YAZI })).wrap());
                if !n.cevap.is_empty() {
                    ui.add(egui::Label::new(egui::RichText::new(&n.cevap).color(tema::CAM).size(11.5)).wrap());
                }
            });
        }
    });
    if let Some(t) = git {
        d.durdur();
        d.git(t);
        d.cizelge.gorunur_yap(t);
    }
    if let Some((id, sil)) = degisen {
        let mut l = oturum::notlar_oku(&d.yan.yol);
        if sil {
            l.retain(|n| n.id != id);
        } else if let Some(n) = l.iter_mut().find(|n| n.id == id) {
            n.cozuldu = !n.cozuldu;
        }
        let _ = oturum::notlar_yaz(&d.yan.yol, &l);
        d.yan.notlar = l;
    }
}
