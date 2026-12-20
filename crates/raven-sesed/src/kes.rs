//! Spiker kesiti çıkarma: dosyadan (video olabilir) a-b saniye aralığını çözer, istenirse baş/son
//! sessizliği kırpar, kısa fade ekler ve WAV yazar.

use raven_dil::t;
use crate::HIZ;
use crate::duzen::Egri;
use crate::ffmpeg;
use crate::lufs;
use crate::spiker;
use anyhow::{Context, Result, bail};
use std::path::Path;

#[derive(Clone, Debug)]
pub struct KesAyar {
    pub bas: f64,
    pub son: f64,
    /// Giriş/çıkış fade süresi (sn). 0 = fade yok.
    pub fade_sn: f64,
    /// Baş/son sessizliği kırp.
    pub sessizlik_kirp: bool,
    /// Sessizlik eşiği (dBFS).
    pub esik_db: f32,
    /// Kırpılan kenara eklenecek pay (sn), konuşma başlangıcı kesilmesin.
    pub pay_sn: f64,
}

impl Default for KesAyar {
    fn default() -> Self {
        KesAyar { bas: 0.0, son: 0.0, fade_sn: 0.02, sessizlik_kirp: false, esik_db: -40.0, pay_sn: 0.02 }
    }
}

#[derive(Debug, Clone)]
pub struct KesSonuc {
    pub sure: f64,
    /// Kaynaktaki gerçek aralık (kırpma sonrası).
    pub bas: f64,
    pub son: f64,
    pub tepe_db: f64,
    pub lufs: Option<f64>,
    /// Sessizlik kırpma baştan/sondan kaç saniye attı.
    pub kirpilan_bas: f64,
    pub kirpilan_son: f64,
    pub ornek_sayisi: usize,
}

/// Kenarlara `fade_kare` örnekte lineer fade uygular.
pub fn kenar_fade(ornekler: &mut [f32], fade_kare: usize) {
    let kare = ornekler.len() / 2;
    let f = fade_kare.min(kare / 2);
    if f == 0 {
        return;
    }
    for i in 0..f {
        let g = i as f32 / f as f32;
        ornekler[2 * i] *= g;
        ornekler[2 * i + 1] *= g;
        let j = kare - 1 - i;
        ornekler[2 * j] *= g;
        ornekler[2 * j + 1] *= g;
    }
}

/// Aralığı çözer, kırpar, fade ekler; sonucu ve ölçüleri döner.
pub fn kes_ornekleri(kaynak: &Path, ayar: &KesAyar) -> Result<(Vec<f32>, KesSonuc)> {
    if !ayar.bas.is_finite() || !ayar.son.is_finite() {
        bail!(t!("start and end must be numbers", "başlangıç ve bitiş sayı olmalı"));
    }
    if ayar.bas < 0.0 {
        bail!(t!("start cannot be negative: {}", "başlangıç negatif olamaz: {}", ayar.bas));
    }
    if ayar.son <= ayar.bas {
        bail!(t!("end must be after the start: {} - {}", "bitiş başlangıçtan büyük olmalı: {} - {}", ayar.bas, ayar.son));
    }
    if ayar.fade_sn < 0.0 || !ayar.fade_sn.is_finite() {
        bail!(t!("fade duration cannot be negative: {}", "fade süresi negatif olamaz: {}", ayar.fade_sn));
    }
    let ham = raven_ses::aralik_oku(kaynak, ayar.bas, ayar.son - ayar.bas).with_context(|| t!("could not get the {} range", "{} aralığı alınamadı", kaynak.display()))?;
    let ham_sure = (ham.len() / 2) as f64 / HIZ as f64;
    if ham_sure <= 0.0 {
        bail!(t!("empty range: {} - {}", "aralık boş: {} - {}", ayar.bas, ayar.son));
    }
    let (bas_kare, bit_kare) = if ayar.sessizlik_kirp {
        match spiker::sessizlik_kirp_sinirlari(&ham, ayar.esik_db) {
            Some((a, b)) => {
                let pay = (ayar.pay_sn * HIZ as f64).round() as usize;
                let kare = ham.len() / 2;
                (a.saturating_sub(pay), (b + pay).min(kare))
            }
            None => (0, ham.len() / 2),
        }
    } else {
        (0, ham.len() / 2)
    };
    let mut ornekler = ham[bas_kare * 2..bit_kare * 2].to_vec();
    let kirpilan_bas = bas_kare as f64 / HIZ as f64;
    let kirpilan_son = (ham.len() / 2 - bit_kare) as f64 / HIZ as f64;
    let fade_kare = (ayar.fade_sn * HIZ as f64).round() as usize;
    kenar_fade(&mut ornekler, fade_kare);
    let sure = (ornekler.len() / 2) as f64 / HIZ as f64;
    let lufs_degeri = lufs::entegre_lufs(&ornekler).ok();
    let sonuc = KesSonuc {
        sure,
        bas: ayar.bas + kirpilan_bas,
        son: ayar.son - kirpilan_son,
        tepe_db: lufs::tepe_db(&ornekler),
        lufs: lufs_degeri,
        kirpilan_bas,
        kirpilan_son,
        ornek_sayisi: ornekler.len() / 2,
    };
    Ok((ornekler, sonuc))
}

/// Kesiti WAV olarak yazar.
pub fn kes_ve_yaz(kaynak: &Path, ayar: &KesAyar, cikti: &Path) -> Result<KesSonuc> {
    let (ornekler, sonuc) = kes_ornekleri(kaynak, ayar)?;
    ffmpeg::wav_yaz(cikti, &ornekler, HIZ)?;
    Ok(sonuc)
}

/// `Egri::Lineer` sabitini kullanan yardımcı; ileride eğri seçimi kesitte de geçerli olsun diye.
pub fn fade_egrisi() -> Egri {
    Egri::Lineer
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::ffmpeg::wav_yaz;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SAYAC: AtomicU64 = AtomicU64::new(0);

    fn gecici(ad: &str) -> PathBuf {
        let n = SAYAC.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("raven_sesed_kes_{}_{n}_{ad}", std::process::id()))
    }

    fn ton(sn: f64, genlik: f32, hz: f32) -> Vec<f32> {
        let n = (sn * HIZ as f64).round() as usize;
        let mut v = Vec::with_capacity(n * 2);
        for i in 0..n {
            let x = genlik * (2.0 * std::f32::consts::PI * hz * i as f32 / HIZ as f32).sin();
            v.push(x);
            v.push(x);
        }
        v
    }

    fn sessiz(sn: f64) -> Vec<f32> {
        vec![0f32; (sn * HIZ as f64).round() as usize * 2]
    }

    #[test]
    fn kesim_sinirlari_tam_ve_icerik_kaymayla_ayni() {
        let yol = gecici("sinirlar.wav");
        let tam = ton(2.60, 0.4, 440.0);
        wav_yaz(&yol, &tam, HIZ).unwrap();
        let ayar = KesAyar { bas: 0.50, son: 1.25, fade_sn: 0.0, ..Default::default() };
        let (kesit, s) = kes_ornekleri(&yol, &ayar).unwrap();
        let beklenen = ((1.25 - 0.50) * HIZ as f64).round() as usize;
        assert_eq!(s.ornek_sayisi, beklenen, "örnek sayısı");
        assert!((s.sure - 0.75).abs() < 1e-6);
        assert_eq!(s.kirpilan_bas, 0.0);
        // Kaynaktan aynı konumla karşılaştır (16 bit yuvarlama toleransı).
        let tam = raven_ses::ornekler(&yol).unwrap();
        let ofset = 24_000 * 2;
        let fark = kesit.iter().zip(&tam[ofset..ofset + kesit.len()]).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
        assert!(fark < 0.002, "kayma farkı {fark}");
        let _ = std::fs::remove_file(&yol);
    }

    #[test]
    fn fade_kenarlari_sifira_indirir() {
        let mut v = ton(1.0, 0.5, 300.0);
        let orta = v[v.len() / 2 - 2];
        kenar_fade(&mut v, 2400); // 50 ms
        assert!(v[0].abs() < 1e-6 && v[1].abs() < 1e-6);
        assert!(v[v.len() - 2].abs() < 1e-6 && v[v.len() - 1].abs() < 1e-6);
        assert_eq!(v[v.len() / 2 - 2], orta, "orta bölge değişmemeli");
        // Geçerli bir örnek: 50 ms sonrasında genlik normal.
        let tepe_sonra = v[2 * 3000..2 * 4000].iter().fold(0f32, |m, x| m.max(x.abs()));
        assert!(tepe_sonra > 0.4);
    }

    #[test]
    fn sessizlik_kirp_bas_ve_sonu_atar() {
        let yol = gecici("sessiz.wav");
        let mut tam = sessiz(0.5);
        tam.extend(ton(1.0, 0.4, 300.0));
        tam.extend(sessiz(0.5));
        wav_yaz(&yol, &tam, HIZ).unwrap();
        let ayar = KesAyar { bas: 0.0, son: 2.0, fade_sn: 0.0, sessizlik_kirp: true, ..Default::default() };
        let (_, s) = kes_ornekleri(&yol, &ayar).unwrap();
        // ~1.0 sn + 2*0.02 pay.
        assert!((s.sure - 1.04).abs() < 0.04, "süre {} (kırpılan {}/{})", s.sure, s.kirpilan_bas, s.kirpilan_son);
        assert!(s.kirpilan_bas > 0.45 && s.kirpilan_bas < 0.53, "baş {}", s.kirpilan_bas);
        assert!(s.kirpilan_son > 0.45 && s.kirpilan_son < 0.53, "son {}", s.kirpilan_son);
        assert!(s.lufs.is_some());
        let _ = std::fs::remove_file(&yol);
    }

    #[test]
    fn gecersiz_aralik_hata() {
        let ayar = KesAyar { bas: 2.0, son: 1.0, ..Default::default() };
        assert!(kes_ornekleri(Path::new("yok.wav"), &ayar).is_err());
        let ayar = KesAyar { bas: -1.0, son: 1.0, ..Default::default() };
        assert!(kes_ornekleri(Path::new("yok.wav"), &ayar).is_err());
    }
}
