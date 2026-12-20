//! Kitaplık sekmesi: eski Raven Video Editor'ün proje kitaplığı. Solda kanal ve kategori ağacı (sayılarıyla,
//! Hepsi / Shorts / Yatay), üstte arama, "+ Yeni proje" ve "Yenile", ortada kategorilere göre gruplanmış
//! kartlar. Veri eski programla aynı yerden gelir: `Kanallar` kökü, `Raven Projeler/kutuphane.json` ve
//! kanal klasörlerindeki videolar (`raven_calisma::kutuphane`).
//!
//! Boşta işlemci kuralı: tarama ve küçük resimler arka plan iş parçacıklarında yapılır, iş bitince pencere
//! uyandırılır. Kartların belirmesi ve yüklenen resmin parıltısı yalnız sürerken yeniden çizim ister.
//! Sekme görünmezken bu dosyadaki hiçbir şey çalışmaz.

mod kart;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2};
use raven_calisma::calisma::kok;
use raven_calisma::kutuphane::{self, Kayit, Sablon, altinda};
use raven_model::dizin::Dizin;
use serde_json::{Value, json};

use super::{Sekme, sekme_sec};
use crate::FilmcraftApp;

/// Eski kitaplığın renkleri (kuzgun tüyünden). Zemin, panel ve yazı renkleri temadan gelir.
pub(super) mod renk {
    use egui::Color32;
    pub const KART: Color32 = Color32::from_rgb(24, 27, 40);
    pub const KART2: Color32 = Color32::from_rgb(33, 37, 54);
    pub const CIZGI: Color32 = Color32::from_rgb(38, 43, 62);
    pub const YAZI: Color32 = Color32::from_rgb(232, 233, 244);
    pub const SONUK: Color32 = Color32::from_rgb(138, 144, 171);
    pub const MOR: Color32 = Color32::from_rgb(139, 118, 238);
    pub const CAM: Color32 = Color32::from_rgb(53, 201, 180);
    pub const KEHRIBAR: Color32 = Color32::from_rgb(255, 179, 71);
    pub const HATA: Color32 = Color32::from_rgb(255, 93, 115);
    pub const ZEMIN: Color32 = Color32::from_rgb(10, 11, 18);
    pub const PANEL: Color32 = Color32::from_rgb(17, 19, 29);
    pub const SECIM: Color32 = Color32::from_rgb(70, 58, 140);
}
use renk::*;

/// Yatay video kartının ve Shorts (dikey) kartının resim alanı.
const RESIM: Vec2 = Vec2::new(236.0, 133.0);
const DIK: Vec2 = Vec2::new(156.0, 272.0);
/// Soldaki ağacın genişliği.
const AGAC_EN: f32 = 250.0;

/// Eski editörün kurulu yeri.
fn eski_editor() -> Option<PathBuf> {
    let yol = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Programs").join("RavenStudio").join("RavenVideoEditor.exe");
    yol.exists().then_some(yol)
}

/// Dikey videolar Shorts sayılır.
fn short_mu(k: &Kayit) -> bool {
    k.boyut.is_some_and(|(w, h)| h > w)
}

/// Yarı kalın yazı (craft'ın ailesi kuruluysa).
fn kalin(ctx: &egui::Context, boyut: f32) -> FontId {
    let istenen = FontFamily::Name(craft::ui::fonts::SEMIBOLD.into());
    let aile = if ctx.fonts(|f| f.definitions().families.contains_key(&istenen)) { istenen } else { FontFamily::Proportional };
    FontId::new(boyut, aile)
}

fn font(boyut: f32) -> FontId {
    FontId::new(boyut, FontFamily::Proportional)
}

pub(super) fn karis(a: Color32, b: Color32, u: f32) -> Color32 {
    let k = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * u.clamp(0.0, 1.0)) as u8;
    Color32::from_rgb(k(a.r(), b.r()), k(a.g(), b.g()), k(a.b(), b.b()))
}

/// Soldaki ağacın hâli: kapattığın kapalı, seçtiğin seçili gelir. Eski programla aynı dosya.
#[derive(serde::Serialize, serde::Deserialize, PartialEq, Clone, Default)]
struct Gorunum {
    acik: BTreeSet<String>,
    secim: Secim,
    dikey: Option<bool>,
}

fn gorunum_dosyasi() -> PathBuf {
    raven_model::oturum::veri_klasoru().join("kutuphane_gorunum.json")
}

#[derive(PartialEq, Clone, Default, serde::Serialize, serde::Deserialize)]
enum Secim {
    #[default]
    Hepsi,
    Kategori(String),
    Gizlenen,
}

/// Açık küçük pencere (ad sorma, onay, kapak).
enum Pencere {
    YeniProje(Sablon, String, bool),
    YeniKategori(String, String, bool),
    Adlandir(String, String, bool),
    SilOnay(String),
    /// MP4'ü olmayan eski video: kapağı büyük gösterilir.
    Kapak(String, egui::TextureHandle),
}

/// Kitaplıktan programa istekler.
pub enum Istek {
    /// Raven projesini yeni editörde aç (`.raven.json`).
    Duzenle(PathBuf),
    /// Projesi olmayan videoyu yeni editörde aç (MP4 içe aktarılır).
    VideoDuzenle(PathBuf, String),
    /// Projeyi eski Raven Video Editor'de aç.
    EskiEditor(PathBuf),
    Bildir(String),
}

pub struct Kitaplik {
    liste: Vec<Kayit>,
    dizin: Dizin,
    gelen: Receiver<(Vec<Kayit>, Dizin)>,
    gonder: Sender<(Vec<Kayit>, Dizin)>,
    taraniyor: bool,
    secim: Secim,
    dikey: Option<bool>,
    arama: String,
    acik: BTreeSet<String>,
    pencere: Option<Pencere>,
    suruklenen: Option<String>,
    /// Dosyadaki ağaç hâli; `None` ise henüz hiç kaydedilmemiş (kanallar açık gelir).
    kayitli: Option<Gorunum>,
    /// Küçük resimler, kart hareketleri.
    canli: kart::Canli,
    /// En son çizilen görünüm: değişince kartlar yeniden belirir.
    gosterilen: (Secim, Option<bool>, String),
    /// Yeni açılan dal -> açıldığı an (satırları belirerek gelir).
    acilma: HashMap<String, Instant>,
    odakli: bool,
    son_tarama: Instant,
}

impl Kitaplik {
    pub fn yeni(ctx: &egui::Context) -> Kitaplik {
        let (gonder, gelen) = channel();
        let mut k = Kitaplik {
            liste: vec![],
            dizin: Dizin::default(),
            gelen,
            gonder,
            taraniyor: false,
            secim: Secim::Hepsi,
            dikey: None,
            arama: String::new(),
            acik: BTreeSet::new(),
            pencere: None,
            suruklenen: None,
            kayitli: std::fs::read_to_string(gorunum_dosyasi()).ok().and_then(|s| serde_json::from_str(&s).ok()),
            canli: kart::Canli::yeni(),
            gosterilen: (Secim::Hepsi, None, String::new()),
            acilma: HashMap::new(),
            odakli: true,
            son_tarama: Instant::now(),
        };
        if let Some(g) = &k.kayitli {
            (k.acik, k.secim, k.dikey) = (g.acik.clone(), g.secim.clone(), g.dikey);
        }
        if k.secim == Secim::Gizlenen {
            k.secim = Secim::Hepsi;
        }
        k.yenile(ctx);
        k
    }

    /// Kanallar klasörünü arka planda yeniden tarar.
    pub fn yenile(&mut self, ctx: &egui::Context) {
        self.taraniyor = true;
        self.son_tarama = Instant::now();
        let (tx, c) = (self.gonder.clone(), ctx.clone());
        std::thread::Builder::new()
            .name("raven-kitaplik-tarama".into())
            .spawn(move || {
                let d = Dizin::oku(&kok());
                let k = kutuphane::kayitlar(&kutuphane::tara(), &d);
                let _ = tx.send((k, d));
                c.request_repaint();
            })
            .ok();
    }

    fn uygula(&mut self, ctx: &egui::Context, sonuc: anyhow::Result<()>, istekler: &mut Vec<Istek>) {
        match sonuc {
            Ok(()) => self.yenile(ctx),
            Err(e) => istekler.push(Istek::Bildir(format!("{e:#}"))),
        }
    }

    /// Sekmenin içeriğini `r` alanına çizer.
    pub fn ciz(&mut self, ui: &mut Ui, r: Rect, zemin: Color32, panel: Color32) -> Vec<Istek> {
        let mut istekler = Vec::new();
        let ctx = ui.ctx().clone();
        while let Ok((l, d)) = self.gelen.try_recv() {
            // Yalnız ilk kez: sonradan hepsini kapattıysan öyle kalır.
            if self.kayitli.is_none() {
                self.acik = l.iter().filter(|k| !k.gizli).map(|k| k.kategori.split('/').next().unwrap_or("").to_string()).collect();
            }
            // Değişen projenin küçük resmi yeniden çizilir.
            for k in l.iter().filter(|k| k.proje.is_some()) {
                if self.liste.iter().any(|e| e.yol == k.yol && e.degisme != k.degisme) {
                    self.canli.unut(&k.yol);
                }
            }
            self.liste = l;
            self.dizin = d;
            self.taraniyor = false;
        }
        self.canli.topla(&ctx);
        // Pencere yeniden öne gelince (uzun süre sonra) liste tazelenir.
        let odakli = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if odakli && !self.odakli && self.son_tarama.elapsed().as_secs() > 15 && !self.taraniyor {
            self.yenile(&ctx);
        }
        self.odakli = odakli;
        let simdi = (self.secim.clone(), self.dikey, self.arama.clone());
        if simdi != self.gosterilen {
            self.gosterilen = simdi;
            self.canli.gecis = Instant::now();
        }
        self.canli.sira = 0;
        self.gorunumu_kaydet();

        let sol = Rect::from_min_size(r.min, vec2(AGAC_EN.min(r.width() * 0.4), r.height()));
        let orta = Rect::from_min_max(pos2(sol.right(), r.top()), r.max);
        ui.painter().rect_filled(sol, 0.0, panel);
        ui.painter().rect_filled(orta, 0.0, zemin);
        ui.painter().vline(sol.right(), sol.y_range(), Stroke::new(1.0, karis(panel, CIZGI, 0.5)));
        ui.scope_builder(UiBuilder::new().max_rect(sol.shrink(10.0)).id_salt("raven.kitaplik.agac"), |ui| {
            ui.set_clip_rect(sol.intersect(ui.clip_rect()));
            self.agac(ui, &mut istekler);
        });
        ui.scope_builder(UiBuilder::new().max_rect(orta.shrink(20.0)).id_salt("raven.kitaplik.orta"), |ui| {
            ui.set_clip_rect(orta.intersect(ui.clip_rect()));
            self.ust_satir(ui);
            ui.add_space(10.0);
            egui::ScrollArea::vertical().id_salt("raven.kitaplik.kartlar").auto_shrink([false, false]).show(ui, |ui| self.icerik(ui, &mut istekler));
        });
        self.pencereler(&ctx, &mut istekler);
        // Sürüklenen kartın adı farenin yanında.
        if let Some(a) = &self.suruklenen {
            if let Some(p) = ctx.input(|i| i.pointer.latest_pos())
                && ctx.input(|i| i.pointer.primary_down())
            {
                let boya = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("raven.kitaplik.surukleme")));
                let ad = a.rsplit('/').next().unwrap_or(a).to_string();
                let yazi = boya.layout_no_wrap(ad, kalin(&ctx, 12.5), YAZI);
                let r = Rect::from_min_size(p + vec2(14.0, 10.0), yazi.size() + vec2(18.0, 10.0));
                boya.rect_filled(r, CornerRadius::same(8), SECIM);
                boya.galley(r.min + vec2(9.0, 5.0), yazi, YAZI);
            } else {
                self.suruklenen = None;
            }
        }
        istekler
    }

    /// Az önce açılan dalın altındaki satırların görünürlüğü.
    fn satir_alfasi(&self, ctx: &egui::Context, ust: &str) -> f32 {
        let a = self.acilma.get(ust).map_or(1.0, |t| (t.elapsed().as_secs_f32() / 0.22).min(1.0));
        if a < 1.0 {
            ctx.request_repaint();
        }
        a
    }

    fn gorunumu_kaydet(&mut self) {
        // Liste gelmeden (ilk karelerde) yazma: varsayılanlar henüz kurulmadı.
        if self.liste.is_empty() {
            return;
        }
        if self.kayitli.as_ref().is_some_and(|g| g.acik == self.acik && g.secim == self.secim && g.dikey == self.dikey) {
            return;
        }
        let g = Gorunum { acik: self.acik.clone(), secim: self.secim.clone(), dikey: self.dikey };
        if let Ok(m) = serde_json::to_string(&g) {
            let _ = std::fs::write(gorunum_dosyasi(), m);
        }
        self.kayitli = Some(g);
    }

    /// Ağacın satır sırası: her kategorinin altları hemen ardından; kardeşler elle verilen sırada.
    fn sirali(&self, veri: &BTreeMap<String, (usize, usize)>) -> Vec<String> {
        fn gez(ust: &str, veri: &BTreeMap<String, (usize, usize)>, d: &Dizin, cikti: &mut Vec<String>) {
            let mut kardes: Vec<&String> = veri.keys().filter(|k| k.rsplit_once('/').map_or("", |x| x.0) == ust).collect();
            kardes.sort_by_key(|k| (d.sira_no(k), k.to_lowercase()));
            for k in kardes {
                cikti.push(k.clone());
                gez(k, veri, d, cikti);
            }
        }
        let mut v = Vec::new();
        gez("", veri, &self.dizin, &mut v);
        v
    }

    /// Kategori -> (Shorts sayısı, yatay sayısı); üst kategoriler altlarını da sayar. Elle açılanlar boş da görünür.
    fn agac_verisi(&self) -> BTreeMap<String, (usize, usize)> {
        let mut m: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        let mut ekle = |k: &str, s: usize, y: usize| {
            let mut yol = String::new();
            for p in k.split('/') {
                if !yol.is_empty() {
                    yol.push('/');
                }
                yol.push_str(p);
                let e = m.entry(yol.clone()).or_insert((0, 0));
                e.0 += s;
                e.1 += y;
            }
        };
        for k in self.liste.iter().filter(|k| !k.gizli) {
            let s = usize::from(short_mu(k));
            ekle(&k.kategori, s, 1 - s);
        }
        for k in &self.dizin.kategoriler {
            ekle(k, 0, 0);
        }
        m
    }

    /// "Shorts" ve "Yatay" satırları: bir kategorinin (ya da hepsinin) iki video türü.
    fn tur_satirlari(&mut self, ui: &mut Ui, derinlik: usize, secim: &Secim, sayilar: (usize, usize), birakilan: &mut Option<(String, String)>) {
        for (short, ad, n) in [(true, "Shorts", sayilar.0), (false, tl!("Landscape"), sayilar.1)] {
            if n == 0 {
                continue;
            }
            let secili = &self.secim == secim && self.dikey == Some(short);
            let y = satir(ui, derinlik, None, Some(short), ad, n, secili);
            if y.clicked() {
                self.secim = secim.clone();
                self.dikey = Some(short);
            }
            // Türün üstüne bırakılan kart o kategoriye gider (türü dosyanın kendisi belirler).
            if let Secim::Kategori(k) = secim
                && let Some(a) = y.dnd_release_payload::<String>()
            {
                *birakilan = Some(((*a).clone(), k.clone()));
            }
        }
    }

    fn agac(&mut self, ui: &mut Ui, istekler: &mut Vec<Istek>) {
        let veri = self.agac_verisi();
        let gorunen = self.liste.iter().filter(|k| !k.gizli).count();
        let shortlar = self.liste.iter().filter(|k| !k.gizli && short_mu(k)).count();
        let mut birakilan: Option<(String, String)> = None;
        let sirali = self.sirali(&veri);
        let y = satir(ui, 0, None, None, tl!("All"), gorunen, self.secim == Secim::Hepsi && self.dikey.is_none());
        super::kabuk::erisim(ui, &y, "raven.library.all", tl!("All"), egui::accesskit::Role::TreeItem, Some(self.secim == Secim::Hepsi));
        if y.clicked() {
            self.secim = Secim::Hepsi;
            self.dikey = None;
        }
        self.tur_satirlari(ui, 1, &Secim::Hepsi, (shortlar, gorunen - shortlar), &mut birakilan);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add(egui::Label::new(egui::RichText::new(tl!("CHANNELS")).font(kalin(ui.ctx(), 12.0)).color(SONUK)).selectable(false));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if simge_dugme(ui, kart::Simge::Arti).on_hover_text(tl!("New channel or category")).clicked() {
                    self.pencere = Some(Pencere::YeniKategori(String::new(), String::new(), true));
                }
            });
        });
        egui::ScrollArea::vertical().id_salt("raven.kitaplik.agac.kaydir").max_height(ui.available_height()).auto_shrink([false, false]).show(ui, |ui| {
            for yol in &sirali {
                let (s, y_) = veri.get(yol).copied().unwrap_or_default();
                let parcalar: Vec<&str> = yol.split('/').collect();
                // Üstü kapalıysa gösterme.
                if (1..parcalar.len()).any(|i| !self.acik.contains(&parcalar[..i].join("/"))) {
                    continue;
                }
                let derinlik = parcalar.len() - 1;
                let secim = Secim::Kategori(yol.clone());
                let secili = self.secim == secim && self.dikey.is_none();
                let alti_var = s + y_ > 0 || veri.keys().any(|k| k != yol && altinda(k, yol));
                let ok = alti_var.then(|| self.acik.contains(yol));
                let alfa = self.satir_alfasi(ui.ctx(), yol.rsplit_once('/').map_or("", |x| x.0));
                ui.set_opacity(alfa);
                let y = satir(ui, derinlik, ok, None, parcalar[derinlik], s + y_, secili);
                ui.set_opacity(1.0);
                if y.clicked() {
                    // Oka tıklanınca aç/kapa; ada tıklanınca seç ve aç.
                    let okta = y.interact_pointer_pos().is_some_and(|p| p.x < y.rect.left() + 22.0 + derinlik as f32 * 16.0);
                    if okta && alti_var {
                        if !self.acik.remove(yol) {
                            self.acik.insert(yol.clone());
                            self.acilma.insert(yol.clone(), Instant::now());
                        }
                    } else {
                        self.secim = secim.clone();
                        self.dikey = None;
                        if self.acik.insert(yol.clone()) {
                            self.acilma.insert(yol.clone(), Instant::now());
                        }
                    }
                }
                if y.dnd_hover_payload::<String>().is_some() {
                    ui.painter().rect_stroke(y.rect, CornerRadius::same(7), Stroke::new(1.5, CAM), StrokeKind::Inside);
                }
                if let Some(a) = y.dnd_release_payload::<String>() {
                    birakilan = Some(((*a).clone(), yol.clone()));
                }
                y.context_menu(|ui| {
                    if ui.button(tl!("Add subcategory")).clicked() {
                        self.pencere = Some(Pencere::YeniKategori(yol.clone(), String::new(), true));
                        ui.close();
                    }
                    if ui.button(tl!("Rename")).clicked() {
                        self.pencere = Some(Pencere::Adlandir(yol.clone(), yol.clone(), true));
                        ui.close();
                    }
                    if ui.button(tl!("Remove category")).clicked() {
                        self.pencere = Some(Pencere::SilOnay(yol.clone()));
                        ui.close();
                    }
                });
                if self.acik.contains(yol) {
                    let alfa = self.satir_alfasi(ui.ctx(), yol);
                    ui.set_opacity(alfa);
                    self.tur_satirlari(ui, derinlik + 1, &secim, (s, y_), &mut birakilan);
                    ui.set_opacity(1.0);
                }
            }
        });
        if let Some((a, k)) = birakilan {
            let r = kutuphane::tasi(&a, &k);
            self.uygula(ui.ctx(), r, istekler);
        }
    }

    fn ust_satir(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let ara = ui.add(egui::TextEdit::singleline(&mut self.arama).hint_text(tl!("Search")).desired_width(300.0).margin(vec2(10.0, 7.0)));
            super::kabuk::erisim(ui, &ara, "raven.library.search", tl!("Search"), egui::accesskit::Role::SearchInput, None);
            ui.add_space(8.0);
            if self.taraniyor {
                ui.spinner();
                ui.label(egui::RichText::new(tl!("scanning")).color(SONUK).size(12.0));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let yenile = ui.button(tl!("Refresh"));
                super::kabuk::erisim(ui, &yenile, "raven.library.refresh", tl!("Refresh"), egui::accesskit::Role::Button, None);
                if yenile.clicked() {
                    self.canli.hepsini_unut();
                    self.yenile(ui.ctx());
                }
                let yeni = egui::RichText::new(tl!("+ New project")).font(kalin(ui.ctx(), 13.0)).color(CAM);
                ui.menu_button(yeni, |ui| {
                    for (sablon, ad, aciklama) in Sablon::HEPSI {
                        if ui.button(ad).on_hover_text(aciklama).clicked() {
                            self.pencere = Some(Pencere::YeniProje(sablon, String::new(), true));
                            ui.close();
                        }
                    }
                });
            });
        });
    }

    fn icerik(&mut self, ui: &mut Ui, istekler: &mut Vec<Istek>) {
        let ara = self.arama.to_lowercase();
        let mut secilen: Vec<Kayit> = self
            .liste
            .iter()
            .filter(|k| match &self.secim {
                Secim::Hepsi => !k.gizli,
                Secim::Kategori(c) => !k.gizli && altinda(&k.kategori, c),
                Secim::Gizlenen => k.gizli,
            })
            .filter(|k| self.dikey.is_none_or(|d| short_mu(k) == d))
            .filter(|k| ara.is_empty() || format!("{} {}", k.ad, k.kategori).to_lowercase().contains(&ara))
            .cloned()
            .collect();
        if secilen.is_empty() {
            ui.add_space(30.0);
            let metin = if self.taraniyor { tl!("Scanning videos…") } else { tl!("Nothing here yet. Drag cards onto a category on the left.") };
            ui.label(egui::RichText::new(metin).color(SONUK));
            return;
        }
        // Kategori başlıkları altında önce Shorts, sonra yatay; her birinde projeler önce, sonra en yeni video.
        // Gruplar soldaki ağaçla aynı sırada dizilir.
        let agac_sirasi: HashMap<String, usize> = self.sirali(&self.agac_verisi()).into_iter().enumerate().map(|(i, k)| (k, i)).collect();
        secilen.sort_by(|a, b| {
            agac_sirasi
                .get(&a.kategori)
                .cmp(&agac_sirasi.get(&b.kategori))
                .then_with(|| a.kategori.cmp(&b.kategori))
                .then(short_mu(b).cmp(&short_mu(a)))
                .then(b.proje.is_some().cmp(&a.proje.is_some()))
                .then(b.degisme.cmp(&a.degisme))
        });
        let mut i = 0;
        while i < secilen.len() {
            let kat = secilen[i].kategori.clone();
            let son = i + secilen[i..].iter().take_while(|k| k.kategori == kat).count();
            let alfa = self.canli.belirme(self.canli.sira);
            ui.horizontal(|ui| {
                ui.set_opacity(alfa);
                ui.label(egui::RichText::new(kat.replace('/', "  ›  ")).font(kalin(ui.ctx(), 14.5)).color(YAZI));
                ui.label(egui::RichText::new((son - i).to_string()).color(SONUK).size(12.0));
            });
            for short in [true, false] {
                let grup: Vec<&Kayit> = secilen[i..son].iter().filter(|k| short_mu(k) == short).collect();
                if grup.is_empty() {
                    continue;
                }
                ui.add_space(6.0);
                let tur = egui::RichText::new(format!("{}  {}", if short { "Shorts" } else { tl!("Landscape") }, grup.len()))
                    .color(if short { KEHRIBAR } else { CAM })
                    .font(kalin(ui.ctx(), 12.0));
                ui.label(tur);
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(14.0, 16.0);
                    for k in grup {
                        self.kart(ui, k, istekler);
                    }
                });
            }
            ui.add_space(18.0);
            i = son;
        }
    }

    fn pencereler(&mut self, ctx: &egui::Context, istekler: &mut Vec<Istek>) {
        let Some(mut pencere) = self.pencere.take() else { return };
        let mut bitti = false;
        let mut sonuc: Option<anyhow::Result<()>> = None;
        let m = egui::Modal::new(egui::Id::new("raven.kitaplik.pencere")).show(ctx, |ui| {
            ui.set_width(380.0);
            // Başlık + tek satır giriş + onay düğmesi; Enter da onaylar.
            let giris = |ui: &mut Ui, baslik: &str, ipucu: &str, ad: &mut String, odak: &mut bool, dugme: &str| -> bool {
                ui.label(egui::RichText::new(baslik).font(kalin(ui.ctx(), 15.0)));
                ui.add_space(6.0);
                let k = ui.add(egui::TextEdit::singleline(ad).hint_text(ipucu).desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
                if std::mem::take(odak) {
                    k.request_focus();
                }
                ui.add_space(8.0);
                (ana_dugme(ui, dugme, MOR).clicked() || k.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) && !ad.trim().is_empty()
            };
            match &mut pencere {
                Pencere::Kapak(ad, doku) => {
                    let boy = doku.size_vec2();
                    let ekran = ui.ctx().content_rect();
                    let k = (ekran.width() * 0.6 / boy.x).min(ekran.height() * 0.68 / boy.y).min(2.0);
                    ui.set_width((boy.x * k).max(380.0));
                    ui.label(egui::RichText::new(ad.as_str()).font(kalin(ui.ctx(), 15.0)));
                    ui.add_space(6.0);
                    ui.vertical_centered(|ui| ui.add(egui::Image::new((doku.id(), boy * k)).corner_radius(8)));
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(tlf!("This old video has no MP4. If you like, ask the AI to \"Extract {ad} MP4\".", ad)).color(SONUK));
                }
                Pencere::YeniProje(sablon, ad, odak) => {
                    if giris(ui, tl!("New project"), tl!("Project name"), ad, odak, tl!("Create")) {
                        match kutuphane::yeni(ad, *sablon) {
                            Ok(p) => {
                                // Seçili kategori varsa proje oraya gider.
                                if let Secim::Kategori(c) = &self.secim {
                                    let _ = kutuphane::tasi(&raven_model::dizin::anahtar(&kok(), &p), c);
                                }
                                istekler.push(Istek::Duzenle(p));
                                self.yenile(ui.ctx());
                            }
                            Err(e) => istekler.push(Istek::Bildir(format!("{e:#}"))),
                        }
                        bitti = true;
                    }
                }
                Pencere::YeniKategori(ust, ad, odak) => {
                    let baslik = if ust.is_empty() { tl!("New channel or category").to_string() } else { tlf!("Under {ust}", ust) };
                    if giris(ui, &baslik, tl!("Example: Red Cartoon/Vertical"), ad, odak, tl!("Add")) {
                        let tam = if ust.is_empty() { ad.clone() } else { format!("{ust}/{ad}") };
                        sonuc = Some(kutuphane::kategori_ekle(&tam));
                        self.acik.insert(ust.clone());
                        bitti = true;
                    }
                }
                Pencere::Adlandir(eski, yeni, odak) => {
                    if giris(ui, tl!("New name (changing the path moves it)"), "", yeni, odak, tl!("Change")) {
                        sonuc = Some(kutuphane::kategori_adlandir(eski, yeni));
                        self.secim = Secim::Hepsi;
                        bitti = true;
                    }
                }
                Pencere::SilOnay(k) => {
                    ui.label(egui::RichText::new(tlf!("Remove the category \"{k}\"?", k)).font(kalin(ui.ctx(), 15.0)));
                    ui.label(tl!("Contents move to the parent category. No files are deleted."));
                    ui.add_space(8.0);
                    if ana_dugme(ui, tl!("Remove"), HATA).clicked() {
                        sonuc = Some(kutuphane::kategori_sil(k));
                        self.secim = Secim::Hepsi;
                        bitti = true;
                    }
                }
            }
        });
        if let Some(r) = sonuc {
            self.uygula(ctx, r, istekler);
        }
        if !bitti && !m.should_close() {
            self.pencere = Some(pencere);
        }
    }
}

/// Ağaç satırı: girinti, aç/kapa oku, ad, sayı.
fn satir(ui: &mut Ui, derinlik: usize, ok: Option<bool>, tur: Option<bool>, ad: &str, sayi: usize, secili: bool) -> egui::Response {
    let (r, y) = ui.allocate_exact_size(vec2(ui.available_width(), if tur.is_some() { 25.0 } else { 29.0 }), Sense::click());
    let h = ui.ctx().animate_bool_with_time(y.id, y.hovered() || secili, 0.12);
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(7), KART2.gamma_multiply(h * if secili { 1.0 } else { 0.6 }));
    if secili {
        p.rect_filled(Rect::from_min_size(r.min + vec2(0.0, 7.0), vec2(3.0, 15.0)), CornerRadius::same(2), MOR);
    }
    let x = r.left() + 8.0 + derinlik as f32 * 16.0;
    if let Some(acik) = ok {
        kart::simge(p, if acik { kart::Simge::Asagi } else { kart::Simge::Saga }, Rect::from_center_size(pos2(x + 5.0, r.center().y), Vec2::splat(9.0)), SONUK);
    }
    if let Some(short) = tur {
        // Shorts: dik, yatay: yatık küçük çerçeve.
        let boy = if short { vec2(7.0, 12.0) } else { vec2(13.0, 8.0) };
        let renk = if short { KEHRIBAR } else { CAM };
        p.rect_stroke(Rect::from_center_size(pos2(x + 6.0, r.center().y), boy), CornerRadius::same(2), Stroke::new(1.3, renk.gamma_multiply(0.85)), StrokeKind::Inside);
    }
    let yazi = if derinlik == 0 && tur.is_none() { kalin(ui.ctx(), 13.0) } else if tur.is_some() { font(12.5) } else { font(13.0) };
    let boya = p.with_clip_rect(Rect::from_min_max(r.min, pos2(r.right() - 36.0, r.bottom())).intersect(ui.clip_rect()));
    boya.text(pos2(x + 16.0, r.center().y), Align2::LEFT_CENTER, ad, yazi, if secili || derinlik == 0 { YAZI } else { SONUK });
    p.text(pos2(r.right() - 9.0, r.center().y), Align2::RIGHT_CENTER, sayi.to_string(), font(11.0), SONUK);
    y
}

/// Üzerine gelince yumuşakça aydınlanan simge düğmesi.
fn simge_dugme(ui: &mut Ui, s: kart::Simge) -> egui::Response {
    let (r, yanit) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let h = ui.ctx().animate_bool_with_time(yanit.id, yanit.hovered(), 0.12);
    ui.painter().rect_filled(r, CornerRadius::same(7), KART2.gamma_multiply(h));
    kart::simge(ui.painter(), s, Rect::from_center_size(r.center(), Vec2::splat(13.0)), karis(SONUK, YAZI, h));
    yanit
}

/// Vurgulu ana düğme.
fn ana_dugme(ui: &mut Ui, metin: &str, renk: Color32) -> egui::Response {
    let yazi = ui.painter().layout_no_wrap(metin.to_string(), kalin(ui.ctx(), 13.5), ZEMIN);
    let (r, yanit) = ui.allocate_exact_size(vec2(yazi.size().x + 24.0, 30.0), Sense::click());
    let h = ui.ctx().animate_bool_with_time(yanit.id, yanit.hovered(), 0.12);
    ui.painter().rect_filled(r.expand(h), CornerRadius::same(8), karis(renk, YAZI, h * 0.18));
    ui.painter().galley(Pos2::new(r.left() + 12.0, r.center().y - yazi.size().y / 2.0), yazi, ZEMIN);
    yanit
}

/// Dosyayı Windows Gezgini'nde seçili gösterir.
fn goster(yol: &Path) {
    let _ = std::process::Command::new("explorer").arg("/select,").arg(yol).spawn();
}

// ------------------------------------------------------------------ kabuk bağlantısı

/// Kitaplık sekmesini `r` alanına çizer ve isteklerini yürütür. Durum ilk görüldüğünde kurulur.
pub fn ciz(app: &mut FilmcraftApp, ui: &mut Ui, r: Rect, zemin: Color32, panel: Color32) {
    let ctx = ui.ctx().clone();
    let k = app.raven.kitaplik.get_or_insert_with(|| Kitaplik::yeni(&ctx));
    let istekler = k.ciz(ui, r, zemin, panel);
    for i in istekler {
        match i {
            Istek::Duzenle(yol) => {
                if let Err(e) = projeyi_ac(app, &yol) {
                    app.status(e);
                }
            }
            Istek::VideoDuzenle(yol, ad) => {
                if let Err(e) = videoyu_ac(app, &yol, &ad) {
                    app.status(e);
                }
            }
            Istek::EskiEditor(yol) => match eski_editor() {
                Some(exe) => match std::process::Command::new(&exe).arg(&yol).spawn() {
                    Ok(_) => app.status(tlf!("Opening {name} in the old editor", name = yol.file_name().map(|a| a.to_string_lossy()).unwrap_or_default())),
                    Err(e) => app.status(tlf!("Could not open the old editor: {e}", e)),
                },
                None => app.status(tl!("Old editor not found (%LOCALAPPDATA%\\Programs\\RavenStudio\\RavenVideoEditor.exe)")),
            },
            Istek::Bildir(m) => app.status(m),
        }
    }
}

/// Proje yoksa adıyla yeni (kaydedilmemiş) bir FilmCraft projesi açar.
fn proje_hazirla(app: &mut FilmcraftApp, ad: &str) -> Result<(), String> {
    if !app.project_open() {
        app.session.execute("file.newProject", json!({"name": ad})).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Düzenleyiciye geçer: Video sekmesi, giriş ekranındaysa düzenleme görünümü.
fn video_sekmesine_gec(app: &mut FilmcraftApp) {
    let simdi = app.now();
    sekme_sec(app, Sekme::Video, simdi);
    if app.ui.mode == crate::state::Mode::Home {
        app.ui.mode = crate::state::Mode::Edit;
    }
}

/// Aynı yolu gösteren iki yazımı eşler (göreli yol projenin klasörüne göre çözülür).
fn ayni_yol(app: &FilmcraftApp, kayitli: &str, istenen: &Path) -> bool {
    let mut y = PathBuf::from(kayitli);
    if y.is_relative()
        && let Some(klasor) = app.session.path.as_deref().map(Path::new).and_then(Path::parent)
    {
        y = klasor.join(y);
    }
    let duz = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    duz(&y) == duz(istenen)
}

/// Raven projesini yeni editörde açar: Video sekmesi, gerekirse yeni FilmCraft projesi, sahne klibi ve onunla
/// kurulan bir dizi. Sahne bu projede zaten varsa yeniden eklenmez; onu içeren dizi açılır.
pub fn projeyi_ac(app: &mut FilmcraftApp, yol: &Path) -> Result<Value, String> {
    let yol = std::path::absolute(yol).unwrap_or_else(|_| yol.to_path_buf());
    let ad = raven_model::Proje::oku(&yol).map(|p| p.ad).unwrap_or_else(|_| yol.file_stem().map(|a| a.to_string_lossy().trim_end_matches(".raven").to_string()).unwrap_or_default());
    video_sekmesine_gec(app);
    if app.project_open() {
        let var = app.session.project.items.values().find_map(|i| match i.as_media().map(|m| &m.media) {
            Some(filmcraft_project::MediaRef::Generator(filmcraft_media::Generator::RavenScene { path })) if ayni_yol(app, path, &yol) => Some(i.id),
            _ => None,
        });
        if let Some(item) = var {
            let dizi = app.session.project.sequences().find(|q| q.as_sequence().is_some_and(|s| s.video_tracks.iter().chain(&s.audio_tracks).any(|t| t.items.iter().any(|c| c.item == item)))).map(|q| q.id);
            if let Some(dizi) = dizi {
                app.session.execute("sequence.open", json!({"item": dizi.0})).map_err(|e| e.to_string())?;
                return Ok(json!({"item": item.0, "sequence": dizi.0, "existing": true}));
            }
            let r = app.session.execute("file.newSequence", json!({"name": ad, "fromItem": item.0})).map_err(|e| e.to_string())?;
            return Ok(json!({"item": item.0, "sequence": r["sequence"], "existing": true}));
        }
    }
    proje_hazirla(app, &ad)?;
    let yol_metni = yol.to_string_lossy().replace('\\', "/");
    let item = app.session.execute("file.newRavenScene", json!({"path": yol_metni})).map_err(|e| e.to_string())?["item"].clone();
    let dizi = app.session.execute("file.newSequence", json!({"name": ad, "fromItem": item})).map_err(|e| e.to_string())?;
    // Her Raven sahnesi zaman çizelgesinde ayrı bir klip olsun: görüntü izi sahne sınırlarından kesilir, ses tek parça
    // kalır (müzik bölünmez). Böylece sahnelere tek tek geçiş, efekt ve keyframe eklenebilir.
    let kesim = sahne_sinirlari(&yol);
    for sn in &kesim {
        let _ = app.session.execute("timeline.razor", json!({"seconds": sn, "track": "V1"}));
    }
    video_sekmesine_gec(app);
    Ok(json!({"item": item, "sequence": dizi["sequence"], "existing": false, "scenes": kesim.len() + 1}))
}

/// Raven projesindeki sahnelerin başladığı anlar (ilk sahne hariç, sıralı, tekrarsız, sürenin içinde).
fn sahne_sinirlari(yol: &Path) -> Vec<f64> {
    let Ok(p) = raven_model::Proje::oku(yol) else { return Vec::new() };
    let son = p.sahneler.iter().map(|s| s.bas + s.sure).fold(0.0_f64, f64::max);
    let mut v: Vec<f64> = p.sahneler.iter().map(|s| s.bas).filter(|&b| b > 0.05 && b < son - 0.05).collect();
    v.sort_by(f64::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < 0.05);
    v
}

/// Projesi olmayan bir videoyu yeni editörde açar: MP4 içe aktarılır ve onunla bir dizi kurulur.
fn videoyu_ac(app: &mut FilmcraftApp, yol: &Path, ad: &str) -> Result<Value, String> {
    video_sekmesine_gec(app);
    let yol_metni = yol.to_string_lossy().replace('\\', "/");
    if app.project_open() {
        let var = app.session.project.items.values().find_map(|i| match i.as_media().map(|m| &m.media) {
            Some(filmcraft_project::MediaRef::File { path }) if ayni_yol(app, path, yol) => Some(i.id),
            _ => None,
        });
        if let Some(item) = var {
            let dizi = app.session.project.sequences().find(|q| q.as_sequence().is_some_and(|s| s.video_tracks.iter().any(|t| t.items.iter().any(|c| c.item == item)))).map(|q| q.id);
            if let Some(dizi) = dizi {
                return app.session.execute("sequence.open", json!({"item": dizi.0})).map_err(|e| e.to_string());
            }
        }
    }
    proje_hazirla(app, ad)?;
    let r = app.session.execute("file.import", json!({"paths": [yol_metni]})).map_err(|e| e.to_string())?;
    let item = r["items"].get(0).cloned().ok_or_else(|| tlf!("Could not import {ad}: {errors}", ad, errors = r["errors"]))?;
    let dizi = app.session.execute("file.newSequence", json!({"name": ad, "fromItem": item})).map_err(|e| e.to_string())?;
    video_sekmesine_gec(app);
    Ok(dizi)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gecici(ad: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("raven_kitaplik_{ad}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// "Düzenle": Video sekmesine geçer, sahneyi klip olarak ekler ve diziye koyar; ikinci kez eklemez.
    #[test]
    fn duzenle_sahneyi_bir_kez_ekler() {
        let d = gecici("duzenle");
        let mut p = raven_model::Proje::bos("Deneme", 64, 36, 25.0);
        p.sahneler = vec![kutuphane::sahne("s01", "sahne 1", 0.0, 2.0, vec![])];
        let yol = d.join(format!("Deneme{}", raven_model::UZANTI));
        p.yaz(&yol).expect("proje yazılır");
        let mut app = FilmcraftApp::new(filmcraft_engine::Session::default(), &egui::Context::default());
        app.raven = super::super::Raven::kabuk(false);
        app.raven.sekme = Sekme::Kitaplik;
        let r = projeyi_ac(&mut app, &yol).expect("açılır");
        assert_eq!(app.raven.sekme, Sekme::Video);
        assert_eq!(r["existing"], json!(false));
        let say = |app: &FilmcraftApp| app.session.project.items.values().filter(|i| matches!(i.as_media().map(|m| &m.media), Some(filmcraft_project::MediaRef::Generator(filmcraft_media::Generator::RavenScene { .. })))).count();
        assert_eq!(say(&app), 1);
        let q = app.session.active_sequence().expect("dizi açık");
        assert_eq!(q.video_tracks[0].items.len(), 1, "klip zaman çizelgesinde");
        app.raven.sekme = Sekme::Kitaplik;
        let r2 = projeyi_ac(&mut app, &yol).expect("yeniden açılır");
        assert_eq!(r2["existing"], json!(true));
        assert_eq!(say(&app), 1, "aynı sahne ikinci kez eklenmez");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sahneler_ayri_klip_olur() {
        let d = gecici("sahneler");
        let mut p = raven_model::Proje::bos("Uc", 64, 36, 25.0);
        p.sahneler = vec![
            kutuphane::sahne("s01", "a", 0.0, 2.0, vec![]),
            kutuphane::sahne("s02", "b", 2.0, 1.5, vec![]),
            kutuphane::sahne("s03", "c", 3.5, 2.5, vec![]),
        ];
        let yol = d.join(format!("Uc{}", raven_model::UZANTI));
        p.yaz(&yol).expect("proje yazılır");
        assert_eq!(sahne_sinirlari(&yol), vec![2.0, 3.5]);
        let mut app = FilmcraftApp::new(filmcraft_engine::Session::default(), &egui::Context::default());
        app.raven = super::super::Raven::kabuk(false);
        let r = projeyi_ac(&mut app, &yol).expect("açılır");
        assert_eq!(r["scenes"], json!(3));
        let q = app.session.active_sequence().expect("dizi açık");
        assert_eq!(q.video_tracks[0].items.len(), 3, "her sahne ayrı klip");
        // Kesilmiş ama dokunulmamış sahneler hâlâ saf Raven: hızlı motor kullanılabilir.
        let (sahne, sure) = super::super::hizli_aktar::saf_raven(&app).expect("saf Raven dizisi");
        assert_eq!(sahne.file_name(), yol.file_name());
        assert!((sure - 6.0).abs() < 0.05, "süre {sure}");
        // Bir klibe efekt eklenince artık saf değil: FilmCraft'ın dışa aktarması kullanılır.
        let klip = app.session.active_sequence().unwrap().video_tracks[0].items[1].id.0;
        app.session.execute("effects.apply", json!({"clips": [klip], "effect": "Gaussian Blur"})).expect("efekt eklenir");
        assert!(super::super::hizli_aktar::saf_raven(&app).is_none(), "efektli dizi saf değil");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn short_dikey_videodur() {
        let mut k = Kayit {
            anahtar: String::new(),
            ad: String::new(),
            yol: PathBuf::new(),
            kategori: String::new(),
            gizli: false,
            boyut: Some((1080, 1920)),
            degisme: std::time::SystemTime::UNIX_EPOCH,
            proje: None,
            mb: 0.0,
            studyo: None,
            kapak: None,
            mp4_var: true,
            sure: None,
            izle: None,
        };
        assert!(short_mu(&k));
        k.boyut = Some((1920, 1080));
        assert!(!short_mu(&k));
    }
}
