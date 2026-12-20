//! Panelin arka plan işleri: dosya yükleme, LUFS normalleştirme, tepe sınırlama, hız, dışa aktarma,
//! spiker kesiti ve konuşma bölgeleri. Ağır işler (çözme/kodlama) arayüz iş parçacığını bloklamaz.

use raven_dil::{t, tf};
use crate::dalga::TepeOnbellek;
use crate::donustur::{self, Bicim, DonusturAyar, Kanal};
use crate::duzen::Belge;
use crate::ffmpeg;
use crate::kes::{self, KesAyar};
use crate::spiker::{self, AlgilamaAyar, Aralik};
use anyhow::{Result, bail};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

#[derive(Clone, Debug)]
pub struct DisaAktarAyar {
    pub cikti: PathBuf,
    pub bicim: Bicim,
    pub kalite: u32,
    pub ornek_hz: Option<u32>,
    pub kanal: Option<Kanal>,
}

pub enum IsGirdi {
    Yukle(PathBuf),
    Normallestir { belge: Belge, hedef: f64 },
    Sinirla { belge: Belge, esik_db: f32 },
    Hiz { belge: Belge, oran: f32 },
    /// ffmpeg ses süzgeci (bas/tiz, filtre, gürültü azaltma, yankı...).
    Suzgec { belge: Belge, af: String, ad: String },
    DisaAktar { belge: Belge, ayar: DisaAktarAyar },
    Kes { kaynak: PathBuf, ayar: KesAyar, cikti: PathBuf },
    Konusma { kaynak: PathBuf, ayar: AlgilamaAyar },
}

pub enum IsCikti {
    Yuklendi { belge: Belge, dalga: TepeOnbellek },
    BelgeGuncel { belge: Belge, dalga: TepeOnbellek, mesaj: String },
    DisaAktarildi { cikti: PathBuf, mesaj: String },
    Kesildi { cikti: PathBuf, mesaj: String },
    Konusma { sure: f64, bolgeler: Vec<Aralik> },
}

fn calistir(girdi: IsGirdi) -> Result<IsCikti> {
    match girdi {
        IsGirdi::Yukle(yol) => {
            let belge = Belge::dosyadan(&yol)?;
            let dalga = belge.dalga();
            Ok(IsCikti::Yuklendi { belge, dalga })
        }
        IsGirdi::Normallestir { mut belge, hedef } => {
            let b = belge.normallestir(hedef)?;
            let dalga = belge.dalga();
            let mesaj = t!(
                "normalized: {:.2} -> {:.2} LUFS (target {:.0}, gain {:+.2} dB), peak {:.1} dBFS", "normalleştirildi: {:.2} -> {:.2} LUFS (hedef {:.0}, kazanç {:+.2} dB), tepe {:.1} dBFS",
                b.once_lufs, b.sonra_lufs, hedef, b.kazanc_db, b.tepe_db
            );
            Ok(IsCikti::BelgeGuncel { belge, dalga, mesaj })
        }
        IsGirdi::Sinirla { mut belge, esik_db } => {
            let b = belge.tepe_sinirla(esik_db)?;
            let dalga = belge.dalga();
            let mesaj = t!("peak limited: {:.1} -> {:.1} dBFS ({} frames affected)", "tepe sınırlandı: {:.1} -> {:.1} dBFS ({} kare etkilendi)", b.once_tepe_db, b.sonra_tepe_db, b.etkilenen_kare);
            Ok(IsCikti::BelgeGuncel { belge, dalga, mesaj })
        }
        IsGirdi::Hiz { mut belge, oran } => {
            let once = belge.sure();
            belge.hiz_degistir(oran)?;
            let dalga = belge.dalga();
            let mesaj = t!("speed {oran:.2}x (pitch kept): {once:.2} -> {:.2} s", "hız {oran:.2}x (perde korundu): {once:.2} -> {:.2} sn", belge.sure());
            Ok(IsCikti::BelgeGuncel { belge, dalga, mesaj })
        }
        IsGirdi::Suzgec { mut belge, af, ad } => {
            let once = belge.sure();
            belge.suzgec_uygula(&af, &ad)?;
            let dalga = belge.dalga();
            let mesaj = if (belge.sure() - once).abs() > 0.01 { t!("{ad} applied ({once:.2} -> {:.2} s)", "{ad} uygulandı ({once:.2} -> {:.2} sn)", belge.sure()) } else { tf!("{ad} applied", "{ad} uygulandı") };
            Ok(IsCikti::BelgeGuncel { belge, dalga, mesaj })
        }
        IsGirdi::DisaAktar { belge, ayar } => {
            if belge.kaynak.as_deref() == Some(ayar.cikti.as_path()) {
                bail!(t!("output cannot overwrite the source: {}", "çıktı kaynağın üstüne yazılamaz: {}", ayar.cikti.display()));
            }
            let bicim = ayar.bicim;
            if bicim == Bicim::Wav {
                ffmpeg::wav_yaz(&ayar.cikti, &belge.ornekler, crate::HIZ)?;
            } else {
                let gecici = ffmpeg::gecici_yol("disa.wav");
                ffmpeg::wav_yaz(&gecici, &belge.ornekler, crate::HIZ)?;
                let da = DonusturAyar { bicim, kalite: ayar.kalite, ornek_hz: ayar.ornek_hz, kanal: ayar.kanal };
                let s = donustur::donustur_dosya(&gecici, &ayar.cikti, &da);
                let _ = std::fs::remove_file(&gecici);
                s?;
            }
            let bayt = std::fs::metadata(&ayar.cikti).map(|m| m.len()).unwrap_or(0);
            let mesaj = t!(
                "exported: {} ({} formats, {} bytes, {:.2} s)", "dışa aktarıldı: {} ({} biçim, {} bayt, {:.2} sn)",
                ayar.cikti.display(),
                bicim.ad(),
                bayt,
                belge.sure()
            );
            Ok(IsCikti::DisaAktarildi { cikti: ayar.cikti, mesaj })
        }
        IsGirdi::Kes { kaynak, ayar, cikti } => {
            let s = kes::kes_ve_yaz(&kaynak, &ayar, &cikti)?;
            let mut mesaj = format!(
                "spiker kesiti: {} ({:.2}-{:.2} sn -> {:.3} sn, tepe {:.1} dBFS",
                cikti.display(),
                s.bas,
                s.son,
                s.sure,
                s.tepe_db
            );
            if let Some(l) = s.lufs {
                mesaj.push_str(&format!(", {l:.1} LUFS"));
            }
            mesaj.push(')');
            if ayar.sessizlik_kirp && (s.kirpilan_bas > 0.0 || s.kirpilan_son > 0.0) {
                mesaj.push_str(&t!(", silence trimmed: start {:.3} / end {:.3} s", ", sessizlik kırpıldı: baş {:.3} / son {:.3} sn", s.kirpilan_bas, s.kirpilan_son));
            }
            Ok(IsCikti::Kesildi { cikti, mesaj })
        }
        IsGirdi::Konusma { kaynak, ayar } => {
            let ornekler = raven_ses::ornekler(&kaynak)?;
            let sure = (ornekler.len() / 2) as f64 / crate::HIZ as f64;
            let bolgeler = spiker::konusma_bolgeleri(&ornekler, ayar);
            Ok(IsCikti::Konusma { sure, bolgeler })
        }
    }
}

#[cfg(feature = "panel")]
type Uyandir = Option<(egui::Context, u64)>;
#[cfg(not(feature = "panel"))]
type Uyandir = ();

fn uyandir_bir_kez(ctx: &Mutex<Uyandir>) {
    #[cfg(feature = "panel")]
    if let Some((c, _)) = ctx.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        c.request_repaint();
    }
    #[cfg(not(feature = "panel"))]
    let _ = ctx;
}

struct Paylasim {
    calisiyor: AtomicBool,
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
        let kare = ctx.cumulative_pass_nr();
        let mut g = self.p.ctx.lock().unwrap_or_else(|e| e.into_inner());
        *g = Some((ctx, kare));
    }
    pub fn calisiyor(&self) -> bool {
        self.p.calisiyor.load(Ordering::Acquire)
    }
    pub fn hata_al(&self) -> Option<String> {
        self.p.hata.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
    pub fn sonuc_al(&self) -> Option<IsCikti> {
        self.p.sonuc.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

/// İşi arka plan iş parçacığında başlatır.
pub fn basla(girdi: IsGirdi) -> IsKolu {
    let p = Arc::new(Paylasim {
        calisiyor: AtomicBool::new(true),
        hata: Mutex::new(None),
        sonuc: Mutex::new(None),
        ctx: Mutex::new(Uyandir::default()),
    });
    let p2 = p.clone();
    let is = std::thread::Builder::new()
        .name("raven-sesed-is".into())
        .spawn(move || {
            match calistir(girdi) {
                Ok(s) => {
                    *p2.sonuc.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
                }
                Err(e) => {
                    *p2.hata.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("{e:#}"));
                }
            }
            p2.calisiyor.store(false, Ordering::Release);
            uyandir_bir_kez(&p2.ctx);
        })
        .expect(t!("could not start the background thread", "arka plan iş parçacığı açılamadı"));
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
    use crate::ffmpeg::wav_yaz;
    use std::sync::atomic::AtomicU64;

    static SAYAC: AtomicU64 = AtomicU64::new(0);

    fn gecici_dir(ad: &str) -> PathBuf {
        let n = SAYAC.fetch_add(1, Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("raven_sesed_is_{}_{n}_{ad}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn ornek(genlik: f32, hz: f32, sn: f64) -> Vec<f32> {
        let n = (sn * crate::HIZ as f64).round() as usize;
        let mut v = Vec::with_capacity(n * 2);
        for i in 0..n {
            let x = genlik * (2.0 * std::f32::consts::PI * hz * i as f32 / crate::HIZ as f32).sin();
            v.push(x);
            v.push(x);
        }
        v
    }

    #[test]
    fn yukleme_ve_disa_aktarma_isi() {
        let d = gecici_dir("yukle");
        let girdi = d.join("girdi.wav");
        wav_yaz(&girdi, &ornek(0.4, 440.0, 1.0), crate::HIZ).unwrap();
        let kol = basla(IsGirdi::Yukle(girdi.clone()));
        let (sonuc, hata) = bitmesini_bekle(&kol);
        assert!(hata.is_none(), "{hata:?}");
        let (belge, dalga) = match sonuc {
            Some(IsCikti::Yuklendi { belge, dalga }) => (belge, dalga),
            _ => panic!("beklenen sonuç yok"),
        };
        assert!((belge.sure() - 1.0).abs() < 0.02, "süre {}", belge.sure());
        assert!(dalga.seviye_sayisi() >= 1);
        assert!(dalga.toplam_tepe().1 > 0.3);
        // WAV dışa aktar.
        let cikti = d.join("cikti.wav");
        let kol = basla(IsGirdi::DisaAktar {
            belge,
            ayar: DisaAktarAyar { cikti: cikti.clone(), bicim: Bicim::Wav, kalite: 192, ornek_hz: None, kanal: None },
        });
        let (sonuc, hata) = bitmesini_bekle(&kol);
        assert!(hata.is_none(), "{hata:?}");
        assert!(matches!(sonuc, Some(IsCikti::DisaAktarildi { .. })));
        assert!(cikti.is_file());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn normalestirme_ve_konusma_isi() {
        let d = gecici_dir("norm");
        let girdi = d.join("girdi.wav");
        wav_yaz(&girdi, &ornek(0.1, 997.0, 2.55), crate::HIZ).unwrap();
        let kol = basla(IsGirdi::Yukle(girdi.clone()));
        let (sonuc, _) = bitmesini_bekle(&kol);
        let Some(IsCikti::Yuklendi { belge, .. }) = sonuc else { panic!("yükleme yok") };
        let kol = basla(IsGirdi::Normallestir { belge, hedef: -14.0 });
        let (sonuc, hata) = bitmesini_bekle(&kol);
        assert!(hata.is_none(), "{hata:?}");
        let Some(IsCikti::BelgeGuncel { belge, .. }) = sonuc else { panic!("sonuç yok") };
        let l = crate::lufs::entegre_lufs(&belge.ornekler).unwrap();
        assert!((l - (-14.0)).abs() < 0.1, "LUFS {l}");
        // Konuşma bölgeleri: 1 sn ton ortada.
        let kol = basla(IsGirdi::Konusma { kaynak: girdi, ayar: AlgilamaAyar::default() });
        let (sonuc, hata) = bitmesini_bekle(&kol);
        assert!(hata.is_none(), "{hata:?}");
        let Some(IsCikti::Konusma { sure, bolgeler }) = sonuc else { panic!("konuşma sonucu yok") };
        assert!((sure - 2.55).abs() < 0.05);
        assert_eq!(bolgeler.len(), 1, "{bolgeler:?}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
