//! Ses editörünün ekranı: Audacity düzeninde. Üstte menüler ve araç çubuğu (oynatma, düzen, yakınlaştırma,
//! seviye ölçer), ortada zaman cetveli, iz başlığı ve büyük dalga, altında konuşma etiketleri ve genel bakış
//! şeridi, en altta seçim çubuğu. Efektler ve dışa aktarma küçük pencerelerde açılır.
//!
//! Ses işleme `duzen::Belge` ve `isler` üzerinden yapılır; bu dosya yalnız arayüzdür.

use raven_dil::{t, tf};
use crate::donustur::{Bicim, Kanal};
use crate::duzen::{Belge, Egri, FadeTuru};
use crate::isler::{DisaAktarAyar, IsGirdi};
use crate::panel::SesDurumu;
use crate::png;
use crate::spiker::AlgilamaAyar;
use crate::tema::{self, CAM, CIZGI, HATA, KART, KART2, MOR, PANEL, SONUK, YAZI, ZEMIN};
use egui::{Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use std::path::PathBuf;

/// Açık efekt / dışa aktarma penceresi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pencere {
    Fade(FadeTuru),
    Kazanc,
    Normallestir,
    Sinirla,
    Hiz,
    Sessizlik,
    DisaAktar,
    Konusma,
    Suzgec(Suzgec),
}

/// ffmpeg süzgeciyle yapılan efektler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suzgec {
    BasTiz,
    AlcakGecir,
    YuksekGecir,
    Gurultu,
    Sikistirici,
    Yanki,
    Perde,
    Ters,
    SessizlikSil,
}

impl Suzgec {
    pub fn ad(self) -> &'static str {
        match self {
            Suzgec::BasTiz => t!("Bass and treble", "Bas ve tiz"),
            Suzgec::AlcakGecir => t!("Low-pass filter", "Alçak geçiren filtre"),
            Suzgec::YuksekGecir => t!("High-pass filter", "Yüksek geçiren filtre"),
            Suzgec::Gurultu => t!("Reduce noise", "Gürültü azalt"),
            Suzgec::Sikistirici => t!("Compressor", "Sıkıştırıcı"),
            Suzgec::Yanki => t!("Echo", "Yankı"),
            Suzgec::Perde => t!("Pitch", "Perde (ton)"),
            Suzgec::Ters => t!("Reverse", "Tersine çevir"),
            Suzgec::SessizlikSil => t!("Shorten gaps", "Boşlukları kısalt"),
        }
    }
    fn aciklama(self) -> &'static str {
        match self {
            Suzgec::BasTiz => t!("Raises or lowers the low (bass) and high (treble) sounds separately.", "Kalın (bas) ve ince (tiz) sesleri ayrı ayrı yükseltir ya da kısar."),
            Suzgec::AlcakGecir => t!("Cuts everything above this frequency: removes hiss and crackle, the sound gets muffled.", "Bu frekansın üstünü keser: tıslamayı ve cızırtıyı alır, ses boğuklaşır."),
            Suzgec::YuksekGecir => t!("Cuts everything below this frequency: removes hum, wind and desk rumble.", "Bu frekansın altını keser: uğultuyu, rüzgârı ve masa titreşimini alır."),
            Suzgec::Gurultu => t!("Reduces constant background noise (fan, AC, rustle). Too much makes the sound metallic.", "Sabit arka plan gürültüsünü (fan, klima, hışırtı) azaltır. Fazlası sesi metalikleştirir."),
            Suzgec::Sikistirici => t!("Presses down loud parts and lifts quiet ones: speech sounds fuller and more even.", "Yüksek yerleri bastırıp alçak yerleri yaklaştırır: konuşma daha dolgun ve eşit duyulur."),
            Suzgec::Yanki => t!("Adds a delayed copy of the sound.", "Sesin gecikmiş bir kopyasını ekler."),
            Suzgec::Perde => t!("Makes the sound higher or lower, speed stays the same. 12 semitones make one octave.", "Sesi inceltir ya da kalınlaştırır, hız aynı kalır. 12 yarım ton bir oktavdır."),
            Suzgec::Ters => t!("Plays the sound backwards.", "Sesi sondan başa çalar."),
            Suzgec::SessizlikSil => t!("Shortens silent gaps above the threshold to at most this length. Shorter pauses are left alone, so speech stays natural.", "Eşikten sessiz boşlukları en fazla bu süreye kısaltır. Daha kısa duraklamalara dokunmaz, konuşma doğal kalır."),
        }
    }
    pub fn hepsi() -> [Suzgec; 9] {
        [Suzgec::BasTiz, Suzgec::AlcakGecir, Suzgec::YuksekGecir, Suzgec::Gurultu, Suzgec::Sikistirici, Suzgec::Yanki, Suzgec::Perde, Suzgec::Ters, Suzgec::SessizlikSil]
    }
}

/// Efekt pencerelerinin değerleri (oturum boyunca hatırlanır).
#[derive(Clone, Debug)]
pub struct EfektAyar {
    pub bas_db: f64,
    pub tiz_db: f64,
    pub alcak_hz: f64,
    pub yuksek_hz: f64,
    pub gurultu_db: f64,
    pub sik_esik_db: f64,
    pub sik_oran: f64,
    pub yanki_ms: f64,
    pub yanki_sonum: f64,
    pub perde_yarim: f64,
    pub sessiz_esik_db: f64,
    pub sessiz_sn: f64,
}

impl Default for EfektAyar {
    fn default() -> Self {
        EfektAyar { bas_db: 3.0, tiz_db: 0.0, alcak_hz: 8000.0, yuksek_hz: 80.0, gurultu_db: 12.0, sik_esik_db: -18.0, sik_oran: 3.0, yanki_ms: 250.0, yanki_sonum: 0.35, perde_yarim: 0.0, sessiz_esik_db: -45.0, sessiz_sn: 0.4 }
    }
}

impl EfektAyar {
    /// ffmpeg `-af` metni.
    pub fn af(&self, s: Suzgec) -> String {
        match s {
            Suzgec::BasTiz => format!("bass=g={:.1}:f=100,treble=g={:.1}:f=6000", self.bas_db, self.tiz_db),
            Suzgec::AlcakGecir => format!("lowpass=f={:.0}", self.alcak_hz),
            Suzgec::YuksekGecir => format!("highpass=f={:.0}", self.yuksek_hz),
            Suzgec::Gurultu => format!("afftdn=nr={:.1}:nf=-40", self.gurultu_db),
            Suzgec::Sikistirici => format!("acompressor=threshold={:.5}:ratio={:.2}:attack=10:release=200:makeup=1", 10f64.powf(self.sik_esik_db / 20.0), self.sik_oran),
            Suzgec::Yanki => format!("aecho=0.8:0.88:{:.0}:{:.2}", self.yanki_ms, self.yanki_sonum),
            Suzgec::Perde => {
                let k = 2f64.powf(self.perde_yarim / 12.0);
                format!("asetrate={:.0},aresample={},atempo={:.6}", crate::HIZ as f64 * k, crate::HIZ, 1.0 / k)
            }
            Suzgec::Ters => "areverse".into(),
            Suzgec::SessizlikSil => format!(
                "silenceremove=start_periods=1:start_threshold={0:.0}dB:stop_periods=-1:stop_duration={1:.2}:stop_threshold={0:.0}dB",
                self.sessiz_esik_db, self.sessiz_sn
            ),
        }
    }
}

const BASLIK_EN: f32 = 196.0;
const CETVEL: f32 = 26.0;
const ETIKET: f32 = 30.0;
const GENEL: f32 = 34.0;

/// Segoe MDL2 simgeleri.
mod s {
    pub const BASA: &str = "\u{E892}";
    pub const OYNAT: &str = "\u{E768}";
    pub const DURAKLAT: &str = "\u{E769}";
    pub const DUR: &str = "\u{E71A}";
    pub const SONA: &str = "\u{E893}";
    pub const DONGU: &str = "\u{E8EE}";
    pub const KES: &str = "\u{E8C6}";
    pub const KOPYA: &str = "\u{E8C8}";
    pub const YAPISTIR: &str = "\u{E77F}";
    pub const SIL: &str = "\u{E74D}";
    pub const KIRP: &str = "\u{E7A8}";
    pub const SESSIZ: &str = "\u{E74F}";
    pub const GERI: &str = "\u{E7A7}";
    pub const ILERI: &str = "\u{E7A6}";
    pub const YAKIN: &str = "\u{E8A3}";
    pub const UZAK: &str = "\u{E71F}";
    pub const SECIME: &str = "\u{E9A6}";
    pub const TUMU: &str = "\u{E740}";
    pub const SES: &str = "\u{E8D6}";
    pub const KAPAT: &str = "\u{E711}";
}

/// Saati `dd:ss.mmm` (bir saatten uzunsa `s:dd:ss.mmm`) yazar.
pub fn zaman_tam(sn: f64) -> String {
    let sn = sn.max(0.0);
    let ms = ((sn - sn.floor()) * 1000.0).round().min(999.0) as u64;
    let t = sn.floor() as u64;
    let (s, d, sa) = (t % 60, (t / 60) % 60, t / 3600);
    if sa > 0 { format!("{sa}:{d:02}:{s:02}.{ms:03}") } else { format!("{d:02}:{s:02}.{ms:03}") }
}

fn zaman_coz(m: &str) -> Option<f64> {
    let m = m.trim().replace(',', ".");
    let parca: Vec<&str> = m.split(':').collect();
    let mut sn = 0.0;
    for p in &parca {
        sn = sn * 60.0 + p.trim().parse::<f64>().ok()?;
    }
    Some(sn)
}

/// Kare boyutunda simgeli araç düğmesi.
fn dugme(ui: &mut Ui, simge: &str, ipucu: &str, etkin: bool, aktif: bool) -> egui::Response {
    let (r, y) = ui.allocate_exact_size(vec2(32.0, 32.0), if etkin { Sense::click() } else { Sense::hover() });
    let ustunde = ui.ctx().animate_bool_with_time(y.id, etkin && y.hovered(), 0.08);
    let zemin = if aktif { tema::karis(KART2, MOR, 0.35) } else { KART2.gamma_multiply(ustunde) };
    ui.painter().rect_filled(r, CornerRadius::same(7), zemin);
    let renk = if !etkin { SONUK.gamma_multiply(0.45) } else if aktif { YAZI } else { tema::karis(tema::karis(SONUK, YAZI, 0.55), YAZI, ustunde) };
    ui.painter().text(r.center(), Align2::CENTER_CENTER, simge, tema::simge_font(15.0), renk);
    y.on_hover_text(ipucu)
}

fn ayrac(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(13.0, 26.0), Sense::hover());
    ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, CIZGI));
}

/// Üstteki menü düğmesi (Dosya, Düzen ...).
fn menu<R>(ui: &mut Ui, ad: &str, icerik: impl FnOnce(&mut Ui) -> R) {
    ui.menu_button(egui::RichText::new(ad).font(tema::font(13.5)).color(YAZI), |ui| {
        ui.set_min_width(230.0);
        icerik(ui);
    });
}

fn menu_ogesi(ui: &mut Ui, ad: &str, kisayol: &str, etkin: bool) -> bool {
    let tik = ui.add_enabled(etkin, egui::Button::new(ad).shortcut_text(kisayol).min_size(vec2(220.0, 24.0))).clicked();
    if tik {
        ui.close();
    }
    tik
}

/// Ses editörünün bütün ekranı.
pub fn ciz(ui: &mut Ui, d: &mut SesDurumu, ctx: &egui::Context) {
    kisayollar(d, ctx);
    let var = d.belge.is_some();
    let bos = !d.mesgul();

    // ---- Araç çubuğu ----
    egui::Panel::top("ses_arac").exact_size(50.0).frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(10, 0))).show_inside(ui, |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            menu(ui, t!("File", "Dosya"), |ui| {
                if menu_ogesi(ui, t!("Open…", "Aç…"), "Ctrl+O", bos) {
                    dosya_sec(d, ctx);
                }
                ui.separator();
                if menu_ogesi(ui, t!("Export…", "Dışa aktar…"), "Ctrl+Shift+E", var && bos) {
                    d.disa_secim = false;
                    d.pencere = Some(Pencere::DisaAktar);
                }
                let secim_var = d.belge.as_ref().is_some_and(|b| b.secim.is_some());
                if menu_ogesi(ui, t!("Export selection…", "Seçimi dışa aktar…"), "", secim_var && bos) {
                    d.disa_secim = true;
                    d.pencere = Some(Pencere::DisaAktar);
                }
                ui.separator();
                if menu_ogesi(ui, t!("Open folder", "Klasörü aç"), "", var) {
                    if let Some(k) = d.belge.as_ref().and_then(|b| b.kaynak.as_ref()).and_then(|p| p.parent()) {
                        crate::panel::klasor_ac(k);
                    }
                }
            });
            menu(ui, t!("Edit", "Düzen"), |ui| {
                let secim_var = d.belge.as_ref().is_some_and(|b| b.secim.is_some());
                let (geri, ileri) = d.belge.as_ref().map(|b| (b.geri_var(), b.yinele_var())).unwrap_or((false, false));
                if menu_ogesi(ui, t!("Undo", "Geri al"), "Ctrl+Z", geri) {
                    d.geri_ileri(false);
                }
                if menu_ogesi(ui, t!("Redo", "Yinele"), "Ctrl+Y", ileri) {
                    d.geri_ileri(true);
                }
                ui.separator();
                if menu_ogesi(ui, t!("Cut", "Kes"), "Ctrl+X", secim_var && bos) {
                    duzenle(d, Islem::Kes);
                }
                if menu_ogesi(ui, t!("Copy", "Kopyala"), "Ctrl+C", secim_var) {
                    duzenle(d, Islem::Kopyala);
                }
                if menu_ogesi(ui, t!("Paste", "Yapıştır"), "Ctrl+V", var && bos) {
                    duzenle(d, Islem::Yapistir);
                }
                if menu_ogesi(ui, t!("Delete", "Sil"), "Delete", secim_var && bos) {
                    duzenle(d, Islem::Sil);
                }
                if menu_ogesi(ui, t!("Trim to selection", "Seçime kırp"), "Ctrl+T", secim_var && bos) {
                    duzenle(d, Islem::Kirp);
                }
                ui.separator();
                if menu_ogesi(ui, t!("Select all", "Hepsini seç"), "Ctrl+A", var) {
                    if let Some(b) = &mut d.belge {
                        let n = b.kare_sayisi();
                        b.secim_kur_kare(0, n);
                    }
                }
                if menu_ogesi(ui, t!("Clear selection", "Seçimi kaldır"), "Esc", secim_var) {
                    if let Some(b) = &mut d.belge {
                        b.secim_temizle();
                    }
                }
            });
            menu(ui, t!("Effect", "Efekt"), |ui| {
                let e = var && bos;
                if menu_ogesi(ui, t!("Fade in…", "Giriş fade…"), "", e) {
                    d.pencere = Some(Pencere::Fade(FadeTuru::Giris));
                }
                if menu_ogesi(ui, t!("Fade out…", "Çıkış fade…"), "", e) {
                    d.pencere = Some(Pencere::Fade(FadeTuru::Cikis));
                }
                ui.separator();
                if menu_ogesi(ui, t!("Gain…", "Kazanç…"), "", e) {
                    d.pencere = Some(Pencere::Kazanc);
                }
                if menu_ogesi(ui, t!("Normalize (LUFS)…", "Normalleştir (LUFS)…"), "", e) {
                    d.pencere = Some(Pencere::Normallestir);
                }
                if menu_ogesi(ui, t!("Peak limiter…", "Tepe sınırlayıcı…"), "", e) {
                    d.pencere = Some(Pencere::Sinirla);
                }
                if menu_ogesi(ui, t!("Speed (keep pitch)…", "Hız (perde korunur)…"), "", e) {
                    d.pencere = Some(Pencere::Hiz);
                }
                ui.separator();
                for s in Suzgec::hepsi() {
                    if menu_ogesi(ui, &format!("{}…", s.ad()), "", e) {
                        d.pencere = Some(Pencere::Suzgec(s));
                    }
                }
                ui.separator();
                if menu_ogesi(ui, t!("Insert silence…", "Sessizlik ekle…"), "", e) {
                    d.pencere = Some(Pencere::Sessizlik);
                }
            });
            menu(ui, t!("Analyze", "Analiz"), |ui| {
                let kaynak = d.belge.as_ref().and_then(|b| b.kaynak.clone()).is_some();
                if menu_ogesi(ui, t!("Find speech regions…", "Konuşma bölgelerini bul…"), "", kaynak && bos) {
                    d.pencere = Some(Pencere::Konusma);
                }
                if menu_ogesi(ui, t!("Clear labels", "Etiketleri temizle"), "", !d.konusma_bolgeleri.is_empty()) {
                    d.konusma_bolgeleri.clear();
                }
            });
            ui.add_space(8.0);
            ayrac(ui);

            // Oynatma.
            if dugme(ui, s::BASA, t!("Go to start (Home)", "Başa git (Home)"), var, false).clicked() {
                d.calma_durdur();
                d.imlec = 0.0;
                d.gorunum_bas = 0.0;
            }
            oynat_dugmesi(ui, d, var && bos);
            if dugme(ui, s::DUR, t!("Stop", "Durdur"), var, false).clicked() {
                d.calma_durdur();
            }
            if dugme(ui, s::SONA, "Sona git (End)", var, false).clicked() {
                d.calma_durdur();
                d.imlec = d.sure();
            }
            if dugme(ui, s::DONGU, t!("Loop (Shift+Space)", "Döngü (Shift+Boşluk)"), var, d.dongu).clicked() {
                d.dongu = !d.dongu;
            }
            ayrac(ui);

            // Düzen.
            let secim_var = d.belge.as_ref().is_some_and(|b| b.secim.is_some());
            if dugme(ui, s::KES, "Kes (Ctrl+X)", secim_var && bos, false).clicked() {
                duzenle(d, Islem::Kes);
            }
            if dugme(ui, s::KOPYA, "Kopyala (Ctrl+C)", secim_var, false).clicked() {
                duzenle(d, Islem::Kopyala);
            }
            let pano = d.belge.as_ref().is_some_and(|b| !b.pano.is_empty());
            if dugme(ui, s::YAPISTIR, t!("Paste (Ctrl+V)", "Yapıştır (Ctrl+V)"), pano && bos, false).clicked() {
                duzenle(d, Islem::Yapistir);
            }
            if dugme(ui, s::SIL, "Sil (Delete)", secim_var && bos, false).clicked() {
                duzenle(d, Islem::Sil);
            }
            if dugme(ui, s::KIRP, t!("Trim to selection (Ctrl+T)", "Seçime kırp (Ctrl+T)"), secim_var && bos, false).clicked() {
                duzenle(d, Islem::Kirp);
            }
            if dugme(ui, s::SESSIZ, t!("Insert silence", "Sessizlik ekle"), var && bos, false).clicked() {
                d.pencere = Some(Pencere::Sessizlik);
            }
            ayrac(ui);
            let (geri, ileri) = d.belge.as_ref().map(|b| (b.geri_var(), b.yinele_var())).unwrap_or((false, false));
            if dugme(ui, s::GERI, "Geri al (Ctrl+Z)", geri && bos, false).clicked() {
                d.geri_ileri(false);
            }
            if dugme(ui, s::ILERI, "Yinele (Ctrl+Y)", ileri && bos, false).clicked() {
                d.geri_ileri(true);
            }
            ayrac(ui);
            if dugme(ui, s::YAKIN, t!("Zoom in (Ctrl++)", "Yakınlaştır (Ctrl++)"), var, false).clicked() {
                yakinlastir(d, 0.5);
            }
            if dugme(ui, s::UZAK, t!("Zoom out (Ctrl+-)", "Uzaklaştır (Ctrl+-)"), var, false).clicked() {
                yakinlastir(d, 2.0);
            }
            if dugme(ui, s::SECIME, t!("Fit to selection (Ctrl+E)", "Seçime sığdır (Ctrl+E)"), secim_var, false).clicked() {
                secime_sigdir(d);
            }
            if dugme(ui, s::TUMU, t!("Show all (Ctrl+F)", "Tümünü göster (Ctrl+F)"), var, false).clicked() {
                d.gorunum_bas = 0.0;
                d.gorunum_sn = d.sure().max(0.001);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                seviye_olcer(ui, d);
            });
        });
        let alan = ui.max_rect();
        ui.painter().hline(alan.x_range(), alan.bottom() - 0.5, Stroke::new(1.0, CIZGI));
    });

    // ---- Seçim çubuğu ----
    egui::Panel::bottom("ses_alt").exact_size(40.0).frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(12, 0))).show_inside(ui, |ui| {
        let alan = ui.max_rect();
        ui.painter().hline(alan.x_range(), alan.top() + 0.5, Stroke::new(1.0, CIZGI));
        ui.horizontal_centered(|ui| secim_cubugu(ui, d));
    });

    // ---- İz alanı ----
    egui::CentralPanel::default().frame(egui::Frame::new().fill(ZEMIN)).show_inside(ui, |ui| {
        if d.belge.is_none() {
            bos_ekran(ui, d, ctx);
        } else {
            iz_alani(ui, d, ctx);
        }
    });

    pencereler(d, ctx);
}

fn oynat_dugmesi(ui: &mut Ui, d: &mut SesDurumu, etkin: bool) {
    let (r, y) = ui.allocate_exact_size(vec2(38.0, 38.0), if etkin { Sense::click() } else { Sense::hover() });
    let ustunde = ui.ctx().animate_bool_with_time(y.id, etkin && y.hovered(), 0.08);
    let renk = if etkin { tema::karis(MOR, Color32::from_rgb(166, 148, 255), ustunde) } else { KART2 };
    ui.painter().circle_filled(r.center(), 17.0, renk);
    let simge = if d.oynuyor { s::DURAKLAT } else { s::OYNAT };
    ui.painter().text(r.center() + vec2(if d.oynuyor { 0.0 } else { 1.0 }, 0.0), Align2::CENTER_CENTER, simge, tema::simge_font(15.0), if etkin { Color32::WHITE } else { SONUK });
    if y.on_hover_text(t!("Play / pause (Space)", "Oynat / duraklat (Boşluk)")).clicked() {
        d.calma_degistir();
    }
}

/// İmlecin çevresindeki 50 ms'nin sol ve sağ tepe değeri (0..1). Oynamıyorken sıfır.
fn anlik_seviye(d: &SesDurumu) -> [f32; 2] {
    let Some(b) = &d.belge else { return [0.0; 2] };
    if !d.oynuyor {
        return [0.0; 2];
    }
    let k = Belge::sn_den_kare(d.imlec);
    let n = b.kare_sayisi();
    let (a, son) = (k.min(n), (k + crate::HIZ as usize / 20).min(n));
    let mut t = [0.0f32; 2];
    for i in a..son {
        t[0] = t[0].max(b.ornekler[2 * i].abs());
        t[1] = t[1].max(b.ornekler[2 * i + 1].abs());
    }
    t
}

fn seviye_olcer(ui: &mut Ui, d: &mut SesDurumu) {
    let (r, y) = ui.allocate_exact_size(vec2(210.0, 30.0), Sense::hover());
    let anlik = anlik_seviye(d);
    let simdi = ui.ctx().input(|i| i.time);
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(6), ZEMIN);
    let db = |v: f32| -> f32 { if v <= 1e-5 { -60.0 } else { (20.0 * v.log10()).max(-60.0) } };
    let x_db = |x: f32| -> f32 { ((x + 60.0) / 60.0).clamp(0.0, 1.0) };
    for (i, kanal) in anlik.iter().enumerate() {
        // Tepe tutma: 1,2 sn durur, sonra iner.
        if *kanal >= d.olcer_tepe[i] || simdi - d.olcer_zaman[i] > 1.2 {
            d.olcer_tepe[i] = if *kanal >= d.olcer_tepe[i] { *kanal } else { (d.olcer_tepe[i] * 0.92).max(*kanal) };
            if *kanal >= d.olcer_tepe[i] {
                d.olcer_zaman[i] = simdi;
            }
        }
        let satir = Rect::from_min_size(pos2(r.left() + 16.0, r.top() + 5.0 + i as f32 * 11.0), vec2(r.width() - 22.0, 8.0));
        p.rect_filled(satir, CornerRadius::same(2), KART);
        let dolu = x_db(db(*kanal));
        let parca = 40;
        for j in 0..parca {
            let u = j as f32 / parca as f32;
            if u >= dolu {
                break;
            }
            let renk = if u > 0.93 { HATA } else if u > 0.78 { tema::UYARI } else { CAM };
            let x0 = satir.left() + u * satir.width();
            p.rect_filled(Rect::from_min_max(pos2(x0, satir.top()), pos2(x0 + satir.width() / parca as f32 - 1.0, satir.bottom())), CornerRadius::ZERO, renk);
        }
        let tepe_x = satir.left() + x_db(db(d.olcer_tepe[i])) * satir.width();
        if d.olcer_tepe[i] > 1e-4 {
            p.vline(tepe_x, satir.y_range(), Stroke::new(1.5, YAZI));
        }
        p.text(pos2(r.left() + 7.0, satir.center().y), Align2::CENTER_CENTER, if i == 0 { "L" } else { "R" }, tema::font(9.0), SONUK);
    }
    y.on_hover_text(t!("Level meter (dBFS): green is safe, yellow is loud, red is close to clipping", "Seviye ölçer (dBFS): yeşil güvenli, sarı yüksek, kırmızı kırpılmaya yakın"));
    if d.oynuyor || d.olcer_tepe.iter().any(|t| *t > 1e-4) {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }
}

fn secim_cubugu(ui: &mut Ui, d: &mut SesDurumu) {
    ui.spacing_mut().item_spacing.x = 8.0;
    let etiket = |ui: &mut Ui, m: &str| {
        ui.label(egui::RichText::new(m).font(tema::font(11.5)).color(SONUK));
    };
    etiket(ui, t!("Project rate", "Proje hızı"));
    ui.label(egui::RichText::new(format!("{} Hz", crate::HIZ)).font(tema::font(12.5)).color(YAZI));
    ayrac(ui);
    let sure = d.sure();
    let (mut a, mut b) = d.belge.as_ref().and_then(|x| x.secim_sn()).unwrap_or((d.imlec, d.imlec));
    let zaman_kutusu = |ui: &mut Ui, v: &mut f64| -> bool {
        ui.add_sized(
            vec2(96.0, 24.0),
            egui::DragValue::new(v).speed(0.01).range(0.0..=sure).custom_formatter(|n, _| zaman_tam(n)).custom_parser(zaman_coz),
        )
        .changed()
    };
    etiket(ui, t!("Selection start", "Seçim başı"));
    let d1 = zaman_kutusu(ui, &mut a);
    etiket(ui, t!("End", "Sonu"));
    let d2 = zaman_kutusu(ui, &mut b);
    etiket(ui, t!("Length", "Uzunluk"));
    let mut uzunluk = (b - a).max(0.0);
    let d3 = zaman_kutusu(ui, &mut uzunluk);
    if d3 {
        b = (a + uzunluk).min(sure);
    }
    if (d1 || d2 || d3) && let Some(belge) = &mut d.belge {
        belge.secim_kur_sn(a, b);
        d.imlec = a;
    }
    ayrac(ui);
    etiket(ui, t!("Cursor", "İmleç"));
    ui.label(egui::RichText::new(zaman_tam(d.imlec)).font(egui::FontId::monospace(12.5)).color(YAZI));

    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if let Some(e) = &d.is_etiket {
            ui.label(egui::RichText::new(e).font(tema::font(12.0)).color(CAM));
            ui.add(egui::Spinner::new().size(14.0).color(CAM));
        } else if let Some(h) = &d.hata {
            ui.label(egui::RichText::new(h).font(tema::font(12.0)).color(HATA));
        } else if let Some(m) = &d.mesaj {
            ui.label(egui::RichText::new(m).font(tema::font(12.0)).color(SONUK));
        }
    });
}

fn bos_ekran(ui: &mut Ui, d: &mut SesDurumu, ctx: &egui::Context) {
    let alan = ui.max_rect();
    let kutu = Rect::from_center_size(alan.center(), vec2(460.0, 250.0));
    let p = ui.painter();
    p.rect_filled(kutu, CornerRadius::same(16), PANEL);
    let kenar = if ctx.input(|i| !i.raw.hovered_files.is_empty()) { MOR } else { CIZGI };
    p.rect_stroke(kutu.shrink(10.0), CornerRadius::same(12), Stroke::new(1.5, kenar), StrokeKind::Inside);
    p.circle_filled(pos2(kutu.center().x, kutu.top() + 72.0), 30.0, tema::karis(KART2, MOR, 0.25));
    p.text(pos2(kutu.center().x, kutu.top() + 72.0), Align2::CENTER_CENTER, s::SES, tema::simge_font(26.0), MOR);
    p.text(pos2(kutu.center().x, kutu.top() + 128.0), Align2::CENTER_CENTER, t!("Drop an audio or video file here", "Ses ya da video dosyasını buraya bırak"), tema::kalin(16.0), YAZI);
    p.text(pos2(kutu.center().x, kutu.top() + 152.0), Align2::CENTER_CENTER, "WAV, MP3, M4A, FLAC, OGG, MP4, MOV …", tema::font(12.0), SONUK);
    let dugme_r = Rect::from_center_size(pos2(kutu.center().x, kutu.top() + 196.0), vec2(150.0, 34.0));
    let y = ui.interact(dugme_r, ui.scope_id().with("ac"), Sense::click());
    let ustunde = ctx.animate_bool_with_time(y.id, y.hovered(), 0.08);
    ui.painter().rect_filled(dugme_r, CornerRadius::same(8), tema::karis(MOR, Color32::from_rgb(166, 148, 255), ustunde));
    ui.painter().text(dugme_r.center(), Align2::CENTER_CENTER, t!("Open file…", "Dosya aç…"), tema::kalin(13.5), Color32::WHITE);
    if y.clicked() && !d.mesgul() {
        dosya_sec(d, ctx);
    }
    if let Some(e) = &d.is_etiket {
        ui.painter().text(pos2(kutu.center().x, kutu.bottom() + 24.0), Align2::CENTER_CENTER, e, tema::font(12.5), CAM);
    }
}

pub fn dosya_sec(d: &mut SesDurumu, ctx: &egui::Context) {
    let mut dlg = rfd::FileDialog::new()
        .set_title(t!("Open an audio or video file", "Ses ya da video dosyası aç"))
        .add_filter("Ses ve video", &["wav", "mp3", "m4a", "flac", "ogg", "opus", "aac", "mp4", "mov", "mkv", "webm"])
        .add_filter("Hepsi", &["*"]);
    if let Some(k) = d.belge.as_ref().and_then(|b| b.kaynak.as_ref()).and_then(|p| p.parent()) {
        dlg = dlg.set_directory(k);
    }
    if let Some(yol) = dlg.pick_file() {
        d.ac(yol, ctx);
    }
}

// ------------------------------------------------------------------ iz alanı

fn iz_alani(ui: &mut Ui, d: &mut SesDurumu, ctx: &egui::Context) {
    let alan = ui.max_rect();
    let etiket_var = !d.konusma_bolgeleri.is_empty();
    let alt = GENEL + if etiket_var { ETIKET } else { 0.0 };
    // Sol: iz başlığı. Sağ: cetvel + dalga.
    let baslik = Rect::from_min_max(pos2(alan.left(), alan.top() + CETVEL), pos2(alan.left() + BASLIK_EN, alan.bottom() - alt));
    let cetvel = Rect::from_min_max(pos2(alan.left() + BASLIK_EN, alan.top()), pos2(alan.right(), alan.top() + CETVEL));
    let dalga = Rect::from_min_max(pos2(alan.left() + BASLIK_EN, alan.top() + CETVEL), pos2(alan.right(), alan.bottom() - alt));
    let etiket = Rect::from_min_max(pos2(dalga.left(), dalga.bottom()), pos2(dalga.right(), dalga.bottom() + if etiket_var { ETIKET } else { 0.0 }));
    let genel = Rect::from_min_max(pos2(alan.left() + BASLIK_EN, alan.bottom() - GENEL), alan.max);

    let sure = d.sure().max(0.001);
    d.gorunum_sn = d.gorunum_sn.clamp(0.005, sure);
    d.gorunum_bas = d.gorunum_bas.clamp(0.0, (sure - d.gorunum_sn).max(0.0));

    iz_basligi(ui, d, baslik);
    dalga_ve_girdi(ui, d, ctx, dalga, cetvel);
    if etiket_var {
        etiket_seridi(ui, d, etiket);
    }
    genel_bakis(ui, d, genel);
    // Sol alt köşe.
    let kose = Rect::from_min_max(pos2(alan.left(), baslik.bottom()), pos2(alan.left() + BASLIK_EN, alan.bottom()));
    ui.painter().rect_filled(kose, CornerRadius::ZERO, PANEL);
    ui.painter().rect_filled(Rect::from_min_max(alan.min, pos2(alan.left() + BASLIK_EN, alan.top() + CETVEL)), CornerRadius::ZERO, PANEL);
    ui.painter().vline(alan.left() + BASLIK_EN - 0.5, alan.y_range(), Stroke::new(1.0, CIZGI));
}

fn iz_basligi(ui: &mut Ui, d: &mut SesDurumu, r: Rect) {
    let p = ui.painter_at(r);
    p.rect_filled(r, CornerRadius::ZERO, PANEL);
    let kart = r.shrink2(vec2(8.0, 8.0));
    p.rect_filled(kart, CornerRadius::same(10), KART);
    p.rect_filled(Rect::from_min_size(kart.min, vec2(4.0, kart.height())), CornerRadius::same(2), MOR);
    let Some(b) = &d.belge else { return };
    let ad = b.ad.clone();
    let yazi = ui.painter().layout(ad, tema::kalin(13.5), YAZI, kart.width() - 24.0);
    p.galley(pos2(kart.left() + 14.0, kart.top() + 12.0), yazi.clone(), YAZI);
    let y0 = kart.top() + 16.0 + yazi.size().y;
    let bilgi = [(t!("Duration", "Süre"), zaman_tam(b.sure())), (t!("Channel", "Kanal"), "Stereo".to_string()), (t!("Speed", "Hız"), format!("{} kHz", crate::HIZ / 1000))];
    for (i, (k, v)) in bilgi.iter().enumerate() {
        let y = y0 + i as f32 * 19.0;
        p.text(pos2(kart.left() + 14.0, y), Align2::LEFT_TOP, *k, tema::font(11.0), SONUK);
        p.text(pos2(kart.right() - 12.0, y), Align2::RIGHT_TOP, v, tema::font(11.5), YAZI);
    }
    if let Some((a, bb)) = b.secim_sn() {
        let y = y0 + 3.0 * 19.0 + 6.0;
        p.text(pos2(kart.left() + 14.0, y), Align2::LEFT_TOP, t!("Selection", "Seçim"), tema::font(11.0), SONUK);
        p.text(pos2(kart.right() - 12.0, y), Align2::RIGHT_TOP, zaman_tam(bb - a), tema::font(11.5), MOR);
    }
    // Kapat.
    let kapat = Rect::from_min_size(pos2(kart.right() - 26.0, kart.top() + 8.0), vec2(18.0, 18.0));
    let y = ui.interact(kapat, ui.scope_id().with("iz_kapat"), Sense::click());
    if y.hovered() {
        ui.painter().rect_filled(kapat, CornerRadius::same(4), KART2);
    }
    ui.painter().text(kapat.center(), Align2::CENTER_CENTER, s::KAPAT, tema::simge_font(9.0), SONUK);
    if y.on_hover_text(t!("Close file", "Dosyayı kapat")).clicked() {
        d.calma_durdur();
        d.belge = None;
        d.dalga = None;
        d.konusma_bolgeleri.clear();
        d.mesaj = None;
    }
}

fn x_den_t(d: &SesDurumu, r: Rect, x: f32) -> f64 {
    (d.gorunum_bas + ((x - r.left()) / r.width()).clamp(0.0, 1.0) as f64 * d.gorunum_sn).clamp(0.0, d.sure())
}
fn t_den_x(d: &SesDurumu, r: Rect, t: f64) -> f32 {
    r.left() + ((t - d.gorunum_bas) / d.gorunum_sn) as f32 * r.width()
}

fn dalga_ve_girdi(ui: &mut Ui, d: &mut SesDurumu, ctx: &egui::Context, r: Rect, cetvel: Rect) {
    let y = ui.interact(r.union(cetvel), ui.scope_id().with("dalga"), Sense::click_and_drag());
    let (shift, ctrl) = ctx.input(|i| (i.modifiers.shift, i.modifiers.command));

    // Tekerlek: kaydır; Ctrl+tekerlek: fare noktasında yakınlaştır.
    if y.hovered() {
        let (kaydir, fare) = ctx.input(|i| (i.smooth_scroll_delta, i.pointer.hover_pos()));
        if let Some(f) = fare {
            let t_fare = x_den_t(d, r, f.x);
            let dy = kaydir.y as f64;
            if ctrl && dy.abs() > 0.01 {
                let carpan = (-dy * 0.004).exp();
                let yeni = (d.gorunum_sn * carpan).clamp(0.005, d.sure().max(0.005));
                d.gorunum_bas = t_fare - (t_fare - d.gorunum_bas) * (yeni / d.gorunum_sn);
                d.gorunum_sn = yeni;
            } else if dy.abs() > 0.01 || kaydir.x.abs() > 0.01 {
                let dx = if kaydir.x.abs() > 0.01 { kaydir.x as f64 } else { dy };
                d.gorunum_bas -= dx / r.width() as f64 * d.gorunum_sn;
            }
        }
    }
    if y.dragged_by(egui::PointerButton::Middle) {
        d.gorunum_bas -= y.drag_delta().x as f64 / r.width() as f64 * d.gorunum_sn;
    }
    let sure = d.sure().max(0.001);
    d.gorunum_sn = d.gorunum_sn.clamp(0.005, sure);
    d.gorunum_bas = d.gorunum_bas.clamp(0.0, (sure - d.gorunum_sn).max(0.0));

    // Tık: imleç; Shift+tık: seçimi genişlet; sürükle: seç; çift tık: hepsini seç.
    if y.double_clicked() {
        if let Some(b) = &mut d.belge {
            let n = b.kare_sayisi();
            b.secim_kur_kare(0, n);
        }
    } else if y.clicked() && let Some(p) = y.interact_pointer_pos() {
        let t = x_den_t(d, r, p.x);
        if shift {
            if let Some(b) = &mut d.belge {
                let (a, bb) = b.secim_sn().unwrap_or((d.imlec, d.imlec));
                b.secim_kur_sn(a.min(t), bb.max(t).max(a.min(t)));
                if t < a {
                    b.secim_kur_sn(t, bb.max(d.imlec));
                }
            }
        } else {
            if let Some(b) = &mut d.belge {
                b.secim_temizle();
            }
            let calisiyordu = d.oynuyor;
            d.calma_durdur();
            d.imlec = t;
            if calisiyordu {
                d.calma_degistir();
            }
        }
    }
    if y.drag_started_by(egui::PointerButton::Primary) && let Some(p) = y.interact_pointer_pos() {
        d.surukle_bas = Some(x_den_t(d, r, p.x));
    }
    if y.dragged_by(egui::PointerButton::Primary) && let (Some(a), Some(p)) = (d.surukle_bas, y.interact_pointer_pos()) {
        // Kenara yaklaşınca görünüm kayar.
        if p.x > r.right() - 8.0 {
            d.gorunum_bas += d.gorunum_sn * 0.02;
        } else if p.x < r.left() + 8.0 {
            d.gorunum_bas -= d.gorunum_sn * 0.02;
        }
        let t = x_den_t(d, r, p.x);
        if let Some(b) = &mut d.belge {
            b.secim_kur_sn(a.min(t), a.max(t));
        }
        d.imlec = a.min(t);
    }
    if y.drag_stopped() {
        d.surukle_bas = None;
    }

    // Sağ tık menüsü.
    y.context_menu(|ui| {
        ui.set_min_width(220.0);
        let secim_var = d.belge.as_ref().is_some_and(|b| b.secim.is_some());
        let pano = d.belge.as_ref().is_some_and(|b| !b.pano.is_empty());
        let bos = !d.mesgul();
        if menu_ogesi(ui, t!("Cut", "Kes"), "Ctrl+X", secim_var && bos) {
            duzenle(d, Islem::Kes);
        }
        if menu_ogesi(ui, t!("Copy", "Kopyala"), "Ctrl+C", secim_var) {
            duzenle(d, Islem::Kopyala);
        }
        if menu_ogesi(ui, t!("Paste at cursor", "İmlece yapıştır"), "Ctrl+V", pano && bos) {
            duzenle(d, Islem::Yapistir);
        }
        if menu_ogesi(ui, t!("Delete", "Sil"), "Delete", secim_var && bos) {
            duzenle(d, Islem::Sil);
        }
        if menu_ogesi(ui, t!("Trim to selection", "Seçime kırp"), "Ctrl+T", secim_var && bos) {
            duzenle(d, Islem::Kirp);
        }
        ui.separator();
        if menu_ogesi(ui, t!("Insert silence…", "Sessizlik ekle…"), "", bos) {
            d.pencere = Some(Pencere::Sessizlik);
        }
        if menu_ogesi(ui, t!("Fade in…", "Giriş fade…"), "", bos) {
            d.pencere = Some(Pencere::Fade(FadeTuru::Giris));
        }
        if menu_ogesi(ui, t!("Fade out…", "Çıkış fade…"), "", bos) {
            d.pencere = Some(Pencere::Fade(FadeTuru::Cikis));
        }
        if menu_ogesi(ui, t!("Gain…", "Kazanç…"), "", bos) {
            d.pencere = Some(Pencere::Kazanc);
        }
        ui.menu_button(t!("Effects", "Efektler"), |ui| {
            for s in Suzgec::hepsi() {
                if menu_ogesi(ui, &format!("{}…", s.ad()), "", bos) {
                    d.pencere = Some(Pencere::Suzgec(s));
                }
            }
        });
        ui.separator();
        if menu_ogesi(ui, t!("Export selection…", "Seçimi dışa aktar…"), "", secim_var && bos) {
            d.disa_secim = true;
            d.pencere = Some(Pencere::DisaAktar);
        }
    });

    // ---- çizim ----
    let p = ui.painter_at(r.union(cetvel));
    p.rect_filled(cetvel, CornerRadius::ZERO, PANEL);
    p.hline(cetvel.x_range(), cetvel.bottom() - 0.5, Stroke::new(1.0, CIZGI));
    p.rect_filled(r, CornerRadius::ZERO, ZEMIN);

    // Klip kutusu: başlık şeridi + gövde.
    let bas_x = t_den_x(d, r, 0.0).max(r.left());
    let son_x = t_den_x(d, r, d.sure()).min(r.right());
    let klip = Rect::from_min_max(pos2(bas_x + 1.0, r.top() + 8.0), pos2(son_x - 1.0, r.bottom() - 8.0));
    let klip_baslik = Rect::from_min_max(klip.min, pos2(klip.right(), klip.top() + 20.0));
    let govde = Rect::from_min_max(pos2(klip.left(), klip_baslik.bottom()), klip.max);
    p.rect_filled(klip, CornerRadius::same(8), Color32::from_rgb(19, 33, 44));
    p.rect_filled(klip_baslik, CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 }, Color32::from_rgb(29, 62, 72));
    if let Some(b) = &d.belge {
        p.text(pos2(klip_baslik.left() + 10.0, klip_baslik.center().y), Align2::LEFT_CENTER, &b.ad, tema::font(11.5), YAZI.gamma_multiply(0.9));
    }

    // Seçim.
    let secim = d.belge.as_ref().and_then(|b| b.secim_sn());
    if let Some((a, b)) = secim {
        let (x0, x1) = (t_den_x(d, r, a).max(r.left()), t_den_x(d, r, b).min(r.right()));
        if x1 > x0 {
            p.rect_filled(Rect::from_min_max(pos2(x0, r.top()), pos2(x1, r.bottom())), CornerRadius::ZERO, Color32::from_rgba_unmultiplied(139, 118, 238, 46));
            p.rect_filled(Rect::from_min_max(pos2(x0, cetvel.top()), pos2(x1, cetvel.bottom())), CornerRadius::ZERO, Color32::from_rgba_unmultiplied(139, 118, 238, 70));
        }
    }

    // Dalga: orta çizgi, -6 dB kılavuzları, sütunlar.
    let orta = govde.center().y;
    let yari = (govde.height() / 2.0 - 8.0).max(1.0);
    for g in [0.5f32, -0.5] {
        p.hline(govde.x_range(), orta - g * yari, Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 8)));
    }
    p.hline(govde.x_range(), orta, Stroke::new(1.0, Color32::from_rgba_unmultiplied(53, 201, 180, 60)));
    if let Some(dalga) = &d.dalga {
        let en = (r.width().floor() as usize).max(1);
        let sutun = dalga.tepe(d.gorunum_bas, d.gorunum_bas + d.gorunum_sn, en);
        for (i, (mn, mx)) in sutun.iter().enumerate() {
            let x = r.left() + i as f32 + 0.5;
            if x < govde.left() || x > govde.right() {
                continue;
            }
            let t = x_den_t(d, r, x);
            let secili = secim.is_some_and(|(a, b)| t >= a && t <= b);
            let kirpik = mx.abs() >= 0.995 || mn.abs() >= 0.995;
            let renk = if kirpik { HATA } else if secili { Color32::from_rgb(190, 240, 232) } else { CAM };
            let mut y0 = orta - mx.clamp(-1.0, 1.0) * yari;
            let mut y1 = orta - mn.clamp(-1.0, 1.0) * yari;
            if y1 < y0 {
                std::mem::swap(&mut y0, &mut y1);
            }
            if y1 - y0 < 1.0 {
                y0 = orta - 0.5;
                y1 = orta + 0.5;
            }
            p.vline(x, y0..=y1, Stroke::new(1.0, renk));
        }
    }
    p.rect_stroke(klip, CornerRadius::same(8), Stroke::new(1.0, Color32::from_rgb(44, 86, 96)), StrokeKind::Inside);

    // Cetvel çentikleri.
    let adim = png::cetvel_araligi(d.gorunum_sn, r.width() as f64);
    let mut t = (d.gorunum_bas / adim).ceil() * adim;
    while t <= d.gorunum_bas + d.gorunum_sn + 1e-9 {
        let x = t_den_x(d, r, t);
        p.vline(x, (cetvel.bottom() - 8.0)..=cetvel.bottom(), Stroke::new(1.0, SONUK.gamma_multiply(0.7)));
        let yarim = t_den_x(d, r, t + adim / 2.0);
        p.vline(yarim, (cetvel.bottom() - 4.0)..=cetvel.bottom(), Stroke::new(1.0, CIZGI));
        p.text(pos2(x + 4.0, cetvel.top() + 9.0), Align2::LEFT_CENTER, crate::panel::zaman_yazi(t, d.gorunum_sn < 10.0), tema::font(10.0), SONUK);
        t += adim;
    }

    // Fare altındaki zaman.
    if let Some(f) = y.hover_pos() {
        let tf = x_den_t(d, r, f.x);
        p.vline(f.x, r.y_range(), Stroke::new(1.0, Color32::from_rgba_unmultiplied(232, 233, 244, 40)));
        let yazi = zaman_tam(tf);
        let g = p.layout_no_wrap(yazi, tema::font(10.5), YAZI);
        let kutu = Rect::from_min_size(pos2(f.x + 6.0, cetvel.top() + 2.0), g.size() + vec2(10.0, 4.0));
        p.rect_filled(kutu, CornerRadius::same(4), KART2);
        p.galley(kutu.min + vec2(5.0, 2.0), g, YAZI);
    }

    // Oynatma imleci.
    if d.imlec >= d.gorunum_bas && d.imlec <= d.gorunum_bas + d.gorunum_sn {
        let x = t_den_x(d, r, d.imlec);
        let renk = tema::KEHRIBAR;
        p.vline(x, cetvel.bottom()..=r.bottom(), Stroke::new(1.5, renk));
        let uc = vec![pos2(x - 6.0, cetvel.bottom() - 9.0), pos2(x + 6.0, cetvel.bottom() - 9.0), pos2(x, cetvel.bottom())];
        p.add(egui::Shape::convex_polygon(uc, renk, Stroke::NONE));
    }
    // Oynarken imleç görünümün dışına çıkarsa sayfa çevir.
    if d.oynuyor && d.imlec > d.gorunum_bas + d.gorunum_sn * 0.97 {
        d.gorunum_bas = d.imlec - d.gorunum_sn * 0.05;
    }
}

fn etiket_seridi(ui: &mut Ui, d: &mut SesDurumu, r: Rect) {
    let p = ui.painter_at(r);
    p.rect_filled(r, CornerRadius::ZERO, PANEL);
    p.hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0, CIZGI));
    let mut tikla = None;
    for (i, bolge) in d.konusma_bolgeleri.iter().enumerate() {
        let (x0, x1) = (t_den_x(d, r, bolge.bas), t_den_x(d, r, bolge.son));
        if x1 < r.left() || x0 > r.right() {
            continue;
        }
        let kutu = Rect::from_min_max(pos2(x0.max(r.left()), r.top() + 6.0), pos2(x1.min(r.right()), r.bottom() - 6.0));
        p.rect_filled(kutu, CornerRadius::same(5), tema::karis(KART2, tema::KEHRIBAR, 0.22));
        p.vline(x0, r.y_range(), Stroke::new(1.0, tema::KEHRIBAR.gamma_multiply(0.7)));
        if kutu.width() > 34.0 {
            p.text(pos2(kutu.left() + 6.0, kutu.center().y), Align2::LEFT_CENTER, t!("Speech {}", "Konuşma {}", i + 1), tema::font(10.5), YAZI);
        }
        let y = ui.interact(kutu, ui.scope_id().with(("etiket", i)), Sense::click());
        if y.on_hover_text(t!("{} - {}  ({:.2} s). Click: select", "{} - {}  ({:.2} sn). Tıkla: seç", zaman_tam(bolge.bas), zaman_tam(bolge.son), bolge.sure())).clicked() {
            tikla = Some((bolge.bas, bolge.son));
        }
    }
    if let (Some((a, b)), Some(belge)) = (tikla, &mut d.belge) {
        belge.secim_kur_sn(a, b);
        d.imlec = a;
    }
}

/// Bütün dosyanın küçük dalgası ve görünen bölümün kutusu; kutu sürüklenerek kaydırılır.
fn genel_bakis(ui: &mut Ui, d: &mut SesDurumu, r: Rect) {
    let p = ui.painter_at(r);
    p.rect_filled(r, CornerRadius::ZERO, PANEL);
    p.hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0, CIZGI));
    let ic = r.shrink2(vec2(8.0, 6.0));
    let sure = d.sure().max(0.001);
    if let Some(dalga) = &d.dalga {
        let en = (ic.width() as usize).max(1);
        let orta = ic.center().y;
        let yari = ic.height() / 2.0 - 1.0;
        for (i, (mn, mx)) in dalga.tepe(0.0, sure, en).iter().enumerate() {
            let x = ic.left() + i as f32 + 0.5;
            p.vline(x, (orta - mx.abs().max(mn.abs()) * yari)..=(orta + mx.abs().max(mn.abs()) * yari), Stroke::new(1.0, SONUK.gamma_multiply(0.45)));
        }
    }
    let x0 = ic.left() + (d.gorunum_bas / sure) as f32 * ic.width();
    let x1 = ic.left() + ((d.gorunum_bas + d.gorunum_sn) / sure) as f32 * ic.width();
    let kutu = Rect::from_min_max(pos2(x0, ic.top() - 2.0), pos2(x1.max(x0 + 6.0), ic.bottom() + 2.0));
    p.rect_filled(kutu, CornerRadius::same(4), Color32::from_rgba_unmultiplied(139, 118, 238, 40));
    p.rect_stroke(kutu, CornerRadius::same(4), Stroke::new(1.0, MOR), StrokeKind::Inside);
    if d.imlec <= sure {
        let xi = ic.left() + (d.imlec / sure) as f32 * ic.width();
        p.vline(xi, ic.y_range(), Stroke::new(1.0, tema::KEHRIBAR));
    }
    let y = ui.interact(r, ui.scope_id().with("genel"), Sense::click_and_drag());
    if (y.dragged() || y.clicked()) && let Some(f) = y.interact_pointer_pos() {
        let t = ((f.x - ic.left()) / ic.width()).clamp(0.0, 1.0) as f64 * sure;
        d.gorunum_bas = (t - d.gorunum_sn / 2.0).clamp(0.0, (sure - d.gorunum_sn).max(0.0));
    }
}

// ------------------------------------------------------------------ işlemler

enum Islem {
    Kes,
    Kopyala,
    Yapistir,
    Sil,
    Kirp,
}

fn duzenle(d: &mut SesDurumu, islem: Islem) {
    let imlec_kare = Belge::sn_den_kare(d.imlec);
    let Some(b) = &mut d.belge else { return };
    let sonuc = match islem {
        Islem::Kes => b.kes().map(|_| "kesildi"),
        Islem::Kopyala => b.kopyala().map(|_| t!("copied", "kopyalandı")),
        Islem::Yapistir => b.yapistir(imlec_kare).map(|_| t!("pasted", "yapıştırıldı")),
        Islem::Sil => b.sil().map(|_| "silindi"),
        Islem::Kirp => match b.secim_aralik() {
            Some((a, son)) => {
                let n = b.kare_sayisi();
                // Seçimin sonrasını, sonra öncesini sil.
                let mut r = Ok(());
                if son < n {
                    b.secim_kur_kare(son, n);
                    r = b.sil();
                }
                if r.is_ok() && a > 0 {
                    b.secim_kur_kare(0, a);
                    r = b.sil();
                }
                r.map(|_| t!("trimmed to selection", "seçime kırpıldı"))
            }
            None => Err(anyhow::anyhow!(t!("no selection", "seçim yok"))),
        },
    };
    match sonuc {
        Ok(m) => {
            if !matches!(islem, Islem::Kopyala) {
                d.belge_degisti();
            }
            d.hata = None;
            d.mesaj = Some(m.to_string());
        }
        Err(e) => d.hata = Some(format!("{e:#}")),
    }
}

fn yakinlastir(d: &mut SesDurumu, carpan: f64) {
    let merkez = if d.imlec >= d.gorunum_bas && d.imlec <= d.gorunum_bas + d.gorunum_sn { d.imlec } else { d.gorunum_bas + d.gorunum_sn / 2.0 };
    let yeni = (d.gorunum_sn * carpan).clamp(0.005, d.sure().max(0.005));
    d.gorunum_bas = merkez - (merkez - d.gorunum_bas) * (yeni / d.gorunum_sn);
    d.gorunum_sn = yeni;
}

fn secime_sigdir(d: &mut SesDurumu) {
    if let Some((a, b)) = d.belge.as_ref().and_then(|x| x.secim_sn()) {
        let pay = (b - a) * 0.04;
        d.gorunum_bas = (a - pay).max(0.0);
        d.gorunum_sn = (b - a + 2.0 * pay).max(0.005);
    }
}

fn kisayollar(d: &mut SesDurumu, ctx: &egui::Context) {
    if ctx.egui_wants_keyboard_input() {
        return;
    }
    use egui::{Key, Modifiers as M};
    let bos = !d.mesgul();
    let bas = |m: M, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
    if bas(M::SHIFT, Key::Space) {
        d.dongu = !d.dongu;
    }
    if bas(M::CTRL, Key::O) && bos {
        dosya_sec(d, ctx);
    }
    if d.belge.is_none() {
        return;
    }
    if bas(M::CTRL, Key::Z) && bos {
        d.geri_ileri(false);
    }
    if (bas(M::CTRL, Key::Y) || bas(M::CTRL | M::SHIFT, Key::Z)) && bos {
        d.geri_ileri(true);
    }
    // egui Ctrl+C/X/V'yi tuş olarak değil Kopyala/Kes/Yapıştır olayı olarak gönderir.
    let (olay_kes, olay_kopya, olay_yapistir) = ctx.input(|i| {
        (
            i.events.iter().any(|e| matches!(e, egui::Event::Cut)),
            i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
            i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))) || i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::V, pressed: true, modifiers, .. } if modifiers.command)),
        )
    });
    if olay_kes && bos {
        duzenle(d, Islem::Kes);
    }
    if olay_kopya {
        duzenle(d, Islem::Kopyala);
    }
    if olay_yapistir && bos {
        duzenle(d, Islem::Yapistir);
    }
    if (bas(M::NONE, Key::Delete) || bas(M::NONE, Key::Backspace)) && bos {
        duzenle(d, Islem::Sil);
    }
    if bas(M::CTRL, Key::T) && bos {
        duzenle(d, Islem::Kirp);
    }
    if bas(M::CTRL, Key::A) && let Some(b) = &mut d.belge {
        let n = b.kare_sayisi();
        b.secim_kur_kare(0, n);
    }
    if bas(M::NONE, Key::Escape) && let Some(b) = &mut d.belge {
        b.secim_temizle();
    }
    if bas(M::NONE, Key::Home) {
        d.calma_durdur();
        d.imlec = 0.0;
        d.gorunum_bas = 0.0;
    }
    if bas(M::NONE, Key::End) {
        d.calma_durdur();
        d.imlec = d.sure();
    }
    if bas(M::CTRL, Key::Plus) || bas(M::CTRL, Key::Equals) {
        yakinlastir(d, 0.5);
    }
    if bas(M::CTRL, Key::Minus) {
        yakinlastir(d, 2.0);
    }
    if bas(M::CTRL, Key::E) {
        secime_sigdir(d);
    }
    if bas(M::CTRL, Key::F) {
        d.gorunum_bas = 0.0;
        d.gorunum_sn = d.sure().max(0.001);
    }
    if bas(M::CTRL | M::SHIFT, Key::E) && bos {
        d.disa_secim = false;
        d.pencere = Some(Pencere::DisaAktar);
    }
}

// ------------------------------------------------------------------ pencereler

fn pencereler(d: &mut SesDurumu, ctx: &egui::Context) {
    let Some(pencere) = d.pencere else { return };
    let baslik = match pencere {
        Pencere::Fade(FadeTuru::Giris) => t!("Fade in", "Giriş fade"),
        Pencere::Fade(FadeTuru::Cikis) => t!("Fade out", "Çıkış fade"),
        Pencere::Kazanc => t!("Gain", "Kazanç"),
        Pencere::Normallestir => t!("Normalize (LUFS)", "Normalleştir (LUFS)"),
        Pencere::Sinirla => t!("Peak limiter", "Tepe sınırlayıcı"),
        Pencere::Hiz => t!("Speed", "Hız"),
        Pencere::Sessizlik => t!("Insert silence", "Sessizlik ekle"),
        Pencere::DisaAktar => {
            if d.disa_secim {
                t!("Export selection", "Seçimi dışa aktar")
            } else {
                t!("Export", "Dışa aktar")
            }
        }
        Pencere::Konusma => t!("Find speech regions", "Konuşma bölgelerini bul"),
        Pencere::Suzgec(s) => s.ad(),
    };
    let mut kapat = false;
    let mut uygula = false;
    let modal = egui::Modal::new(egui::Id::unique("ses_pencere")).frame(egui::Frame::new().fill(PANEL).corner_radius(14).inner_margin(20).stroke(Stroke::new(1.0, CIZGI))).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.label(egui::RichText::new(baslik).font(tema::kalin(16.0)).color(YAZI));
        let kapsam = if d.belge.as_ref().is_some_and(|b| b.secim.is_some()) { t!("Applies to the selected part.", "Seçili bölüme uygulanır.") } else { t!("No selection: applies to the whole file.", "Seçim yok: bütün dosyaya uygulanır.") };
        ui.add_space(4.0);
        ui.label(egui::RichText::new(kapsam).font(tema::font(12.0)).color(SONUK));
        ui.add_space(14.0);
        egui::Grid::new("ses_pencere_izgara").num_columns(2).spacing(vec2(14.0, 10.0)).show(ui, |ui| match pencere {
            Pencere::Fade(_) => {
                ui.label(t!("Curve", "Eğri"));
                egui::ComboBox::from_id_salt("egri").selected_text(d.fade_egri.ad()).show_ui(ui, |ui| {
                    for e in Egri::hepsi() {
                        ui.selectable_value(&mut d.fade_egri, e, e.ad());
                    }
                });
                ui.end_row();
            }
            Pencere::Kazanc => {
                ui.label(t!("Gain", "Kazanç"));
                ui.add(egui::Slider::new(&mut d.kazanc_db, -40.0..=40.0).suffix(" dB").step_by(0.1).clamping(egui::SliderClamping::Never));
                ui.end_row();
                ui.label("");
                ui.label(egui::RichText::new(t!("+6 dB sounds about twice as loud, -6 dB halves it. You can also type the value in the box.", "+6 dB sesi yaklaşık iki kat güçlü duyurur, -6 dB yarıya indirir. Değeri kutuya da yazabilirsin.")).font(tema::font(11.5)).color(SONUK));
                ui.end_row();
            }
            Pencere::Suzgec(s) => {
                let e = &mut d.efekt;
                match s {
                    Suzgec::BasTiz => {
                        ui.label(t!("Bass (100 Hz)", "Bas (100 Hz)"));
                        ui.add(egui::Slider::new(&mut e.bas_db, -20.0..=20.0).suffix(" dB").step_by(0.5));
                        ui.end_row();
                        ui.label(t!("Treble (6 kHz)", "Tiz (6 kHz)"));
                        ui.add(egui::Slider::new(&mut e.tiz_db, -20.0..=20.0).suffix(" dB").step_by(0.5));
                        ui.end_row();
                    }
                    Suzgec::AlcakGecir => {
                        ui.label(t!("Cutoff", "Kesim"));
                        ui.add(egui::Slider::new(&mut e.alcak_hz, 500.0..=20000.0).logarithmic(true).suffix(" Hz"));
                        ui.end_row();
                    }
                    Suzgec::YuksekGecir => {
                        ui.label(t!("Cutoff", "Kesim"));
                        ui.add(egui::Slider::new(&mut e.yuksek_hz, 20.0..=1000.0).logarithmic(true).suffix(" Hz"));
                        ui.end_row();
                    }
                    Suzgec::Gurultu => {
                        ui.label(t!("Reduction", "Azaltma"));
                        ui.add(egui::Slider::new(&mut e.gurultu_db, 1.0..=40.0).suffix(" dB"));
                        ui.end_row();
                    }
                    Suzgec::Sikistirici => {
                        ui.label(t!("Threshold", "Eşik"));
                        ui.add(egui::Slider::new(&mut e.sik_esik_db, -50.0..=0.0).suffix(" dB"));
                        ui.end_row();
                        ui.label(t!("Ratio", "Oran"));
                        ui.add(egui::Slider::new(&mut e.sik_oran, 1.0..=20.0).suffix(" : 1"));
                        ui.end_row();
                    }
                    Suzgec::Yanki => {
                        ui.label(t!("Delay", "Gecikme"));
                        ui.add(egui::Slider::new(&mut e.yanki_ms, 20.0..=2000.0).suffix(" ms"));
                        ui.end_row();
                        ui.label(t!("Decay", "Sönüm"));
                        ui.add(egui::Slider::new(&mut e.yanki_sonum, 0.05..=0.9));
                        ui.end_row();
                    }
                    Suzgec::Perde => {
                        ui.label(t!("Semitone", "Yarım ton"));
                        ui.add(egui::Slider::new(&mut e.perde_yarim, -12.0..=12.0).step_by(0.5));
                        ui.end_row();
                    }
                    Suzgec::Ters => {}
                    Suzgec::SessizlikSil => {
                        ui.label(t!("Threshold", "Eşik"));
                        ui.add(egui::Slider::new(&mut e.sessiz_esik_db, -70.0..=-20.0).suffix(" dBFS"));
                        ui.end_row();
                        ui.label(t!("Longest gap", "En uzun boşluk"));
                        ui.add(egui::Slider::new(&mut e.sessiz_sn, 0.05..=3.0).suffix(" sn"));
                        ui.end_row();
                    }
                }
                ui.label("");
                ui.label(egui::RichText::new(s.aciklama()).font(tema::font(11.5)).color(SONUK));
                ui.end_row();
            }
            Pencere::Normallestir => {
                ui.label(t!("Target", "Hedef"));
                ui.horizontal(|ui| {
                    for (v, ad) in [(-14.0, "-14 (YouTube)"), (-16.0, "-16"), (-23.0, t!("-23 (broadcast)", "-23 (yayın)"))] {
                        ui.selectable_value(&mut d.lufs_hedef, v, ad);
                    }
                });
                ui.end_row();
                ui.label(t!("Manual", "Elle"));
                ui.add(egui::DragValue::new(&mut d.lufs_hedef).range(-40.0..=-5.0).speed(0.1).suffix(" LUFS"));
                ui.end_row();
                ui.label("");
                ui.label(egui::RichText::new(t!("LUFS is the perceived loudness. YouTube and Instagram pull it to around -14; if you make it louder, it gets turned down.", "LUFS algılanan ses yüksekliğidir. YouTube ve Instagram -14 civarına çeker; daha yüksek yaparsan kısılırsın.")).font(tema::font(11.5)).color(SONUK));
                ui.end_row();
            }
            Pencere::Sinirla => {
                ui.label(t!("Threshold", "Eşik"));
                ui.add(egui::Slider::new(&mut d.tepe_esik_db, -12.0..=0.0).suffix(" dBFS").step_by(0.1));
                ui.end_row();
            }
            Pencere::Hiz => {
                ui.label(t!("Ratio", "Oran"));
                ui.add(egui::Slider::new(&mut d.hiz_oran, 0.5..=2.0).suffix("x").step_by(0.01));
                ui.end_row();
                ui.label("");
                ui.label(egui::RichText::new(t!("Pitch is kept (ffmpeg atempo). Applies to the whole file.", "Perde korunur (ffmpeg atempo). Bütün dosyaya uygulanır.")).font(tema::font(11.5)).color(SONUK));
                ui.end_row();
            }
            Pencere::Sessizlik => {
                ui.label(t!("Duration", "Süre"));
                ui.add(egui::Slider::new(&mut d.sessizlik_sn, 0.05..=10.0).suffix(" sn").logarithmic(true));
                ui.end_row();
                ui.label("");
                ui.label(egui::RichText::new(t!("Added at cursor: {}", "İmlece eklenir: {}", zaman_tam(d.imlec))).font(tema::font(11.5)).color(SONUK));
                ui.end_row();
            }
            Pencere::DisaAktar => {
                ui.label(t!("Format", "Biçim"));
                ui.horizontal(|ui| {
                    for b in [Bicim::Wav, Bicim::Mp3, Bicim::M4a, Bicim::Ogg, Bicim::Flac] {
                        if ui.selectable_value(&mut d.bicim, b, b.uzanti().to_uppercase()).changed() {
                            let yol = PathBuf::from(&d.disa_yol).with_extension(b.uzanti());
                            d.disa_yol = yol.display().to_string();
                        }
                    }
                });
                ui.end_row();
                if !matches!(d.bicim, Bicim::Wav | Bicim::Flac) {
                    ui.label(t!("Quality", "Kalite"));
                    egui::ComboBox::from_id_salt("kalite").selected_text(format!("{} kb/sn", d.kalite)).show_ui(ui, |ui| {
                        for k in [128, 192, 256, 320] {
                            ui.selectable_value(&mut d.kalite, k, format!("{k} kb/sn"));
                        }
                    });
                    ui.end_row();
                }
                ui.label(t!("Channel", "Kanal"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut d.kanal, None, t!("Source", "Kaynak"));
                    ui.selectable_value(&mut d.kanal, Some(Kanal::Stereo), "Stereo");
                    ui.selectable_value(&mut d.kanal, Some(Kanal::Mono), "Mono");
                });
                ui.end_row();
                if d.disa_secim {
                    ui.label(t!("Edges", "Kenarlar"));
                    ui.vertical(|ui| {
                        ui.checkbox(&mut d.kes_sessizlik, t!("Trim silence at the start and end", "Baştaki ve sondaki sessizliği kırp"));
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(t!("Short fade", "Kısa fade")).color(SONUK));
                            ui.add(egui::DragValue::new(&mut d.kes_fade).speed(0.005).range(0.0..=1.0).suffix(" sn"));
                        });
                    });
                    ui.end_row();
                }
                ui.label(t!("File", "Dosya"));
                ui.horizontal(|ui| {
                    ui.add_sized(vec2(250.0, 24.0), egui::TextEdit::singleline(&mut d.disa_yol));
                    if ui.button("…").clicked() {
                        let mevcut = PathBuf::from(&d.disa_yol);
                        let mut dlg = rfd::FileDialog::new().add_filter(d.bicim.uzanti(), &[d.bicim.uzanti()]);
                        if let Some(k) = mevcut.parent() {
                            dlg = dlg.set_directory(k);
                        }
                        if let Some(ad) = mevcut.file_name().and_then(|s| s.to_str()) {
                            dlg = dlg.set_file_name(ad);
                        }
                        if let Some(y) = dlg.save_file() {
                            d.disa_yol = y.display().to_string();
                        }
                    }
                });
                ui.end_row();
            }
            Pencere::Konusma => {
                ui.label(t!("Threshold", "Eşik"));
                ui.add(egui::Slider::new(&mut d.konusma_esik_db, -60.0..=-15.0).suffix(" dBFS"));
                ui.end_row();
                ui.label(t!("Shortest gap", "En kısa boşluk"));
                ui.add(egui::Slider::new(&mut d.konusma_min_sessiz, 0.05..=2.0).suffix(" sn"));
                ui.end_row();
            }
        });
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ana = egui::Button::new(egui::RichText::new(if pencere == Pencere::DisaAktar { t!("Export", "Dışa aktar") } else { t!("Apply", "Uygula") }).color(Color32::WHITE).font(tema::kalin(13.0)))
                    .fill(MOR)
                    .min_size(vec2(110.0, 32.0))
                    .corner_radius(8);
                if ui.add(ana).clicked() {
                    uygula = true;
                }
                if ui.add(egui::Button::new(t!("Cancel", "İptal")).min_size(vec2(80.0, 32.0)).corner_radius(8)).clicked() {
                    kapat = true;
                }
            });
        });
    });
    if modal.should_close() {
        kapat = true;
    }
    if uygula {
        pencere_uygula(d, pencere, ctx);
        kapat = true;
    }
    if kapat {
        d.pencere = None;
    }
}

fn pencere_uygula(d: &mut SesDurumu, pencere: Pencere, ctx: &egui::Context) {
    match pencere {
        Pencere::Fade(tur) => {
            let egri = d.fade_egri;
            let Some(b) = &mut d.belge else { return };
            let sonuc = if b.secim.is_some() {
                b.fade_secim(tur, egri)
            } else {
                let n = b.kare_sayisi();
                b.fade_kare(0, n, tur, egri)
            };
            crate::panel::sonuc_yaz(d, sonuc, t!("fade applied", "fade uygulandı"));
        }
        Pencere::Kazanc => {
            let db = d.kazanc_db as f32;
            let Some(b) = &mut d.belge else { return };
            let sonuc = if b.secim.is_some() {
                b.kazanc_secim(db)
            } else {
                let n = b.kare_sayisi();
                b.kazanc_kare(0, n, db)
            };
            crate::panel::sonuc_yaz(d, sonuc, &tf!("gain {db:+.1} dB", "kazanç {db:+.1} dB"));
        }
        Pencere::Normallestir => {
            if let Some(b) = d.belge.clone() {
                let hedef = d.lufs_hedef;
                d.is_baslat(IsGirdi::Normallestir { belge: b, hedef }, t!("normalizing", "normalleştiriliyor"), ctx);
            }
        }
        Pencere::Suzgec(s) => {
            if let Some(b) = d.belge.clone() {
                let af = d.efekt.af(s);
                d.is_baslat(IsGirdi::Suzgec { belge: b, af, ad: s.ad().to_lowercase() }, &t!("applying {}", "{} uygulanıyor", s.ad().to_lowercase()), ctx);
            }
        }
        Pencere::Sinirla => {
            if let Some(b) = d.belge.clone() {
                let esik = d.tepe_esik_db as f32;
                d.is_baslat(IsGirdi::Sinirla { belge: b, esik_db: esik }, t!("limiting peaks", "tepe sınırlanıyor"), ctx);
            }
        }
        Pencere::Hiz => {
            if let Some(b) = d.belge.clone() {
                let oran = d.hiz_oran as f32;
                d.is_baslat(IsGirdi::Hiz { belge: b, oran }, t!("changing speed", "hız değiştiriliyor"), ctx);
            }
        }
        Pencere::Sessizlik => {
            let k = Belge::sn_den_kare(d.imlec);
            let sn = d.sessizlik_sn;
            let Some(b) = &mut d.belge else { return };
            let sonuc = b.sessizlik_ekle(k, sn);
            crate::panel::sonuc_yaz(d, sonuc, &format!("{sn:.2} sn sessizlik eklendi"));
        }
        Pencere::DisaAktar => {
            let Some(kaynak) = &d.belge else { return };
            let mut belge = kaynak.clone();
            if d.disa_secim && let Some((a, b)) = kaynak.secim_aralik() {
                let mut parca = kaynak.ornekler[a * 2..b * 2].to_vec();
                if d.kes_sessizlik && let Some((s0, s1)) = crate::spiker::sessizlik_kirp_sinirlari(&parca, d.kes_esik_db as f32) {
                    let pay = (crate::HIZ as f64 * 0.02) as usize;
                    let (s0, s1) = (s0.saturating_sub(pay), (s1 + pay).min(parca.len() / 2));
                    parca = parca[s0 * 2..s1 * 2].to_vec();
                }
                let fade = (d.kes_fade * crate::HIZ as f64) as usize;
                crate::kes::kenar_fade(&mut parca, fade);
                belge = Belge::yeni(kaynak.kaynak.clone(), parca);
            }
            let ornek_hz = d.ornek_hz_metin.trim().parse::<u32>().ok();
            let ayar = DisaAktarAyar { cikti: PathBuf::from(&d.disa_yol), bicim: d.bicim, kalite: d.kalite, ornek_hz, kanal: d.kanal };
            d.is_baslat(IsGirdi::DisaAktar { belge, ayar }, t!("exporting", "dışa aktarılıyor"), ctx);
        }
        Pencere::Konusma => {
            if let Some(kaynak) = d.belge.as_ref().and_then(|b| b.kaynak.clone()) {
                let ayar = AlgilamaAyar { esik_db: d.konusma_esik_db, min_sessiz_sn: d.konusma_min_sessiz, min_konusma_sn: 0.1 };
                d.is_baslat(IsGirdi::Konusma { kaynak, ayar }, t!("scanning for speech regions", "konuşma bölgeleri taranıyor"), ctx);
            }
        }
    }
}
