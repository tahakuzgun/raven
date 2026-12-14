//! Kütüphane: solda kanal ve kategori ağacı (kullanıcı açar, adlandırır, kartı sürükleyip bırakır),
//! sağda projeler ve videolar kategorilere göre. Aynı işleri yapay zekâ `raven kategori/tasi` ile yapar.

use super::Istek;
use super::tema::{self, simge};
use crate::betik::Betikler;
use crate::calisma::{Calisma, hedef_boyutu, kok};
use crate::kutuphane::{self, Kayit, Sablon, altinda};
use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, Sense, Stroke, Ui, Vec2, pos2};
use eframe::egui_wgpu::RenderState;
use raven_gpu::{Cizici, pencresiz};
use raven_model::dizin::Dizin;
use raven_sahne::Cizim;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

mod kart;

/// Yatay video kartının ve Shorts (dikey) kartının resim alanı.
const RESIM: Vec2 = Vec2::new(236.0, 133.0);
const DIK: Vec2 = Vec2::new(156.0, 272.0);

/// Dikey videolar Shorts sayılır.
fn short_mu(k: &Kayit) -> bool {
    k.boyut.is_some_and(|(w, h)| h > w)
}

/// Sürüklenen kategori satırı (kartlardan ayrı tür: karışmasınlar).
struct KategoriYuku(String);

/// Soldaki ağacın hâli: kapattığın kapalı, seçtiğin seçili gelir.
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

enum Pencere {
    YeniProje(Sablon, String, bool),
    Kopya(PathBuf, String),
    YeniKategori(String, String, bool),
    Adlandir(String, String, bool),
    SilOnay(String),
    /// MP4'ü olmayan eski video: kapağı program içinde büyük gösterilir.
    Kapak(String, egui::TextureHandle),
}

struct Bekleyen {
    c: Calisma,
    cizimler: Vec<Cizim>,
    betikler: Betikler,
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
    resimler: HashMap<PathBuf, Option<egui::TextureHandle>>,
    bekleyen: Option<Bekleyen>,
    video_istek: Sender<PathBuf>,
    video_gelen: Receiver<(PathBuf, Option<egui::ColorImage>)>,
    pencere: Option<Pencere>,
    suruklenen: Option<String>,
    /// Açılış animasyonu oynarken ağır iş (küçük resim) başlatılmaz.
    pub beklet: bool,
    /// Dosyadaki ağaç hâli; None means no saved tree exists yet.
    kayitli: Option<Gorunum>,
    /// Kart ve satır hareketleri.
    canli: kart::Canli,
    /// En son çizilen görünüm: değişince kartlar yeniden belirir.
    gosterilen: (Secim, Option<bool>, String),
    /// Yeni açılan dal -> açıldığı an (satırları kayarak gelir).
    acilma: HashMap<String, std::time::Instant>,
    odakli: bool,
    son_tarama: std::time::Instant,
    /// Düzenlemeye hazırlanan video (arka planda kesimler bulunur).
    hazirlanan: Option<Receiver<anyhow::Result<PathBuf>>>,
    /// Hazırlanan kartın anahtarı ve başlama anı.
    hazirlanan_is: Option<(String, std::time::Instant)>,
    /// Yeni proje ya da yeni stüdyo işi belirdi: liste yenilenir.
    degisti: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// Videonun 3. saniyesinden küçük resim (diske yazmadan, arka planda). Resim dosyasıysa doğrudan küçültülür.
/// Kenar dolgusu yoktur: dikey videonun resmi dikey gelir.
fn video_karesi(yol: &Path) -> Option<egui::ColorImage> {
    let (en, boy) = (RESIM.x as u32, DIK.y as u32);
    if yol.extension().is_some_and(|e| e.eq_ignore_ascii_case("jpg")) {
        let r = image::open(yol).ok()?.thumbnail(en, boy).into_rgba8();
        return Some(egui::ColorImage::from_rgba_unmultiplied([r.width() as usize, r.height() as usize], &r));
    }
    let (vw, vh) = raven_model::dizin::video_boyutu(yol).unwrap_or((16, 9));
    let k = (en as f32 / vw as f32).min(boy as f32 / vh as f32);
    let (w, h) = (((vw as f32 * k) as usize).max(2) & !1, ((vh as f32 * k) as usize).max(2) & !1);
    let c = pencresiz(&mut std::process::Command::new("ffmpeg"))
        .args(["-v", "error", "-nostdin", "-ss", "3", "-i"])
        .arg(yol)
        .args(["-frames:v", "1", "-vf", &format!("scale={w}:{h}"), "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
        .output()
        .ok()?;
    (c.stdout.len() == w * h * 4).then(|| egui::ColorImage::from_rgba_unmultiplied([w, h], &c.stdout))
}

impl Kitaplik {
    pub fn yeni(ctx: &egui::Context) -> Kitaplik {
        let (gonder, gelen) = channel();
        let (video_istek, rx) = channel::<PathBuf>();
        let (tx, video_gelen) = channel();
        let c = ctx.clone();
        std::thread::spawn(move || {
            for yol in rx {
                let k = video_karesi(&yol);
                if tx.send((yol, k)).is_err() {
                    break;
                }
                c.request_repaint();
            }
        });
        let c = ctx.clone();
        let degisti = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let bayrak = degisti.clone();
        std::thread::spawn(move || {
            let git = raven_model::oturum::veri_klasoru().join("git.json");
            let mut vardi = false;
            let imza = || {
                let projeler: BTreeSet<_> = std::fs::read_dir(crate::kutuphane::proje_klasoru())
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|d| d.path().is_dir())
                    .map(|d| (d.path(), d.metadata().and_then(|m| m.modified()).ok()))
                    .collect();
                projeler
            };
            let (mut eski, mut tur) = (imza(), 0u32);
            loop {
                std::thread::sleep(std::time::Duration::from_millis(400));
                let var = git.exists();
                if var && !vardi {
                    c.request_repaint();
                }
                vardi = var;
                tur += 1;
                if tur.is_multiple_of(8) {
                    let yeni = imza();
                    if yeni != eski {
                        eski = yeni;
                        bayrak.store(true, std::sync::atomic::Ordering::Relaxed);
                        c.request_repaint();
                    }
                }
            }
        });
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
            resimler: HashMap::new(),
            bekleyen: None,
            video_istek,
            video_gelen,
            pencere: None,
            suruklenen: None,
            beklet: false,
            kayitli: std::fs::read_to_string(gorunum_dosyasi()).ok().and_then(|s| serde_json::from_str(&s).ok()),
            canli: kart::Canli::yeni(ctx),
            gosterilen: (Secim::Hepsi, None, String::new()),
            acilma: HashMap::new(),
            odakli: true,
            son_tarama: std::time::Instant::now(),
            hazirlanan: None,
            hazirlanan_is: None,
            degisti,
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

    pub fn yenile(&mut self, ctx: &egui::Context) {
        self.taraniyor = true;
        self.son_tarama = std::time::Instant::now();
        let (tx, c) = (self.gonder.clone(), ctx.clone());
        std::thread::spawn(move || {
            let d = Dizin::oku(&kok());
            let k = kutuphane::kayitlar(&kutuphane::tara(), &d);
            let _ = tx.send((k, d));
            c.request_repaint();
        });
        self.bekleyen = None;
    }

    /// Kategori değişikliğinden sonra dosyaları yeniden taramadan listeyi tazeler.
    fn uygula(&mut self, ctx: &egui::Context, sonuc: anyhow::Result<()>, istekler: &mut Vec<Istek>) {
        match sonuc {
            Ok(()) => self.yenile(ctx),
            Err(e) => istekler.push(Istek::Hata(format!("{e:#}"))),
        }
    }

    /// Proje küçük resmi: kare başına bir adım, hiç beklemeden.
    fn proje_resmi(&mut self, ctx: &egui::Context, cizici: &mut Cizici, yol: Option<PathBuf>) {
        if self.bekleyen.is_none()
            && let Some(yol) = yol
        {
            match Calisma::ac(&yol) {
                Ok(c) => {
                    cizici.kaynak_ayarla(c.cozucu());
                    let mut betikler = Betikler::yeni(false);
                    betikler.proje_ayarla(&c.dizin);
                    let sure = c.proje.sure();
                    let t = (sure * if sure > 30.0 { 0.2 } else { 0.25 }).min((sure - 0.1).max(0.0));
                    let cizimler = raven_model::degerlendir(&c.proje, t, &mut betikler).cizimler;
                    self.bekleyen = Some(Bekleyen { c, cizimler, betikler });
                }
                Err(_) => {
                    self.resimler.insert(yol, None);
                }
            }
        }
        let Some(b) = &mut self.bekleyen else { return };
        b.betikler.yokla();
        let (w, h) = hedef_boyutu(&b.c.proje, if b.c.proje.yukseklik > b.c.proje.genislik { 150 } else { 472 });
        let (hazir, toplam) = cizici.hazirlik(&b.cizimler, b.c.boyut(), w);
        if hazir < toplam {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
            return;
        }
        let hedef = cizici.hedef(w, h);
        let arka = raven_model::renk(if b.c.proje.arka.is_empty() { "#000000" } else { &b.c.proje.arka });
        cizici.ciz(&b.cizimler, b.c.boyut(), &hedef, arka);
        let doku = cizici.oku(&hedef).ok().map(|mut rgba| {
            rgba.chunks_exact_mut(4).for_each(|p| p[3] = 255);
            ctx.load_texture(b.c.yol.to_string_lossy(), egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba), egui::TextureOptions::LINEAR)
        });
        self.resimler.insert(b.c.yol.clone(), doku);
        self.bekleyen = None;
        // Büyük dokular küçük resim için yüklendi: hemen bırak.
        cizici.unut();
        ctx.request_repaint();
    }

    pub fn ciz(&mut self, ui: &mut Ui, _rs: &RenderState, cizici: &mut Cizici) -> Vec<Istek> {
        let mut istekler = Vec::new();
        let ctx = ui.ctx().clone();
        while let Ok((l, d)) = self.gelen.try_recv() {
            // Yalnız ilk kez: sonradan hepsini kapattıysan öyle kalır.
            if self.kayitli.is_none() {
                self.acik = l.iter().filter(|k| !k.gizli).map(|k| k.kategori.split('/').next().unwrap_or("").to_string()).collect();
            }
            // Değişen projenin küçük resmi yeniden çizilir (video yapılırken kart canlı kalsın).
            for k in l.iter().filter(|k| k.proje.is_some()) {
                if self.liste.iter().any(|e| e.yol == k.yol && e.degisme != k.degisme) {
                    self.resimler.remove(&k.yol);
                }
            }
            self.liste = l;
            self.dizin = d;
            self.taraniyor = false;
        }
        while let Ok((yol, resim)) = self.video_gelen.try_recv() {
            let doku = resim.map(|r| ctx.load_texture(yol.to_string_lossy(), r, egui::TextureOptions::LINEAR));
            self.resimler.insert(yol, doku);
        }
        self.canli.topla(&ctx);
        if self.degisti.load(std::sync::atomic::Ordering::Relaxed) {
            // Sık kayıt yapılırken en çok 8 saniyede bir yeniden taranır.
            if self.son_tarama.elapsed().as_secs() >= 8 {
                self.degisti.store(false, std::sync::atomic::Ordering::Relaxed);
                self.yenile(&ctx);
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs(2));
            }
        }
        if let Some(r) = &self.hazirlanan
            && let Ok(sonuc) = r.try_recv()
        {
            self.hazirlanan = None;
            self.hazirlanan_is = None;
            self.yenile(&ctx);
            match sonuc {
                Ok(p) => istekler.push(Istek::Ac(p)),
                Err(e) => istekler.push(Istek::Hata(format!("{e:#}"))),
            }
        }
        let odakli = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if odakli && !self.odakli && self.son_tarama.elapsed().as_secs() > 15 {
            self.yenile(&ctx);
        }
        self.odakli = odakli;
        let simdi = (self.secim.clone(), self.dikey, self.arama.clone());
        if simdi != self.gosterilen {
            self.gosterilen = simdi;
            self.canli.gecis = std::time::Instant::now();
        }
        self.canli.sira = 0;
        self.gorunumu_kaydet();
        egui::Panel::left("kategoriler").resizable(true).default_size(250.0).size_range(200.0..=420.0).frame(egui::Frame::new().fill(tema::PANEL).inner_margin(10)).show(ui, |ui| self.agac(ui, &mut istekler));
        let mut resimsiz = None;
        egui::CentralPanel::default().frame(egui::Frame::new().fill(tema::ZEMIN).inner_margin(20)).show(ui, |ui| {
            self.ust_satir(ui);
            ui.add_space(10.0);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.icerik(ui, &mut resimsiz, &mut istekler));
        });
        if !self.beklet {
            self.proje_resmi(&ctx, cizici, resimsiz);
        }
        self.pencereler(&ctx, &mut istekler);
        // Sürüklenen kartın adı farenin yanında.
        if let Some(a) = &self.suruklenen {
            if let Some(p) = ctx.input(|i| i.pointer.latest_pos())
                && ctx.input(|i| i.pointer.primary_down())
            {
                let boya = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("surukleme")));
                let ad = a.rsplit('/').next().unwrap_or(a).to_string();
                let yazi = boya.layout_no_wrap(ad, tema::kalin(12.5), tema::YAZI);
                let r = Rect::from_min_size(p + Vec2::new(14.0, 10.0), yazi.size() + Vec2::new(18.0, 10.0));
                boya.rect_filled(r, CornerRadius::same(8), Color32::from_rgb(70, 58, 140));
                boya.galley(r.min + Vec2::new(9.0, 5.0), yazi, tema::YAZI);
                ctx.request_repaint();
            } else {
                self.suruklenen = None;
            }
        }
        istekler
    }

    /// Kategori ağacı: görünen öğelerin kategorileri + elle açılanlar, üstleriyle.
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
        if self.liste.is_empty() || super::SESSIZ.load(std::sync::atomic::Ordering::Relaxed) {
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
            let s = short_mu(k) as usize;
            ekle(&k.kategori, s, 1 - s);
        }
        for k in &self.dizin.kategoriler {
            ekle(k, 0, 0);
        }
        m
    }

    /// "Shorts" ve "Yatay" satırları: bir kategorinin (ya da hepsinin) iki video türü.
    fn tur_satirlari(&mut self, ui: &mut Ui, derinlik: usize, secim: &Secim, sayilar: (usize, usize), birakilan: &mut Option<(String, String)>) {
        for (short, ad, n) in [(true, "Shorts", sayilar.0), (false, "Yatay", sayilar.1)] {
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
                && egui::DragAndDrop::has_payload_of_type::<String>(ui.ctx())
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
        let mut sira_degisti: Option<Vec<String>> = None;
        let sirali = self.sirali(&veri);
        let tasinan = egui::DragAndDrop::payload::<KategoriYuku>(ui.ctx()).map(|y| y.0.clone());
        if satir(ui, 0, None, None, super::metin("all"), gorunen, self.secim == Secim::Hepsi && self.dikey.is_none()).clicked() {
            self.secim = Secim::Hepsi;
            self.dikey = None;
        }
        self.tur_satirlari(ui, 1, &Secim::Hepsi, (shortlar, gorunen - shortlar), &mut birakilan);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            tema::baslik(ui, "PROJECTS");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if tema::simge_dugme(ui, simge::ARTI, super::metin("new_category"), false).clicked() {
                    self.pencere = Some(Pencere::YeniKategori(String::new(), String::new(), true));
                }
            });
        });
        egui::ScrollArea::vertical().id_salt("agac").max_height(ui.available_height()).auto_shrink([false, false]).show(ui, |ui| {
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
                            self.acilma.insert(yol.clone(), std::time::Instant::now());
                        }
                    } else {
                        self.secim = secim.clone();
                        self.dikey = None;
                        if self.acik.insert(yol.clone()) {
                            self.acilma.insert(yol.clone(), std::time::Instant::now());
                        }
                    }
                }
                y.dnd_set_drag_payload(KategoriYuku(yol.clone()));
                match &tasinan {
                    // Kategori sürükleniyor: yalnız aynı düzeydeki kardeşin üstüne ya da altına bırakılır.
                    Some(t) => {
                        let ust = |k: &str| k.rsplit_once('/').map_or("", |x| x.0).to_string();
                        if t != yol && ust(t) == ust(yol) && y.contains_pointer() {
                            let once = ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| p.y < y.rect.center().y);
                            let cizgi_y = if once { y.rect.top() } else { y.rect.bottom() };
                            ui.painter().hline(y.rect.x_range(), cizgi_y, Stroke::new(2.5, tema::KEHRIBAR));
                            if y.dnd_release_payload::<KategoriYuku>().is_some() {
                                let mut kardes: Vec<String> = sirali.iter().filter(|k| ust(k) == ust(yol) && *k != t).cloned().collect();
                                let yer = kardes.iter().position(|k| k == yol).map_or(kardes.len(), |i| if once { i } else { i + 1 });
                                kardes.insert(yer, t.clone());
                                sira_degisti = Some(kardes);
                            }
                        }
                    }
                    None => {
                        if y.dnd_hover_payload::<String>().is_some() {
                            ui.painter().rect_stroke(y.rect, CornerRadius::same(7), Stroke::new(1.5, tema::CAM), egui::StrokeKind::Inside);
                        }
                        if let Some(a) = y.dnd_release_payload::<String>() {
                            birakilan = Some(((*a).clone(), yol.clone()));
                        }
                    }
                }
                y.context_menu(|ui| {
                    if ui.button(super::metin("add_subcategory")).clicked() {
                        self.pencere = Some(Pencere::YeniKategori(yol.clone(), String::new(), true));
                        ui.close();
                    }
                    if ui.button(super::metin("rename")).clicked() {
                        self.pencere = Some(Pencere::Adlandir(yol.clone(), yol.clone(), true));
                        ui.close();
                    }
                    if ui.button(super::metin("remove_category")).clicked() {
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
        if let Some(kardes) = sira_degisti {
            // Dosyaları yeniden taramaya gerek yok: sıra hemen görünür.
            self.dizin.sirala(&kardes);
            if let Err(e) = kutuphane::kategori_sirala(&kardes) {
                istekler.push(Istek::Hata(format!("{e:#}")));
            }
        }
        // Sürüklenen kategorinin adı farenin yanında.
        if let Some(t) = &tasinan
            && let Some(p) = ui.input(|i| i.pointer.latest_pos())
        {
            let boya = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("kategori_surukleme")));
            let yazi = boya.layout_no_wrap(t.rsplit('/').next().unwrap_or(t).to_string(), tema::kalin(12.5), tema::YAZI);
            let r = Rect::from_min_size(p + Vec2::new(14.0, 8.0), yazi.size() + Vec2::new(18.0, 10.0));
            boya.rect_filled(r, CornerRadius::same(8), Color32::from_rgb(70, 58, 140));
            boya.galley(r.min + Vec2::new(9.0, 5.0), yazi, tema::YAZI);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
    }

    fn ust_satir(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.arama).hint_text(super::metin("search")).desired_width(300.0).margin(Vec2::new(10.0, 7.0)));
            ui.add_space(8.0);
            if self.hazirlanan.is_some() {
                ui.spinner();
                let metin = if super::metin("language") == "Language" { "Preparing to edit: separating scenes…" } else { "Düzenlemeye hazırlanıyor: sahneler ayrılıyor…" };
                ui.label(egui::RichText::new(metin).color(tema::KEHRIBAR).size(12.5));
            }
            if self.taraniyor {
                ui.spinner();
                ui.label(egui::RichText::new(super::metin("scanning")).color(tema::SONUK).size(12.0));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(super::metin("refresh")).clicked() {
                    self.yenile(ui.ctx());
                }
                ui.menu_button(egui::RichText::new(super::metin("new_project")).font(tema::kalin(13.0)).color(tema::CAM), |ui| {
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

    fn icerik(&mut self, ui: &mut Ui, resimsiz: &mut Option<PathBuf>, istekler: &mut Vec<Istek>) {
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
            ui.label(egui::RichText::new(if self.taraniyor { super::metin("scan_videos") } else { super::metin("empty_library") }).color(tema::SONUK));
            return;
        }
        // Kategori başlıkları altında önce Shorts, sonra yatay; her birinde projeler önce, sonra en yeni video.
        // Gruplar soldaki ağaçla aynı sırada dizilir.
        let agac_sirasi: HashMap<String, usize> = self.sirali(&self.agac_verisi()).into_iter().enumerate().map(|(i, k)| (k, i)).collect();
        secilen.sort_by(|a, b| agac_sirasi.get(&a.kategori).cmp(&agac_sirasi.get(&b.kategori)).then_with(|| a.kategori.cmp(&b.kategori)).then(short_mu(b).cmp(&short_mu(a))).then(b.proje.is_some().cmp(&a.proje.is_some())).then(b.degisme.cmp(&a.degisme)));
        let mut i = 0;
        while i < secilen.len() {
            let kat = secilen[i].kategori.clone();
            let son = i + secilen[i..].iter().take_while(|k| k.kategori == kat).count();
            let alfa = self.canli.belirme(self.canli.sira);
            ui.horizontal(|ui| {
                ui.set_opacity(alfa);
                ui.label(egui::RichText::new(kat.replace('/', "  ›  ")).font(tema::kalin(14.5)));
                ui.label(egui::RichText::new((son - i).to_string()).color(tema::SONUK).size(12.0));
            });
            for short in [true, false] {
                let grup: Vec<&Kayit> = secilen[i..son].iter().filter(|k| short_mu(k) == short).collect();
                if grup.is_empty() {
                    continue;
                }
                ui.add_space(6.0);
                ui.label(egui::RichText::new(format!("{}  {}", if short { "Shorts" } else { "Yatay" }, grup.len())).color(if short { tema::KEHRIBAR } else { tema::CAM }).font(tema::kalin(12.0)));
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(14.0, 16.0);
                    for k in grup {
                        self.kart(ui, k, resimsiz, istekler);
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
        let m = egui::Modal::new(egui::Id::unique("kitaplik_penceresi")).show(ctx, |ui| {
            ui.set_width(380.0);
            // Başlık + tek satır giriş + onay düğmesi; Enter da onaylar.
            let giris = |ui: &mut Ui, baslik: &str, ipucu: &str, ad: &mut String, odak: &mut bool, dugme: &str| -> bool {
                ui.label(egui::RichText::new(baslik).font(tema::kalin(15.0)));
                ui.add_space(6.0);
                let k = ui.add(egui::TextEdit::singleline(ad).hint_text(ipucu).desired_width(f32::INFINITY).margin(Vec2::new(10.0, 8.0)));
                if std::mem::take(odak) {
                    k.request_focus();
                }
                ui.add_space(8.0);
                (tema::ana_dugme(ui, "", dugme, tema::MOR).clicked() || k.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) && !ad.trim().is_empty()
            };
            match &mut pencere {
                Pencere::Kapak(ad, doku) => {
                    let boy = doku.resolution_vec2();
                    let ekran = ui.ctx().content_rect();
                    let k = (ekran.width() * 0.6 / boy.x).min(ekran.height() * 0.68 / boy.y).min(2.0);
                    ui.set_width((boy.x * k).max(380.0));
                    ui.label(egui::RichText::new(ad.as_str()).font(tema::kalin(15.0)));
                    ui.add_space(6.0);
                    ui.vertical_centered(|ui| ui.add(egui::Image::new((doku.id(), boy * k)).corner_radius(8)));
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(format!("Bu eski videonun MP4'ü yok. İstersen bu konuşmada \"{ad} MP4'ünü çıkar\" de.")).color(tema::SONUK));
                }
                Pencere::YeniProje(sablon, ad, odak) => {
                    if giris(ui, "Yeni proje", "Proje adı", ad, odak, "Oluştur") {
                        match kutuphane::yeni(ad, *sablon) {
                            Ok(p) => {
                                // Seçili kategori varsa proje oraya gider.
                                if let Secim::Kategori(c) = &self.secim {
                                    let _ = kutuphane::tasi(&raven_model::dizin::anahtar(&kok(), &p), c);
                                }
                                istekler.push(Istek::Ac(p));
                            }
                            Err(e) => istekler.push(Istek::Hata(format!("{e:#}"))),
                        }
                        bitti = true;
                    }
                }
                Pencere::Kopya(yol, ad) => {
                    let mut odak = false;
                    if giris(ui, "Kopyanın adı", "", ad, &mut odak, "Kopyala") {
                        match kutuphane::kopyala(yol, ad) {
                            Ok(p) => istekler.push(Istek::Ac(p)),
                            Err(e) => istekler.push(Istek::Hata(format!("{e:#}"))),
                        }
                        bitti = true;
                    }
                }
                Pencere::YeniKategori(ust, ad, odak) => {
                    let baslik = if ust.is_empty() { "Yeni kanal ya da kategori".to_string() } else { format!("{ust} altına") };
                    if giris(ui, &baslik, "Example: Vertical Project", ad, odak, "Ekle") {
                        let tam = if ust.is_empty() { ad.clone() } else { format!("{ust}/{ad}") };
                        sonuc = Some(kutuphane::kategori_ekle(&tam));
                        self.acik.insert(ust.clone());
                        bitti = true;
                    }
                }
                Pencere::Adlandir(eski, yeni, odak) => {
                    if giris(ui, "Yeni ad (yolunu değiştirirsen taşınır)", "", yeni, odak, "Değiştir") {
                        sonuc = Some(kutuphane::kategori_adlandir(eski, yeni));
                        self.secim = Secim::Hepsi;
                        bitti = true;
                    }
                }
                Pencere::SilOnay(k) => {
                    ui.label(egui::RichText::new(format!("\"{k}\" kategorisi kaldırılsın mı?")).font(tema::kalin(15.0)));
                    ui.label("İçindekiler bir üst kategoriye geçer. Hiçbir dosya silinmez.");
                    ui.add_space(8.0);
                    if tema::ana_dugme(ui, "", "Kaldır", tema::HATA).clicked() {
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
    let algi = if tur.is_some() { Sense::click() } else { Sense::click_and_drag() };
    let (r, y) = ui.allocate_exact_size(Vec2::new(ui.available_width(), if tur.is_some() { 25.0 } else { 29.0 }), algi);
    let h = ui.ctx().animate_bool_with_time(y.id, y.hovered() || secili, 0.12);
    ui.painter().rect_filled(r, CornerRadius::same(7), tema::KART2.gamma_multiply(h * if secili { 1.0 } else { 0.6 }));
    if secili {
        ui.painter().rect_filled(Rect::from_min_size(r.min + Vec2::new(0.0, 7.0), Vec2::new(3.0, 15.0)), CornerRadius::same(2), tema::MOR);
    }
    let x = r.left() + 8.0 + derinlik as f32 * 16.0;
    if let Some(acik) = ok {
        ui.painter().text(pos2(x + 5.0, r.center().y), Align2::CENTER_CENTER, if acik { "\u{E70D}" } else { "\u{E76C}" }, tema::simge_font(9.0), tema::SONUK);
    }
    if let Some(short) = tur {
        // Shorts: dik, yatay: yatık küçük çerçeve.
        let boy = if short { Vec2::new(7.0, 12.0) } else { Vec2::new(13.0, 8.0) };
        let renk = if short { tema::KEHRIBAR } else { tema::CAM };
        ui.painter().rect_stroke(Rect::from_center_size(pos2(x + 6.0, r.center().y), boy), CornerRadius::same(2), Stroke::new(1.3, renk.gamma_multiply(0.85)), egui::StrokeKind::Inside);
    }
    let font = if derinlik == 0 { tema::kalin(13.0) } else if tur.is_some() { tema::font(12.5) } else { tema::font(13.0) };
    let boya = ui.painter().with_clip_rect(Rect::from_min_max(r.min, pos2(r.right() - 36.0, r.bottom())));
    boya.text(pos2(x + 16.0, r.center().y), Align2::LEFT_CENTER, ad, font, if secili || derinlik == 0 { tema::YAZI } else { tema::SONUK });
    ui.painter().text(pos2(r.right() - 9.0, r.center().y), Align2::RIGHT_CENTER, sayi.to_string(), tema::font(11.0), tema::SONUK);
    y
}

pub fn goster(yol: &Path) {
    let _ = std::process::Command::new("explorer").arg("/select,").arg(yol).spawn();
}
