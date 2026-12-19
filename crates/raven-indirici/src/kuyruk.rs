//! İndirme kuyruğu: aynı anda en çok iki iş çalışır, gerisi sırada bekler. Her öğenin
//! durumu (bekliyor, hazırlanıyor, iniyor %, bitti, hata, iptal) paylaşılan bir listede
//! tutulur; ilerleme gelince egui bağlamı uyandırılır.

use crate::ayar::IndirmeAyar;
use crate::indir::{self, Olay};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;

/// Aynı anda çalışabilecek indirme sayısı.
pub const EN_COK_ISCI: usize = 2;

type Paylasilan = (Mutex<Ic>, Condvar);

#[derive(Clone, Debug, PartialEq)]
pub enum Durum {
    Bekliyor,
    Hazirlaniyor,
    Iniyor { yuzde: f32, hiz: Option<f64>, kalan: Option<u64> },
    Bitti { dosyalar: Vec<PathBuf> },
    Hata { mesaj: String },
    Iptal,
}

impl Durum {
    pub fn bitmis_mi(&self) -> bool {
        matches!(self, Durum::Bitti { .. } | Durum::Hata { .. } | Durum::Iptal)
    }
    pub fn calisiyor_mu(&self) -> bool {
        matches!(self, Durum::Hazirlaniyor | Durum::Iniyor { .. })
    }
}

#[derive(Clone, Debug)]
pub struct OgeGorunum {
    pub id: u64,
    pub url: String,
    pub baslik: String,
    pub durum: Durum,
    pub klasor: PathBuf,
}

struct Oge {
    id: u64,
    ayar: IndirmeAyar,
    baslik: String,
    durum: Durum,
    iptal: Arc<AtomicBool>,
}

struct Ic {
    ogeler: Vec<Oge>,
    sonraki_id: u64,
    kapan: bool,
}

#[cfg(feature = "panel")]
type Uyandir = Option<(egui::Context, u64)>;
#[cfg(not(feature = "panel"))]
type Uyandir = ();

pub struct Kuyruk {
    ic: Arc<Paylasilan>,
    ctx: Arc<Mutex<Uyandir>>,
    isler: Mutex<Vec<JoinHandle<()>>>,
}

fn uyandir(ctx: &Mutex<Uyandir>) {
    #[cfg(feature = "panel")]
    if let Some((c, kare)) = ctx.lock().unwrap().as_ref() {
        if c.cumulative_pass_nr() <= kare.saturating_add(1) {
            c.request_repaint();
        }
    }
    #[cfg(not(feature = "panel"))]
    let _ = ctx;
}

fn uyandir_bir_kez(ctx: &Mutex<Uyandir>) {
    #[cfg(feature = "panel")]
    if let Some((c, _)) = ctx.lock().unwrap().as_ref() {
        c.request_repaint();
    }
    #[cfg(not(feature = "panel"))]
    let _ = ctx;
}

fn durum_yaz(ic: &Paylasilan, ctx: &Mutex<Uyandir>, id: u64, f: impl FnOnce(&mut Oge)) {
    {
        let mut g = ic.0.lock().unwrap();
        if let Some(o) = g.ogeler.iter_mut().find(|o| o.id == id) {
            f(o);
        }
    }
    uyandir(ctx);
}

fn durum_yaz_son(ic: &Paylasilan, ctx: &Mutex<Uyandir>, id: u64, f: impl FnOnce(&mut Oge)) {
    {
        let mut g = ic.0.lock().unwrap();
        if let Some(o) = g.ogeler.iter_mut().find(|o| o.id == id) {
            f(o);
        }
    }
    uyandir_bir_kez(ctx);
}

impl Kuyruk {
    /// İki iş parçacığıyla kuyruğu başlatır. Panel egui bağlamını `ctx_koy` ile verir.
    #[cfg(feature = "panel")]
    pub fn yeni(ctx: Option<egui::Context>) -> Arc<Self> {
        Self::baslat(ctx.map(|c| {
            let kare = c.cumulative_pass_nr();
            (c, kare)
        }))
    }

    #[cfg(not(feature = "panel"))]
    pub fn yeni(_ctx: Option<()>) -> Arc<Self> {
        Self::baslat(())
    }

    fn baslat(ctx: Uyandir) -> Arc<Self> {
        let ic: Arc<Paylasilan> = Arc::new((Mutex::new(Ic { ogeler: Vec::new(), sonraki_id: 1, kapan: false }), Condvar::new()));
        let ctx = Arc::new(Mutex::new(ctx));
        let mut isler = Vec::new();
        for _ in 0..EN_COK_ISCI {
            let ic2 = ic.clone();
            let ctx2 = ctx.clone();
            isler.push(std::thread::spawn(move || isci_dongu(ic2, ctx2)));
        }
        Arc::new(Self { ic, ctx, isler: Mutex::new(isler) })
    }

    #[cfg(feature = "panel")]
    pub fn ctx_koy(&self, ctx: egui::Context) {
        let kare = ctx.cumulative_pass_nr();
        let mut g = self.ctx.lock().unwrap();
        *g = Some((ctx, kare));
    }

    /// Kuyruğa yeni indirme ekler; başlangıçta başlık URL'dir, bilgi gelince güncellenir.
    pub fn ekle(&self, ayar: IndirmeAyar) -> u64 {
        let baslik = ayar.url.clone();
        let (m, cv) = &*self.ic;
        let mut g = m.lock().unwrap();
        let id = g.sonraki_id;
        g.sonraki_id += 1;
        g.ogeler.push(Oge { id, ayar, baslik, durum: Durum::Bekliyor, iptal: Arc::new(AtomicBool::new(false)) });
        cv.notify_all();
        drop(g);
        uyandir(&self.ctx);
        id
    }

    /// Ekranda göstermek için anlık kopya.
    pub fn anlik(&self) -> Vec<OgeGorunum> {
        let g = self.ic.0.lock().unwrap();
        g.ogeler
            .iter()
            .map(|o| OgeGorunum { id: o.id, url: o.ayar.url.clone(), baslik: o.baslik.clone(), durum: o.durum.clone(), klasor: o.ayar.hedef_klasor.clone() })
            .collect()
    }

    /// Bekleyen öğeyi iptal eder; ineni durdurur (alt süreç öldürülür).
    pub fn iptal(&self, id: u64) {
        let (m, _) = &*self.ic;
        let mut g = m.lock().unwrap();
        if let Some(o) = g.ogeler.iter_mut().find(|o| o.id == id) {
            o.iptal.store(true, Ordering::SeqCst);
            if matches!(o.durum, Durum::Bekliyor) {
                o.durum = Durum::Iptal;
            }
        }
        drop(g);
        uyandir(&self.ctx);
    }

    /// Bitmiş, hatalı ya da iptal edilmiş öğeyi listeden çıkarır.
    pub fn kaldir(&self, id: u64) {
        {
            let mut g = self.ic.0.lock().unwrap();
            g.ogeler.retain(|o| !(o.id == id && o.durum.bitmis_mi()));
        }
        uyandir(&self.ctx);
    }

    /// Bitmiş öğelerin hepsini listeden siler.
    pub fn bitmisleri_temizle(&self) {
        {
            let mut g = self.ic.0.lock().unwrap();
            g.ogeler.retain(|o| !o.durum.bitmis_mi());
        }
        uyandir(&self.ctx);
    }

    /// Kuyrukta iş kaldı mı.
    pub fn bos_mu(&self) -> bool {
        let g = self.ic.0.lock().unwrap();
        g.ogeler.is_empty() || g.ogeler.iter().all(|o| o.durum.bitmis_mi())
    }
}

impl Drop for Kuyruk {
    fn drop(&mut self) {
        let (m, cv) = &*self.ic;
        {
            let mut g = m.lock().unwrap();
            g.kapan = true;
            for o in &g.ogeler {
                if o.durum.calisiyor_mu() || matches!(o.durum, Durum::Bekliyor) {
                    o.iptal.store(true, Ordering::SeqCst);
                }
            }
            cv.notify_all();
        }
        if let Ok(mut isler) = self.isler.lock() {
            for h in isler.drain(..) {
                let _ = h.join();
            }
        }
    }
}

fn isci_dongu(ic: Arc<Paylasilan>, ctx: Arc<Mutex<Uyandir>>) {
    loop {
        let (id, ayar, iptal) = {
            let (m, cv) = &*ic;
            let mut g = m.lock().unwrap();
            loop {
                if g.kapan {
                    return;
                }
                if let Some(i) = g.ogeler.iter().position(|o| matches!(o.durum, Durum::Bekliyor)) {
                    g.ogeler[i].durum = Durum::Hazirlaniyor;
                    let o = &g.ogeler[i];
                    break (o.id, o.ayar.clone(), o.iptal.clone());
                }
                g = cv.wait(g).unwrap();
            }
        };
        uyandir(&ctx);
        let mut olay = |o: Olay| match o {
            Olay::Baslik(b) => durum_yaz(&ic, &ctx, id, |oge| oge.baslik = b),
            Olay::Ilerleme(i) => {
                let durum = if i.durum == "finished" {
                    Durum::Iniyor { yuzde: 100.0, hiz: i.hiz, kalan: Some(0) }
                } else {
                    Durum::Iniyor { yuzde: i.yuzde, hiz: i.hiz, kalan: i.kalan }
                };
                durum_yaz(&ic, &ctx, id, |oge| oge.durum = durum);
            }
            Olay::Dosya(_) => {}
        };
        let sonuc = indir::indir(&ayar, &iptal, &mut olay);
        let yeni = match sonuc {
            Ok(dosyalar) => Durum::Bitti { dosyalar },
            Err(e) => {
                let metin = format!("{e:#}");
                if iptal.load(Ordering::Relaxed) || metin.contains("iptal edildi") {
                    Durum::Iptal
                } else {
                    Durum::Hata { mesaj: metin }
                }
            }
        };
        durum_yaz_son(&ic, &ctx, id, |oge| oge.durum = yeni);
        // Boşta bekleyen işçi varsa uyandır (bu arada yeni öğe eklenmiş olabilir).
        ic.1.notify_all();
    }
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::ayar::{Cozunurluk, IndirmeAyar, Tur};

    #[test]
    fn iptal_ve_temizleme() {
        let k = Kuyruk::yeni(None);
        // Erişilemeyen yerel adres: işçiler hızla hata ya da iptal durumuna düşer.
        let mut a = IndirmeAyar::yeni("http://127.0.0.1:9/yok", Tur::Mp4, std::env::temp_dir().join("raven_indirici_test"));
        a.cozunurluk = Cozunurluk::P480;
        let id = k.ekle(a.clone());
        let id2 = k.ekle(a.clone());
        assert_ne!(id, id2);
        assert_eq!(k.anlik().len(), 2);
        k.iptal(id);
        k.iptal(id2);
        for _ in 0..200 {
            if k.bos_mu() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let liste = k.anlik();
        assert!(liste.iter().all(|o| o.durum.bitmis_mi()), "hepsi bitmeli: {liste:?}");
        k.bitmisleri_temizle();
        assert!(k.anlik().is_empty());
    }

    #[test]
    fn es_zamanli_siniri_ve_durumlar() {
        assert_eq!(EN_COK_ISCI, 2);
        assert!(Durum::Bitti { dosyalar: vec![] }.bitmis_mi());
        assert!(Durum::Hata { mesaj: "x".into() }.bitmis_mi());
        assert!(Durum::Iptal.bitmis_mi());
        assert!(Durum::Iniyor { yuzde: 1.0, hiz: None, kalan: None }.calisiyor_mu());
        assert!(!Durum::Bekliyor.bitmis_mi());
        assert!(!Durum::Bekliyor.calisiyor_mu());
    }
}
