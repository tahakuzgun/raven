//! Panelin arka plan işi: Python alt sürecini ayrı iş parçacığında çalıştırır, ilerlemeyi paylaşır.
//! Arayüz iş parçacığı bloklanmaz; olay geldikçe `ctx.request_repaint()` ile pencere uyandırılır.

use crate::bolme::{self, Satir};
use crate::model::{Ayar, Sonuc};
use crate::stt;
use anyhow::Result;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

#[derive(Clone, Debug)]
pub struct IsGirdi {
    pub dosya: PathBuf,
    pub ayar: Ayar,
}

#[derive(Clone, Debug)]
pub struct IsCikti {
    pub sonuc: Sonuc,
    pub satirlar: Vec<Satir>,
}

#[cfg(feature = "panel")]
type Uyandir = Option<egui::Context>;
#[cfg(not(feature = "panel"))]
type Uyandir = ();

fn uyandir(ctx: &Mutex<Uyandir>) {
    #[cfg(feature = "panel")]
    if let Some(c) = ctx.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        c.request_repaint();
    }
    #[cfg(not(feature = "panel"))]
    let _ = ctx;
}

struct Paylasim {
    calisiyor: AtomicBool,
    ilerleme: Mutex<f64>,
    hata: Mutex<Option<String>>,
    sonuc: Mutex<Option<IsCikti>>,
    ctx: Mutex<Uyandir>,
}

pub struct IsKolu {
    p: Arc<Paylasim>,
    _is: Option<JoinHandle<()>>,
}

impl IsKolu {
    #[cfg(feature = "panel")]
    pub fn ctx_koy(&self, ctx: egui::Context) {
        let mut g = self.p.ctx.lock().unwrap_or_else(|e| e.into_inner());
        if g.as_ref() != Some(&ctx) {
            *g = Some(ctx);
        }
    }
    pub fn calisiyor(&self) -> bool {
        self.p.calisiyor.load(Ordering::Acquire)
    }
    pub fn ilerleme(&self) -> f64 {
        *self.p.ilerleme.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn hata_al(&self) -> Option<String> {
        self.p.hata.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
    pub fn sonuc_al(&self) -> Option<IsCikti> {
        self.p.sonuc.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

fn calistir(girdi: IsGirdi, paylasim: &Arc<Paylasim>) -> Result<IsCikti> {
    let ilerleme = paylasim.clone();
    let sonuc = stt::calistir(&girdi.dosya, &girdi.ayar, move |y| {
        *ilerleme.ilerleme.lock().unwrap_or_else(|e| e.into_inner()) = y;
        uyandir(&ilerleme.ctx);
    })?;
    let satirlar = bolme::satirlar_uret(&sonuc.kelimeler);
    Ok(IsCikti { sonuc, satirlar })
}

/// İşi arka plan iş parçacığında başlatır.
pub fn basla(girdi: IsGirdi) -> IsKolu {
    let p = Arc::new(Paylasim {
        calisiyor: AtomicBool::new(true),
        ilerleme: Mutex::new(0.0),
        hata: Mutex::new(None),
        sonuc: Mutex::new(None),
        ctx: Mutex::new(Uyandir::default()),
    });
    let p2 = p.clone();
    let is = std::thread::Builder::new()
        .name("raven-altyazi-is".into())
        .spawn(move || {
            match calistir(girdi, &p2) {
                Ok(s) => {
                    *p2.ilerleme.lock().unwrap_or_else(|e| e.into_inner()) = 100.0;
                    *p2.sonuc.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
                }
                Err(e) => {
                    *p2.hata.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("{e:#}"));
                }
            }
            p2.calisiyor.store(false, Ordering::Release);
            uyandir(&p2.ctx);
        })
        .expect("arka plan iş parçacığı açılamadı");
    IsKolu { p, _is: Some(is) }
}

/// İş bitene kadar bekler (testler için): (sonuç, hata).
pub fn bitmesini_bekle(kol: &IsKolu) -> (Option<IsCikti>, Option<String>) {
    while kol.calisiyor() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    (kol.sonuc_al(), kol.hata_al())
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn olmayan_dosya_is_kolunda_hata_doner() {
        let kol = basla(IsGirdi { dosya: PathBuf::from("boyle_bir_dosya_yok.mp4"), ayar: Ayar::default() });
        let (sonuc, hata) = bitmesini_bekle(&kol);
        assert!(sonuc.is_none());
        assert!(hata.unwrap_or_default().contains("dosya yok"));
    }
}
