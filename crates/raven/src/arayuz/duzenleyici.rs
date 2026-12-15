//! Düzenleyici: oynatma, canlı önizleme, ekranda sürükleme, kaydetme ve dışarıdan (yapay zekâ) gelen
//! değişiklikleri anında gösterme.

use super::Istek;
use super::cizelge::Cizelge;
use super::ekran::Yuzey;
use super::tema::{self, simge};
use super::yan::Yan;
use crate::betik::Betikler;
use crate::calisma::{Calisma, degisme_zamani};
use crate::render;
use anyhow::Result;
use eframe::egui::{self, Align2, Color32, CornerRadius, Key, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2};
use eframe::egui_wgpu::RenderState;
use raven_gpu::Cizici;
use raven_model::oturum::{self, Durum};
use raven_model::{Anim, Icerik, Katman, Kutu, Sahne};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Instant, SystemTime};

struct Surukleme {
    basla: Pos2,
    x: f64,
    y: f64,
    /// Ekrandaki bir nokta kaç katman birimi.
    carpan: f32,
}

pub struct Aktarim {
    pub ilerleme: Arc<AtomicU64>,
    pub toplam: Arc<AtomicU64>,
    pub dur: Arc<AtomicBool>,
    pub sonuc: Receiver<Result<String, String>>,
    pub bitti: Option<Result<String, String>>,
    pub cikti: PathBuf,
    pub bas: Instant,
}

pub struct Duzenleyici {
    pub c: Calisma,
    pub betikler: Betikler,
    pub t: f64,
    pub oynuyor: bool,
    saat: (Instant, f64),
    pub ses: Option<raven_ses::SesMotoru>,
    /// Ses aygıtı açılamadıysa nedeni (başlıkta yazar).
    ses_hatasi: Option<String>,
    pub secili_sahne: usize,
    pub secili: Option<String>,
    pub aralik: Option<[f64; 2]>,
    pub dongu: bool,
    kirli: Option<Instant>,
    /// İçerik her değiştiğinde artar: önizleme yeniden çizilir.
    surum: u64,
    yuzey: Yuzey,
    son_cizim: Option<(u64, i64, u32, u32)>,
    kutular: Vec<Kutu>,
    pub kalite: f32,
    surukleme: Option<Surukleme>,
    pub cizelge: Cizelge,
    pub yan: Yan,
    izle_dur: Arc<AtomicBool>,
    son_hazirlik: f64,
    son_durum: Durum,
    son_durum_ani: Instant,
    cizim_ms: f32,
    /// Gereken resimler henüz gelmediyse: (hazır, toplam, ne zamandır).
    yukleme: Option<(usize, usize, Instant)>,
    komsu_hazirlik: Option<usize>,
    efekt_hatasi: Option<String>,
    pub not_kipi: bool,
    aktarim: Option<Aktarim>,
}

/// Dosyaları 0,3 saniyede bir yoklar; yalnız değişiklik varsa pencereyi uyandırır (boşta ekran kartı çalışmaz).
fn izle(ctx: egui::Context, proje: PathBuf, dur: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let betikler = proje.parent().map(|p| p.join("betik"));
        let notlar = oturum::notlar_yolu(&proje);
        let git = oturum::veri_klasoru().join("git.json");
        let damga = || {
            let mut v: Vec<Option<SystemTime>> = vec![degisme_zamani(&proje), degisme_zamani(&notlar), degisme_zamani(&git)];
            if let Some(d) = betikler.as_ref().and_then(|b| std::fs::read_dir(b).ok()) {
                v.extend(d.flatten().map(|e| degisme_zamani(&e.path())));
            }
            v
        };
        let mut son = damga();
        while !dur.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(300));
            let yeni = damga();
            if yeni != son {
                son = yeni;
                ctx.request_repaint();
            }
        }
    });
}

fn ses_ac(c: &Calisma) -> (Option<raven_ses::SesMotoru>, Option<String>) {
    match raven_ses::SesMotoru::yeni() {
        Ok(mut s) => {
            s.yukle(c.proje.ses.clone(), c.ses_cozucu());
            (Some(s), None)
        }
        Err(e) => (None, Some(format!("ses aygıtı açılamadı: {e:#}"))),
    }
}

impl Duzenleyici {
    pub fn ac(ctx: &egui::Context, yol: &Path, cizici: &mut Cizici) -> Result<Duzenleyici> {
        let c = Calisma::ac(yol)?;
        cizici.kaynak_ayarla(c.cozucu());
        let mut betikler = Betikler::yeni(false);
        betikler.proje_ayarla(&c.dizin);
        let (ses, ses_hatasi) = ses_ac(&c);
        let izle_dur = Arc::new(AtomicBool::new(false));
        izle(ctx.clone(), c.yol.clone(), izle_dur.clone());
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("{} - Raven Video Editor", c.proje.ad)));
        let t = std::env::var("RAVEN_TIME").ok().and_then(|s| s.parse::<f64>().ok()).unwrap_or_else(|| c.proje.sure().min(1.0));
        Ok(Duzenleyici {
            yan: Yan::yeni(&c.yol),
            cizelge: Cizelge::default(),
            c,
            betikler,
            t,
            oynuyor: false,
            saat: (Instant::now(), 0.0),
            ses,
            ses_hatasi,
            secili_sahne: 0,
            secili: None,
            aralik: None,
            dongu: false,
            kirli: None,
            surum: 1,
            yuzey: Yuzey::default(),
            son_cizim: None,
            kutular: vec![],
            kalite: 1.0,
            surukleme: None,
            izle_dur,
            son_hazirlik: -100.0,
            son_durum: Durum::default(),
            son_durum_ani: Instant::now(),
            cizim_ms: 0.0,
            yukleme: None,
            komsu_hazirlik: None,
            efekt_hatasi: None,
            not_kipi: false,
            aktarim: None,
        })
    }

    pub fn kapat(&mut self, rs: &RenderState) {
        self.durdur();
        self.kaydet_simdi();
        self.izle_dur.store(true, Ordering::Relaxed);
        if let Some(a) = &self.aktarim {
            a.dur.store(true, Ordering::Relaxed);
        }
        self.yan.iptal();
        self.yuzey.birak(rs);
        let _ = oturum::durum_yaz(&Durum::default());
    }

    pub fn sure(&self) -> f64 {
        self.c.proje.sure()
    }

    // ───── oynatma ─────

    pub fn git(&mut self, t: f64) {
        let son = (self.sure() - 1.0 / self.c.proje.fps).max(0.0);
        self.t = t.clamp(0.0, son);
        if self.oynuyor {
            self.saat = (Instant::now(), self.t);
            if let Some(s) = &mut self.ses {
                s.oynat(self.t);
            }
        }
    }

    pub fn oynat(&mut self) {
        if self.t >= self.sure() - 0.1 {
            self.t = 0.0;
        }
        self.oynuyor = true;
        self.saat = (Instant::now(), self.t);
        // Kulaklık değişmiş ya da açılış başarısız olmuş olabilir: her oynatışta tazele.
        if self.ses.as_ref().is_none_or(|s| s.bayat()) {
            self.ses = None;
            (self.ses, self.ses_hatasi) = ses_ac(&self.c);
        }
        if let Some(s) = &mut self.ses {
            s.oynat(self.t);
        }
    }

    pub fn durdur(&mut self) {
        self.oynuyor = false;
        if let Some(s) = &mut self.ses {
            s.durdur();
        }
    }

    fn ilerlet(&mut self) {
        if !self.oynuyor {
            return;
        }
        self.t = match &self.ses {
            Some(s) if s.oynuyor() => s.konum(),
            _ => self.saat.1 + self.saat.0.elapsed().as_secs_f64(),
        };
        if let Some([a, b]) = self.aralik.filter(|_| self.dongu)
            && self.t >= b
        {
            self.git(a);
            return;
        }
        if self.t >= self.sure() {
            if self.dongu {
                self.git(0.0);
            } else {
                self.durdur();
                self.git(self.sure());
            }
        }
    }

    // ───── değiştirme ve kaydetme ─────

    /// Projede bir şey değişmeden ÖNCE çağrılır: geri alma yedeği alınır.
    pub fn degisecek(&mut self) {
        if self.kirli.is_none() {
            let _ = oturum::yedekle(&self.c.yol);
        }
        self.kirli = Some(Instant::now());
        self.surum += 1;
    }

    pub fn ses_degisti(&mut self) {
        let coz = self.c.ses_cozucu();
        if let Some(s) = &mut self.ses {
            s.yukle(self.c.proje.ses.clone(), coz);
        }
    }

    pub fn kaydet_simdi(&mut self) {
        if self.kirli.take().is_some() && self.c.proje.yaz(&self.c.yol).is_ok() {
            self.c.degisme = degisme_zamani(&self.c.yol);
        }
    }

    pub fn geri_al(&mut self) -> bool {
        self.kaydet_simdi();
        match oturum::geri_al(&self.c.yol) {
            Ok(Some(p)) => {
                self.c.proje = p;
                self.c.degisme = degisme_zamani(&self.c.yol);
                self.surum += 1;
                self.ses_degisti();
                true
            }
            _ => false,
        }
    }

    /// Dosya dışarıdan (yapay zekâ ya da elle) değiştiyse yeniden okur.
    fn disaridan(&mut self, cizici: &mut Cizici, istekler: &mut Vec<Istek>) {
        if self.kirli.is_none() && degisme_zamani(&self.c.yol) != self.c.degisme {
            match Calisma::ac(&self.c.yol) {
                Ok(c) => {
                    let ses_ayni = serde_json::to_string(&c.proje.ses).ok() == serde_json::to_string(&self.c.proje.ses).ok();
                    self.c = c;
                    cizici.eksikler.clear();
                    self.surum += 1;
                    if !ses_ayni {
                        self.ses_degisti();
                    }
                }
                Err(e) => {
                    self.c.degisme = degisme_zamani(&self.c.yol);
                    istekler.push(Istek::Hata(format!("{e:#}")));
                }
            }
        }
        if self.betikler.yokla() {
            self.surum += 1;
        }
        if !super::SESSIZ.load(Ordering::Relaxed)
            && let Some(g) = oturum::git_al()
            && std::path::absolute(&g.proje).is_ok_and(|p| p == self.c.yol)
        {
            self.durdur();
            self.git(g.t);
            self.cizelge.gorunur_yap(g.t);
            if let Some(a) = g.aralik {
                self.aralik = Some(a);
                self.dongu = true;
            }
            if g.oynat {
                self.oynat();
            }
            if !g.mesaj.is_empty() {
                istekler.push(Istek::Bildir(g.mesaj));
            }
        }
    }

    // ───── seçim ─────

    pub fn sahne(&self) -> Option<&Sahne> {
        self.c.proje.sahneler.get(self.secili_sahne)
    }

    /// Oynatma çizgisinin altındaki sahne seçili olur.
    fn sahneyi_izle(&mut self) {
        let yeni = self.c.proje.sahneler.iter().rposition(|s| s.bas <= self.t + 1e-6).unwrap_or(0);
        if yeni != self.secili_sahne {
            self.secili_sahne = yeni;
            self.secili = None;
        }
    }

    pub fn katman(&self) -> Option<&Katman> {
        let id = self.secili.as_deref()?;
        bul(&self.sahne()?.katmanlar, id)
    }

    pub fn katman_mut(&mut self) -> Option<&mut Katman> {
        let id = self.secili.clone()?;
        bul_mut(&mut self.c.proje.sahneler.get_mut(self.secili_sahne)?.katmanlar, &id)
    }

    /// Sahne içinde anahtar karelerin saati (kayma dahil).
    pub fn anahtar_saati(&self) -> f64 {
        self.sahne().map_or(0.0, |s| (self.t - s.bas).max(0.0) + s.kayma)
    }

    pub fn katman_ekle(&mut self, ad: &str, icerik: Icerik) {
        if self.c.proje.sahneler.is_empty() {
            return;
        }
        self.degisecek();
        let s = &mut self.c.proje.sahneler[self.secili_sahne];
        let mut n = s.katmanlar.len() + 1;
        while bul(&s.katmanlar, &format!("k{n}")).is_some() {
            n += 1;
        }
        let id = format!("k{n}");
        let mut k = crate::kutuphane::katman(&id, ad, icerik);
        if matches!(k.icerik, Icerik::Yazi { .. }) {
            k.x = Anim::Sabit(self.c.proje.genislik as f64 / 2.0);
            k.y = Anim::Sabit(self.c.proje.yukseklik as f64 * 0.45);
            k.ekran = true;
        }
        s.katmanlar.push(k);
        self.secili = Some(id);
    }

    pub fn katman_sil(&mut self) {
        let Some(id) = self.secili.clone() else { return };
        self.degisecek();
        if let Some(s) = self.c.proje.sahneler.get_mut(self.secili_sahne) {
            sil(&mut s.katmanlar, &id);
        }
        self.secili = None;
    }

    pub fn katman_cogalt(&mut self) {
        let Some(mut k) = self.katman().cloned() else { return };
        self.degisecek();
        let s = &mut self.c.proje.sahneler[self.secili_sahne];
        let mut n = 2;
        while bul(&s.katmanlar, &format!("{}_{n}", k.id)).is_some() {
            n += 1;
        }
        k.id = format!("{}_{n}", k.id);
        k.ad = format!("{} kopya", k.ad);
        self.secili = Some(k.id.clone());
        s.katmanlar.push(k);
    }

    /// Pencereye bırakılan dosya: resim ve video katman olur, ses yeni klip olur.
    pub fn dosya_birak(&mut self, yol: &Path) {
        let ad = yol.file_name().and_then(|a| a.to_str()).unwrap_or("dosya").to_string();
        let uzanti = yol.extension().and_then(|u| u.to_str()).unwrap_or("").to_lowercase();
        // Dosya projenin varlıklar klasörüne kopyalanır (proje taşınabilir kalsın); büyük video kopyalanmaz.
        let video = matches!(uzanti.as_str(), "mp4" | "mov" | "mkv" | "webm");
        let kaynak = if video {
            yol.to_string_lossy().replace('\\', "/")
        } else {
            let hedef = self.c.dizin.join("varliklar");
            if std::fs::create_dir_all(&hedef).is_err() || std::fs::copy(yol, hedef.join(&ad)).is_err() {
                return;
            }
            if !self.c.proje.klasorler.iter().any(|k| k == "varliklar") {
                self.c.proje.klasorler.push("varliklar".into());
            }
            format!("varliklar/{ad}")
        };
        if video {
            self.katman_ekle(&ad, Icerik::Video { kaynak, ofset: 0.0, w: 0.0, h: 0.0 });
        } else if matches!(uzanti.as_str(), "png" | "jpg" | "jpeg" | "webp") {
            self.katman_ekle(&ad, Icerik::Resim { kaynak, w: 0.0, h: 0.0 });
        } else if matches!(uzanti.as_str(), "wav" | "mp3" | "m4a" | "ogg" | "flac" | "aac") {
            let Some(tam) = self.c.proje.bul(&self.c.dizin, &kaynak) else { return };
            let sure = raven_ses::sure(&tam).unwrap_or(5.0);
            let t = self.t;
            self.degisecek();
            if self.c.proje.ses.is_empty() {
                self.c.proje.ses.push(raven_model::SesIzi { ad: "ses".into(), seviye: 1.0, sessiz: false, klipler: vec![] });
            }
            self.c.proje.ses[0].klipler.push(raven_model::SesKlip { kaynak, bas: t, sure, ofset: 0.0, seviye: 1.0, giris: 0.0, cikis: 0.0, dongu: false });
            self.ses_degisti();
        }
        self.c.cozucu();
    }

    // ───── çizim ─────

    pub fn ciz(&mut self, ui: &mut Ui, rs: &RenderState, cizici: &mut Cizici) -> Vec<Istek> {
        let mut istekler = Vec::new();
        let ctx = ui.ctx().clone();
        self.disaridan(cizici, &mut istekler);
        self.ilerlet();
        self.sahneyi_izle();
        self.klavye(&ctx);

        egui::Panel::bottom("cizelge").resizable(true).default_size(250.0).size_range(170.0..=480.0).frame(egui::Frame::new().fill(tema::PANEL)).show(ui, |ui| super::cizelge::ciz(self, ui, rs, cizici));
        egui::Panel::left("katmanlar").resizable(true).default_size(250.0).size_range(190.0..=420.0).frame(egui::Frame::new().fill(tema::PANEL).inner_margin(10)).show(ui, |ui| super::ozellikler::sahneler_ve_katmanlar(self, ui));
        egui::Panel::right("yan").resizable(true).default_size(340.0).size_range(280.0..=560.0).frame(egui::Frame::new().fill(tema::PANEL).inner_margin(10)).show(ui, |ui| super::yan::ciz(self, ui, &mut istekler));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(tema::ZEMIN).inner_margin(10)).show(ui, |ui| self.onizleme(ui, rs, cizici));
        self.aktarim_penceresi(&ctx, &mut istekler);

        // Otomatik kayıt: son değişiklikten yarım saniye sonra.
        if let Some(an) = self.kirli {
            if an.elapsed().as_secs_f32() > 0.5 && self.surukleme.is_none() && !ctx.input(|i| i.pointer.any_down()) {
                self.kaydet_simdi();
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        self.durumu_yaz();
        if self.oynuyor || self.betikler.derleniyor() {
            ctx.request_repaint();
        }
        istekler
    }

    /// Yapay zekâ "where is the preview?" diye sorabilsin.
    fn durumu_yaz(&mut self) {
        let d = Durum {
            proje: Some(self.c.yol.clone()),
            t: (self.t * 100.0).round() / 100.0,
            sahne: self.sahne().map(|s| s.id.clone()).unwrap_or_default(),
            katman: self.secili.clone().unwrap_or_default(),
            oynuyor: self.oynuyor,
            aralik: self.aralik,
        };
        if !super::SESSIZ.load(Ordering::Relaxed) && d != self.son_durum && self.son_durum_ani.elapsed().as_secs_f32() > 0.4 && oturum::durum_yaz(&d).is_ok() {
            self.son_durum = d;
            self.son_durum_ani = Instant::now();
        }
    }

    fn klavye(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let kare = 1.0 / self.c.proje.fps;
        let (bosluk, sol, sag, bas, son, geri, sil_, cogalt, not, i_, o, esc, shift) = ctx.input(|i| {
            (
                i.key_pressed(Key::Space),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::Home),
                i.key_pressed(Key::End),
                i.modifiers.command && i.key_pressed(Key::Z),
                i.key_pressed(Key::Delete),
                i.modifiers.command && i.key_pressed(Key::D),
                i.key_pressed(Key::N),
                i.key_pressed(Key::I),
                i.key_pressed(Key::O),
                i.key_pressed(Key::Escape),
                i.modifiers.shift,
            )
        });
        if bosluk {
            if self.oynuyor { self.durdur() } else { self.oynat() }
        }
        let adim = if shift { 1.0 } else { kare };
        if sol {
            self.git(((self.t / kare).round() * kare) - adim);
        }
        if sag {
            self.git(((self.t / kare).round() * kare) + adim);
        }
        if bas {
            self.git(0.0);
        }
        if son {
            self.git(self.sure());
        }
        if geri {
            self.geri_al();
        }
        if sil_ {
            self.katman_sil();
        }
        if cogalt {
            self.katman_cogalt();
        }
        if not {
            self.not_kipi = !self.not_kipi;
        }
        if i_ {
            let b = self.aralik.map_or(self.sure(), |a| a[1]);
            self.aralik = Some([self.t, b.max(self.t + kare)]);
        }
        if o {
            let a = self.aralik.map_or(0.0, |a| a[0]);
            self.aralik = Some([a.min(self.t), self.t.max(a + kare)]);
        }
        if esc {
            self.secili = None;
            self.not_kipi = false;
            self.aralik = None;
        }
    }

    pub fn baslik_sol(&mut self, ui: &mut Ui, istekler: &mut Vec<Istek>) {
        if tema::simge_dugme(ui, simge::GERI, super::metin("back"), false).clicked() {
            istekler.push(Istek::Kapat);
        }
        ui.label(egui::RichText::new(&self.c.proje.ad).font(tema::kalin(14.0)));
        let p = &self.c.proje;
        ui.label(egui::RichText::new(format!("{}×{} · {} fps · {}", p.genislik, p.yukseklik, p.fps, tema::sure_yazi(p.sure()))).color(tema::SONUK).size(12.0));
        let durum = if let Some(h) = &self.ses_hatasi {
            (h.as_str(), tema::HATA)
        } else if self.betikler.derleniyor() {
            ("Compiling Rust scene…", tema::UYARI)
        } else if !self.betikler.hatalar.is_empty() || self.efekt_hatasi.is_some() {
            ("Scene or effect error (Issues)", tema::HATA)
        } else if self.kirli.is_some() {
            ("Saving…", tema::SONUK)
        } else {
            ("Saved", tema::SONUK)
        };
        ui.label(egui::RichText::new(durum.0).color(durum.1).size(12.0));
    }

    /// Başlıktaki düğmeler (sağdan sola dizilir).
    pub fn baslik_sag(&mut self, ui: &mut Ui, istekler: &mut Vec<Istek>) {
        if tema::ana_dugme(ui, simge::AKTAR, super::metin("export"), tema::KEHRIBAR).clicked() && self.aktarim.is_none() {
            self.aktarimi_baslat();
        }
        if tema::simge_dugme(ui, simge::KLASOR, super::metin("project_folder"), false).clicked() {
            super::kitaplik::goster(&self.c.yol);
        }
        if tema::simge_dugme(ui, simge::NOT, super::metin("drop_note"), self.not_kipi).clicked() {
            self.not_kipi = !self.not_kipi;
        }
        if tema::simge_dugme(ui, simge::GERIAL, super::metin("undo"), false).clicked() && !self.geri_al() {
            istekler.push(Istek::Bildir("Nothing to undo.".into()));
        }
    }

    /// Önizlemedeki kare tamam (arka planda yüklenen bir şey beklenmiyor).
    pub fn hazir(&self) -> bool {
        self.yukleme.is_none()
    }

    pub fn efekt_hatasi(&self) -> Option<&str> {
        self.efekt_hatasi.as_deref()
    }

    fn onizleme(&mut self, ui: &mut Ui, rs: &RenderState, cizici: &mut Cizici) {
        let alan = ui.available_rect_before_wrap();
        let ulasim_boy = 44.0;
        let ust = Rect::from_min_max(alan.min, pos2(alan.right(), alan.bottom() - ulasim_boy));
        let (pw, ph) = (self.c.proje.genislik as f32, self.c.proje.yukseklik as f32);
        let olcek = (ust.width() / pw).min(ust.height() / ph);
        let resim = Rect::from_center_size(ust.center(), Vec2::new(pw * olcek, ph * olcek));
        let ppp = ui.ctx().pixels_per_point();
        let w = (((resim.width() * ppp * self.kalite) as u32).clamp(64, self.c.proje.genislik.max(64))) & !1;
        let h = ((w as f32 * ph / pw).round() as u32).max(2) & !1;
        let kare_no = (self.t * self.c.proje.fps + 1e-4).floor() as i64;
        let anahtar = (self.surum, kare_no, w, h);
        if self.son_cizim != Some(anahtar) {
            let t = kare_no as f64 / self.c.proje.fps;
            let bas = Instant::now();
            if self.oynuyor && (self.t - self.son_hazirlik).abs() > 0.8 {
                self.son_hazirlik = self.t;
                self.c.onceden(cizici, &mut self.betikler, self.t + 3.0);
            }
            let kare = raven_model::degerlendir(&self.c.proje, t, &mut self.betikler);
            let (hazir, toplam) = cizici.hazirlik(&kare.cizimler, self.c.boyut(), w);
            if hazir >= toplam {
                let hedef = self.yuzey.hedef(rs, cizici, w, h);
                let arka = raven_model::renk(if self.c.proje.arka.is_empty() { "#000000" } else { &self.c.proje.arka });
                cizici.ciz(&kare.cizimler, self.c.boyut(), hedef, arka);
                self.kutular = kare.kutular;
                self.cizim_ms = self.cizim_ms * 0.85 + bas.elapsed().as_secs_f32() * 1000.0 * 0.15;
                self.son_cizim = Some(anahtar);
                self.yukleme = None;
                self.efekt_hatasi = cizici.efekt_hatalari().iter().next().map(|(a, h)| format!("{a}: {h}"));
            } else {
                // Gelmeyen varken son kare ekranda kalır; işçi bitirince pencere kendini uyandırır.
                let ne_zaman = self.yukleme.map_or_else(Instant::now, |y| y.2);
                self.yukleme = Some((hazir, toplam, ne_zaman));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
        } else if !self.oynuyor && self.komsu_hazirlik != Some(self.secili_sahne) {
            // Boşken komşu sahneleri hazırla: ileri geri gidince beklenmesin.
            self.komsu_hazirlik = Some(self.secili_sahne);
            let komsu: Vec<f64> = [self.secili_sahne + 1, self.secili_sahne.saturating_sub(1)]
                .iter()
                .filter_map(|&i| self.c.proje.sahneler.get(i).map(|s| s.bas + s.gecis.min(s.sure * 0.5) + 0.05))
                .collect();
            for t in komsu {
                self.c.onceden(cizici, &mut self.betikler, t);
            }
        }
        ui.painter().rect_filled(resim.expand(1.0), CornerRadius::same(2), Color32::BLACK);
        if let Some(id) = self.yuzey.kimlik {
            ui.painter().image(id, resim, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        if let Some((hazir, toplam, ne_zaman)) = self.yukleme
            && ne_zaman.elapsed().as_millis() > 120
        {
            let kutu = Rect::from_center_size(pos2(resim.center().x, resim.bottom() - 30.0), Vec2::new(190.0, 32.0));
            ui.painter().rect_filled(kutu, CornerRadius::same(16), Color32::from_black_alpha(200));
            let a = ui.input(|i| i.time) as f32 * 5.0;
            let m = pos2(kutu.left() + 20.0, kutu.center().y);
            for k in 0..8 {
                let aci = k as f32 * std::f32::consts::TAU / 8.0;
                let sonuk = ((aci - a).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU).powi(2);
                ui.painter().circle_filled(m + Vec2::angled(aci) * 7.0, 1.8, tema::KEHRIBAR.gamma_multiply(0.25 + 0.75 * sonuk));
            }
            ui.painter().text(pos2(kutu.left() + 38.0, kutu.center().y), Align2::LEFT_CENTER, format!("Loading… {hazir}/{toplam}"), tema::kalin(12.5), tema::YAZI);
        }
        self.onizleme_etkilesim(ui, resim, olcek);
        let alt = Rect::from_min_max(pos2(alan.left(), alan.bottom() - ulasim_boy + 6.0), alan.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(alt), |ui| self.ulasim(ui));
    }

    fn onizleme_etkilesim(&mut self, ui: &mut Ui, resim: Rect, olcek: f32) {
        let yanit = ui.interact(resim, ui.scope_id().with("onizleme"), Sense::click_and_drag());
        let ekrana = |x: f32, y: f32| pos2(resim.left() + x * olcek, resim.top() + y * olcek);
        let sahneye = |p: Pos2| ((p.x - resim.left()) / olcek, (p.y - resim.top()) / olcek);

        // Notlar: o anın yakınındakiler görüntünün üstünde.
        for n in self.yan.notlar.iter().filter(|n| !n.cozuldu && n.x >= 0.0 && (n.t - self.t).abs() < 0.6) {
            let p = ekrana(n.x, n.y);
            ui.painter().circle_filled(p, 9.0, tema::KEHRIBAR);
            ui.painter().text(p, Align2::CENTER_CENTER, n.id.to_string(), tema::kalin(11.0), tema::ZEMIN);
        }

        let secili = self.secili.clone();
        let secili_kutu = secili.as_ref().and_then(|id| self.kutular.iter().find(|k| &k.katman == id && k.sahne == self.secili_sahne)).cloned();
        if let Some(k) = &secili_kutu {
            let kose = |u: f32, v: f32| {
                let (x, y) = k.mat.nokta(u * k.boyut[0], v * k.boyut[1]);
                ekrana(x, y)
            };
            let noktalar = vec![kose(0.0, 0.0), kose(1.0, 0.0), kose(1.0, 1.0), kose(0.0, 1.0), kose(0.0, 0.0)];
            let p = ui.painter().with_clip_rect(resim.expand(2.0));
            p.add(egui::Shape::line(noktalar.clone(), Stroke::new(1.5, tema::CAM)));
            for n in &noktalar[..4] {
                p.circle_filled(*n, 3.5, tema::CAM);
            }
        }

        if self.not_kipi {
            ui.painter().text(resim.center_top() + Vec2::new(0.0, 14.0), Align2::CENTER_TOP, "Click where you want to add a note", tema::kalin(14.0), tema::KEHRIBAR);
            if yanit.clicked()
                && let Some(p) = yanit.interact_pointer_pos()
            {
                let (x, y) = sahneye(p);
                self.durdur();
                self.yan.not_basla(self.t, x, y);
                self.not_kipi = false;
            }
            return;
        }

        if (yanit.clicked() || yanit.drag_started())
            && let Some(p) = yanit.interact_pointer_pos()
        {
            let (x, y) = sahneye(p);
            let alan = (self.c.proje.genislik * self.c.proje.yukseklik) as f32;
            let icinde = |k: &&Kutu| {
                let [a, b, c, d, e, f] = k.mat.0;
                let det = a * d - b * c;
                if det.abs() < 1e-6 {
                    return false;
                }
                let (lx, ly) = ((d * (x - e) - c * (y - f)) / det, (a * (y - f) - b * (x - e)) / det);
                lx >= 0.0 && ly >= 0.0 && lx <= k.boyut[0] && ly <= k.boyut[1]
            };
            // Seçili katmanın üstünde sürükleniyorsa o taşınır; yoksa en üstteki küçük öğe, o da yoksa en üstteki.
            let secili_uzerinde = yanit.drag_started() && secili_kutu.as_ref().is_some_and(|k| icinde(&k));
            if !secili_uzerinde {
                let bulunan = self.kutular.iter().rev().filter(icinde).find(|k| k.boyut[0] * k.boyut[1] < alan * 0.9).or_else(|| self.kutular.iter().rev().find(icinde));
                if let Some(k) = bulunan {
                    self.secili_sahne = k.sahne;
                    self.secili = Some(k.katman.clone());
                } else {
                    self.secili = None;
                }
            }
            if yanit.drag_started() {
                let t = self.anahtar_saati();
                let carpan = self
                    .secili
                    .as_ref()
                    .and_then(|id| self.kutular.iter().find(|k| &k.katman == id))
                    .zip(self.katman())
                    .map(|(k, kat)| {
                        let [a, b, c, d, ..] = k.mat.0;
                        let toplam = (a * d - b * c).abs().sqrt();
                        let kendi = (kat.olcek_x.deger(t) * kat.olcek_y.deger(t)).abs().sqrt() as f32;
                        kendi / toplam.max(1e-4)
                    });
                self.surukleme = self.katman().zip(carpan).map(|(k, carpan)| Surukleme { basla: p, x: k.x.deger(t), y: k.y.deger(t), carpan: carpan / olcek });
            }
        }
        if yanit.dragged()
            && let Some(p) = yanit.interact_pointer_pos()
            && let Some(s) = &self.surukleme
        {
            let d = p - s.basla;
            let (x, y) = ((s.x + (d.x * s.carpan) as f64).round(), (s.y + (d.y * s.carpan) as f64).round());
            if d.length() > 2.0 {
                self.degisecek();
                let t = self.anahtar_saati();
                if let Some(k) = self.katman_mut() {
                    deger_koy(&mut k.x, t, x);
                    deger_koy(&mut k.y, t, y);
                }
            }
        }
        if yanit.drag_stopped() {
            self.surukleme = None;
        }
        // Ctrl + tekerlek: büyüt/küçült. Alt + tekerlek: döndür.
        if yanit.hovered() && self.secili.is_some() {
            let (yaklas, tekerlek, alt) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta().y + i.smooth_scroll_delta().x, i.modifiers.alt));
            let t = self.anahtar_saati();
            if (yaklas - 1.0).abs() > 1e-3 {
                self.degisecek();
                if let Some(k) = self.katman_mut() {
                    let (sx, sy) = (k.olcek_x.deger(t), k.olcek_y.deger(t));
                    deger_koy(&mut k.olcek_x, t, (sx * yaklas as f64 * 1000.0).round() / 1000.0);
                    deger_koy(&mut k.olcek_y, t, (sy * yaklas as f64 * 1000.0).round() / 1000.0);
                }
            } else if alt && tekerlek.abs() > 0.5 {
                self.degisecek();
                if let Some(k) = self.katman_mut() {
                    let a = k.donme.deger(t);
                    deger_koy(&mut k.donme, t, a + (tekerlek / 20.0).round() as f64);
                }
            }
        }
    }

    fn ulasim(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            if tema::simge_dugme(ui, simge::BASA, "Go to start (Home)", false).clicked() {
                self.git(0.0);
            }
            let (s, ipucu) = if self.oynuyor { (simge::DURAKLAT, super::metin("pause")) } else { (simge::OYNAT, super::metin("play")) };
            if tema::simge_dugme(ui, s, ipucu, self.oynuyor).clicked() {
                if self.oynuyor { self.durdur() } else { self.oynat() }
            }
            if tema::simge_dugme(ui, simge::SONA, "Go to end (End)", false).clicked() {
                self.git(self.sure());
            }
            ui.add_space(6.0);
            ui.label(egui::RichText::new(tema::zaman_yazi(self.t)).font(tema::kalin(15.0)).color(tema::KEHRIBAR));
            ui.label(egui::RichText::new(format!("/ {}", tema::sure_yazi(self.sure()))).color(tema::SONUK));
            if let Some([a, b]) = self.aralik {
                ui.label(egui::RichText::new(format!("range {} - {}", tema::zaman_yazi(a), tema::zaman_yazi(b))).color(tema::CAM).size(12.0));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(format!("draw {:.0} ms", self.cizim_ms)).color(tema::SONUK).size(11.0));
                for (k, ad) in [(1.0, "Full"), (0.5, "Half")] {
                    if ui.selectable_label(self.kalite == k, ad).clicked() {
                        self.kalite = k;
                    }
                }
                ui.checkbox(&mut self.dongu, "loop");
                if let Some(s) = &self.ses
                    && self.oynuyor
                {
                    let [l, r] = s.seviye();
                    for v in [r, l] {
                        let (kutu, _) = ui.allocate_exact_size(Vec2::new(5.0, 22.0), Sense::hover());
                        ui.painter().rect_filled(kutu, CornerRadius::same(2), tema::KART);
                        let dolu = Rect::from_min_max(pos2(kutu.left(), kutu.bottom() - kutu.height() * v.min(1.0).sqrt()), kutu.max);
                        ui.painter().rect_filled(dolu, CornerRadius::same(2), if v > 0.98 { tema::HATA } else { tema::CAM });
                    }
                }
            });
        });
    }

    // ───── MP4 ─────

    fn aktarimi_baslat(&mut self) {
        self.durdur();
        self.kaydet_simdi();
        let (bas, son) = match self.aralik {
            Some([a, b]) => (a, Some(b)),
            None => (0.0, None),
        };
        let mut cikti = render::varsayilan_cikti(&self.c.yol);
        if son.is_some() {
            cikti = cikti.with_extension("aralik.mp4");
        }
        let ayar = render::Ayar { bas, son, cikti: cikti.clone(), kalite: 17, hevc: self.sure() > 600.0, telefon: false };
        let (tx, sonuc) = channel();
        let ilerleme = Arc::new(AtomicU64::new(0));
        let toplam = Arc::new(AtomicU64::new(1));
        let dur = Arc::new(AtomicBool::new(false));
        let (i2, t2, d2, yol) = (ilerleme.clone(), toplam.clone(), dur.clone(), self.c.yol.clone());
        std::thread::spawn(move || {
            let r = render::aktar(&yol, &ayar, &mut |k, n| {
                i2.store(k, Ordering::Relaxed);
                t2.store(n, Ordering::Relaxed);
                !d2.load(Ordering::Relaxed)
            });
            let _ = tx.send(r.map(|b| format!("{} {}, {:.0} {}, {:.0} MB. {}", b.kare, super::metin("frames"), b.saniye, super::metin("seconds"), b.mb, b.ses_uyarisi)).map_err(|e| format!("{e:#}")));
        });
        self.aktarim = Some(Aktarim { ilerleme, toplam, dur, sonuc, bitti: None, cikti, bas: Instant::now() });
    }

    fn aktarim_penceresi(&mut self, ctx: &egui::Context, _istekler: &mut [Istek]) {
        let Some(a) = &mut self.aktarim else { return };
        if a.bitti.is_none()
            && let Ok(s) = a.sonuc.try_recv()
        {
            a.bitti = Some(s);
        }
        let mut kapat = false;
        egui::Window::new("MP4").collapsible(false).resizable(false).anchor(Align2::RIGHT_TOP, [-16.0, 60.0]).show(ctx, |ui| {
            ui.set_width(300.0);
            match &a.bitti {
                None => {
                    let (k, n) = (a.ilerleme.load(Ordering::Relaxed), a.toplam.load(Ordering::Relaxed).max(1));
                    let oran = k as f32 / n as f32;
                    ui.add(egui::ProgressBar::new(oran).text(format!("%{:.0}", oran * 100.0)).fill(tema::MOR));
                    let gecen = a.bas.elapsed().as_secs_f64();
                    if k > 30 {
                        let hiz = k as f64 / gecen;
                        ui.label(egui::RichText::new(format!("{hiz:.0} {}/s, remaining {}", super::metin("frames"), tema::sure_yazi((n - k) as f64 / hiz))).color(tema::SONUK));
                    } else {
                        ui.label(egui::RichText::new(super::metin("mixing_audio")).color(tema::SONUK));
                    }
                    if ui.button(super::metin("stop")).clicked() {
                        a.dur.store(true, Ordering::Relaxed);
                    }
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                }
                Some(Ok(m)) => {
                    ui.colored_label(tema::CAM, super::metin("export_done"));
                    ui.label(m);
                    ui.horizontal(|ui| {
                        if ui.button(super::metin("show_file")).clicked() {
                            super::kitaplik::goster(&a.cikti);
                        }
                        kapat = ui.button(super::metin("close")).clicked();
                    });
                }
                Some(Err(e)) => {
                    ui.colored_label(tema::HATA, super::metin("export_failed"));
                    ui.label(e);
                    kapat = ui.button(super::metin("close")).clicked();
                }
            }
        });
        if kapat {
            self.aktarim = None;
        }
    }
}

/// Sabitse sabiti değiştirir; anahtar karelerse o ana anahtar koyar.
pub fn deger_koy(a: &mut Anim, t: f64, d: f64) {
    match a {
        Anim::Sabit(v) => *v = d,
        Anim::Anahtarlar(k) => {
            let i = k.partition_point(|x| x.t < t - 1.0 / 60.0);
            match k.get_mut(i) {
                Some(x) if (x.t - t).abs() <= 1.0 / 60.0 => x.d = d,
                _ => k.insert(i, raven_model::Anahtar { t, d, e: raven_model::Yumusatma::Yumusak }),
            }
        }
    }
}

pub fn bul<'a>(l: &'a [Katman], id: &str) -> Option<&'a Katman> {
    for k in l {
        if k.id == id {
            return Some(k);
        }
        if let Icerik::Grup { katmanlar } = &k.icerik
            && let Some(x) = bul(katmanlar, id)
        {
            return Some(x);
        }
    }
    None
}

pub fn bul_mut<'a>(l: &'a mut [Katman], id: &str) -> Option<&'a mut Katman> {
    for k in l {
        if k.id == id {
            return Some(k);
        }
        if let Icerik::Grup { katmanlar } = &mut k.icerik
            && let Some(x) = bul_mut(katmanlar, id)
        {
            return Some(x);
        }
    }
    None
}

fn sil(l: &mut Vec<Katman>, id: &str) {
    l.retain(|k| k.id != id);
    for k in l {
        if let Icerik::Grup { katmanlar } = &mut k.icerik {
            sil(katmanlar, id);
        }
    }
}
