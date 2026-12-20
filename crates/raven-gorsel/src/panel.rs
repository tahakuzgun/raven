//! Görsel araçları ekranı. Solda işlem kartları (Sıkıştır, Dönüştür, Anahtarla, Sayfa kes) ve seçilen işlemin
//! ayarları, altta Başlat. Ortada büyük küçük-resim ızgarası: önce girdiler, iş bitince sonuçlar (boyut farkı,
//! kesik figür uyarısı). Dosyalar sürükle-bırak ya da "Ekle" ile gelir.
//!
//! Panel görünmezken hiçbir şey çizmez. Küçük resimler yalnız görünen kutular için arka planda üretilir;
//! işler arka plan iş parçacığında (rayon ile çok çekirdek) döner, ilerleme gelince pencere uyandırılır.

use raven_dil::{t, tf};
use crate::donustur::DonusturAyar;
use crate::isler::{self, IsAyar, IsKolu, IsSonuc, IslemTuru};
use crate::kes::KesAyar;
use crate::resim::Bicim;
use crate::sikistir::SikistirmaAyar;
use crate::tema::{self, CAM, CIZGI, HATA, KART, KART2, MOR, PANEL, SONUK, UYARI, YAZI, ZEMIN};
use egui::{Align2, Color32, CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

const KUCUK_EN: u32 = 220;
const SOL_EN: f32 = 300.0;
const KUTU: f32 = 168.0;

/// Segoe simgeleri.
mod s {
    pub const SIKISTIR: &str = "\u{E73F}";
    pub const DONUSTUR: &str = "\u{E8AB}";
    pub const ANAHTAR: &str = "\u{E7E6}";
    pub const KES: &str = "\u{E8C6}";
    pub const RESIM: &str = "\u{E91B}";
    pub const KLASOR: &str = "\u{E838}";
    pub const OYNAT: &str = "\u{E768}";
    pub const DUR: &str = "\u{E71A}";
    pub const KAPAT: &str = "\u{E711}";
    pub const UYARI: &str = "\u{E7BA}";
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Gorunum {
    Girdiler,
    Sonuclar,
}

pub struct GorselDurumu {
    pub islem: IslemTuru,
    pub seviye: u8,
    pub metadata_temizle: bool,
    pub bicim: Bicim,
    pub kalite: u8,
    pub boyut: String,
    pub yuzde: String,
    pub kirp: bool,
    pub anahtar_onek: String,
    pub kes_onek: String,
    pub kes_sablon: String,
    pub kes_boy: u32,
    pub cikti: String,
    pub dosyalar: Vec<PathBuf>,
    pub mesaj: Option<String>,
    pub sonuclar: Vec<IsSonuc>,
    pub hata: Option<String>,
    pub calisiyor: bool,
    pub biten: usize,
    pub toplam: usize,
    is: Option<IsKolu>,
    kucukler: KucukResimler,
    gorunum: Gorunum,
    onizleme: Option<crate::onizleme::Onizleme>,
    onizle_iste: Option<PathBuf>,
    bolme: f32,
    yakin: f32,
    kaydir: egui::Vec2,
    anahtar_zamani: f64,
    boyutlar: HashMap<PathBuf, Option<u64>>,
}

impl GorselDurumu {
    /// Sekmeden çıkınca durum silinebilir mi: işlenen resim yoksa.
    pub fn bosaltilabilir(&self) -> bool {
        !self.calisiyor && self.is.is_none()
    }

    pub fn yeni() -> Self {
        let cikti = std::env::var("USERPROFILE").map(|p| PathBuf::from(p).join("Pictures").join("Raven")).unwrap_or_else(|_| PathBuf::from("gorsel_cikti"));
        Self {
            islem: IslemTuru::Sikistir,
            seviye: 2,
            metadata_temizle: true,
            bicim: Bicim::Webp,
            kalite: 90,
            boyut: String::new(),
            yuzde: String::new(),
            kirp: true,
            anahtar_onek: String::new(),
            kes_onek: String::new(),
            kes_sablon: "{onek}{no}".into(),
            kes_boy: 900,
            cikti: cikti.display().to_string(),
            dosyalar: Vec::new(),
            mesaj: None,
            sonuclar: Vec::new(),
            hata: None,
            calisiyor: false,
            biten: 0,
            toplam: 0,
            is: None,
            kucukler: KucukResimler::yeni(),
            gorunum: Gorunum::Girdiler,
            boyutlar: HashMap::new(),
            onizleme: None,
            onizle_iste: None,
            bolme: 0.5,
            yakin: 1.0,
            kaydir: egui::Vec2::ZERO,
            anahtar_zamani: 0.0,
        }
    }

    /// Panel ayarlarından arka plan işinin ayarını üretir.
    pub fn ayar_olustur(&self) -> anyhow::Result<IsAyar> {
        let cikti = self.cikti.trim();
        if cikti.is_empty() {
            anyhow::bail!(t!("output folder cannot be empty", "çıktı klasörü boş olamaz"));
        }
        if !(1..=100).contains(&self.kalite) {
            anyhow::bail!(t!("quality must be 1..100: {}", "kalite 1..100 olmalı: {}", self.kalite));
        }
        let boyut = match self.boyut.trim() {
            "" => None,
            s => {
                let v: u32 = s.parse().map_err(|_| anyhow::anyhow!(tf!("size is not a number: {s}", "boyut sayı değil: {s}")))?;
                if v == 0 {
                    anyhow::bail!(t!("size cannot be 0", "boyut 0 olamaz"));
                }
                Some(v)
            }
        };
        let yuzde = match self.yuzde.trim() {
            "" => None,
            s => {
                let v: f32 = s.parse().map_err(|_| anyhow::anyhow!(tf!("percentage is not a number: {s}", "yüzde sayı değil: {s}")))?;
                if !(v > 0.0) {
                    anyhow::bail!(t!("percentage must be greater than zero", "yüzde sıfırdan büyük olmalı"));
                }
                Some(v)
            }
        };
        Ok(IsAyar {
            tur: self.islem,
            dosyalar: self.dosyalar.clone(),
            cikti_klasor: PathBuf::from(cikti),
            sikistirma: SikistirmaAyar { seviye: self.seviye.min(6), metadata_temizle: self.metadata_temizle },
            donustur: DonusturAyar { bicim: self.bicim, kalite: self.kalite, boyut, yuzde },
            anahtar_kirp: self.kirp,
            anahtar_onek: self.anahtar_onek.clone(),
            kes: KesAyar {
                onek: self.kes_onek.clone(),
                sablon: if self.kes_sablon.trim().is_empty() { "{onek}{no}".into() } else { self.kes_sablon.clone() },
                boy: self.kes_boy.max(1),
                bosluk: None,
            },
        })
    }

    fn baslat(&mut self, ctx: &egui::Context) {
        if self.calisiyor {
            return;
        }
        self.hata = None;
        self.mesaj = None;
        let ayar = match self.ayar_olustur() {
            Ok(a) => a,
            Err(e) => {
                self.hata = Some(format!("{e:#}"));
                return;
            }
        };
        self.sonuclar.clear();
        self.biten = 0;
        self.toplam = 0;
        let kol = isler::basla(ayar);
        kol.ctx_koy(ctx.clone());
        self.is = Some(kol);
        self.calisiyor = true;
        self.gorunum = Gorunum::Sonuclar;
    }

    /// Dosya ve klasörleri ekler; klasörlerin içindeki resimler tek tek eklenir.
    pub fn dosya_ekle(&mut self, yollar: Vec<PathBuf>) -> usize {
        let mut eklenen = 0;
        for p in yollar {
            let icerik = if p.is_dir() { crate::resim::yollari_topla(&[p.display().to_string()]).unwrap_or_default() } else { vec![p] };
            for y in icerik {
                if crate::resim::resim_mi(&y) && !self.dosyalar.contains(&y) {
                    self.dosyalar.push(y);
                    eklenen += 1;
                }
            }
        }
        if eklenen > 0 {
            self.gorunum = Gorunum::Girdiler;
            self.hata = None;
            self.mesaj = Some(format!("{eklenen} resim eklendi"));
        }
        eklenen
    }

    /// Deneme için: işlemi seçip ilk resmin önizlemesini açar.
    pub fn deneme_onizle(&mut self, islem: &str, kalite: u8) {
        self.islem = match islem {
            "donustur" => IslemTuru::Donustur,
            "anahtarla" => IslemTuru::Anahtarla,
            "kes" => IslemTuru::Kes,
            _ => IslemTuru::Sikistir,
        };
        self.kalite = kalite;
        self.onizle_iste = self.dosyalar.first().cloned();
    }

    /// Deneme için: işlemi seçip hemen başlatır.
    pub fn deneme_baslat(&mut self, islem: &str, ctx: &egui::Context) {
        self.islem = match islem {
            "donustur" => IslemTuru::Donustur,
            "anahtarla" => IslemTuru::Anahtarla,
            "kes" => IslemTuru::Kes,
            _ => IslemTuru::Sikistir,
        };
        self.baslat(ctx);
    }

    fn boyut_al(&mut self, yol: &Path) -> Option<u64> {
        *self.boyutlar.entry(yol.to_path_buf()).or_insert_with(|| std::fs::metadata(yol).ok().map(|m| m.len()))
    }
}

/// Dosya yöneticisinde klasör açar.
pub fn klasor_ac(yol: &Path) {
    if std::fs::create_dir_all(yol).is_err() {
        return;
    }
    let _ = std::process::Command::new("explorer").arg(yol).spawn();
}

fn klasorde_goster(dosya: &Path) {
    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", dosya.display())).spawn();
}

fn boyut_yazi(b: u64) -> String {
    let b = b as f64;
    if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / 1024.0 / 1024.0)
    } else if b >= 1024.0 {
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{b:.0} B")
    }
}

fn islem_bilgi(t: IslemTuru) -> (&'static str, &'static str, &'static str) {
    match t {
        IslemTuru::Sikistir => (s::SIKISTIR, t!("Compress", "Sıkıştır"), t!("Shrink without quality loss", "Kalite kaybı olmadan küçült")),
        IslemTuru::Donustur => (s::DONUSTUR, t!("Convert", "Dönüştür"), t!("WEBP, JPG, PNG and resizing", "WEBP, JPG, PNG ve boyutlandırma")),
        IslemTuru::Anahtarla => (s::ANAHTAR, t!("Key out", "Anahtarla"), t!("Remove the magenta or green background", "Magenta ya da yeşil zemini sil")),
        IslemTuru::Kes => (s::KES, t!("Cut page", "Sayfa kes"), t!("Split figures from the drawing page", "Çizim sayfasından figürleri ayır")),
    }
}

// ------------------------------------------------------------------ ekran

/// Görsel araçları ekranı. Görünmezse hemen döner.
pub fn panel(ui: &mut Ui, d: &mut GorselDurumu) {
    if !ui.is_visible() {
        return;
    }
    let ctx = ui.ctx().clone();
    let birakilan: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
    if !birakilan.is_empty() {
        ctx.input_mut(|i| i.raw.dropped_files.clear());
        d.dosya_ekle(birakilan);
    }
    if let Some(kol) = &d.is {
        kol.ctx_koy(ctx.clone());
        let an = kol.anlik();
        d.sonuclar = an.sonuclar;
        d.biten = an.biten;
        d.toplam = an.toplam;
        d.hata = an.hata;
        if !an.calisiyor {
            d.is = None;
            d.calisiyor = false;
            if d.hata.is_none() {
                d.mesaj = Some(t!("Done: {} results", "Bitti: {} sonuç", d.sonuclar.len()));
            }
        }
    }
    d.kucukler.topla(&ctx);
    onizleme_guncelle(d, &ctx);

    egui::Panel::left("gorsel_sol").exact_size(SOL_EN).resizable(false).frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(16, 18))).show_inside(ui, |ui| {
        sol_panel(ui, d, &ctx);
    });
    egui::CentralPanel::default().frame(egui::Frame::new().fill(ZEMIN).inner_margin(egui::Margin::symmetric(22, 18))).show_inside(ui, |ui| {
        orta(ui, d, &ctx);
    });
}

fn sol_panel(ui: &mut Ui, d: &mut GorselDurumu, ctx: &egui::Context) {
    let alan = ui.max_rect();
    ui.painter().vline(alan.right() + 15.5, (alan.top() - 18.0)..=(alan.bottom() + 18.0), Stroke::new(1.0, CIZGI));
    ui.label(RichText::new(t!("Action", "İşlem")).font(tema::kalin(13.0)).color(SONUK));
    ui.add_space(8.0);
    for t in IslemTuru::hepsi() {
        let (simge, ad, alt) = islem_bilgi(t);
        let (r, y) = ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::click());
        let secili = d.islem == t;
        let h = ctx.animate_bool_with_time(y.id, y.hovered(), 0.08);
        let sa = ctx.animate_bool_with_time(y.id.with("s"), secili, 0.15);
        let p = ui.painter();
        p.rect_filled(r, CornerRadius::same(10), tema::karis(tema::karis(PANEL, KART, h), Color32::from_rgb(34, 30, 64), sa));
        if sa > 0.01 {
            p.rect_stroke(r, CornerRadius::same(10), Stroke::new(1.0, MOR.gamma_multiply(sa)), StrokeKind::Inside);
        }
        let daire = pos2(r.left() + 26.0, r.center().y);
        p.circle_filled(daire, 16.0, tema::karis(KART2, MOR, sa * 0.85));
        p.text(daire, Align2::CENTER_CENTER, simge, tema::simge_font(14.0), tema::karis(SONUK, Color32::WHITE, sa));
        p.text(pos2(r.left() + 52.0, r.center().y - 9.0), Align2::LEFT_CENTER, ad, tema::kalin(13.5), YAZI);
        p.text(pos2(r.left() + 52.0, r.center().y + 10.0), Align2::LEFT_CENTER, alt, tema::font(11.5), SONUK);
        if y.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !d.calisiyor {
            d.islem = t;
        }
        ui.add_space(6.0);
    }
    ui.add_space(12.0);
    ui.label(RichText::new(t!("Settings", "Ayarlar")).font(tema::kalin(13.0)).color(SONUK));
    ui.add_space(8.0);
    ayarlar(ui, d);

    // Alt: çıktı klasörü, ilerleme, Başlat.
    // Alt bölüm sabit genişlikte: panelin iç genişliği (kenar boşlukları hariç).
    let kalan = ui.available_rect_before_wrap();
    let en_sabit = SOL_EN - 32.0;
    let alt_boy = 150.0;
    let alt = Rect::from_min_size(pos2(kalan.left(), (kalan.bottom() - alt_boy).max(kalan.top())), vec2(en_sabit, alt_boy));
    ui.new_child(egui::UiBuilder::new().max_rect(alt)).scope(|ui| {
        ui.set_max_width(en_sabit);
        ui.label(RichText::new(t!("Output folder", "Çıktı klasörü")).font(tema::font(11.5)).color(SONUK));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.add_sized(vec2(en_sabit - 68.0, 26.0), egui::TextEdit::singleline(&mut d.cikti));
            if ui.add_sized(vec2(28.0, 26.0), egui::Button::new("…")).on_hover_text(t!("Choose folder", "Klasör seç")).clicked()
                && let Some(k) = rfd::FileDialog::new().set_directory(d.cikti.trim()).pick_folder()
            {
                d.cikti = k.display().to_string();
            }
            if ui.add_sized(vec2(28.0, 26.0), egui::Button::new(RichText::new(s::KLASOR).font(tema::simge_font(12.0)))).on_hover_text(t!("Open folder", "Klasörü aç")).clicked() {
                klasor_ac(Path::new(d.cikti.trim()));
            }
        });
        ui.add_space(10.0);
        let (r, y) = ui.allocate_exact_size(vec2(en_sabit, 44.0), if d.dosyalar.is_empty() && !d.calisiyor { Sense::hover() } else { Sense::click() });
        let etkin = d.calisiyor || !d.dosyalar.is_empty();
        let h = ctx.animate_bool_with_time(y.id, etkin && y.hovered(), 0.08);
        let p = ui.painter();
        if d.calisiyor {
            let oran = if d.toplam > 0 { d.biten.min(d.toplam) as f32 / d.toplam as f32 } else { 0.0 };
            p.rect_filled(r, CornerRadius::same(10), KART2);
            p.rect_filled(Rect::from_min_size(r.min, vec2(r.width() * oran, r.height())), CornerRadius::same(10), MOR.gamma_multiply(0.55));
            p.text(pos2(r.left() + 18.0, r.center().y), Align2::LEFT_CENTER, format!("{} / {}", d.biten.min(d.toplam), d.toplam), tema::kalin(13.5), YAZI);
            p.text(pos2(r.right() - 18.0, r.center().y), Align2::RIGHT_CENTER, format!("{}  Durdur", s::DUR), tema::kalin(13.0), YAZI);
            if y.clicked()
                && let Some(k) = &d.is
            {
                k.iptal();
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        } else {
            let renk = if etkin { tema::karis(MOR, Color32::from_rgb(166, 148, 255), h) } else { KART };
            p.rect_filled(r, CornerRadius::same(10), renk);
            let yazi = if d.dosyalar.is_empty() { t!("Add images first", "Önce resim ekle").to_string() } else { t!("Process {} images", "{} resmi işle", d.dosyalar.len()) };
            let yc = if etkin { Color32::WHITE } else { SONUK };
            p.text(pos2(r.center().x - 8.0, r.center().y), Align2::RIGHT_CENTER, s::OYNAT, tema::simge_font(13.0), yc);
            p.text(pos2(r.center().x + 2.0, r.center().y), Align2::LEFT_CENTER, yazi, tema::kalin(14.0), yc);
            if y.clicked() {
                d.baslat(ctx);
            }
        }
        ui.add_space(8.0);
        if let Some(h) = &d.hata {
            ui.label(RichText::new(h).font(tema::font(12.0)).color(if h.contains("iptal") { UYARI } else { HATA }));
        } else if let Some(m) = &d.mesaj {
            ui.label(RichText::new(m).font(tema::font(12.0)).color(CAM));
        }
    });
}

/// Açık önizlemeyi yürütür: ayar değişince (0,35 sn bekleyip) yeniden hesaplar, biteni dokuya çevirir.
fn onizleme_guncelle(d: &mut GorselDurumu, ctx: &egui::Context) {
    use crate::onizleme::{self, Durum, Onizleme};
    if let Some(yol) = d.onizle_iste.take() {
        d.onizleme = Some(Onizleme { yol, anahtar: String::new(), durum: Durum::Hata(String::new()) });
        d.yakin = 1.0;
        d.kaydir = egui::Vec2::ZERO;
        d.anahtar_zamani = 0.0;
    }
    let Some(o) = &mut d.onizleme else { return };
    let ayar = match d_ayar(d) {
        Ok(a) => a,
        Err(e) => {
            if let Some(o) = &mut d.onizleme {
                o.durum = Durum::Hata(e);
                o.anahtar.clear();
            }
            return;
        }
    };
    let Some(o) = &mut d.onizleme else { return };
    let _ = &o;
    let anahtar = format!("{:?}|{:?}|{:?}|{:?}|{}|{}|{:?}", o.yol, ayar.tur, ayar.sikistirma, ayar.donustur, ayar.anahtar_kirp, ayar.kes.boy, ayar.kes.sablon);
    let simdi = ctx.input(|i| i.time);
    if anahtar != o.anahtar {
        if d.anahtar_zamani == 0.0 {
            d.anahtar_zamani = simdi;
        }
        let ilk = o.anahtar.is_empty() && matches!(o.durum, Durum::Hata(ref m) if m.is_empty());
        if ilk || simdi - d.anahtar_zamani > 0.35 {
            o.anahtar = anahtar;
            o.durum = Durum::Bekliyor(onizleme::baslat(o.yol.clone(), ayar, ctx.clone()));
            d.anahtar_zamani = 0.0;
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
    }
    let Some(o) = &mut d.onizleme else { return };
    if let Durum::Bekliyor(al) = &o.durum
        && let Ok(s) = al.try_recv()
    {
        o.durum = match s {
            Ok(sonuc) => {
                let once = ctx.load_texture("oniz_once", sonuc.once.clone(), egui::TextureOptions { magnification: egui::TextureFilter::Nearest, ..egui::TextureOptions::LINEAR });
                let sonra = ctx.load_texture("oniz_sonra", sonuc.sonra.clone(), egui::TextureOptions { magnification: egui::TextureFilter::Nearest, ..egui::TextureOptions::LINEAR });
                Durum::Hazir { sonuc, once, sonra }
            }
            Err(e) => Durum::Hata(e),
        };
    }
}

fn d_ayar(d: &GorselDurumu) -> Result<IsAyar, String> {
    d.ayar_olustur().map_err(|e| format!("{e:#}"))
}

fn ayarlar(ui: &mut Ui, d: &mut GorselDurumu) {
    let etiket = |ui: &mut Ui, m: &str| {
        ui.label(RichText::new(m).font(tema::font(12.0)).color(SONUK));
    };
    ui.spacing_mut().slider_width = 150.0;
    match d.islem {
        IslemTuru::Sikistir => {
            etiket(ui, t!("Compression strength", "Sıkıştırma gücü"));
            ui.add(egui::Slider::new(&mut d.seviye, 0..=6).show_value(true));
            ui.label(
                RichText::new(t!("Losslessly shrinks PNG: pixels stay identical, only the file gets lighter. Higher strength shrinks it more but takes longer: 2 is a good balance, 6 is the smallest but slow. Leaves JPG and WEBP alone, use Convert for those.", "PNG'yi kayıpsız küçültür: resim piksel piksel aynı kalır, yalnız dosya hafifler. Güç arttıkça biraz daha küçülür ama uzun sürer: 2 iyi denge, 6 en küçük ama yavaş. JPG ve WEBP'ye dokunmaz, onlar için Dönüştür'ü kullan."))
                    .font(tema::font(11.0))
                    .color(SONUK),
            );
            ui.add_space(6.0);
            ui.checkbox(&mut d.metadata_temizle, t!("Remove camera and location data", "Kamera ve konum bilgisini sil"));
        }
        IslemTuru::Donustur => {
            etiket(ui, t!("Format", "Biçim"));
            ui.horizontal(|ui| {
                for b in [Bicim::Webp, Bicim::Jpg, Bicim::Png] {
                    ui.selectable_value(&mut d.bicim, b, b.ad());
                }
            });
            if d.bicim != Bicim::Png {
                ui.add_space(4.0);
                etiket(ui, t!("Quality", "Kalite"));
                ui.add(egui::Slider::new(&mut d.kalite, 1..=100));
                let (yorum, renk) = match d.kalite {
                    90..=100 => (t!("Not noticeable to the eye, the file still gets smaller.", "Göze fark edilmez, dosya yine de küçülür."), CAM),
                    75..=89 => (t!("Small difference up close, the file gets much smaller.", "Yakından bakınca az fark, dosya epey küçülür."), CAM),
                    50..=74 => (t!("Visible damage starts.", "Fark edilir bozulma başlar."), UYARI),
                    _ => (t!("Clear damage, only if you need a very small file.", "Belirgin bozulma, yalnız çok küçük dosya gerekiyorsa."), HATA),
                };
                ui.label(RichText::new(yorum).font(tema::font(11.0)).color(renk));
            }
            ui.add_space(4.0);
            etiket(ui, t!("Resize (leave empty to keep the same size)", "Boyutlandır (boş bırakırsan aynı kalır)"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut d.boyut).hint_text(t!("long edge px", "uzun kenar px")).desired_width(110.0));
                ui.label(RichText::new("ya da").color(SONUK));
                ui.add(egui::TextEdit::singleline(&mut d.yuzde).hint_text("%").desired_width(50.0));
            });
        }
        IslemTuru::Anahtarla => {
            ui.label(RichText::new(t!("The background color is found from the edges and made transparent.", "Zemin rengi kenarlardan bulunur ve saydam yapılır.")).font(tema::font(11.5)).color(SONUK));
            ui.add_space(4.0);
            ui.checkbox(&mut d.kirp, t!("Trim empty space", "Boşlukları kırp"));
            ui.add_space(4.0);
            etiket(ui, t!("Name prefix", "Ad öneki"));
            ui.add(egui::TextEdit::singleline(&mut d.anahtar_onek).hint_text(t!("optional", "isteğe bağlı")).desired_width(200.0));
        }
        IslemTuru::Kes => {
            etiket(ui, t!("Name prefix", "Ad öneki"));
            ui.add(egui::TextEdit::singleline(&mut d.kes_onek).hint_text("s_lukaku_").desired_width(200.0));
            ui.add_space(4.0);
            etiket(ui, t!("Name template", "Ad şablonu"));
            ui.add(egui::TextEdit::singleline(&mut d.kes_sablon).hint_text("{onek}{no}").desired_width(200.0));
            ui.add_space(4.0);
            etiket(ui, t!("Largest figure size", "En büyük figür boyu"));
            ui.add(egui::DragValue::new(&mut d.kes_boy).range(1..=4000).suffix(" px"));
            ui.add_space(4.0);
            ui.label(RichText::new(t!("Figures on the same page are cut at the same scale. A figure touching the edge is marked CUT OFF.", "Aynı sayfadaki figürler aynı ölçekte kesilir. Kenara değen figür KESİK diye işaretlenir.")).font(tema::font(11.0)).color(SONUK));
        }
    }
    ui.add_space(10.0);
    ui.label(RichText::new(t!("Click an image in the middle: the action is applied to it, before and after appear side by side, and the real size difference and quality loss are measured.", "Ortadaki bir resme tıkla: işlem o resme uygulanır, önce ve sonra yan yana gelir, gerçek boyut farkı ve kalite kaybı ölçülür.")).font(tema::font(11.0)).color(MOR));
}

fn orta(ui: &mut Ui, d: &mut GorselDurumu, ctx: &egui::Context) {
    // Başlık satırı.
    ui.horizontal(|ui| {
        let sonuc_var = !d.sonuclar.is_empty() || d.calisiyor;
        for (g, ad) in [(Gorunum::Girdiler, t!("Inputs  {}", "Girdiler  {}", d.dosyalar.len())), (Gorunum::Sonuclar, t!("Results  {}", "Sonuçlar  {}", d.sonuclar.len()))] {
            if g == Gorunum::Sonuclar && !sonuc_var {
                continue;
            }
            let secili = d.gorunum == g;
            let yazi = RichText::new(ad).font(tema::kalin(14.0)).color(if secili { YAZI } else { SONUK });
            let y = ui.add(egui::Button::new(yazi).frame(false));
            if secili {
                let r = y.rect;
                ui.painter().hline(r.x_range(), r.bottom() + 3.0, Stroke::new(2.0, MOR));
            }
            if y.clicked() {
                d.gorunum = g;
            }
            ui.add_space(10.0);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !d.dosyalar.is_empty() && !d.calisiyor && ui.add(egui::Button::new(RichText::new(t!("Clear", "Temizle")).color(SONUK)).frame(false)).clicked() {
                d.dosyalar.clear();
                d.sonuclar.clear();
                d.boyutlar.clear();
                d.mesaj = None;
                d.hata = None;
                d.gorunum = Gorunum::Girdiler;
            }
            if ui.button(RichText::new(t!("Add folder", "Klasör ekle")).font(tema::font(12.5))).clicked()
                && let Some(k) = rfd::FileDialog::new().pick_folder()
            {
                d.dosya_ekle(vec![k]);
            }
            if ui.button(RichText::new(t!("Add image", "Resim ekle")).font(tema::font(12.5))).clicked()
                && let Some(y) = rfd::FileDialog::new().add_filter(t!("Image", "Resim"), &["png", "jpg", "jpeg", "webp"]).pick_files()
            {
                d.dosya_ekle(y);
            }
        });
    });
    ui.add_space(14.0);

    let surukleniyor = ctx.input(|i| !i.raw.hovered_files.is_empty());
    if d.dosyalar.is_empty() {
        let r = ui.available_rect_before_wrap();
        let kutu = Rect::from_center_size(r.center() - vec2(0.0, 30.0), vec2(r.width().min(560.0), 260.0));
        let p = ui.painter();
        p.rect_filled(kutu, CornerRadius::same(18), PANEL);
        p.rect_stroke(kutu.shrink(10.0), CornerRadius::same(14), Stroke::new(1.5, if surukleniyor { MOR } else { CIZGI }), StrokeKind::Inside);
        p.circle_filled(pos2(kutu.center().x, kutu.top() + 84.0), 32.0, tema::karis(KART2, MOR, 0.25));
        p.text(pos2(kutu.center().x, kutu.top() + 84.0), Align2::CENTER_CENTER, s::RESIM, tema::simge_font(26.0), MOR);
        p.text(pos2(kutu.center().x, kutu.top() + 146.0), Align2::CENTER_CENTER, t!("Drop images or a folder here", "Resimleri ya da klasörü buraya bırak"), tema::kalin(16.0), YAZI);
        p.text(pos2(kutu.center().x, kutu.top() + 172.0), Align2::CENTER_CENTER, t!("PNG, JPG, WEBP. Files inside the folder are added one by one.", "PNG, JPG, WEBP. Klasörün içindekiler tek tek eklenir."), tema::font(12.0), SONUK);
        return;
    }

    if d.onizleme.is_some() {
        onizleme_ekrani(ui, d);
        return;
    }
    let gosterilecek: Vec<(PathBuf, Option<IsSonuc>)> = match d.gorunum {
        Gorunum::Girdiler => d.dosyalar.iter().map(|p| (p.clone(), None)).collect(),
        Gorunum::Sonuclar => d.sonuclar.iter().map(|s| (s.cikti.clone().unwrap_or_else(|| s.kaynak.clone()), Some(s.clone()))).collect(),
    };
    if d.gorunum == Gorunum::Sonuclar {
        let kesik = d.sonuclar.iter().filter(|s| s.kesik).count();
        let hatali = d.sonuclar.iter().filter(|s| s.hata.is_some()).count();
        if kesik + hatali > 0 {
            ui.horizontal(|ui| {
                ui.label(RichText::new(s::UYARI).font(tema::simge_font(13.0)).color(HATA));
                let mut m = Vec::new();
                if kesik > 0 {
                    m.push(tf!("{kesik} figures touch the edge (CUT OFF)", "{kesik} figür kenara değiyor (KESİK)"));
                }
                if hatali > 0 {
                    m.push(format!("{hatali} dosyada hata"));
                }
                ui.label(RichText::new(m.join(", ")).font(tema::font(12.5)).color(HATA));
            });
            ui.add_space(8.0);
        }
    }
    let en = ui.available_width();
    let ara = 12.0;
    let sutun = (((en + ara) / (KUTU + ara)).floor() as usize).max(1);
    let kutu_en = (en - ara * (sutun as f32 - 1.0)) / sutun as f32;
    let kutu_boy = kutu_en * 0.75 + 46.0;
    let satir = gosterilecek.len().div_ceil(sutun);
    let mut kaldir = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, kutu_boy + ara, satir, |ui, aralik| {
        for sira in aralik {
            let (r, _) = ui.allocate_exact_size(vec2(en, kutu_boy + ara), Sense::hover());
            for k in 0..sutun {
                let i = sira * sutun + k;
                let Some((yol, sonuc)) = gosterilecek.get(i) else { break };
                let kutu = Rect::from_min_size(pos2(r.left() + k as f32 * (kutu_en + ara), r.top()), vec2(kutu_en, kutu_boy));
                if resim_kutusu(ui, d, kutu, yol, sonuc.as_ref(), i) {
                    kaldir = Some(i);
                }
            }
        }
    });
    if let Some(i) = kaldir
        && d.gorunum == Gorunum::Girdiler
        && !d.calisiyor
        && i < d.dosyalar.len()
    {
        d.dosyalar.remove(i);
    }
}

/// Tek resim kutusu. Girdiyi kaldırmak istenirse `true` döner.
fn resim_kutusu(ui: &mut Ui, d: &mut GorselDurumu, r: Rect, yol: &Path, sonuc: Option<&IsSonuc>, i: usize) -> bool {
    d.kucukler.iste(yol.to_path_buf(), ui.ctx().clone());
    let y = ui.interact(r, ui.scope_id().with(("kutu", i, d.gorunum == Gorunum::Sonuclar)), Sense::click());
    let h = ui.ctx().animate_bool_with_time(y.id, y.hovered(), 0.1);
    let kotu = sonuc.is_some_and(|s| s.kesik || s.hata.is_some());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(12), tema::karis(PANEL, KART, h));
    if kotu {
        p.rect_stroke(r, CornerRadius::same(12), Stroke::new(1.5, HATA), StrokeKind::Inside);
    }
    let resim_r = Rect::from_min_max(r.min + vec2(8.0, 8.0), pos2(r.right() - 8.0, r.bottom() - 46.0));
    // Saydamlık için damalı zemin.
    let kare = 10.0;
    p.rect_filled(resim_r, CornerRadius::same(8), Color32::from_rgb(28, 30, 42));
    let pc = p.with_clip_rect(resim_r);
    let mut yy = resim_r.top();
    let mut satir = 0;
    while yy < resim_r.bottom() {
        let mut xx = resim_r.left() + if satir % 2 == 0 { 0.0 } else { kare };
        while xx < resim_r.right() {
            pc.rect_filled(Rect::from_min_size(pos2(xx, yy), vec2(kare, kare)), CornerRadius::ZERO, Color32::from_rgb(36, 39, 54));
            xx += kare * 2.0;
        }
        yy += kare;
        satir += 1;
    }
    if let Some(doku) = d.kucukler.al(yol) {
        let boy = doku.size_vec2();
        let olcek = (resim_r.width() / boy.x).min(resim_r.height() / boy.y);
        let hedef = Rect::from_center_size(resim_r.center(), boy * olcek);
        p.image(doku.id(), hedef, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    } else {
        p.text(resim_r.center(), Align2::CENTER_CENTER, s::RESIM, tema::simge_font(20.0), SONUK.gamma_multiply(0.5));
    }
    let ad = yol.file_name().and_then(|s| s.to_str()).unwrap_or("?").to_string();
    let ad_g = p.layout_no_wrap(ad, tema::kalin(12.0), if kotu { HATA } else { YAZI });
    p.with_clip_rect(Rect::from_min_max(pos2(r.left() + 10.0, r.top()), pos2(r.right() - 10.0, r.bottom()))).galley(pos2(r.left() + 10.0, r.bottom() - 40.0), ad_g, YAZI);
    let alt = match sonuc {
        Some(s) if s.hata.is_some() => (s.hata.clone().unwrap_or_default(), HATA),
        Some(s) if s.kesik => (t!("CUT OFF  ·  {}", "KESİK  ·  {}", s.ozet), HATA),
        Some(s) => {
            let once = d.boyut_al(&s.kaynak);
            let sonra = s.cikti.as_ref().and_then(|c| d.boyut_al(c));
            match (once, sonra) {
                (Some(a), Some(b)) if a > 0 => {
                    let fark = (b as f64 / a as f64 - 1.0) * 100.0;
                    let ne = if fark <= 0.0 { t!("%{:.0} smaller", "%{:.0} küçüldü", -fark) } else { tf!("%{fark:.0} larger", "%{fark:.0} büyüdü") };
                    (format!("{} → {}  ·  {ne}", boyut_yazi(a), boyut_yazi(b)), if fark <= 0.0 { CAM } else { UYARI })
                }
                _ => (s.ozet.clone(), CAM),
            }
        }
        None => (d.boyut_al(yol).map(boyut_yazi).unwrap_or_default(), SONUK),
    };
    let alt_g = ui.painter().layout_no_wrap(alt.0, tema::font(11.0), alt.1);
    ui.painter().with_clip_rect(Rect::from_min_max(pos2(r.left() + 10.0, r.top()), pos2(r.right() - 10.0, r.bottom()))).galley(pos2(r.left() + 10.0, r.bottom() - 21.0), alt_g, alt.1);
    let mut kaldir = false;
    if y.hovered() {
        // Sağ üstte kaldır (girdi) ya da klasörde göster (sonuç).
        let k = Rect::from_min_size(pos2(r.right() - 34.0, r.top() + 14.0), vec2(22.0, 22.0));
        ui.painter().circle_filled(k.center(), 12.0, Color32::from_black_alpha(170));
        let simge = if sonuc.is_some() { s::KLASOR } else { s::KAPAT };
        ui.painter().text(k.center(), Align2::CENTER_CENTER, simge, tema::simge_font(10.0), YAZI);
        if let Some(pos) = ui.ctx().pointer_interact_pos()
            && k.expand(2.0).contains(pos)
            && y.clicked()
        {
            if sonuc.is_some() {
                klasorde_goster(yol);
            } else {
                kaldir = true;
            }
        }
    }
    if y.double_clicked() {
        let _ = std::process::Command::new("cmd").args(["/c", "start", ""]).arg(yol).spawn();
    } else if y.clicked() && !kaldir {
        // Tek tık: önizleme (sonuçta asıl resimle karşılaştır).
        d.onizle_iste = Some(sonuc.map(|s| s.kaynak.clone()).unwrap_or_else(|| yol.to_path_buf()));
    }
    let ipucu = if sonuc.is_some() { t!("Click: preview. Double-click: open", "Tık: önizleme. Çift tık: aç") } else { t!("Click: preview. Double-click: open. Top right: remove from list", "Tık: önizleme. Çift tık: aç. Sağ üst: listeden çıkar") };
    y.on_hover_text(format!("{}\n{ipucu}", yol.display()));
    kaldir
}

fn kisalt(s: &str, en: usize) -> String {
    let n = s.chars().count();
    if n <= en {
        return s.to_string();
    }
    let bas: String = s.chars().take(en.saturating_sub(1)).collect();
    format!("{bas}…")
}

/// Arka planda küçük resim üreten ve yalnız istenen (görünen) yolları önbelleğe alan havuz.
struct KucukResimler {
    istek: Sender<(u64, PathBuf, egui::Context)>,
    gelen: Receiver<(u64, PathBuf, Option<egui::ColorImage>)>,
    dokular: HashMap<PathBuf, Option<egui::TextureHandle>>,
    bekleyen: HashSet<PathBuf>,
    nesil: u64,
}

impl KucukResimler {
    fn yeni() -> Self {
        let (istek, rx) = channel::<(u64, PathBuf, egui::Context)>();
        let (tx, gelen) = channel::<(u64, PathBuf, Option<egui::ColorImage>)>();
        std::thread::spawn(move || {
            for (nesil, yol, ctx) in rx {
                let resim = kucuk_resim(&yol);
                if tx.send((nesil, yol, resim)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self { istek, gelen, dokular: HashMap::new(), bekleyen: HashSet::new(), nesil: 0 }
    }

    fn iste(&mut self, yol: PathBuf, ctx: egui::Context) {
        if self.dokular.contains_key(&yol) || self.bekleyen.contains(&yol) {
            return;
        }
        self.bekleyen.insert(yol.clone());
        let _ = self.istek.send((self.nesil, yol, ctx));
    }

    fn topla(&mut self, ctx: &egui::Context) {
        while let Ok((nesil, yol, resim)) = self.gelen.try_recv() {
            if nesil != self.nesil {
                continue;
            }
            self.bekleyen.remove(&yol);
            let doku = resim.map(|r| ctx.load_texture(format!("gorsel-kucuk-{}", yol.display()), r, egui::TextureOptions::LINEAR));
            self.dokular.insert(yol, doku);
        }
    }

    fn al(&self, yol: &Path) -> Option<&egui::TextureHandle> {
        self.dokular.get(yol).and_then(|d| d.as_ref())
    }

    fn temizle(&mut self) {
        self.nesil = self.nesil.wrapping_add(1);
        self.dokular.clear();
        self.bekleyen.clear();
    }
}

fn kucuk_resim(yol: &Path) -> Option<egui::ColorImage> {
    let img = image::open(yol).ok()?;
    let k = img.thumbnail(KUCUK_EN, KUCUK_EN).to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([k.width() as usize, k.height() as usize], k.as_raw()))
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn ayar_denetimi_ve_varsayilanlar() {
        let mut d = GorselDurumu::yeni();
        assert_eq!(d.seviye, 2);
        assert_eq!(d.bicim, Bicim::Webp);
        let a = d.ayar_olustur().unwrap();
        assert_eq!(a.tur, IslemTuru::Sikistir);
        assert_eq!(a.sikistirma.seviye, 2);
        assert_eq!(a.donustur.boyut, None);
        d.boyut = "1024".into();
        d.yuzde = "50".into();
        let a = d.ayar_olustur().unwrap();
        assert_eq!(a.donustur.boyut, Some(1024));
        assert_eq!(a.donustur.yuzde, Some(50.0));
        d.boyut = "abc".into();
        assert!(d.ayar_olustur().is_err());
        d.boyut.clear();
        d.yuzde = "-5".into();
        assert!(d.ayar_olustur().is_err());
        d.yuzde.clear();
        d.cikti = "   ".into();
        assert!(d.ayar_olustur().is_err());
        d.cikti = "cikti".into();
        d.kalite = 0;
        assert!(d.ayar_olustur().is_err());
    }

    #[test]
    fn kisaltma_ve_dosya_adi() {
        assert_eq!(kisalt("abc", 5), "abc");
        assert_eq!(kisalt("abcdefgh", 5), "abcd…");
        let s = IsSonuc { kaynak: PathBuf::from("C:/x/a.png"), cikti: Some(PathBuf::from("C:/y/b.png")), ozet: String::new(), kesik: false, hata: None };
        assert_eq!(s.baslik(), "b.png");
    }
}

/// Önce/sonra karşılaştırması: ortadaki çizgi sürüklenir; altta gerçek boyutlar ve ölçülen kayıp.
fn onizleme_ekrani(ui: &mut Ui, d: &mut GorselDurumu) {
    use crate::onizleme::{Durum, kayip_yazi};
    let Some(o) = &d.onizleme else { return };
    let ad = o.yol.file_name().and_then(|s| s.to_str()).unwrap_or("?").to_string();
    let mut kapat = false;
    ui.horizontal(|ui| {
        if ui.add(egui::Button::new(RichText::new("←  Tüm resimler").font(tema::font(12.5))).corner_radius(8)).clicked() {
            kapat = true;
        }
        ui.add_space(8.0);
        ui.label(RichText::new(ad).font(tema::kalin(14.0)).color(YAZI));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(format!("Önizleme: {}  ·  tekerlek: yakınlaştır, sağ tuş: kaydır, çift tık: sığdır", islem_bilgi(d.islem).1)).font(tema::font(12.0)).color(SONUK));
            if d.yakin > 1.01 {
                ui.label(RichText::new(format!("%{:.0}", d.yakin * 100.0)).font(tema::kalin(12.0)).color(MOR));
            }
        });
    });
    ui.add_space(12.0);
    let alan = ui.available_rect_before_wrap();
    let resim_r = Rect::from_min_max(alan.min, pos2(alan.right(), alan.bottom() - 110.0));
    let istatistik_r = Rect::from_min_max(pos2(alan.left(), resim_r.bottom() + 14.0), alan.max);
    ui.allocate_rect(alan, Sense::hover());
    ui.painter().rect_filled(resim_r, CornerRadius::same(14), PANEL);
    let Some(o) = &d.onizleme else { return };
    match &o.durum {
        Durum::Bekliyor(_) | Durum::Hata(_) if matches!(&o.durum, Durum::Bekliyor(_)) || matches!(&o.durum, Durum::Hata(m) if m.is_empty()) => {
            ui.put(Rect::from_center_size(resim_r.center(), vec2(240.0, 60.0)), |ui: &mut Ui| {
                ui.vertical_centered(|ui| {
                    ui.add(egui::Spinner::new().size(22.0).color(MOR));
                    ui.label(RichText::new("İşlem bu resme uygulanıyor…").color(SONUK));
                })
                .response
            });
        }
        Durum::Hata(m) => {
            ui.painter().text(resim_r.center(), Align2::CENTER_CENTER, format!("Önizleme yapılamadı: {m}"), tema::font(13.0), HATA);
        }
        Durum::Hazir { sonuc, once, sonra } => {
            // Damalı zemin (saydamlık).
            let ic = resim_r.shrink(16.0);
            let (gw, gh) = (sonuc.once_wh.0 as f32, sonuc.once_wh.1 as f32);
            let olcek = (ic.width() / gw).min(ic.height() / gh);
            // Yakınlaştırma ve kaydırma: tekerlek imlecin altındaki noktaya yakınlaşır, sağ tuşla sürüklenir.
            let y = ui.interact(resim_r, ui.scope_id().with("bolme"), Sense::click_and_drag());
            if y.hovered() {
                let (teker, fare) = ui.input(|i| (i.smooth_scroll_delta.y + i.zoom_delta().ln() * 300.0, i.pointer.hover_pos()));
                if teker.abs() > 0.1
                    && let Some(f) = fare
                {
                    let eski = d.yakin;
                    let yeni = (eski * (teker * 0.0025).exp()).clamp(1.0, 16.0);
                    let merkez = ic.center() + d.kaydir;
                    let o = f - merkez;
                    d.kaydir = f - ic.center() - o * (yeni / eski);
                    d.yakin = yeni;
                    if (yeni - 1.0).abs() < 1e-3 {
                        d.kaydir = egui::Vec2::ZERO;
                    }
                }
            }
            if y.dragged_by(egui::PointerButton::Secondary) || y.dragged_by(egui::PointerButton::Middle) {
                d.kaydir += y.drag_delta();
            }
            if y.double_clicked() {
                d.yakin = 1.0;
                d.kaydir = egui::Vec2::ZERO;
            }
            let img = Rect::from_center_size(ic.center() + d.kaydir, vec2(gw, gh) * olcek * d.yakin);
            let gorunen = img.intersect(resim_r);
            let p = ui.painter_at(resim_r);
            let kare = 12.0;
            p.rect_filled(gorunen, CornerRadius::ZERO, Color32::from_rgb(28, 30, 42));
            // Damalar yalnız görünen bölgeye (yakınken binlerce kare çizilmesin).
            let mut yy = gorunen.top() - (gorunen.top() - img.top()).rem_euclid(kare);
            while yy < gorunen.bottom() {
                let sira = ((yy - img.top()) / kare).round() as i64;
                let mut xx = gorunen.left() - (gorunen.left() - img.left()).rem_euclid(kare * 2.0) + if sira % 2 == 0 { 0.0 } else { kare };
                while xx < gorunen.right() {
                    let k = Rect::from_min_max(pos2(xx, yy), pos2(xx + kare, yy + kare)).intersect(gorunen);
                    if k.is_positive() {
                        p.rect_filled(k, CornerRadius::ZERO, Color32::from_rgb(38, 41, 56));
                    }
                    xx += kare * 2.0;
                }
                yy += kare;
            }
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            p.image(sonra.id(), img, uv, Color32::WHITE);
            if (y.dragged_by(egui::PointerButton::Primary) || y.clicked())
                && let Some(f) = y.interact_pointer_pos()
            {
                d.bolme = ((f.x - gorunen.left()) / gorunen.width().max(1.0)).clamp(0.0, 1.0);
            }
            let x = gorunen.left() + gorunen.width() * d.bolme;
            let sol = Rect::from_min_max(img.min, pos2(x, img.bottom()));
            p.with_clip_rect(sol).image(once.id(), img, uv, Color32::WHITE);
            p.vline(x, gorunen.y_range(), Stroke::new(2.0, Color32::WHITE));
            let m = pos2(x, gorunen.center().y);
            let up = ui.painter();
            up.circle_filled(m, 15.0, Color32::WHITE);
            let koyu = Color32::from_rgb(20, 20, 30);
            up.add(egui::Shape::convex_polygon(vec![m + vec2(-3.0, -5.0), m + vec2(-3.0, 5.0), m + vec2(-8.0, 0.0)], koyu, Stroke::NONE));
            up.add(egui::Shape::convex_polygon(vec![m + vec2(3.0, -5.0), m + vec2(8.0, 0.0), m + vec2(3.0, 5.0)], koyu, Stroke::NONE));
            for (yazi, sag) in [("Önce", false), ("Sonra", true)] {
                let g = p.layout_no_wrap(yazi.into(), tema::kalin(12.0), Color32::WHITE);
                let kutu = if sag { Rect::from_min_size(pos2(gorunen.right() - g.size().x - 26.0, gorunen.top() + 10.0), g.size() + vec2(16.0, 8.0)) } else { Rect::from_min_size(gorunen.min + vec2(10.0, 10.0), g.size() + vec2(16.0, 8.0)) };
                p.rect_filled(kutu, CornerRadius::same(6), Color32::from_black_alpha(170));
                p.galley(kutu.min + vec2(8.0, 4.0), g, Color32::WHITE);
            }
            if d.yakin > 1.01 && y.dragged_by(egui::PointerButton::Secondary) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            } else {
                y.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            }
            // İstatistik kartları.
            let fark = if sonuc.once_boyut > 0 { (sonuc.sonra_boyut as f64 / sonuc.once_boyut as f64 - 1.0) * 100.0 } else { 0.0 };
            let (kayip, iyi) = kayip_yazi(sonuc.psnr);
            let mut kartlar: Vec<(&str, String, String, Color32)> = vec![
                ("Önce", boyut_yazi(sonuc.once_boyut), format!("{}×{}  ·  {}", sonuc.once_wh.0, sonuc.once_wh.1, sonuc.once_bicim), YAZI),
                ("Sonra", boyut_yazi(sonuc.sonra_boyut), format!("{}×{}  ·  {}", sonuc.sonra_wh.0, sonuc.sonra_wh.1, sonuc.sonra_bicim), YAZI),
                (
                    "Fark",
                    if fark <= 0.0 { format!("%{:.0} küçüldü", -fark) } else { format!("%{fark:.0} büyüdü") },
                    format!("{} kazanç", boyut_yazi(sonuc.once_boyut.saturating_sub(sonuc.sonra_boyut))),
                    if fark <= 0.0 { CAM } else { UYARI },
                ),
                ("Görsel kayıp", kayip.split(" (").next().unwrap_or("").to_string(), kayip.split_once(" (").map(|(_, b)| format!("({b}")).unwrap_or_default(), if iyi { CAM } else { UYARI }),
            ];
            if d.islem == IslemTuru::Kes {
                kartlar[2] = ("Figür", format!("{} figür", sonuc.cikti_sayisi), if sonuc.kesik { "kenara değen var (KESİK)".into() } else { "hepsi tam".into() }, if sonuc.kesik { HATA } else { CAM });
            }
            let n = kartlar.len() as f32;
            let ara = 12.0;
            let ken = (istatistik_r.width() - ara * (n - 1.0)) / n;
            for (i, (baslik, buyuk, alt, renk)) in kartlar.iter().enumerate() {
                let r = Rect::from_min_size(pos2(istatistik_r.left() + i as f32 * (ken + ara), istatistik_r.top()), vec2(ken, istatistik_r.height().min(92.0)));
                let p = ui.painter();
                p.rect_filled(r, CornerRadius::same(12), PANEL);
                p.text(r.min + vec2(14.0, 14.0), Align2::LEFT_TOP, *baslik, tema::font(11.5), SONUK);
                p.text(r.min + vec2(14.0, 34.0), Align2::LEFT_TOP, buyuk, tema::kalin(16.0), *renk);
                let g = p.layout_no_wrap(alt.clone(), tema::font(11.5), SONUK);
                p.with_clip_rect(r.shrink(4.0)).galley(r.min + vec2(14.0, 60.0), g, SONUK);
            }
        }
        _ => {}
    }
    if kapat {
        d.onizleme = None;
    }
}
