//! İndirici ekranı: indirme yöneticisi düzeninde. Üstte büyük bağlantı çubuğu; bağlantı girilince video bilgisi
//! (küçük resim, başlık, kanal, süre) kendiliğinden gelir. Altında iki büyük seçenek (Video / Ses) ve kalite,
//! sağda "İndir". Aşağıda indirmeler kart kart: küçük resim, ilerleme, hız, kalan süre, bitince Aç ve Klasörde göster.
//! Klasör, ad şablonu, altyazı gibi ayarlar dişli düğmesinin altında.
//!
//! Panel görünmezken hiçbir şey çizmez, pano taranmaz. Arka plan işleri bitince pencereyi bir kez uyandırır.

use raven_dil::{t, tf};
use crate::ayar::{Cozunurluk, IndirmeAyar, Mp3Kalite, Tur};
use crate::bilgi::VideoBilgi;
use crate::kuyruk::{Durum, Kuyruk, OgeGorunum};
use crate::tema::{self, CAM, CIZGI, HATA, KART, KART2, KEHRIBAR, MOR, PANEL, SONUK, UYARI, YAZI, ZEMIN};
use egui::{Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// Segoe MDL2 simgeleri.
mod s {
    pub const BAG: &str = "\u{E71B}";
    pub const INDIR: &str = "\u{E896}";
    pub const VIDEO: &str = "\u{E714}";
    pub const SES: &str = "\u{E8D6}";
    pub const AYAR: &str = "\u{E713}";
    pub const KLASOR: &str = "\u{E838}";
    pub const KAPAT: &str = "\u{E711}";
    pub const TAMAM: &str = "\u{E73E}";
    pub const UYARI: &str = "\u{E7BA}";
    pub const YENILE: &str = "\u{E72C}";
    pub const OYNAT: &str = "\u{E768}";
}

/// Bağlantının bilgisi: çekiliyor, geldi ya da alınamadı.
enum Bilgi {
    Bos,
    Cekiliyor { gelen: Receiver<Result<VideoBilgi, String>> },
    Geldi { bilgi: Box<VideoBilgi> },
    Hata { mesaj: String },
}

/// Panelin Raven'dan istediği iş (sekme değiştirip dosyayı açmak gibi).
#[derive(Clone, Debug, PartialEq)]
pub enum Istek {
    SesteAc(PathBuf),
    VideoyaEkle(PathBuf),
}

pub struct IndiriciDurumu {
    pub url: String,
    pub tur: Tur,
    pub cozunurluk: Cozunurluk,
    pub mp3_kalite: Mp3Kalite,
    pub altyazi: bool,
    pub kucuk_resim: bool,
    pub oynatma_listesi: bool,
    pub hedef_klasor: String,
    pub dosya_sablonu: String,
    pub onerilen: Option<String>,
    pub mesaj: Option<String>,
    pub kuyruk: Arc<Kuyruk>,
    pano: Option<arboard::Clipboard>,
    pano_son: Instant,
    pano_son_okunan: String,
    bilgi: Bilgi,
    /// Bağlantı son değiştiğinde (bilgi biraz yazmayı bekleyip çekilir).
    url_degisti: Option<Instant>,
    /// Küçük resimler: adres -> doku (inene kadar `None`).
    resimler: HashMap<String, Option<egui::TextureHandle>>,
    resim_gelen: Vec<(String, Receiver<Option<egui::ColorImage>>)>,
    /// Kuyruktaki öğe -> küçük resim adresi.
    oge_resmi: HashMap<u64, String>,
    ayarlar_acik: bool,
    pub aralik_acik: bool,
    pub aralik_bas: f64,
    pub aralik_son: f64,
    pub cerez: Option<String>,
    /// Raven'ın yapacağı iş; Raven okuyunca boşaltır.
    pub istek: Option<Istek>,
    guncelleme: Option<Receiver<Result<String, String>>>,
    guncelleme_bakildi: bool,
    /// Güncelleme bitince yeniden denenecek bağlantı.
    tekrar_url: Option<String>,
    /// Deneme için: bilgi gelince kendiliğinden indir.
    deneme_indir: bool,
}

impl IndiriciDurumu {
    /// Sekmeden çıkınca durum silinebilir mi: kuyrukta hiçbir indirme (bitmiş dahil) ve güncelleme yoksa.
    pub fn bosaltilabilir(&self) -> bool {
        self.kuyruk.anlik().is_empty() && self.guncelleme.is_none()
    }

    pub fn yeni() -> Self {
        let klasor = std::env::var("USERPROFILE").map(|p| PathBuf::from(p).join("Downloads")).unwrap_or_else(|_| PathBuf::from("."));
        Self {
            url: String::new(),
            tur: Tur::Mp4,
            cozunurluk: Cozunurluk::EnIyi,
            mp3_kalite: Mp3Kalite::K192,
            altyazi: false,
            kucuk_resim: false,
            oynatma_listesi: false,
            hedef_klasor: klasor.to_string_lossy().into_owned(),
            dosya_sablonu: "%(title)s".to_string(),
            onerilen: None,
            mesaj: None,
            kuyruk: Kuyruk::yeni(None),
            pano: None,
            pano_son: Instant::now() - Duration::from_secs(60),
            pano_son_okunan: String::new(),
            bilgi: Bilgi::Bos,
            url_degisti: None,
            resimler: HashMap::new(),
            resim_gelen: Vec::new(),
            oge_resmi: HashMap::new(),
            ayarlar_acik: false,
            aralik_acik: false,
            aralik_bas: 0.0,
            aralik_son: 0.0,
            cerez: None,
            istek: None,
            guncelleme: None,
            guncelleme_bakildi: false,
            tekrar_url: None,
            deneme_indir: false,
        }
    }

    pub fn ayar_olustur(&self) -> IndirmeAyar {
        let mut a = IndirmeAyar::yeni(self.url.trim(), self.tur, self.hedef_klasor.trim());
        a.cozunurluk = self.cozunurluk;
        a.mp3_kalite = self.mp3_kalite;
        a.altyazi = self.altyazi;
        a.kucuk_resim = self.kucuk_resim;
        a.oynatma_listesi = self.oynatma_listesi;
        a.dosya_sablonu = self.dosya_sablonu.clone();
        if self.aralik_acik && self.aralik_son > self.aralik_bas + 0.05 {
            a.aralik = Some((self.aralik_bas, self.aralik_son));
        }
        a.cerez_tarayici = self.cerez.clone();
        a
    }

    /// yt-dlp'yi arka planda günceller; bitince `tekrar` bağlantısı yeniden indirilir.
    fn guncelle(&mut self, tekrar: Option<String>, ctx: &egui::Context) {
        if self.guncelleme.is_some() {
            return;
        }
        let (g, al) = channel();
        let c = ctx.clone();
        std::thread::spawn(move || {
            let _ = g.send(crate::indir::ytdlp_guncelle().map_err(|e| format!("{e:#}")));
            c.request_repaint();
        });
        self.guncelleme = Some(al);
        self.tekrar_url = tekrar;
        self.mesaj = Some(t!("Updating yt-dlp…", "yt-dlp güncelleniyor…").into());
    }

    /// Panoyu okur; bağlantı varsa `onerilen`e koyar. Yalnız panel görünürken çağrılır.
    pub fn pano_bak(&mut self) {
        if self.pano_son.elapsed() < Duration::from_millis(700) {
            return;
        }
        self.pano_son = Instant::now();
        if self.pano.is_none() {
            self.pano = arboard::Clipboard::new().ok();
        }
        let Some(pano) = self.pano.as_mut() else { return };
        let Ok(metin) = pano.get_text() else { return };
        if metin == self.pano_son_okunan {
            return;
        }
        self.pano_son_okunan = metin.clone();
        if let Some(link) = pano_baglanti(&metin)
            && link != self.url.trim()
        {
            self.onerilen = Some(link);
        }
    }

    /// Deneme için: bilgi gelince MP3 olarak kendiliğinden indirir.
    pub fn deneme_indir(&mut self, klasor: &str) {
        self.deneme_indir = true;
        self.tur = Tur::Mp3;
        self.hedef_klasor = klasor.to_string();
    }

    /// Bağlantıyı koyar ve bilgisini hemen çekmeye başlar.
    pub fn baglanti_koy(&mut self, url: &str, ctx: &egui::Context) {
        self.url = url.trim().to_string();
        self.onerilen = None;
        self.bilgi_cek(ctx);
    }

    fn bilgi_cek(&mut self, ctx: &egui::Context) {
        self.url_degisti = None;
        let url = self.url.trim().to_string();
        if pano_baglanti(&url).is_none() {
            self.bilgi = Bilgi::Bos;
            return;
        }
        let (gonder, gelen) = channel();
        let c = ctx.clone();
        std::thread::spawn(move || {
            let sonuc = crate::indir::bilgi_al(&url).map_err(|e| format!("{e:#}"));
            let _ = gonder.send(sonuc);
            c.request_repaint();
        });
        self.bilgi = Bilgi::Cekiliyor { gelen };
    }

    /// Küçük resmi arka planda indirir (Windows'un kendi curl'üyle).
    fn resim_iste(&mut self, adres: &str, adaylar: Vec<String>, ctx: &egui::Context) {
        if adres.is_empty() || self.resimler.contains_key(adres) {
            return;
        }
        let mut adaylar = adaylar;
        if !adaylar.iter().any(|a| a == adres) {
            adaylar.insert(0, adres.to_string());
        }
        self.resimler.insert(adres.to_string(), None);
        let (gonder, gelen) = channel();
        let (c, a) = (ctx.clone(), adres.to_string());
        std::thread::spawn(move || {
            let gecici = std::env::temp_dir().join(format!("raven_kucuk_{:x}.img", fxhash(&a)));
            // Adayları sırayla dene; 404 dönen adres atlanır (-f).
            let resim = adaylar.iter().find_map(|u| {
                let mut k = std::process::Command::new("curl");
                k.args(["-s", "-f", "-L", "--max-time", "12", "-o"]).arg(&gecici).arg(u);
                let mut k = crate::indir::pencresiz(k);
                k.status().ok().filter(|s| s.success())?;
                let r = image::ImageReader::open(&gecici).ok()?.with_guessed_format().ok()?.decode().ok()?.thumbnail(480, 270).to_rgba8();
                Some(egui::ColorImage::from_rgba_unmultiplied([r.width() as usize, r.height() as usize], r.as_raw()))
            });
            let _ = std::fs::remove_file(&gecici);
            let _ = gonder.send(resim);
            c.request_repaint();
        });
        self.resim_gelen.push((adres.to_string(), gelen));
    }

    fn resim(&self, adres: &str) -> Option<&egui::TextureHandle> {
        self.resimler.get(adres).and_then(|r| r.as_ref())
    }

    /// Arka plandan gelenleri toplar.
    fn topla(&mut self, ctx: &egui::Context) {
        if let Bilgi::Cekiliyor { gelen } = &self.bilgi
            && let Ok(sonuc) = gelen.try_recv()
        {
            self.bilgi = match sonuc {
                Ok(b) => {
                    if b.oynatma_listesi_mi {
                        self.oynatma_listesi = true;
                    }
                    let resim = b.kucuk_resim.clone();
                    self.resim_iste(&resim, b.kucuk_adaylar.clone(), ctx);
                    if !self.aralik_acik {
                        self.aralik_bas = 0.0;
                        self.aralik_son = b.sure.max(0.0);
                    }
                    Bilgi::Geldi { bilgi: Box::new(b) }
                }
                Err(mesaj) => Bilgi::Hata { mesaj },
            };
        }
        if let Some(al) = &self.guncelleme
            && let Ok(s) = al.try_recv()
        {
            self.guncelleme = None;
            match s {
                Ok(m) => {
                    self.mesaj = Some(m);
                    if let Some(u) = self.tekrar_url.take() {
                        self.url = u;
                        self.indir();
                    }
                }
                Err(e) => self.mesaj = Some(e),
            }
        }
        if self.deneme_indir && matches!(self.bilgi, Bilgi::Geldi { .. }) {
            self.deneme_indir = false;
            self.indir();
        }
        let mut biten = Vec::new();
        for (i, (adres, gelen)) in self.resim_gelen.iter().enumerate() {
            if let Ok(r) = gelen.try_recv() {
                let doku = r.map(|r| ctx.load_texture(format!("kucuk_{adres}"), r, egui::TextureOptions::LINEAR));
                self.resimler.insert(adres.clone(), doku);
                biten.push(i);
            }
        }
        for i in biten.into_iter().rev() {
            self.resim_gelen.remove(i);
        }
    }

    fn indir(&mut self) {
        if pano_baglanti(self.url.trim()).is_none() {
            self.mesaj = Some(t!("enter a valid link (it must start with http)", "geçerli bir bağlantı gir (http ile başlamalı)").into());
            return;
        }
        let id = self.kuyruk.ekle(self.ayar_olustur());
        if let Bilgi::Geldi { bilgi } = &self.bilgi {
            self.oge_resmi.insert(id, bilgi.kucuk_resim.clone());
        }
        self.mesaj = None;
        self.url.clear();
        self.bilgi = Bilgi::Bos;
    }
}

fn fxhash(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// Panodaki metnin içinden ilk http(s) bağlantısını çıkarır.
pub fn pano_baglanti(metin: &str) -> Option<String> {
    for kelime in metin.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '(' | ')' | '[' | ']')) {
        let k = kelime.trim().trim_matches(|c: char| c == ',' || c == '.' || c == ';');
        for onek in ["https://", "http://"] {
            if let Some(i) = k.find(onek) {
                let link = &k[i..];
                if link.len() > onek.len() + 4 && link[onek.len()..].contains('.') {
                    return Some(link.to_string());
                }
            }
        }
    }
    None
}

/// Klasörü işletim sisteminin dosya yöneticisinde açar.
pub fn klasor_ac(yol: &Path) {
    if std::fs::create_dir_all(yol).is_err() {
        return;
    }
    let _ = std::process::Command::new("explorer").arg(yol).spawn();
}

fn klasorde_goster(dosya: &Path) {
    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", dosya.display())).spawn();
}

fn dosya_ac(dosya: &Path) {
    let _ = std::process::Command::new("cmd").args(["/c", "start", ""]).arg(dosya).spawn();
}

fn durum_yazi(d: &Durum) -> String {
    match d {
        Durum::Bekliyor => t!("Queued", "Sırada").into(),
        Durum::Hazirlaniyor => t!("Preparing…", "Hazırlanıyor…").into(),
        Durum::Iniyor { yuzde, hiz, kalan } => format!("%{yuzde:.0}  ·  {}  ·  kalan {}", crate::ilerleme::hiz_yazi(*hiz), crate::ilerleme::kalan_yazi(*kalan)),
        Durum::Bitti { dosyalar } => {
            let ad = dosyalar.first().and_then(|p| p.file_name()).and_then(|s| s.to_str()).unwrap_or("dosya");
            if dosyalar.len() > 1 { format!("Bitti  ·  {} dosya", dosyalar.len()) } else { format!("Bitti  ·  {ad}") }
        }
        Durum::Hata { mesaj } => format!("Hata: {mesaj}"),
        Durum::Iptal => t!("Cancelled", "İptal edildi").into(),
    }
}

fn kisalt(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n - 1).collect::<String>()) }
}

// ------------------------------------------------------------------ çizim parçaları

fn simge_dugme(ui: &mut Ui, simge: &str, ipucu: &str, boy: f32) -> egui::Response {
    let (r, y) = ui.allocate_exact_size(vec2(boy, boy), Sense::click());
    let h = ui.ctx().animate_bool_with_time(y.id, y.hovered(), 0.08);
    ui.painter().rect_filled(r, CornerRadius::same(7), KART2.gamma_multiply(h));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, simge, tema::simge_font(boy * 0.42), tema::karis(SONUK, YAZI, h));
    y.on_hover_text(ipucu).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Yazılı düğme. `ana` ise mor dolgulu.
fn yazi_dugme(ui: &mut Ui, simge: Option<&str>, metin: &str, ana: bool, etkin: bool, en: f32, boy: f32) -> egui::Response {
    let (r, y) = ui.allocate_exact_size(vec2(en, boy), if etkin { Sense::click() } else { Sense::hover() });
    let h = ui.ctx().animate_bool_with_time(y.id, etkin && y.hovered(), 0.08);
    let (zemin, renk) = if !etkin {
        (KART, SONUK.gamma_multiply(0.6))
    } else if ana {
        (tema::karis(MOR, Color32::from_rgb(166, 148, 255), h), Color32::WHITE)
    } else {
        (tema::karis(KART2, Color32::from_rgb(45, 50, 72), h), YAZI)
    };
    ui.painter().rect_filled(r, CornerRadius::same(9), zemin);
    let yazi = ui.painter().layout_no_wrap(metin.to_owned(), tema::kalin(14.0), renk);
    let simge_en = if simge.is_some() { 22.0 } else { 0.0 };
    let x0 = r.center().x - (yazi.size().x + simge_en) / 2.0;
    if let Some(s) = simge {
        ui.painter().text(pos2(x0 + 8.0, r.center().y), Align2::CENTER_CENTER, s, tema::simge_font(14.0), renk);
    }
    ui.painter().galley(pos2(x0 + simge_en, r.center().y - yazi.size().y / 2.0), yazi, renk);
    if etkin { y.on_hover_cursor(egui::CursorIcon::PointingHand) } else { y }
}

/// Küçük resim ya da yerine simgeli kutu (yüklenirken üstünden ışık geçer).
fn kucuk_resim(ui: &Ui, r: Rect, doku: Option<&egui::TextureHandle>, yedek: &str, yukleniyor: bool) {
    let p = ui.painter();
    match doku {
        Some(d) => {
            let [w, h] = d.size();
            let (dw, dh) = (w as f32, h as f32);
            let hedef = r.width() / r.height();
            let uv = if dw / dh > hedef {
                let k = (hedef * dh / dw) / 2.0;
                Rect::from_min_max(pos2(0.5 - k, 0.0), pos2(0.5 + k, 1.0))
            } else {
                let k = (dw / hedef / dh) / 2.0;
                Rect::from_min_max(pos2(0.0, 0.5 - k), pos2(1.0, 0.5 + k))
            };
            p.add(egui::epaint::RectShape::filled(r, CornerRadius::same(8), Color32::WHITE).with_texture(d.id(), uv));
        }
        None => {
            p.rect_filled(r, CornerRadius::same(8), KART2);
            if yukleniyor {
                let t = ui.ctx().input(|i| i.time) as f32;
                let x = r.left() + (t * 0.9).fract() * (r.width() + 60.0) - 60.0;
                let parlak = Rect::from_min_max(pos2(x.max(r.left()), r.top()), pos2((x + 60.0).min(r.right()), r.bottom()));
                p.rect_filled(parlak, CornerRadius::same(8), Color32::from_rgba_unmultiplied(255, 255, 255, 10));
                ui.ctx().request_repaint_after(Duration::from_millis(33));
            }
            p.text(r.center(), Align2::CENTER_CENTER, yedek, tema::simge_font(r.height() * 0.28), SONUK.gamma_multiply(0.7));
        }
    }
}

/// İnce ilerleme çubuğu; `yuzde` yoksa akan bir parça (belirsiz).
fn ilerleme_cubugu(ui: &Ui, r: Rect, yuzde: Option<f32>, renk: Color32) {
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(3), KART2);
    match yuzde {
        Some(y) => {
            let dolu = Rect::from_min_size(r.min, vec2(r.width() * (y / 100.0).clamp(0.0, 1.0), r.height()));
            p.rect_filled(dolu, CornerRadius::same(3), renk);
        }
        None => {
            let t = ui.ctx().input(|i| i.time) as f32;
            let en = r.width() * 0.28;
            let x = r.left() + (t * 0.7).fract() * (r.width() + en) - en;
            let parca = Rect::from_min_max(pos2(x.max(r.left()), r.top()), pos2((x + en).min(r.right()), r.bottom()));
            p.rect_filled(parca, CornerRadius::same(3), renk);
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
    }
}

// ------------------------------------------------------------------ ekran

/// İndirici ekranı. Görünmezse hemen döner.
pub fn panel(ui: &mut Ui, d: &mut IndiriciDurumu) {
    if !ui.is_visible() {
        return;
    }
    let ctx = ui.ctx().clone();
    d.kuyruk.ctx_koy(ctx.clone());
    if !d.guncelleme_bakildi {
        d.guncelleme_bakildi = true;
        crate::indir::gunluk_guncelleme();
    }
    d.pano_bak();
    d.topla(&ctx);
    // Yazmayı bırakınca (0,6 sn) bilgi kendiliğinden çekilir.
    if let Some(t) = d.url_degisti {
        if t.elapsed() > Duration::from_millis(600) {
            d.bilgi_cek(&ctx);
        } else {
            ctx.request_repaint_after(Duration::from_millis(650));
        }
    }

    let alan = ui.max_rect();
    ui.painter().rect_filled(alan, CornerRadius::ZERO, ZEMIN);
    let en = (alan.width() - 48.0).clamp(520.0, 940.0);
    let bosluk = ((alan.width() - en) / 2.0).max(0.0);

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(28.0);
        ui.horizontal(|ui| {
            ui.add_space(bosluk);
            ui.vertical(|ui| {
                ui.set_width(en);
                ust_bolum(ui, d, &ctx, en);
                ui.add_space(28.0);
                kuyruk_bolumu(ui, d, en);
                ui.add_space(30.0);
            });
        });
    });
}

fn ust_bolum(ui: &mut Ui, d: &mut IndiriciDurumu, ctx: &egui::Context, en: f32) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(t!("Downloader", "İndirici")).font(tema::kalin(22.0)).color(YAZI));
        ui.add_space(6.0);
        ui.label(egui::RichText::new(t!("YouTube, Instagram, TikTok, X and hundreds of sites", "YouTube, Instagram, TikTok, X ve yüzlerce site")).font(tema::font(12.5)).color(SONUK));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if simge_dugme(ui, s::AYAR, t!("Download settings", "İndirme ayarları"), 34.0).clicked() {
                d.ayarlar_acik = !d.ayarlar_acik;
            }
            if simge_dugme(ui, s::KLASOR, &t!("Open download folder: {}", "İndirme klasörünü aç: {}", d.hedef_klasor), 34.0).clicked() {
                klasor_ac(Path::new(d.hedef_klasor.trim()));
            }
        });
    });
    if d.ayarlar_acik {
        ui.add_space(10.0);
        ayarlar_karti(ui, d, en);
    }
    ui.add_space(16.0);

    // Bağlantı çubuğu.
    let boy = 54.0;
    let (r, _) = ui.allocate_exact_size(vec2(en, boy), Sense::hover());
    let url_id = egui::Id::new("indir_url");
    let odak = ui.memory(|m| m.has_focus(url_id));
    ui.painter().rect_filled(r, CornerRadius::same(12), PANEL);
    ui.painter().rect_stroke(r, CornerRadius::same(12), Stroke::new(if odak { 1.5 } else { 1.0 }, if odak { MOR } else { CIZGI }), StrokeKind::Inside);
    ui.painter().text(pos2(r.left() + 24.0, r.center().y), Align2::CENTER_CENTER, s::BAG, tema::simge_font(16.0), if odak { MOR } else { SONUK });
    let dugme_en = 128.0;
    let kutu = Rect::from_min_max(pos2(r.left() + 46.0, r.top() + 8.0), pos2(r.right() - dugme_en - 16.0, r.bottom() - 8.0));
    let eski = d.url.clone();
    let yanit = ui.put(
        kutu,
        egui::TextEdit::singleline(&mut d.url).id(url_id).hint_text(t!("Paste link…", "Bağlantıyı yapıştır…")).font(tema::font(15.0)).frame(egui::Frame::NONE).vertical_align(egui::Align::Center),
    );
    if d.url != eski {
        d.url_degisti = Some(Instant::now());
        if d.url.trim().is_empty() {
            d.bilgi = Bilgi::Bos;
        }
    }
    let enter = yanit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let dugme_r = Rect::from_min_size(pos2(r.right() - dugme_en - 8.0, r.top() + 8.0), vec2(dugme_en, boy - 16.0));
    let gecerli = pano_baglanti(d.url.trim()).is_some();
    let dugme = ui.put(dugme_r, |ui: &mut Ui| yazi_dugme(ui, Some(s::INDIR), t!("Download", "İndir"), true, gecerli, dugme_en, boy - 16.0));
    if (dugme.clicked() || enter) && gecerli {
        d.indir();
    }

    // Panodaki bağlantı önerisi.
    if let Some(link) = d.onerilen.clone().filter(|o| o != d.url.trim()) {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(s::BAG).font(tema::simge_font(12.0)).color(KEHRIBAR));
            ui.label(egui::RichText::new(t!("Link on the clipboard:", "Panoda bağlantı var:")).font(tema::font(12.5)).color(SONUK));
            ui.label(egui::RichText::new(kisalt(&link, 60)).font(tema::font(12.5)).color(YAZI));
            if ui.add(egui::Button::new(egui::RichText::new(t!("Paste", "Yapıştır")).color(MOR).font(tema::kalin(12.5))).frame(false)).clicked() {
                d.baglanti_koy(&link, ctx);
            }
            if ui.add(egui::Button::new(egui::RichText::new(t!("Ignore", "Yoksay")).color(SONUK).font(tema::font(12.5))).frame(false)).clicked() {
                d.onerilen = None;
            }
        });
    }
    if let Some(m) = &d.mesaj {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(m).font(tema::font(12.5)).color(HATA));
    }

    if !matches!(d.bilgi, Bilgi::Bos) {
        ui.add_space(14.0);
        bilgi_karti(ui, d, ctx, en);
    }
    ui.add_space(14.0);
    bicim_secimi(ui, d, en);
    ui.add_space(10.0);
    aralik_bolumu(ui, d, en);
}

fn sure_yazi(sn: f64) -> String {
    let t = sn.max(0.0).round() as u64;
    if t >= 3600 { format!("{}:{:02}:{:02}", t / 3600, (t / 60) % 60, t % 60) } else { format!("{:02}:{:02}", t / 60, t % 60) }
}

fn sure_coz(m: &str) -> Option<f64> {
    let mut sn = 0.0;
    for p in m.trim().replace(',', ".").split(':') {
        sn = sn * 60.0 + p.trim().parse::<f64>().ok()?;
    }
    Some(sn)
}

/// "Yalnız bir bölümünü indir": iki tutamaklı çubuk ve elle yazılan saatler.
fn aralik_bolumu(ui: &mut Ui, d: &mut IndiriciDurumu, en: f32) {
    let sure = match &d.bilgi {
        Bilgi::Geldi { bilgi } => bilgi.sure,
        _ => 0.0,
    };
    egui::Frame::new().fill(PANEL).corner_radius(12).inner_margin(egui::Margin::symmetric(16, 12)).show(ui, |ui| {
        ui.set_width(en - 32.0);
        ui.horizontal(|ui| {
            ui.checkbox(&mut d.aralik_acik, egui::RichText::new(t!("Download only a part", "Yalnız bir bölümünü indir")).font(tema::kalin(13.0)).color(YAZI));
            if d.aralik_acik {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let uz = (d.aralik_son - d.aralik_bas).max(0.0);
                    ui.label(egui::RichText::new(format!("{} indirilecek", sure_yazi(uz))).font(tema::font(12.0)).color(CAM));
                });
            }
        });
        if !d.aralik_acik {
            return;
        }
        if d.aralik_son <= 0.0 && sure > 0.0 {
            d.aralik_son = sure;
        }
        let ust = if sure > 0.0 { sure } else { d.aralik_son.max(d.aralik_bas + 1.0).max(60.0) };
        ui.add_space(10.0);
        // Çubuk.
        let (r, y) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click_and_drag());
        let iz = Rect::from_min_max(pos2(r.left() + 8.0, r.center().y - 3.0), pos2(r.right() - 8.0, r.center().y + 3.0));
        let x_t = |x: f32| ((x - iz.left()) / iz.width()).clamp(0.0, 1.0) as f64 * ust;
        let t_x = |t: f64| iz.left() + (t / ust).clamp(0.0, 1.0) as f32 * iz.width();
        let p = ui.painter();
        p.rect_filled(iz, CornerRadius::same(3), KART2);
        let (xa, xb) = (t_x(d.aralik_bas), t_x(d.aralik_son));
        p.rect_filled(Rect::from_min_max(pos2(xa, iz.top()), pos2(xb, iz.bottom())), CornerRadius::same(3), MOR);
        for x in [xa, xb] {
            p.circle_filled(pos2(x, iz.center().y), 8.0, Color32::WHITE);
            p.circle_stroke(pos2(x, iz.center().y), 8.0, Stroke::new(2.0, MOR));
        }
        let tutamak_id = ui.scope_id().with("aralik_tutamak");
        if y.drag_started()
            && let Some(f) = y.interact_pointer_pos()
        {
            let hangi: u8 = if (f.x - xa).abs() <= (f.x - xb).abs() { 0 } else { 1 };
            ui.data_mut(|v| v.insert_temp(tutamak_id, hangi));
        }
        if (y.dragged() || y.clicked())
            && let Some(f) = y.interact_pointer_pos()
        {
            let hangi: u8 = if y.clicked() { if (f.x - xa).abs() <= (f.x - xb).abs() { 0 } else { 1 } } else { ui.data(|v| v.get_temp(tutamak_id)).unwrap_or(0) };
            let t = x_t(f.x);
            if hangi == 0 {
                d.aralik_bas = t.min(d.aralik_son - 1.0).max(0.0);
            } else {
                d.aralik_son = t.max(d.aralik_bas + 1.0).min(ust);
            }
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let alan = |ui: &mut Ui, v: &mut f64, ad: &str| {
                ui.label(egui::RichText::new(ad).font(tema::font(12.0)).color(SONUK));
                ui.add_sized(vec2(84.0, 24.0), egui::DragValue::new(v).speed(1.0).range(0.0..=ust).custom_formatter(|n, _| sure_yazi(n)).custom_parser(sure_coz));
            };
            alan(ui, &mut d.aralik_bas, t!("Start", "Başlangıç"));
            ui.add_space(8.0);
            alan(ui, &mut d.aralik_son, t!("End", "Bitiş"));
            if sure > 0.0 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(format!("Video {}", sure_yazi(sure))).font(tema::font(12.0)).color(SONUK));
                });
            }
        });
        if d.aralik_son <= d.aralik_bas {
            d.aralik_son = (d.aralik_bas + 1.0).min(ust);
        }
    });
}

fn bilgi_karti(ui: &mut Ui, d: &mut IndiriciDurumu, ctx: &egui::Context, en: f32) {
    let boy = 132.0;
    match &d.bilgi {
        Bilgi::Bos => {}
        Bilgi::Cekiliyor { .. } => {
            let (r, _) = ui.allocate_exact_size(vec2(en, boy), Sense::hover());
            ui.painter().rect_filled(r, CornerRadius::same(14), PANEL);
            let resim = Rect::from_min_size(r.min + vec2(14.0, 14.0), vec2(184.0, 104.0));
            kucuk_resim(ui, resim, None, s::VIDEO, true);
            let x = resim.right() + 18.0;
            for (i, w) in [(0, 0.62), (1, 0.38), (2, 0.24)] {
                let satir = Rect::from_min_size(pos2(x, r.top() + 22.0 + i as f32 * 26.0), vec2((r.right() - x - 20.0) * w, 12.0));
                ui.painter().rect_filled(satir, CornerRadius::same(4), KART2);
            }
            ui.painter().text(pos2(x, r.bottom() - 22.0), Align2::LEFT_CENTER, t!("Fetching info…", "Bilgi alınıyor…"), tema::font(12.0), SONUK);
        }
        Bilgi::Hata { mesaj } => {
            let mesaj = mesaj.clone();
            egui::Frame::new().fill(PANEL).corner_radius(14).inner_margin(14).show(ui, |ui| {
                ui.set_width(en - 28.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(s::UYARI).font(tema::simge_font(16.0)).color(UYARI));
                    ui.label(egui::RichText::new(t!("Could not get info for this link. You can still try the download.", "Bu bağlantının bilgisi alınamadı. Yine de indirmeyi deneyebilirsin.")).font(tema::font(13.0)).color(YAZI));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if simge_dugme(ui, s::YENILE, "Tekrar dene", 28.0).clicked() {
                            d.bilgi_cek(ctx);
                        }
                    });
                });
                ui.label(egui::RichText::new(kisalt(&mesaj, 160)).font(tema::font(11.5)).color(SONUK));
            });
        }
        Bilgi::Geldi { bilgi } => {
            let b = bilgi.as_ref().clone();
            let (r, _) = ui.allocate_exact_size(vec2(en, boy), Sense::hover());
            ui.painter().rect_filled(r, CornerRadius::same(14), PANEL);
            let resim = Rect::from_min_size(r.min + vec2(14.0, 14.0), vec2(184.0, 104.0));
            let doku = d.resim(&b.kucuk_resim).cloned();
            kucuk_resim(ui, resim, doku.as_ref(), s::VIDEO, d.resimler.contains_key(&b.kucuk_resim) && doku.is_none());
            if b.sure > 0.0 {
                let g = ui.painter().layout_no_wrap(crate::bilgi::sure_yazi(b.sure), tema::kalin(11.0), Color32::WHITE);
                let kutu = Rect::from_min_size(pos2(resim.right() - g.size().x - 14.0, resim.bottom() - g.size().y - 10.0), g.size() + vec2(8.0, 4.0));
                ui.painter().rect_filled(kutu, CornerRadius::same(4), Color32::from_black_alpha(190));
                ui.painter().galley(kutu.min + vec2(4.0, 2.0), g, Color32::WHITE);
            }
            let x = resim.right() + 18.0;
            let baslik = ui.painter().layout(b.baslik.clone(), tema::kalin(15.5), YAZI, r.right() - x - 20.0);
            let baslik_boy = baslik.size().y.min(44.0);
            ui.painter().with_clip_rect(Rect::from_min_size(pos2(x, r.top() + 16.0), vec2(r.right() - x - 16.0, 44.0))).galley(pos2(x, r.top() + 16.0), baslik, YAZI);
            let mut alt = b.kanal.clone();
            if b.oynatma_listesi_mi {
                alt = t!("{alt}  ·  Playlist, {} videos", "{alt}  ·  Oynatma listesi, {} video", b.oynatma_listesi.len());
            }
            ui.painter().text(pos2(x, r.top() + 24.0 + baslik_boy), Align2::LEFT_TOP, alt, tema::font(12.5), SONUK);
            let site = b.web_url.split('/').nth(2).unwrap_or("").trim_start_matches("www.").to_string();
            ui.painter().text(pos2(x, r.bottom() - 22.0), Align2::LEFT_CENTER, site, tema::font(11.5), SONUK.gamma_multiply(0.8));
            if b.oynatma_listesi_mi {
                let kutu = Rect::from_min_size(pos2(r.right() - 210.0, r.bottom() - 36.0), vec2(196.0, 26.0));
                ui.put(kutu, egui::Checkbox::new(&mut d.oynatma_listesi, t!("Download the whole list", "Bütün listeyi indir")));
            }
        }
    }
}

fn bicim_secimi(ui: &mut Ui, d: &mut IndiriciDurumu, en: f32) {
    let boy = 74.0;
    let ara = 12.0;
    let kart_en = (en - ara) / 2.0;
    let (r, _) = ui.allocate_exact_size(vec2(en, boy), Sense::hover());
    let secenekler = [(true, s::VIDEO, "Video", t!("MP4, video and audio", "MP4, görüntü ve ses")), (false, s::SES, t!("Audio only", "Yalnız ses"), t!("MP3, M4A or WAV", "MP3, M4A ya da WAV"))];
    for (i, (video, simge, ad, alt)) in secenekler.into_iter().enumerate() {
        let kart = Rect::from_min_size(pos2(r.left() + i as f32 * (kart_en + ara), r.top()), vec2(kart_en, boy));
        let secim_r = Rect::from_min_size(pos2(kart.right() - 150.0, kart.center().y - 14.0), vec2(136.0, 28.0));
        let secili = (d.tur == Tur::Mp4) == video;
        let y = ui.interact(kart, ui.scope_id().with(("bicim", i)), Sense::click());
        let h = ui.ctx().animate_bool_with_time(y.id, y.hovered(), 0.08);
        let s_an = ui.ctx().animate_bool_with_time(y.id.with("s"), secili, 0.15);
        let p = ui.painter();
        p.rect_filled(kart, CornerRadius::same(12), tema::karis(tema::karis(PANEL, KART, h), Color32::from_rgb(34, 30, 64), s_an));
        p.rect_stroke(kart, CornerRadius::same(12), Stroke::new(1.0 + s_an * 0.5, tema::karis(CIZGI, MOR, s_an)), StrokeKind::Inside);
        let daire = pos2(kart.left() + 36.0, kart.center().y);
        p.circle_filled(daire, 19.0, tema::karis(KART2, MOR, s_an * 0.85));
        p.text(daire, Align2::CENTER_CENTER, simge, tema::simge_font(16.0), tema::karis(SONUK, Color32::WHITE, s_an));
        p.text(pos2(kart.left() + 66.0, kart.center().y - 9.0), Align2::LEFT_CENTER, ad, tema::kalin(14.5), YAZI);
        p.text(pos2(kart.left() + 66.0, kart.center().y + 11.0), Align2::LEFT_CENTER, alt, tema::font(12.0), SONUK);
        if y.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            d.tur = if video { Tur::Mp4 } else if d.tur == Tur::Mp4 { Tur::Mp3 } else { d.tur };
        }
        if secili {
            // new_child: kartın içine çizer ama sayfanın akışını kaydırmaz.
            ui.new_child(egui::UiBuilder::new().max_rect(secim_r)).scope(|ui| {
                if video {
                    egui::ComboBox::from_id_salt("cozunurluk").width(130.0).selected_text(d.cozunurluk.ad()).show_ui(ui, |ui| {
                        for c in Cozunurluk::secenekler() {
                            ui.selectable_value(&mut d.cozunurluk, c, c.ad());
                        }
                    });
                } else {
                    let ad = match d.tur {
                        Tur::Mp3 => format!("MP3 · {}", d.mp3_kalite.ad()),
                        Tur::M4a => "M4A".to_string(),
                        _ => "WAV".to_string(),
                    };
                    egui::ComboBox::from_id_salt("ses_bicim").width(130.0).selected_text(ad).show_ui(ui, |ui| {
                        for k in Mp3Kalite::secenekler() {
                            if ui.selectable_label(d.tur == Tur::Mp3 && d.mp3_kalite == k, format!("MP3 · {}", k.ad())).clicked() {
                                d.tur = Tur::Mp3;
                                d.mp3_kalite = k;
                            }
                        }
                        ui.separator();
                        ui.selectable_value(&mut d.tur, Tur::M4a, t!("M4A (lossless copy)", "M4A (kayıpsız kopya)"));
                        ui.selectable_value(&mut d.tur, Tur::Wav, t!("WAV (for editing)", "WAV (düzenleme için)"));
                    });
                }
            });
        }
    }
}

fn ayarlar_karti(ui: &mut Ui, d: &mut IndiriciDurumu, en: f32) {
    egui::Frame::new().fill(PANEL).corner_radius(12).inner_margin(16).stroke(Stroke::new(1.0, CIZGI)).show(ui, |ui| {
        ui.set_width(en - 32.0);
        egui::Grid::new("indir_ayar").num_columns(2).spacing(vec2(16.0, 12.0)).show(ui, |ui| {
            ui.label(egui::RichText::new(t!("Folder", "Klasör")).color(SONUK));
            ui.horizontal(|ui| {
                ui.add_sized(vec2((en - 260.0).max(200.0), 26.0), egui::TextEdit::singleline(&mut d.hedef_klasor));
                if ui.button(t!("Change…", "Değiştir…")).clicked()
                    && let Some(k) = rfd::FileDialog::new().set_directory(d.hedef_klasor.trim()).pick_folder()
                {
                    d.hedef_klasor = k.display().to_string();
                }
            });
            ui.end_row();
            ui.label(egui::RichText::new(t!("File name", "Dosya adı")).color(SONUK));
            ui.horizontal(|ui| {
                ui.add_sized(vec2(220.0, 26.0), egui::TextEdit::singleline(&mut d.dosya_sablonu));
                ui.label(egui::RichText::new("%(title)s, %(id)s, %(uploader)s").font(tema::font(11.5)).color(SONUK));
            });
            ui.end_row();
            ui.label(egui::RichText::new(t!("Sites that need sign-in", "Giriş isteyen siteler")).color(SONUK));
            ui.horizontal(|ui| {
                let ad = d.cerez.clone().map(|c| t!("{} cookies", "{} çerezleri", c)).unwrap_or_else(|| t!("Off", "Kapalı").into());
                egui::ComboBox::from_id_salt("cerez").selected_text(ad).width(170.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.cerez, None, t!("Off", "Kapalı"));
                    for t in ["firefox", "chrome", "edge", "brave", "opera"] {
                        ui.selectable_value(&mut d.cerez, Some(t.to_string()), tf!("{t} cookies", "{t} çerezleri"));
                    }
                });
                ui.label(egui::RichText::new(t!("For Instagram, X and age-restricted videos. You must be signed in to that site in your browser.", "Instagram, X, yaş sınırlı videolar için. Tarayıcıda o siteye giriş yapmış olmalısın.")).font(tema::font(11.0)).color(SONUK));
            });
            ui.end_row();
            ui.label(egui::RichText::new("yt-dlp").color(SONUK));
            ui.horizontal(|ui| {
                if ui.add_enabled(d.guncelleme.is_none(), egui::Button::new(t!("Update now", "Şimdi güncelle"))).clicked() {
                    let c = ui.ctx().clone();
                    d.guncelle(None, &c);
                }
                ui.label(egui::RichText::new(t!("Updates itself once a day.", "Günde bir kez kendiliğinden güncellenir.")).font(tema::font(11.0)).color(SONUK));
            });
            ui.end_row();
            ui.label(egui::RichText::new(t!("Extras", "Ekler")).color(SONUK));
            ui.horizontal(|ui| {
                ui.checkbox(&mut d.altyazi, t!("Subtitles (tr, en)", "Altyazı (tr, en)"));
                ui.add_space(12.0);
                ui.checkbox(&mut d.kucuk_resim, t!("Also save the thumbnail", "Küçük resmi de kaydet"));
            });
            ui.end_row();
        });
    });
}

fn kuyruk_bolumu(ui: &mut Ui, d: &mut IndiriciDurumu, en: f32) {
    let ogeler = d.kuyruk.anlik();
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(t!("Downloads", "İndirmeler")).font(tema::kalin(16.0)).color(YAZI));
        let calisan = ogeler.iter().filter(|o| o.durum.calisiyor_mu()).count();
        if !ogeler.is_empty() {
            let m = if calisan > 0 { t!("{calisan} running, {} total", "{calisan} sürüyor, {} toplam", ogeler.len()) } else { t!("{} items", "{} öğe", ogeler.len()) };
            ui.label(egui::RichText::new(m).font(tema::font(12.0)).color(SONUK));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ogeler.iter().any(|o| o.durum.bitmis_mi()) && ui.add(egui::Button::new(egui::RichText::new(t!("Clear finished", "Bitenleri temizle")).color(SONUK).font(tema::font(12.5))).frame(false)).clicked() {
                d.kuyruk.bitmisleri_temizle();
            }
        });
    });
    ui.add_space(10.0);
    if ogeler.is_empty() {
        let (r, _) = ui.allocate_exact_size(vec2(en, 120.0), Sense::hover());
        ui.painter().rect_stroke(r, CornerRadius::same(14), Stroke::new(1.0, CIZGI), StrokeKind::Inside);
        ui.painter().text(pos2(r.center().x, r.center().y - 14.0), Align2::CENTER_CENTER, s::INDIR, tema::simge_font(22.0), SONUK.gamma_multiply(0.6));
        ui.painter().text(pos2(r.center().x, r.center().y + 16.0), Align2::CENTER_CENTER, t!("No downloads yet. Paste a link and press Download.", "Henüz indirme yok. Bir bağlantı yapıştırıp İndir'e bas."), tema::font(13.0), SONUK);
        return;
    }
    for o in ogeler.iter().rev() {
        oge_karti(ui, d, o, en);
        ui.add_space(8.0);
    }
}

fn oge_karti(ui: &mut Ui, d: &mut IndiriciDurumu, o: &OgeGorunum, en: f32) {
    let boy = 82.0;
    let (r, y) = ui.allocate_exact_size(vec2(en, boy), Sense::hover());
    let h = ui.ctx().animate_bool_with_time(y.id.with(o.id), y.hovered(), 0.1);
    ui.painter().rect_filled(r, CornerRadius::same(12), tema::karis(PANEL, KART, h));
    let resim = Rect::from_min_size(r.min + vec2(10.0, 10.0), vec2(110.0, 62.0));
    let adres = d.oge_resmi.get(&o.id).cloned().unwrap_or_default();
    let doku = d.resim(&adres).cloned();
    kucuk_resim(ui, resim, doku.as_ref(), s::VIDEO, false);
    let x = resim.right() + 14.0;
    let sag = r.right() - 196.0;
    let baslik = if o.baslik.is_empty() { o.url.clone() } else { o.baslik.clone() };
    let g = ui.painter().layout_no_wrap(kisalt(&baslik, 80), tema::kalin(13.5), YAZI);
    ui.painter().with_clip_rect(Rect::from_min_max(pos2(x, r.top()), pos2(sag, r.bottom()))).galley(pos2(x, r.top() + 14.0), g, YAZI);
    let (renk, yuzde) = match &o.durum {
        Durum::Iniyor { yuzde, .. } => (MOR, Some(*yuzde)),
        Durum::Hazirlaniyor | Durum::Bekliyor => (UYARI, None),
        Durum::Bitti { .. } => (CAM, Some(100.0)),
        Durum::Hata { .. } => (HATA, Some(100.0)),
        Durum::Iptal => (SONUK, Some(0.0)),
    };
    let hata = matches!(o.durum, Durum::Hata { .. });
    ui.painter().text(pos2(x, r.top() + 40.0), Align2::LEFT_CENTER, kisalt(&durum_yazi(&o.durum), 90), tema::font(12.0), if hata { HATA } else { SONUK });
    let cubuk = Rect::from_min_size(pos2(x, r.bottom() - 18.0), vec2(sag - x, 5.0));
    if matches!(o.durum, Durum::Bekliyor) {
        ui.painter().rect_filled(cubuk, CornerRadius::same(3), KART2);
    } else {
        ilerleme_cubugu(ui, cubuk, yuzde, renk);
    }

    let dugme_alan = Rect::from_min_max(pos2(sag + 8.0, r.top()), pos2(r.right() - 10.0, r.bottom()));
    ui.new_child(egui::UiBuilder::new().max_rect(dugme_alan).layout(egui::Layout::right_to_left(egui::Align::Center))).scope(|ui| match &o.durum {
        Durum::Bitti { dosyalar } => {
            if let Some(ilk) = dosyalar.first().cloned() {
                if simge_dugme(ui, s::KLASOR, t!("Show in folder", "Klasörde göster"), 32.0).clicked() {
                    klasorde_goster(&ilk);
                }
                if simge_dugme(ui, s::OYNAT, t!("Open", "Aç"), 32.0).clicked() {
                    dosya_ac(&ilk);
                }
                if simge_dugme(ui, s::VIDEO, t!("Add to video project (new project if none is open)", "Video projesine ekle (açık proje yoksa yeni proje)"), 32.0).clicked() {
                    d.istek = Some(Istek::VideoyaEkle(ilk.clone()));
                }
                if simge_dugme(ui, s::SES, t!("Open in audio editor", "Ses editöründe aç"), 32.0).clicked() {
                    d.istek = Some(Istek::SesteAc(ilk.clone()));
                }
            } else if simge_dugme(ui, s::KLASOR, t!("Open folder", "Klasörü aç"), 32.0).clicked() {
                klasor_ac(&o.klasor);
            }
            ui.label(egui::RichText::new(s::TAMAM).font(tema::simge_font(14.0)).color(CAM));
        }
        Durum::Hata { .. } | Durum::Iptal => {
            if simge_dugme(ui, s::KAPAT, t!("Remove from list", "Listeden kaldır"), 32.0).clicked() {
                d.kuyruk.kaldir(o.id);
            }
            if simge_dugme(ui, s::YENILE, "Tekrar dene", 32.0).clicked() {
                d.url = o.url.clone();
                d.indir();
                d.kuyruk.kaldir(o.id);
            }
            if let Durum::Hata { mesaj } = &o.durum
                && (mesaj.contains("403") || mesaj.contains("güncel") || mesaj.contains("okunamadı") || mesaj.contains("out of date") || mesaj.contains("Could not read"))
            {
                let c = ui.ctx().clone();
                if d.guncelleme.is_none() && simge_dugme(ui, "\u{E895}", t!("update yt-dlp and try again (a 403 error is usually fixed this way)", "yt-dlp'yi güncelle ve tekrar dene (403 hatası genelde bununla düzelir)"), 32.0).clicked() {
                    let u = o.url.clone();
                    d.kuyruk.kaldir(o.id);
                    d.guncelle(Some(u), &c);
                }
            }
        }
        _ => {
            if simge_dugme(ui, s::KAPAT, t!("Cancel", "İptal et"), 32.0).clicked() {
                d.kuyruk.iptal(o.id);
            }
        }
    });
    if o.durum.calisiyor_mu() {
        ui.ctx().request_repaint_after(Duration::from_millis(250));
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn panodan_baglanti_bulma() {
        assert_eq!(pano_baglanti("https://youtu.be/abc123").as_deref(), Some("https://youtu.be/abc123"));
        assert_eq!(pano_baglanti("bak: (https://ornek.com/v?id=7), sonra").as_deref(), Some("https://ornek.com/v?id=7"));
        assert_eq!(pano_baglanti("link yok burada"), None);
        assert_eq!(pano_baglanti("http://x"), None);
        assert_eq!(pano_baglanti("https://example.com").as_deref(), Some("https://example.com"));
    }

    #[test]
    fn durum_yazilari() {
        assert_eq!(durum_yazi(&Durum::Bekliyor), "Queued");
        assert!(durum_yazi(&Durum::Iniyor { yuzde: 42.0, hiz: Some(1024.0), kalan: Some(65) }).contains("%42"));
        assert!(durum_yazi(&Durum::Hata { mesaj: "bölgeye kapalı".into() }).contains("bölgeye kapalı"));
        assert!(durum_yazi(&Durum::Bitti { dosyalar: vec![PathBuf::from("C:/x/a.mp4")] }).contains("a.mp4"));
    }

    #[test]
    fn kisaltma() {
        assert_eq!(kisalt("abc", 5), "abc");
        assert_eq!(kisalt("abcdefgh", 5), "abcd…");
    }
}
