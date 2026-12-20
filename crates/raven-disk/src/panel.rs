//! Disk temizliği ekranı. Üstte sürücü kartları (doluluk çubuğu açılışta dolarak gelir), altında üç bölüm:
//! Boyut haritası (solda boyuta göre sıralı liste, sağda tıklayınca yakınlaşan kutu haritası), Temizlenebilir
//! (bilinen önbellekler, Windows geçici dosyaları) ve Kopyalar. Silinen her şey Geri Dönüşüm Kutusu'na gider,
//! önce onay penceresi açılır.
//!
//! Ağır işler (tarama, önbellek arama, kopya bulma, taşıma) arka plan iş parçacıklarında çalışır. Panel
//! görünmezken hemen döner; iş ya da animasyon yokken yeniden çizim istemez.

use raven_dil::{t, tf};
use crate::kopya::{self, KopyaGrubu, KopyaSayac};
use crate::onbellek::{self, Onbellek};
use crate::sil::{self, SilmeKalemi, SilmePlani, SilmeSonucu};
use crate::surucu::{self, Surucu};
use crate::tarama::{self, Dugum, Sayac, Tarama};
use crate::tema::{self, CAM, CIZGI, HATA, KART, KART2, KEHRIBAR, MOR, PANEL, SONUK, UYARI, YAZI, ZEMIN};
use crate::treemap;
use egui::{Align2, Color32, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sekme {
    Tarama,
    Onbellek,
    Kopya,
}

impl Sekme {
    fn ad(self) -> &'static str {
        match self {
            Sekme::Tarama => t!("Size map", "Boyut haritası"),
            Sekme::Onbellek => t!("Cleanable", "Temizlenebilir"),
            Sekme::Kopya => t!("Duplicates", "Kopyalar"),
        }
    }
}

mod s {
    pub const SURUCU: &str = "\u{EDA2}";
    pub const USB: &str = "\u{E88E}";
    pub const AG: &str = "\u{E8CE}";
    pub const KLASOR: &str = "\u{E8B7}";
    pub const DOSYA: &str = "\u{E7C3}";
    pub const YUKARI: &str = "\u{E74A}";
    pub const ARA: &str = "\u{E721}";
    pub const SUPUR: &str = "\u{E74D}";
    pub const KOPYA: &str = "\u{E8C8}";
    pub const SAG: &str = "\u{E76C}";
    pub const TAMAM: &str = "\u{E73E}";
}

struct IsTarama {
    sayac: Arc<Sayac>,
    iptal: Arc<AtomicBool>,
    sonuc: Arc<Mutex<Option<Result<Tarama, String>>>>,
}

struct IsOnbellek {
    iptal: Arc<AtomicBool>,
    sonuc: Arc<Mutex<Option<Result<Vec<Onbellek>, String>>>>,
}

struct IsKopya {
    sayac: Arc<KopyaSayac>,
    iptal: Arc<AtomicBool>,
    sonuc: Arc<Mutex<Option<Result<Vec<KopyaGrubu>, String>>>>,
}

enum SilmeKaynak {
    Onbellek(Vec<(PathBuf, bool)>),
    Kopya(Vec<PathBuf>),
    /// Haritadan tek klasör: ağaçtaki indeks yolu ve klasör yolu.
    Tarama(Vec<usize>, PathBuf),
    /// Haritadan tek dosya: bulunduğu klasörün indeks yolu ve dosya adı.
    TaramaDosya(Vec<usize>, String),
}

struct IsSilme {
    sonuc: Arc<Mutex<Option<SilmeSonucu>>>,
    kaynak: SilmeKaynak,
}

pub struct Onay {
    pub baslik: String,
    pub plan: SilmePlani,
    kaynak: SilmeKaynak,
}

/// Harita animasyonu: yakınlaşırken çocuk kutular tıklanan kutunun içinden açılır.
struct Gecis {
    kaynak: Option<Rect>,
    bas: f64,
}

pub struct DiskDurumu {
    pub sekme: Sekme,
    pub hedef: String,
    pub tarama: Option<Tarama>,
    pub agac_indeksi: Vec<usize>,
    pub onbellekler: Vec<Onbellek>,
    pub onbellek_secili: Vec<bool>,
    pub kopyalar: Vec<KopyaGrubu>,
    /// `kopya_secili[grup][dosya]`; ilk dosya tutulur, işaretlenmez.
    pub kopya_secili: Vec<Vec<bool>>,
    pub onay: Option<Onay>,
    pub mesaj: Option<String>,
    pub silme_hatalari: Vec<(PathBuf, String)>,
    tarama_isi: Option<IsTarama>,
    onbellek_isi: Option<IsOnbellek>,
    kopya_isi: Option<IsKopya>,
    silme_isi: Option<IsSilme>,
    suruculer: Vec<Surucu>,
    acilis: Option<f64>,
    gecis: Option<Gecis>,
    vurgu: Option<usize>,
    sag_tik: Option<usize>,
    liste_dosyalar: bool,
    is_bas: f64,
    filtre: String,
    yenile_isi: Option<(Vec<usize>, Arc<Mutex<Option<tarama::Dugum>>>)>,
}

impl DiskDurumu {
    /// Sekmeden çıkınca durum (tarama ağacı dahil) silinebilir mi: süren tarama, silme ya da arama yoksa.
    pub fn bosaltilabilir(&self) -> bool {
        self.tarama_isi.is_none() && self.onbellek_isi.is_none() && self.kopya_isi.is_none() && self.silme_isi.is_none() && self.yenile_isi.is_none()
    }

    pub fn yeni() -> Self {
        let hedef = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".to_string());
        Self {
            sekme: Sekme::Tarama,
            hedef,
            tarama: None,
            agac_indeksi: Vec::new(),
            onbellekler: Vec::new(),
            onbellek_secili: Vec::new(),
            kopyalar: Vec::new(),
            kopya_secili: Vec::new(),
            onay: None,
            mesaj: None,
            silme_hatalari: Vec::new(),
            tarama_isi: None,
            onbellek_isi: None,
            kopya_isi: None,
            silme_isi: None,
            suruculer: Vec::new(),
            acilis: None,
            gecis: None,
            vurgu: None,
            sag_tik: None,
            liste_dosyalar: false,
            is_bas: 0.0,
            filtre: String::new(),
            yenile_isi: None,
        }
    }

    fn hedef_yol(&mut self) -> Option<PathBuf> {
        let s = self.hedef.trim();
        if s.is_empty() {
            self.mesaj = Some(t!("Choose a folder first", "önce bir klasör seç").into());
            return None;
        }
        Some(PathBuf::from(s))
    }

    /// Taramayı başlatır (deneme ve dışarıdan çağrı için de açık).
    pub fn tarama_baslat(&mut self) {
        if self.tarama_isi.is_some() {
            return;
        }
        let Some(yol) = self.hedef_yol() else { return };
        let sayac = Arc::new(Sayac::yeni());
        let iptal = Arc::new(AtomicBool::new(false));
        let sonuc: Arc<Mutex<Option<Result<Tarama, String>>>> = Arc::new(Mutex::new(None));
        self.mesaj = None;
        self.tarama_isi = Some(IsTarama { sayac: sayac.clone(), iptal: iptal.clone(), sonuc: sonuc.clone() });
        std::thread::spawn(move || {
            let s = tarama::tara_ile(&yol, 50, &sayac, &iptal).map_err(|e| format!("{e:#}"));
            if let Ok(mut g) = sonuc.lock() {
                *g = Some(s);
            }
        });
    }

    /// Hedef klasördeki önbellekleri ve sistemdeki bilinen geçici dosyaları arar.
    pub fn onbellek_baslat(&mut self) {
        if self.onbellek_isi.is_some() {
            return;
        }
        let Some(yol) = self.hedef_yol() else { return };
        let iptal = Arc::new(AtomicBool::new(false));
        let sonuc: Arc<Mutex<Option<Result<Vec<Onbellek>, String>>>> = Arc::new(Mutex::new(None));
        self.mesaj = None;
        self.onbellek_isi = Some(IsOnbellek { iptal: iptal.clone(), sonuc: sonuc.clone() });
        let kurallar = onbellek::varsayilan_kurallar();
        std::thread::spawn(move || {
            // Kullanıcı klasörü ve C:\RavenYapi zaten sistem taramasında; iki kez gezme.
            let kullanici = std::env::var("USERPROFILE").map(PathBuf::from).ok();
            let sistemde = kullanici.as_ref().is_some_and(|k| onbellek::altinda_mi(&yol, k)) || onbellek::altinda_mi(&yol, Path::new(r"C:\RavenYapi"));
            let ilk = if sistemde { Ok(Vec::new()) } else { onbellek::bul_ile(&yol, &kurallar, &iptal) };
            let s = ilk.map(|mut v| {
                for o in onbellek::sistem_ile(&iptal) {
                    if !v.iter().any(|x| anahtar(&x.yol) == anahtar(&o.yol)) {
                        v.push(o);
                    }
                }
                v.sort_by(|a, b| b.boyut.cmp(&a.boyut));
                v
            });
            if let Ok(mut g) = sonuc.lock() {
                *g = Some(s.map_err(|e| format!("{e:#}")));
            }
        });
    }

    pub fn kopya_baslat(&mut self) {
        if self.kopya_isi.is_some() {
            return;
        }
        let Some(yol) = self.hedef_yol() else { return };
        let sayac = Arc::new(KopyaSayac::yeni());
        let iptal = Arc::new(AtomicBool::new(false));
        let sonuc: Arc<Mutex<Option<Result<Vec<KopyaGrubu>, String>>>> = Arc::new(Mutex::new(None));
        self.mesaj = None;
        self.kopya_isi = Some(IsKopya { sayac: sayac.clone(), iptal: iptal.clone(), sonuc: sonuc.clone() });
        std::thread::spawn(move || {
            let s = kopya::bul_ile(&yol, &sayac, &iptal).map_err(|e| format!("{e:#}"));
            if let Ok(mut g) = sonuc.lock() {
                *g = Some(s);
            }
        });
    }

    fn calisiyor_mu(&self) -> bool {
        self.tarama_isi.is_some() || self.onbellek_isi.is_some() || self.kopya_isi.is_some() || self.silme_isi.is_some() || self.yenile_isi.is_some()
    }

    /// Tek klasörü arka planda yeniden tarar.
    fn yenile_baslat(&mut self, yol: Vec<usize>) {
        if self.yenile_isi.is_some() {
            return;
        }
        let Some(t) = &self.tarama else { return };
        let klasor = t.dugum(&yol).yol.clone();
        let sonuc: Arc<Mutex<Option<tarama::Dugum>>> = Arc::new(Mutex::new(None));
        let s2 = sonuc.clone();
        std::thread::spawn(move || {
            let d = tarama::alt_tara(&klasor, &Sayac::yeni(), &AtomicBool::new(false));
            if let Ok(mut g) = s2.lock() {
                *g = Some(d);
            }
        });
        self.yenile_isi = Some((yol, sonuc));
    }

    fn surucu_yenile(&mut self) {
        self.suruculer = surucu::listele();
    }
}

fn kisalt(s: &str, en: usize) -> String {
    let n = s.chars().count();
    if n <= en {
        return s.to_string();
    }
    let bas: String = s.chars().take(en.saturating_sub(1)).collect();
    format!("{bas}…")
}

fn anahtar(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\");
    if cfg!(windows) { s.to_lowercase() } else { s }
}

fn silme_yazi(s: &SilmeSonucu) -> String {
    let mut m = t!("{} moved to the Recycle Bin ({} files).", "{} Geri Dönüşüm Kutusu'na taşındı ({} dosya).", tarama::boyut_yazi(s.tasinan_boyut), s.tasinan_dosya);
    if !s.hatalar.is_empty() {
        m.push_str(&t!(" {} items could not be moved (may be in use).", " {} kalem taşınamadı (kullanımda olabilir).", s.hatalar.len()));
    }
    m
}

fn klasorde_goster(yol: &Path) {
    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", yol.display())).spawn();
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    Rect::from_min_max(a.min + (b.min - a.min) * t, a.max + (b.max - a.max) * t)
}

/// Ağaçtan bir klasörü çıkarır, boyutunu bütün atalardan düşer.
fn agactan_cikar(t: &mut Tarama, yol: &[usize]) {
    let Some((son, ust)) = yol.split_last() else { return };
    let (boyut, dosya) = {
        let d = t.dugum(yol);
        (d.boyut, d.dosya)
    };
    let mut d: &mut Dugum = &mut t.agac;
    d.boyut = d.boyut.saturating_sub(boyut);
    d.dosya = d.dosya.saturating_sub(dosya);
    for &i in ust {
        let Some(c) = d.cocuklar.get_mut(i) else { return };
        d = c;
        d.boyut = d.boyut.saturating_sub(boyut);
        d.dosya = d.dosya.saturating_sub(dosya);
    }
    if *son < d.cocuklar.len() {
        let cikan = d.cocuklar.remove(*son);
        let k = anahtar(&cikan.yol);
        t.en_buyuk_dosyalar.retain(|f| !anahtar(&f.yol).starts_with(&k));
        t.en_buyuk_klasorler.retain(|f| !anahtar(&f.yol).starts_with(&k));
    }
    t.boyut = t.agac.boyut;
    t.dosya = t.agac.dosya;
}

/// Önerilen seçim. Raven'ın derleme klasörü (C:\RavenYapi) bilerek seçilmez: silinirse sonraki derleme çok uzun sürer.
fn onerilen(o: &Onbellek) -> bool {
    o.secili_mi() && !onbellek::altinda_mi(&o.yol, Path::new(r"C:\RavenYapi"))
}

fn poll(d: &mut DiskDurumu) {
    let biten = d.tarama_isi.as_ref().and_then(|is| is.sonuc.lock().ok().and_then(|mut g| g.take()));
    if let Some(son) = biten {
        d.tarama_isi = None;
        match son {
            Ok(t) => {
                d.tarama = Some(t);
                d.agac_indeksi.clear();
                d.gecis = Some(Gecis { kaynak: None, bas: 0.0 });
            }
            Err(e) => d.mesaj = Some(tf!("scan error: {e}", "tarama hatası: {e}")),
        }
    }
    let yenilenen = d.yenile_isi.as_ref().and_then(|(_, s)| s.lock().ok().and_then(|mut g| g.take()));
    if let Some(yeni) = yenilenen
        && let Some((yol, _)) = d.yenile_isi.take()
        && let Some(t) = &mut d.tarama
    {
        let eski = t.dugum(&yol).boyut;
        let fark = yeni.boyut as i128 - eski as i128;
        t.dugum_degistir(&yol, yeni);
        d.mesaj = Some(match fark {
            0 => t!("Folder rescanned: no changes.", "Klasör yeniden tarandı: değişiklik yok.").into(),
            f if f < 0 => t!("Folder rescanned: {} smaller.", "Klasör yeniden tarandı: {} azaldı.", tarama::boyut_yazi((-f) as u64)),
            f => t!("Folder rescanned: {} larger.", "Klasör yeniden tarandı: {} arttı.", tarama::boyut_yazi(f as u64)),
        });
    }
    let biten = d.onbellek_isi.as_ref().and_then(|is| is.sonuc.lock().ok().and_then(|mut g| g.take()));
    if let Some(son) = biten {
        d.onbellek_isi = None;
        match son {
            Ok(v) => {
                d.onbellek_secili = v.iter().map(onerilen).collect();
                d.onbellekler = v;
                if d.onbellekler.is_empty() {
                    d.mesaj = Some(t!("No cache to clean was found.", "Temizlenecek önbellek bulunamadı.").into());
                }
            }
            Err(e) => d.mesaj = Some(tf!("cache search error: {e}", "önbellek arama hatası: {e}")),
        }
    }
    let biten = d.kopya_isi.as_ref().and_then(|is| is.sonuc.lock().ok().and_then(|mut g| g.take()));
    if let Some(son) = biten {
        d.kopya_isi = None;
        match son {
            Ok(v) => {
                d.kopya_secili = v.iter().map(|g| vec![false; g.dosyalar.len()]).collect();
                d.kopyalar = v;
                if d.kopyalar.is_empty() {
                    d.mesaj = Some(t!("No duplicate files found in this folder.", "Bu klasörde kopya dosya bulunamadı.").into());
                }
            }
            Err(e) => d.mesaj = Some(tf!("duplicate search error: {e}", "kopya arama hatası: {e}")),
        }
    }
    let biten = d.silme_isi.as_ref().and_then(|is| is.sonuc.lock().ok().and_then(|mut g| g.take()));
    if let Some(sonuc) = biten
        && let Some(is) = d.silme_isi.take()
    {
        match is.kaynak {
            SilmeKaynak::Onbellek(secilen) => {
                let mut yeni_on = Vec::new();
                let mut yeni_sec = Vec::new();
                for (i, o) in d.onbellekler.drain(..).enumerate() {
                    let kaldir = secilen
                        .iter()
                        .find(|(p, _)| anahtar(p) == anahtar(&o.yol))
                        .is_some_and(|(p, _)| !sonuc.hatalar.iter().any(|(h, _)| onbellek::altinda_mi(h, p)));
                    if !kaldir {
                        yeni_on.push(o);
                        yeni_sec.push(d.onbellek_secili.get(i).copied().unwrap_or(false));
                    }
                }
                d.onbellekler = yeni_on;
                d.onbellek_secili = yeni_sec;
            }
            SilmeKaynak::Kopya(secilen) => {
                let sec_set: std::collections::HashSet<String> = secilen.iter().map(|p| anahtar(p)).collect();
                let mut yeni_gruplar = Vec::new();
                let mut yeni_sec = Vec::new();
                for g in d.kopyalar.drain(..) {
                    let kalan: Vec<PathBuf> = g
                        .dosyalar
                        .into_iter()
                        .filter(|f| {
                            let k = anahtar(f);
                            !(sec_set.contains(&k) && !sonuc.hatalar.iter().any(|(h, _)| anahtar(h) == k))
                        })
                        .collect();
                    if kalan.len() >= 2 {
                        yeni_sec.push(vec![false; kalan.len()]);
                        yeni_gruplar.push(KopyaGrubu { boyut: g.boyut, hash: g.hash, dosyalar: kalan });
                    }
                }
                d.kopyalar = yeni_gruplar;
                d.kopya_secili = yeni_sec;
            }
            SilmeKaynak::TaramaDosya(indeks, ad) => {
                if sonuc.hatalar.is_empty() && let Some(t) = &mut d.tarama {
                    t.dosya_cikar(&indeks, &ad);
                }
            }
            SilmeKaynak::Tarama(indeks, yol) => {
                let tamam = !sonuc.hatalar.iter().any(|(h, _)| onbellek::altinda_mi(h, &yol));
                if tamam && let Some(t) = &mut d.tarama {
                    agactan_cikar(t, &indeks);
                }
            }
        }
        d.mesaj = Some(silme_yazi(&sonuc));
        d.silme_hatalari = sonuc.hatalar;
        d.surucu_yenile();
    }
}

// ------------------------------------------------------------------ ekran

pub fn panel(ui: &mut Ui, d: &mut DiskDurumu) {
    if !ui.is_visible() {
        return;
    }
    let ctx = ui.ctx().clone();
    let simdi = ctx.input(|i| i.time);
    if d.acilis.is_none() {
        d.acilis = Some(simdi);
        d.surucu_yenile();
    }
    let onceki = d.calisiyor_mu();
    poll(d);
    if !onceki || d.is_bas == 0.0 {
        d.is_bas = simdi;
    }
    if d.calisiyor_mu() {
        ctx.request_repaint_after(Duration::from_millis(80));
    }
    let alan = ui.max_rect();
    ui.painter().rect_filled(alan, CornerRadius::ZERO, ZEMIN);

    egui::Frame::new().inner_margin(egui::Margin::symmetric(22, 18)).show(ui, |ui| {
        surucu_seridi(ui, d, simdi);
        ui.add_space(16.0);
        ust_cubuk(ui, d);
        ui.add_space(14.0);
        match d.sekme {
            Sekme::Tarama => harita_bolumu(ui, d, simdi),
            Sekme::Onbellek => onbellek_bolumu(ui, d),
            Sekme::Kopya => kopya_bolumu(ui, d),
        }
    });
    onay_penceresi(ui, d);
}

fn surucu_seridi(ui: &mut Ui, d: &mut DiskDurumu, simdi: f64) {
    let t = ease(((simdi - d.acilis.unwrap_or(simdi)) / 0.9) as f32);
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
    let en = ui.available_width();
    let n = d.suruculer.len().max(1);
    let ara = 12.0;
    let kart_en = ((en - ara * (n as f32 - 1.0)) / n as f32).min(330.0);
    let boy = 92.0;
    let (satir, _) = ui.allocate_exact_size(vec2(en, boy), Sense::hover());
    let hedef = anahtar(Path::new(d.hedef.trim()));
    let mut tik = None;
    for (i, s) in d.suruculer.iter().enumerate() {
        let r = Rect::from_min_size(pos2(satir.left() + i as f32 * (kart_en + ara), satir.top()), vec2(kart_en, boy));
        let y = ui.interact(r, ui.scope_id().with(("surucu", i)), Sense::click());
        let h = ui.ctx().animate_bool_with_time(y.id, y.hovered(), 0.1);
        let secili = hedef.starts_with(&anahtar(&s.kok));
        let p = ui.painter();
        p.rect_filled(r, CornerRadius::same(14), tema::karis(PANEL, KART, h));
        p.rect_stroke(r, CornerRadius::same(14), Stroke::new(1.0, if secili { MOR } else { CIZGI }), StrokeKind::Inside);
        let simge = if s.ag { s::AG } else if s.cikarilabilir { s::USB } else { s::SURUCU };
        let daire = pos2(r.left() + 30.0, r.top() + 32.0);
        p.circle_filled(daire, 17.0, if secili { tema::karis(KART2, MOR, 0.7) } else { KART2 });
        p.text(daire, Align2::CENTER_CENTER, simge, tema::simge_font(15.0), if secili { Color32::WHITE } else { SONUK });
        p.text(pos2(r.left() + 56.0, r.top() + 22.0), Align2::LEFT_CENTER, format!("{} ({}:)", s.ad, s.harf), tema::kalin(13.5), YAZI);
        p.text(pos2(r.left() + 56.0, r.top() + 42.0), Align2::LEFT_CENTER, t!("{} free, {} total", "{} boş, toplam {}", tarama::boyut_yazi(s.bos), tarama::boyut_yazi(s.toplam)), tema::font(11.5), SONUK);
        let cubuk = Rect::from_min_size(pos2(r.left() + 16.0, r.bottom() - 26.0), vec2(r.width() - 32.0, 8.0));
        p.rect_filled(cubuk, CornerRadius::same(4), KART2);
        let oran = s.oran() * t;
        let renk = if s.oran() > 0.9 { HATA } else if s.oran() > 0.75 { UYARI } else { MOR };
        p.rect_filled(Rect::from_min_size(cubuk.min, vec2(cubuk.width() * oran, cubuk.height())), CornerRadius::same(4), renk);
        p.text(pos2(cubuk.right(), cubuk.top() - 8.0), Align2::RIGHT_CENTER, format!("%{:.0}", s.oran() * 100.0 * t), tema::kalin(11.0), if s.oran() > 0.9 { HATA } else { SONUK });
        if y.on_hover_text(t!("Select this drive", "Bu sürücüyü seç")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            tik = Some(s.kok.display().to_string());
        }
    }
    if let Some(k) = tik {
        d.hedef = k;
    }
}

fn ust_cubuk(ui: &mut Ui, d: &mut DiskDurumu) {
    ui.horizontal(|ui| {
        // Bölüm seçici (yuvarlak hap).
        let bolumler = [Sekme::Tarama, Sekme::Onbellek, Sekme::Kopya];
        let hap_en = 132.0;
        let (r, _) = ui.allocate_exact_size(vec2(hap_en * 3.0 + 8.0, 38.0), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(19), PANEL);
        let sec_i = bolumler.iter().position(|b| *b == d.sekme).unwrap_or(0) as f32;
        let x = ui.ctx().animate_value_with_time(ui.scope_id().with("hap"), sec_i, 0.18);
        let secili_r = Rect::from_min_size(pos2(r.left() + 4.0 + x * hap_en, r.top() + 4.0), vec2(hap_en, 30.0));
        ui.painter().rect_filled(secili_r, CornerRadius::same(15), Color32::from_rgb(45, 40, 86));
        for (i, b) in bolumler.iter().enumerate() {
            let br = Rect::from_min_size(pos2(r.left() + 4.0 + i as f32 * hap_en, r.top() + 4.0), vec2(hap_en, 30.0));
            let y = ui.interact(br, ui.scope_id().with(("bolum", i)), Sense::click());
            let secili = d.sekme == *b;
            ui.painter().text(br.center(), Align2::CENTER_CENTER, b.ad(), tema::kalin(12.5), if secili { YAZI } else if y.hovered() { tema::karis(SONUK, YAZI, 0.5) } else { SONUK });
            if y.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                d.sekme = *b;
            }
        }
        ui.add_space(14.0);
        // Hedef klasör.
        let kalan = ui.available_width() - 150.0;
        let (kr, _) = ui.allocate_exact_size(vec2(kalan.max(200.0), 38.0), Sense::hover());
        ui.painter().rect_filled(kr, CornerRadius::same(10), PANEL);
        ui.painter().text(pos2(kr.left() + 18.0, kr.center().y), Align2::CENTER_CENTER, s::KLASOR, tema::simge_font(13.0), SONUK);
        ui.put(
            Rect::from_min_max(pos2(kr.left() + 34.0, kr.top() + 6.0), pos2(kr.right() - 90.0, kr.bottom() - 6.0)),
            egui::TextEdit::singleline(&mut d.hedef).frame(egui::Frame::NONE).font(tema::font(13.0)).vertical_align(egui::Align::Center),
        );
        let deg = Rect::from_min_max(pos2(kr.right() - 84.0, kr.top() + 5.0), pos2(kr.right() - 5.0, kr.bottom() - 5.0));
        if ui.put(deg, egui::Button::new(RichText::new(t!("Change", "Değiştir")).font(tema::font(12.0))).corner_radius(7)).clicked()
            && let Some(k) = rfd::FileDialog::new().set_directory(d.hedef.trim()).pick_folder()
        {
            d.hedef = k.display().to_string();
        }
        ui.add_space(8.0);
        // Ana eylem.
        let (ad, calisiyor) = match d.sekme {
            Sekme::Tarama => (t!("Scan", "Tara"), d.tarama_isi.is_some()),
            Sekme::Onbellek => (t!("Find", "Bul"), d.onbellek_isi.is_some()),
            Sekme::Kopya => (t!("Find duplicates", "Kopyaları bul"), d.kopya_isi.is_some()),
        };
        let (br, y) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
        let h = ui.ctx().animate_bool_with_time(y.id, y.hovered(), 0.08);
        ui.painter().rect_filled(br, CornerRadius::same(10), if calisiyor { KART2 } else { tema::karis(MOR, Color32::from_rgb(166, 148, 255), h) });
        if calisiyor {
            ui.painter().text(br.center(), Align2::CENTER_CENTER, t!("Stop", "Durdur"), tema::kalin(13.0), YAZI);
        } else {
            ui.painter().text(pos2(br.center().x - 4.0, br.center().y), Align2::RIGHT_CENTER, s::ARA, tema::simge_font(12.0), Color32::WHITE);
            ui.painter().text(pos2(br.center().x + 2.0, br.center().y), Align2::LEFT_CENTER, ad, tema::kalin(13.0), Color32::WHITE);
        }
        if y.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            match (d.sekme, calisiyor) {
                (Sekme::Tarama, false) => d.tarama_baslat(),
                (Sekme::Onbellek, false) => d.onbellek_baslat(),
                (Sekme::Kopya, false) => d.kopya_baslat(),
                (Sekme::Tarama, true) => {
                    if let Some(is) = &d.tarama_isi {
                        is.iptal.store(true, Ordering::Relaxed);
                    }
                }
                (Sekme::Onbellek, true) => {
                    if let Some(is) = &d.onbellek_isi {
                        is.iptal.store(true, Ordering::Relaxed);
                    }
                }
                (Sekme::Kopya, true) => {
                    if let Some(is) = &d.kopya_isi {
                        is.iptal.store(true, Ordering::Relaxed);
                    }
                }
            }
        }
    });
    if let Some(m) = &d.mesaj {
        ui.add_space(8.0);
        let hata = m.contains("hata") || m.contains("taşınamadı") || m.contains("error") || m.contains("could not");
        ui.label(RichText::new(m).font(tema::font(12.5)).color(if hata { UYARI } else { CAM }));
    }
}

/// İş sürerken ortada dönen halka ve canlı sayaç.
fn calisiyor_ekrani(ui: &mut Ui, baslik: &str, satir: String, gecen: f64) {
    let r = ui.available_rect_before_wrap();
    let merkez = pos2(r.center().x, r.top() + (r.height() * 0.38).max(110.0));
    let t = ui.ctx().input(|i| i.time) as f32;
    let p = ui.painter();
    p.circle_stroke(merkez, 42.0, Stroke::new(5.0, KART2));
    let n = 48;
    let bas = t * 4.0;
    let pts: Vec<egui::Pos2> = (0..=n)
        .map(|i| {
            let a = bas + i as f32 / n as f32 * std::f32::consts::PI * 1.2;
            merkez + vec2(a.cos(), a.sin()) * 42.0
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(5.0, MOR)));
    p.text(merkez + vec2(0.0, 72.0), Align2::CENTER_CENTER, baslik, tema::kalin(16.0), YAZI);
    p.text(merkez + vec2(0.0, 98.0), Align2::CENTER_CENTER, satir, tema::font(13.0), SONUK);
    p.text(merkez, Align2::CENTER_CENTER, format!("{gecen:.0} sn"), tema::kalin(14.0), YAZI);
    ui.ctx().request_repaint();
}

fn bos_ekran(ui: &mut Ui, simge: &str, baslik: &str, alt: &str) {
    let r = ui.available_rect_before_wrap();
    let kutu = Rect::from_center_size(pos2(r.center().x, r.top() + (r.height() * 0.4).max(130.0)), vec2(r.width().min(560.0), 220.0));
    let p = ui.painter();
    p.rect_filled(kutu, CornerRadius::same(18), PANEL);
    p.circle_filled(pos2(kutu.center().x, kutu.top() + 70.0), 30.0, tema::karis(KART2, MOR, 0.25));
    p.text(pos2(kutu.center().x, kutu.top() + 70.0), Align2::CENTER_CENTER, simge, tema::simge_font(24.0), MOR);
    p.text(pos2(kutu.center().x, kutu.top() + 128.0), Align2::CENTER_CENTER, baslik, tema::kalin(16.0), YAZI);
    p.text(pos2(kutu.center().x, kutu.top() + 154.0), Align2::CENTER_CENTER, alt, tema::font(12.5), SONUK);
}

fn harita_renk(i: usize, derinlik: usize) -> Color32 {
    const PALET: [Color32; 8] = [
        Color32::from_rgb(139, 118, 238),
        Color32::from_rgb(53, 201, 180),
        Color32::from_rgb(90, 150, 240),
        Color32::from_rgb(255, 179, 71),
        Color32::from_rgb(240, 110, 140),
        Color32::from_rgb(176, 120, 220),
        Color32::from_rgb(110, 200, 120),
        Color32::from_rgb(230, 140, 90),
    ];
    let taban = PALET[(i + derinlik * 3) % PALET.len()];
    tema::karis(taban, PANEL, 0.12 + ((i / PALET.len()) % 3) as f32 * 0.14)
}

/// Haritadaki bir öğe: klasör (çocuk indeksi), dosya (dosyalar indeksi) ya da sığmayan kalanlar.
#[derive(Clone, Copy, PartialEq)]
enum Oge {
    Klasor(usize),
    Dosya(usize),
    Kalan(usize),
}

fn dosya_ac(yol: &Path) {
    let _ = std::process::Command::new("cmd").args(["/c", "start", ""]).arg(yol).spawn();
}

/// Yolun ağaçtaki klasör indeksini bulur (kökün altındaysa).
fn yol_indeksi(t: &Tarama, hedef: &Path) -> Option<Vec<usize>> {
    let hedef = anahtar(hedef);
    let mut d = &t.agac;
    let mut yol = Vec::new();
    if anahtar(&d.yol) == hedef {
        return Some(yol);
    }
    loop {
        let (i, c) = d.cocuklar.iter().enumerate().find(|(_, c)| {
            let k = anahtar(&c.yol);
            hedef == k || hedef.starts_with(&format!("{k}\\"))
        })?;
        yol.push(i);
        d = c;
        if anahtar(&d.yol) == hedef {
            return Some(yol);
        }
    }
}

/// Sağ tık menüsü: klasör ve dosya için ortak.
fn oge_menusu(ui: &mut Ui, yol: &Path, klasor: bool, git: &mut Option<bool>, sil: &mut bool, yenile: &mut bool) {
    ui.set_min_width(210.0);
    if klasor {
        if ui.button(t!("Enter folder", "İçine gir")).clicked() {
            *git = Some(true);
            ui.close();
        }
    } else if ui.button(t!("Open", "Aç")).clicked() {
        dosya_ac(yol);
        ui.close();
    }
    if ui.button(t!("Show in folder", "Klasörde göster")).clicked() {
        klasorde_goster(yol);
        ui.close();
    }
    if ui.button(t!("Copy path", "Yolu kopyala")).clicked() {
        ui.ctx().copy_text(yol.display().to_string());
        ui.close();
    }
    if klasor && ui.button(t!("Rescan this folder", "Bu klasörü yeniden tara")).clicked() {
        *yenile = true;
        ui.close();
    }
    ui.separator();
    if ui.button(RichText::new(t!("Move to Recycle Bin…", "Geri Dönüşüm'e taşı…")).color(HATA)).clicked() {
        *sil = true;
        ui.close();
    }
}

fn harita_bolumu(ui: &mut Ui, d: &mut DiskDurumu, simdi: f64) {
    if let Some(is) = &d.tarama_isi {
        let a = is.sayac.anlik();
        calisiyor_ekrani(ui, t!("Scanning…", "Taranıyor…"), t!("{} files  ·  {} folders  ·  {}", "{} dosya  ·  {} klasör  ·  {}", a.dosya, a.klasor, tarama::boyut_yazi(a.boyut)), simdi - d.is_bas);
        return;
    }
    if d.tarama.is_none() {
        bos_ekran(ui, s::SURUCU, t!("Find what takes up space", "Yer kaplayanları bul"), t!("Pick a drive or folder, then press Scan. The user folder takes a few seconds.", "Bir sürücü ya da klasör seç, Tara'ya bas. Kullanıcı klasörü birkaç saniye sürer."));
        return;
    }
    let mut git: Option<(usize, Rect)> = None;
    let mut yukari: Option<usize> = None;
    let mut sil_iste: Option<(SilmeKaynak, PathBuf, u64, u64)> = None;
    let mut yenile_iste: Option<Vec<usize>> = None;
    let derinlik = d.agac_indeksi.len();
    let yenileniyor = d.yenile_isi.is_some();
    let Some(t) = &d.tarama else { return };

    // Yol kırıntısı, yenile ve arama.
    ui.horizontal(|ui| {
        if derinlik > 0 && ui.add_sized(vec2(30.0, 28.0), egui::Button::new(RichText::new(s::YUKARI).font(tema::simge_font(12.0))).corner_radius(7)).on_hover_text(t!("Up one folder (Back)", "Bir üst klasör (Geri)")).clicked() {
            yukari = Some(derinlik - 1);
        }
        let mut d_ = &t.agac;
        let mut adlar = vec![(t.agac.yol.display().to_string(), 0usize)];
        for (k, &i) in d.agac_indeksi.iter().enumerate() {
            if let Some(c) = d_.cocuklar.get(i) {
                d_ = c;
                adlar.push((c.ad.clone(), k + 1));
            }
        }
        for (j, (ad, seviye)) in adlar.iter().enumerate() {
            if j > 0 {
                ui.label(RichText::new(s::SAG).font(tema::simge_font(9.0)).color(SONUK));
            }
            let son = j + 1 == adlar.len();
            let yazi = RichText::new(kisalt(ad, if j == 0 { 80 } else { 40 })).font(if son { tema::kalin(13.0) } else { tema::font(13.0) }).color(if son { YAZI } else { SONUK });
            if ui.add(egui::Button::new(yazi).frame(false)).clicked() && !son {
                yukari = Some(*seviye);
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let yazi = if yenileniyor { t!("Scanning…", "Taranıyor…") } else { t!("Refresh this folder", "Bu klasörü yenile") };
            if ui.add_enabled(!yenileniyor, egui::Button::new(RichText::new(yazi).font(tema::font(12.0))).corner_radius(7).min_size(vec2(130.0, 28.0))).on_hover_text(t!("Rescans only this folder. Deleted and added items show up right away.", "Yalnız bu klasörü yeniden tarar; silip eklediklerin hemen görünür.")).clicked() {
                yenile_iste = Some(d.agac_indeksi.clone());
            }
            ui.add_space(6.0);
            ui.add_sized(vec2(200.0, 28.0), egui::TextEdit::singleline(&mut d.filtre).hint_text(t!("Search in this folder…", "Bu klasörde ara…")).font(tema::font(12.5)));
            ui.add_space(10.0);
            ui.label(RichText::new(format!("{}  ·  {} dosya  ·  {:.1} sn", tarama::boyut_yazi(d_.boyut), d_.dosya, t.sure.as_secs_f64())).font(tema::font(12.0)).color(SONUK));
        });
    });
    ui.add_space(10.0);

    let dugum = t.dugum(&d.agac_indeksi);
    let toplam = dugum.boyut.max(1);
    let filtre = d.filtre.trim().to_lowercase();
    let uyar = |ad: &str| filtre.is_empty() || ad.to_lowercase().contains(&filtre);
    let mut hepsi: Vec<(u64, Oge, String)> = dugum
        .cocuklar
        .iter()
        .enumerate()
        .filter(|(_, c)| uyar(&c.ad))
        .map(|(i, c)| (c.boyut, Oge::Klasor(i), c.ad.clone()))
        .chain(dugum.dosyalar.iter().enumerate().filter(|(_, f)| uyar(&f.0)).map(|(i, f)| (f.1, Oge::Dosya(i), f.0.to_string())))
        .collect();
    hepsi.sort_by(|a, b| b.0.cmp(&a.0).then(a.2.cmp(&b.2)));
    // Harita en fazla 200 kutu; kalanı tek kutu.
    let mut ogeler: Vec<(u64, Oge, String)> = hepsi.iter().take(200).cloned().collect();
    if hepsi.len() > 200 {
        let kalan: u64 = hepsi[200..].iter().map(|o| o.0).sum();
        ogeler.push((kalan, Oge::Kalan(hepsi.len() - 200), t!("+{} small items", "+{} küçük öğe", hepsi.len() - 200)));
    }
    let yol_of = |o: Oge| -> Option<PathBuf> {
        match o {
            Oge::Klasor(i) => dugum.cocuklar.get(i).map(|c| c.yol.clone()),
            Oge::Dosya(i) => dugum.dosyalar.get(i).map(|f| dugum.yol.join(&*f.0)),
            Oge::Kalan(_) => None,
        }
    };

    let alan = ui.available_rect_before_wrap();
    let liste_en = (alan.width() * 0.38).clamp(320.0, 520.0);
    let liste_r = Rect::from_min_size(alan.min, vec2(liste_en, alan.height()));
    let harita_r = Rect::from_min_max(pos2(alan.left() + liste_en + 14.0, alan.top()), alan.max);
    ui.allocate_rect(alan, Sense::hover());

    // ---- Liste ----
    let mut yeni_vurgu = None;
    let mut menu_istek: Option<(Oge, Option<bool>, bool, bool)> = None;
    ui.painter().rect_filled(liste_r, CornerRadius::same(14), PANEL);
    let mut lui = ui.new_child(egui::UiBuilder::new().max_rect(liste_r.shrink(10.0)));
    lui.horizontal(|ui| {
        for (dosya, ad) in [(false, t!("This folder  {}", "Bu klasör  {}", hepsi.len())), (true, t!("Largest files in the scan", "Taramadaki en büyük dosyalar").to_string())] {
            let secili = d.liste_dosyalar == dosya;
            let y = ui.add(egui::Button::new(RichText::new(ad).font(tema::kalin(12.5)).color(if secili { YAZI } else { SONUK })).frame(false));
            if secili {
                ui.painter().hline(y.rect.x_range(), y.rect.bottom() + 2.0, Stroke::new(2.0, MOR));
            }
            if y.clicked() {
                d.liste_dosyalar = dosya;
            }
            ui.add_space(6.0);
        }
    });
    lui.add_space(8.0);
    if d.liste_dosyalar {
        let en_buyuk = t.en_buyuk_dosyalar.first().map(|f| f.boyut).unwrap_or(1).max(1);
        let n = t.en_buyuk_dosyalar.len();
        egui::ScrollArea::vertical().id_salt("disk_buyukler").auto_shrink([false, false]).show_rows(&mut lui, 42.0, n, |ui, aralik| {
            for i in aralik {
                let f = &t.en_buyuk_dosyalar[i];
                let ad = f.yol.file_name().and_then(|s| s.to_str()).unwrap_or("?").to_string();
                let ust = f.yol.parent().map(|p| p.display().to_string()).unwrap_or_default();
                let y = liste_satiri(ui, i, s::DOSYA, &ad, &ust, f.boyut, f.boyut as f32 / en_buyuk as f32, KEHRIBAR, false);
                if y.double_clicked() {
                    dosya_ac(&f.yol);
                }
                let (mut g, mut sl, mut yn) = (None, false, false);
                y.context_menu(|ui| oge_menusu(ui, &f.yol, false, &mut g, &mut sl, &mut yn));
                if sl
                    && let Some(ust) = f.yol.parent().and_then(|p| yol_indeksi(t, p))
                {
                    sil_iste = Some((SilmeKaynak::TaramaDosya(ust, ad.clone()), f.yol.clone(), f.boyut, 1));
                }
            }
        });
    } else {
        let n = hepsi.len();
        egui::ScrollArea::vertical().id_salt("disk_liste").auto_shrink([false, false]).show_rows(&mut lui, 42.0, n, |ui, aralik| {
            for sira in aralik {
                let (boyut, oge, ad) = &hepsi[sira];
                let klasor = matches!(oge, Oge::Klasor(_));
                let renk = if sira < 200 { harita_renk(sira, derinlik) } else { SONUK };
                let alt = match oge {
                    Oge::Klasor(i) => format!("{} dosya", dugum.cocuklar[*i].dosya),
                    _ => String::new(),
                };
                let oran = *boyut as f32 / toplam as f32;
                let y = liste_satiri(ui, sira, if klasor { s::KLASOR } else { s::DOSYA }, ad, &alt, *boyut, oran, renk, d.vurgu == Some(sira));
                if y.hovered() {
                    yeni_vurgu = Some(sira);
                }
                if y.clicked() && let Oge::Klasor(i) = oge {
                    git = Some((*i, Rect::NOTHING));
                }
                if y.double_clicked() && !klasor && let Some(p) = yol_of(*oge) {
                    dosya_ac(&p);
                }
                if let Some(p) = yol_of(*oge) {
                    let (mut g, mut sl, mut yn) = (None, false, false);
                    y.context_menu(|ui| oge_menusu(ui, &p, klasor, &mut g, &mut sl, &mut yn));
                    if g.is_some() || sl || yn {
                        menu_istek = Some((*oge, g, sl, yn));
                    }
                }
            }
        });
    }

    // ---- Kutu haritası ----
    let p = ui.painter_at(harita_r);
    p.rect_filled(harita_r, CornerRadius::same(14), PANEL);
    let ic = harita_r.shrink(8.0);
    let degerler: Vec<f64> = ogeler.iter().map(|o| o.0 as f64).collect();
    let kutular = treemap::duzenle(&degerler, (ic.left(), ic.top(), ic.width(), ic.height()));
    let y = ui.interact(harita_r, ui.scope_id().with("harita"), Sense::click());
    let fare = y.hover_pos();
    let gecis_t = match &mut d.gecis {
        Some(g) => {
            if g.bas == 0.0 {
                g.bas = simdi;
            }
            let t = ((simdi - g.bas) / 0.32) as f32;
            if t >= 1.0 {
                1.0
            } else {
                ui.ctx().request_repaint();
                ease(t)
            }
        }
        None => 1.0,
    };
    let kaynak = d.gecis.as_ref().and_then(|g| g.kaynak);
    if gecis_t >= 1.0 {
        d.gecis = None;
    }
    let mut uzerinde = None;
    for (i, k) in kutular.iter().enumerate() {
        if k.w < 1.0 || k.h < 1.0 {
            continue;
        }
        let hedef = Rect::from_min_size(pos2(k.x, k.y), vec2(k.w, k.h));
        let r = match kaynak {
            Some(kr) => {
                let olcek = vec2(kr.width() / ic.width(), kr.height() / ic.height());
                let bas = Rect::from_min_size(kr.min + (hedef.min - ic.min) * olcek, hedef.size() * olcek);
                lerp_rect(bas, hedef, gecis_t)
            }
            None => hedef,
        }
        .shrink(if k.w > 6.0 && k.h > 6.0 { 1.5 } else { 0.5 });
        if fare.is_some_and(|f| r.contains(f)) {
            uzerinde = Some(i);
        }
        let vurgulu = d.vurgu == Some(i) || uzerinde == Some(i);
        let (_, oge, ad) = &ogeler[i];
        let mut renk = match oge {
            Oge::Kalan(_) => KART2,
            Oge::Dosya(_) => tema::karis(harita_renk(i, derinlik), PANEL, 0.35),
            Oge::Klasor(_) => harita_renk(i, derinlik),
        };
        if vurgulu {
            renk = tema::karis(renk, Color32::WHITE, 0.18);
        }
        let alfa = if kaynak.is_none() && gecis_t < 1.0 { gecis_t } else { 1.0 };
        p.rect_filled(r, CornerRadius::same(if r.width() > 12.0 { 5 } else { 1 }), renk.gamma_multiply(alfa));
        if vurgulu {
            p.rect_stroke(r, CornerRadius::same(5), Stroke::new(1.5, Color32::WHITE), StrokeKind::Inside);
        }
        if r.width() > 70.0 && r.height() > 34.0 && gecis_t > 0.6 {
            let koyu = Color32::from_rgb(12, 13, 22);
            let ad = kisalt(ad, ((r.width() - 14.0) / 7.0) as usize);
            p.text(r.min + vec2(8.0, 7.0), Align2::LEFT_TOP, ad, tema::kalin(12.0), koyu);
            if r.height() > 52.0 {
                p.text(r.min + vec2(8.0, 25.0), Align2::LEFT_TOP, tarama::boyut_yazi(ogeler[i].0), tema::font(11.0), koyu.gamma_multiply(0.8));
            }
        }
        if y.clicked() && uzerinde == Some(i) && let Oge::Klasor(idx) = oge {
            git = Some((*idx, r));
        }
        if y.double_clicked() && uzerinde == Some(i) && let Oge::Dosya(_) = oge && let Some(p) = yol_of(*oge) {
            dosya_ac(&p);
        }
        if y.secondary_clicked() && uzerinde == Some(i) {
            d.sag_tik = Some(i);
        }
    }
    if ogeler.is_empty() {
        p.text(harita_r.center(), Align2::CENTER_CENTER, if filtre.is_empty() { t!("Empty folder", "Boş klasör") } else { "Aramaya uyan yok" }, tema::font(13.5), SONUK);
    }
    if let Some(i) = uzerinde {
        yeni_vurgu = Some(i);
        let (b, oge, ad) = &ogeler[i];
        y.clone().on_hover_ui_at_pointer(|ui| {
            ui.label(RichText::new(ad).font(tema::kalin(13.0)).color(YAZI));
            ui.label(RichText::new(format!("{}  ·  %{:.1}", tarama::boyut_yazi(*b), *b as f64 / toplam as f64 * 100.0)).color(SONUK));
            let ipucu = match oge {
                Oge::Klasor(_) => t!("Click: enter. Right-click: options", "Tık: içine gir. Sağ tık: seçenekler"),
                Oge::Dosya(_) => t!("Double-click: open. Right-click: options", "Çift tık: aç. Sağ tık: seçenekler"),
                Oge::Kalan(_) => t!("Scroll down the list to see them all", "Listeden aşağı kaydırarak hepsini görebilirsin"),
            };
            ui.label(RichText::new(ipucu).font(tema::font(11.0)).color(SONUK));
        });
    }
    if let Some(si) = d.sag_tik
        && let Some((_, oge, _)) = ogeler.get(si)
        && let Some(p) = yol_of(*oge)
    {
        let klasor = matches!(oge, Oge::Klasor(_));
        let (mut g, mut sl, mut yn) = (None, false, false);
        y.context_menu(|ui| oge_menusu(ui, &p, klasor, &mut g, &mut sl, &mut yn));
        if g.is_some() || sl || yn {
            menu_istek = Some((*oge, g, sl, yn));
        }
    }
    // Menüden gelen istekler.
    if let Some((oge, g, sl, yn)) = menu_istek {
        match oge {
            Oge::Klasor(i) => {
                let mut yol = d.agac_indeksi.clone();
                yol.push(i);
                if g.is_some() {
                    git = Some((i, Rect::NOTHING));
                }
                if yn {
                    yenile_iste = Some(yol.clone());
                }
                if sl {
                    let c = &dugum.cocuklar[i];
                    sil_iste = Some((SilmeKaynak::Tarama(yol, c.yol.clone()), c.yol.clone(), c.boyut, c.dosya));
                }
            }
            Oge::Dosya(i) => {
                if sl && let Some(f) = dugum.dosyalar.get(i) {
                    sil_iste = Some((SilmeKaynak::TaramaDosya(d.agac_indeksi.clone(), f.0.to_string()), dugum.yol.join(&*f.0), f.1, 1));
                }
            }
            Oge::Kalan(_) => {}
        }
    }
    d.vurgu = yeni_vurgu;

    // Fare geri tuşu ve Backspace: bir üst klasör.
    let geri = ui.input(|i| i.pointer.button_clicked(egui::PointerButton::Extra1)) || (ui.input(|i| i.key_pressed(egui::Key::Backspace)) && !ui.ctx().egui_wants_keyboard_input());
    if geri && derinlik > 0 && yukari.is_none() {
        yukari = Some(derinlik - 1);
    }

    if let Some((i, r)) = git {
        d.agac_indeksi.push(i);
        d.gecis = Some(Gecis { kaynak: if r == Rect::NOTHING { None } else { Some(r) }, bas: 0.0 });
        d.vurgu = None;
        d.sag_tik = None;
        d.filtre.clear();
    }
    if let Some(seviye) = yukari {
        d.agac_indeksi.truncate(seviye);
        d.gecis = Some(Gecis { kaynak: None, bas: 0.0 });
        d.vurgu = None;
        d.filtre.clear();
    }
    if let Some(yol) = yenile_iste {
        d.yenile_baslat(yol);
    }
    if let Some((kaynak, yol, boyut, dosya)) = sil_iste {
        let mut plan = SilmePlani::default();
        let ad = yol.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| yol.display().to_string());
        plan.ekle(SilmeKalemi { ad: ad.clone(), yol: yol.clone(), boyut, dosya, icerik: false });
        let ne = if matches!(kaynak, SilmeKaynak::Tarama(..)) { t!("folder", "klasörü") } else { t!("file", "dosyası") };
        d.onay = Some(Onay { baslik: tf!("\"{ad}\" {ne} will be moved to the Recycle Bin", "\"{ad}\" {ne} Geri Dönüşüm Kutusu'na taşınacak"), plan, kaynak });
    }
}

#[allow(clippy::too_many_arguments)]
fn liste_satiri(ui: &mut Ui, i: usize, simge: &str, ad: &str, alt: &str, boyut: u64, oran: f32, renk: Color32, vurgulu: bool) -> egui::Response {
    let (r, y) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
    let h = ui.ctx().animate_bool_with_time(y.id.with(i), y.hovered() || vurgulu, 0.08);
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(8), KART.gamma_multiply(h));
    p.rect_filled(Rect::from_min_size(pos2(r.left() + 6.0, r.top() + 10.0), vec2(4.0, 20.0)), CornerRadius::same(2), renk);
    p.text(pos2(r.left() + 24.0, r.top() + 14.0), Align2::CENTER_CENTER, simge, tema::simge_font(12.0), SONUK);
    let ad_g = p.layout_no_wrap(ad.to_string(), tema::font(12.5), YAZI);
    p.with_clip_rect(Rect::from_min_max(r.min, pos2(r.right() - 84.0, r.bottom()))).galley(pos2(r.left() + 38.0, r.top() + 6.0), ad_g, YAZI);
    p.text(pos2(r.right() - 10.0, r.top() + 14.0), Align2::RIGHT_CENTER, tarama::boyut_yazi(boyut), tema::kalin(12.0), YAZI);
    if !alt.is_empty() {
        let g = p.layout_no_wrap(alt.to_string(), tema::font(10.5), SONUK);
        let x = (r.right() - 90.0 - g.size().x).max(r.left() + 40.0);
        p.with_clip_rect(r).galley(pos2(x, r.top() + 7.0), g, SONUK);
    }
    let cubuk = Rect::from_min_size(pos2(r.left() + 38.0, r.bottom() - 11.0), vec2(r.width() - 48.0, 4.0));
    p.rect_filled(cubuk, CornerRadius::same(2), KART2);
    p.rect_filled(Rect::from_min_size(cubuk.min, vec2(cubuk.width() * oran.clamp(0.0, 1.0), 4.0)), CornerRadius::same(2), renk);
    y.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn secim_kutusu(ui: &mut Ui, r: Rect, secili: bool, etkin: bool) {
    let p = ui.painter();
    if secili {
        p.rect_filled(r, CornerRadius::same(5), MOR);
        p.text(r.center(), Align2::CENTER_CENTER, s::TAMAM, tema::simge_font(11.0), Color32::WHITE);
    } else {
        p.rect_stroke(r, CornerRadius::same(5), Stroke::new(1.5, if etkin { SONUK } else { CIZGI }), StrokeKind::Inside);
    }
}

fn alt_eylem_cubugu(ui: &mut Ui, metin: String, boyut: u64, etkin: bool) -> bool {
    let en = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(en, 58.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(14), PANEL);
    ui.painter().text(pos2(r.left() + 20.0, r.center().y), Align2::LEFT_CENTER, metin, tema::font(13.0), SONUK);
    let br = Rect::from_min_size(pos2(r.right() - 230.0, r.top() + 10.0), vec2(220.0, 38.0));
    let y = ui.interact(br, ui.scope_id().with("alt_eylem"), if etkin { Sense::click() } else { Sense::hover() });
    let h = ui.ctx().animate_bool_with_time(y.id, etkin && y.hovered(), 0.08);
    ui.painter().rect_filled(br, CornerRadius::same(10), if etkin { tema::karis(HATA, Color32::from_rgb(255, 130, 150), h) } else { KART2 });
    let yazi = if boyut > 0 { t!("Clear {}", "{} boşalt", tarama::boyut_yazi(boyut)) } else { t!("Nothing selected", "Seçim yok").into() };
    ui.painter().text(br.center(), Align2::CENTER_CENTER, yazi, tema::kalin(13.5), if etkin { Color32::WHITE } else { SONUK });
    etkin && y.on_hover_text(t!("Selected items move to the Recycle Bin", "Seçilenler Geri Dönüşüm Kutusu'na taşınır")).clicked()
}

fn onbellek_bolumu(ui: &mut Ui, d: &mut DiskDurumu) {
    if d.onbellek_isi.is_some() {
        calisiyor_ekrani(ui, t!("Searching caches…", "Önbellekler aranıyor…"), t!("User folder, build folders and Windows temp files. May take 15-30 s.", "Kullanıcı klasörü, derleme klasörleri ve Windows geçici dosyaları. 15-30 sn sürebilir.").into(), ui.ctx().input(|i| i.time) - d.is_bas);
        return;
    }
    if d.onbellekler.is_empty() {
        bos_ekran(ui, s::SUPUR, t!("Find what is safe to delete", "Güvenle silinebilenleri bul"), t!("Build folders, package caches and Windows temp files. Press Find.", "Derleme klasörleri, paket önbellekleri ve Windows geçici dosyaları. Bul'a bas."));
        return;
    }
    const ESIK: u64 = 1024 * 1024;
    let en_buyuk = d.onbellekler.iter().map(|o| o.boyut).max().unwrap_or(1).max(1);
    let kucukler: Vec<usize> = (0..d.onbellekler.len()).filter(|i| d.onbellekler[*i].boyut < ESIK).collect();
    let kucuk_toplam: u64 = kucukler.iter().map(|i| d.onbellekler[*i].boyut).sum();
    let toplam_boyut: u64 = d.onbellekler.iter().filter(|o| o.secilebilir).map(|o| o.boyut).sum();
    ui.horizontal(|ui| {
        ui.label(RichText::new(t!("{} caches found, {} can be cleaned in total", "{} önbellek bulundu, silinebilir toplam {}", d.onbellekler.len(), tarama::boyut_yazi(toplam_boyut))).font(tema::font(12.5)).color(SONUK));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new(RichText::new(t!("Clear selection", "Seçimi kaldır")).color(SONUK)).frame(false)).clicked() {
                d.onbellek_secili.iter_mut().for_each(|x| *x = false);
            }
            if ui.add(egui::Button::new(RichText::new(t!("Select recommended", "Önerilenleri seç")).color(MOR)).frame(false)).clicked() {
                for (i, o) in d.onbellekler.iter().enumerate() {
                    if let Some(v) = d.onbellek_secili.get_mut(i) {
                        *v = onerilen(o);
                    }
                }
            }
        });
    });
    ui.add_space(8.0);
    let alan_boy = ui.available_height() - 72.0;
    egui::ScrollArea::vertical().id_salt("disk_onbellek").max_height(alan_boy).auto_shrink([false, false]).show(ui, |ui| {
        for i in 0..d.onbellekler.len() {
            let o = &d.onbellekler[i];
            if o.boyut < ESIK {
                continue;
            }
            let (r, y) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), if o.secilebilir { Sense::click() } else { Sense::hover() });
            let secili = d.onbellek_secili.get(i).copied().unwrap_or(false);
            let h = ui.ctx().animate_bool_with_time(y.id, y.hovered(), 0.08);
            let p = ui.painter();
            p.rect_filled(r, CornerRadius::same(12), tema::karis(PANEL, KART, h));
            if secili {
                p.rect_stroke(r, CornerRadius::same(12), Stroke::new(1.0, MOR.gamma_multiply(0.7)), StrokeKind::Inside);
            }
            secim_kutusu(ui, Rect::from_center_size(pos2(r.left() + 24.0, r.center().y), vec2(18.0, 18.0)), secili, o.secilebilir);
            let p = ui.painter();
            p.text(pos2(r.left() + 48.0, r.top() + 18.0), Align2::LEFT_CENTER, &o.ad, tema::kalin(13.5), YAZI);
            let yol_g = p.layout_no_wrap(format!("{}  ·  {}", o.aciklama, o.yol.display()), tema::font(11.5), SONUK);
            p.with_clip_rect(Rect::from_min_max(r.min, pos2(r.right() - 230.0, r.bottom()))).galley(pos2(r.left() + 48.0, r.top() + 31.0), yol_g, SONUK);
            p.text(pos2(r.right() - 16.0, r.top() + 20.0), Align2::RIGHT_CENTER, tarama::boyut_yazi(o.boyut), tema::kalin(14.0), if o.secilebilir { YAZI } else { SONUK });
            let cubuk = Rect::from_min_size(pos2(r.right() - 196.0, r.bottom() - 18.0), vec2(180.0, 5.0));
            p.rect_filled(cubuk, CornerRadius::same(3), KART2);
            p.rect_filled(Rect::from_min_size(cubuk.min, vec2(cubuk.width() * o.boyut as f32 / en_buyuk as f32, 5.0)), CornerRadius::same(3), if o.secilebilir { CAM } else { SONUK });
            if !o.secilebilir {
                p.text(pos2(r.right() - 196.0, r.top() + 20.0), Align2::RIGHT_CENTER, t!("info only", "yalnız bilgi"), tema::font(11.0), UYARI);
            }
            if y.clicked() && o.secilebilir && let Some(v) = d.onbellek_secili.get_mut(i) {
                *v = !*v;
            }
            y.context_menu(|ui| {
                if ui.button(t!("Show in folder", "Klasörde göster")).clicked() {
                    klasorde_goster(&o.yol);
                    ui.close();
                }
            });
            ui.add_space(6.0);
        }
        if !kucukler.is_empty() {
            let secilebilen: Vec<usize> = kucukler.iter().copied().filter(|i| d.onbellekler[*i].secilebilir).collect();
            let hepsi = !secilebilen.is_empty() && secilebilen.iter().all(|i| d.onbellek_secili.get(*i).copied().unwrap_or(false));
            let (r, y) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
            let h = ui.ctx().animate_bool_with_time(y.id, y.hovered(), 0.08);
            ui.painter().rect_filled(r, CornerRadius::same(12), tema::karis(PANEL, KART, h));
            secim_kutusu(ui, Rect::from_center_size(pos2(r.left() + 24.0, r.center().y), vec2(18.0, 18.0)), hepsi, !secilebilen.is_empty());
            ui.painter().text(pos2(r.left() + 48.0, r.center().y), Align2::LEFT_CENTER, t!("{} more caches under 1 MB", "1 MB'tan küçük {} önbellek daha", kucukler.len()), tema::font(12.5), SONUK);
            ui.painter().text(pos2(r.right() - 16.0, r.center().y), Align2::RIGHT_CENTER, tarama::boyut_yazi(kucuk_toplam), tema::kalin(13.0), SONUK);
            if y.clicked() {
                for i in &secilebilen {
                    if let Some(v) = d.onbellek_secili.get_mut(*i) {
                        *v = !hepsi;
                    }
                }
            }
        }
    });
    ui.add_space(8.0);
    let secilen: Vec<(PathBuf, bool, u64, u64)> = d
        .onbellekler
        .iter()
        .enumerate()
        .filter(|(i, o)| o.secilebilir && d.onbellek_secili.get(*i).copied().unwrap_or(false))
        .map(|(_, o)| (o.yol.clone(), o.icerik, o.boyut, o.dosya))
        .collect();
    let boyut: u64 = secilen.iter().map(|x| x.2).sum();
    let dosya: u64 = secilen.iter().map(|x| x.3).sum();
    if alt_eylem_cubugu(ui, t!("{} items selected  ·  {} files", "{} kalem seçili  ·  {} dosya", secilen.len(), dosya), boyut, !secilen.is_empty() && d.onay.is_none() && d.silme_isi.is_none()) {
        let mut plan = SilmePlani::default();
        for (yol, icerik, boyut, dosya) in &secilen {
            let ad = yol.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| yol.display().to_string());
            plan.ekle(SilmeKalemi { ad, yol: yol.clone(), boyut: *boyut, dosya: *dosya, icerik: *icerik });
        }
        d.onay = Some(Onay {
            baslik: t!("{} caches will be moved to the Recycle Bin", "{} önbellek Geri Dönüşüm Kutusu'na taşınacak", plan.kalemler.len()),
            plan,
            kaynak: SilmeKaynak::Onbellek(secilen.iter().map(|x| (x.0.clone(), x.1)).collect()),
        });
    }
}

fn kopya_bolumu(ui: &mut Ui, d: &mut DiskDurumu) {
    if let Some(is) = &d.kopya_isi {
        let a = is.sayac.anlik();
        calisiyor_ekrani(ui, t!("Searching for duplicates…", "Kopyalar aranıyor…"), format!("{}  ·  {} dosya  ·  {} aday", a.asama, a.dosya, a.aday), ui.ctx().input(|i| i.time) - d.is_bas);
        return;
    }
    if d.kopyalar.is_empty() {
        bos_ekran(ui, s::KOPYA, t!("Find duplicates of the same file", "Aynı dosyanın kopyalarını bul"), t!("Finds files with identical content. One from each group is always kept.", "İçeriği birebir aynı dosyalar bulunur. Her gruptan biri hep kalır."));
        return;
    }
    let toplam: u64 = d.kopyalar.iter().map(|g| g.kazanc()).sum();
    ui.horizontal(|ui| {
        ui.label(RichText::new(t!("{} groups  ·  {} wasted", "{} grup  ·  boşa giden {}", d.kopyalar.len(), tarama::boyut_yazi(toplam))).font(tema::font(12.5)).color(SONUK));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new(RichText::new(t!("Clear selection", "Seçimi kaldır")).color(SONUK)).frame(false)).clicked() {
                for v in &mut d.kopya_secili {
                    v.iter_mut().for_each(|x| *x = false);
                }
            }
            if ui.add(egui::Button::new(RichText::new(t!("Keep one from each group, select the rest", "Her gruptan birini tut, gerisini seç")).color(MOR)).frame(false)).clicked() {
                for v in &mut d.kopya_secili {
                    for (i, x) in v.iter_mut().enumerate() {
                        *x = i > 0;
                    }
                }
            }
        });
    });
    ui.add_space(8.0);
    let alan_boy = ui.available_height() - 72.0;
    egui::ScrollArea::vertical().id_salt("disk_kopya").max_height(alan_boy).auto_shrink([false, false]).show(ui, |ui| {
        for gi in 0..d.kopyalar.len() {
            let g = &d.kopyalar[gi];
            egui::Frame::new().fill(PANEL).corner_radius(12).inner_margin(egui::Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(g.dosyalar.first().and_then(|p| p.file_name()).and_then(|s| s.to_str()).unwrap_or("?")).font(tema::kalin(13.0)).color(YAZI));
                    ui.label(RichText::new(format!("{}  ·  {} kopya", tarama::boyut_yazi(g.boyut), g.dosyalar.len())).font(tema::font(12.0)).color(SONUK));
                });
                ui.add_space(4.0);
                for (fi, p) in g.dosyalar.iter().enumerate() {
                    let (r, y) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), if fi > 0 { Sense::click() } else { Sense::hover() });
                    let secili = d.kopya_secili.get(gi).and_then(|v| v.get(fi)).copied().unwrap_or(false);
                    if y.hovered() {
                        ui.painter().rect_filled(r, CornerRadius::same(6), KART);
                    }
                    if fi == 0 {
                        ui.painter().text(pos2(r.left() + 12.0, r.center().y), Align2::CENTER_CENTER, s::TAMAM, tema::simge_font(11.0), CAM);
                    } else {
                        secim_kutusu(ui, Rect::from_center_size(pos2(r.left() + 12.0, r.center().y), vec2(16.0, 16.0)), secili, true);
                    }
                    let yazi_g = ui.painter().layout_no_wrap(p.display().to_string(), tema::font(12.0), if fi == 0 { CAM } else { YAZI });
                    ui.painter().with_clip_rect(r).galley(pos2(r.left() + 30.0, r.center().y - 8.0), yazi_g, YAZI);
                    if fi == 0 {
                        ui.painter().text(pos2(r.right() - 8.0, r.center().y), Align2::RIGHT_CENTER, "tutulur", tema::font(11.0), CAM);
                    }
                    if y.clicked() && fi > 0 && let Some(v) = d.kopya_secili.get_mut(gi) {
                        v[fi] = !v[fi];
                    }
                    if y.double_clicked() {
                        klasorde_goster(p);
                    }
                }
            });
            ui.add_space(6.0);
        }
    });
    ui.add_space(8.0);
    let mut secilen: Vec<(PathBuf, u64)> = Vec::new();
    for (gi, g) in d.kopyalar.iter().enumerate() {
        for (fi, p) in g.dosyalar.iter().enumerate() {
            if fi > 0 && d.kopya_secili.get(gi).and_then(|v| v.get(fi)).copied().unwrap_or(false) {
                secilen.push((p.clone(), g.boyut));
            }
        }
    }
    let boyut: u64 = secilen.iter().map(|x| x.1).sum();
    if alt_eylem_cubugu(ui, t!("{} duplicates selected", "{} kopya seçili", secilen.len()), boyut, !secilen.is_empty() && d.onay.is_none() && d.silme_isi.is_none()) {
        let mut plan = SilmePlani::default();
        for (yol, boyut) in &secilen {
            let ad = yol.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| yol.display().to_string());
            plan.ekle(SilmeKalemi { ad, yol: yol.clone(), boyut: *boyut, dosya: 1, icerik: false });
        }
        d.onay = Some(Onay {
            baslik: t!("{} duplicate files will be moved to the Recycle Bin", "{} kopya dosya Geri Dönüşüm Kutusu'na taşınacak", plan.kalemler.len()),
            plan,
            kaynak: SilmeKaynak::Kopya(secilen.iter().map(|x| x.0.clone()).collect()),
        });
    }
}

fn onay_penceresi(ui: &Ui, d: &mut DiskDurumu) {
    let Some(onay) = &d.onay else { return };
    let mut vazgec = false;
    let mut uygula = false;
    let modal = egui::Modal::new(egui::Id::unique("disk_onay")).frame(egui::Frame::new().fill(PANEL).corner_radius(16).inner_margin(22).stroke(Stroke::new(1.0, CIZGI))).show(ui.ctx(), |ui| {
        ui.set_width(520.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(s::SUPUR).font(tema::simge_font(18.0)).color(HATA));
            ui.label(RichText::new(&onay.baslik).font(tema::kalin(15.5)).color(YAZI));
        });
        ui.add_space(6.0);
        ui.label(RichText::new(t!("Total {}, {} files. Nothing is permanently deleted: you can restore them from the Recycle Bin.", "Toplam {}, {} dosya. Kalıcı silinmez: Geri Dönüşüm Kutusu'ndan geri alabilirsin.", tarama::boyut_yazi(onay.plan.boyut), onay.plan.dosya)).font(tema::font(12.5)).color(SONUK));
        ui.add_space(12.0);
        egui::Frame::new().fill(ZEMIN).corner_radius(10).inner_margin(10).show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                for k in &onay.plan.kalemler {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tarama::boyut_yazi(k.boyut)).font(tema::kalin(12.0)).color(CAM));
                        ui.label(RichText::new(kisalt(&k.yol.display().to_string(), 64)).font(tema::font(12.0)).color(YAZI));
                    });
                }
            });
        });
        ui.add_space(16.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new(RichText::new(t!("Move to Recycle Bin", "Geri Dönüşüm'e taşı")).font(tema::kalin(13.0)).color(Color32::WHITE)).fill(HATA).min_size(vec2(170.0, 34.0)).corner_radius(9)).clicked() {
                uygula = true;
            }
            if ui.add(egui::Button::new(t!("Cancel", "Vazgeç")).min_size(vec2(90.0, 34.0)).corner_radius(9)).clicked() {
                vazgec = true;
            }
        });
    });
    if modal.should_close() {
        vazgec = true;
    }
    if vazgec {
        d.onay = None;
    } else if uygula && let Some(onay) = d.onay.take() {
        let sonuc: Arc<Mutex<Option<SilmeSonucu>>> = Arc::new(Mutex::new(None));
        let plan = onay.plan.clone();
        let sonuc2 = sonuc.clone();
        d.mesaj = Some(t!("Moving to the Recycle Bin…", "Geri Dönüşüm Kutusu'na taşınıyor…").into());
        d.silme_hatalari.clear();
        d.silme_isi = Some(IsSilme { sonuc, kaynak: onay.kaynak });
        std::thread::spawn(move || {
            let s = sil::uygula_plan(&plan);
            if let Ok(mut g) = sonuc2.lock() {
                *g = Some(s);
            }
        });
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn durum_baslangic_ve_kisaltma() {
        let d = DiskDurumu::yeni();
        assert_eq!(d.sekme, Sekme::Tarama);
        assert!(d.tarama.is_none());
        assert!(!d.calisiyor_mu());
        assert_eq!(kisalt("abc", 5), "abc");
        assert_eq!(kisalt("abcdefgh", 5), "abcd…");
        assert_eq!(anahtar(Path::new("a/b")), anahtar(Path::new("a\\b")));
    }
}
