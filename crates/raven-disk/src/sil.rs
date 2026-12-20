//! Silme her zaman Geri Dönüşüm Kutusu'na (`trash` crate) yapılır; burada kalıcı silme yok.
//! Önce plan çıkarılır (kaç dosya, toplam boyut, liste), uygulama ayrı çağrılır.

use raven_dil::tf;
use crate::tarama::boyut_topla;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SilmeKalemi {
    pub ad: String,
    pub yol: PathBuf,
    pub boyut: u64,
    pub dosya: u64,
    /// Doğruysa klasörün kendisi değil doğrudan içindeki girişler taşınır (Temp gibi).
    pub icerik: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SilmePlani {
    pub kalemler: Vec<SilmeKalemi>,
    pub boyut: u64,
    pub dosya: u64,
}

impl SilmePlani {
    pub fn ekle(&mut self, k: SilmeKalemi) {
        self.boyut += k.boyut;
        self.dosya += k.dosya;
        self.kalemler.push(k);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SilmeSonucu {
    pub tasinan: usize,
    pub tasinan_dosya: u64,
    pub tasinan_boyut: u64,
    pub hatalar: Vec<(PathBuf, String)>,
}

fn ad_al(yol: &Path) -> String {
    yol.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| yol.display().to_string())
}

/// Tek bir yol için plan kalemi. `icerik` doğruysa klasörün kendisi değil doğrudan
/// içindeki girişler taşınır (Temp klasörü yerinde kalsın diye).
pub fn kalem(yol: &Path, icerik: bool, iptal: &AtomicBool) -> SilmeKalemi {
    let (boyut, dosya) = boyut_topla(yol, iptal);
    SilmeKalemi { ad: ad_al(yol), yol: yol.to_path_buf(), boyut, dosya, icerik }
}

pub fn plan(yollar: &[(PathBuf, bool)]) -> SilmePlani {
    plan_ile(yollar, &AtomicBool::new(false))
}

pub fn plan_ile(yollar: &[(PathBuf, bool)], iptal: &AtomicBool) -> SilmePlani {
    let mut p = SilmePlani::default();
    for (yol, icerik) in yollar {
        p.ekle(kalem(yol, *icerik, iptal));
    }
    p
}

fn hata_yazi(e: trash::Error) -> String {
    let s = e.to_string();
    let kucuk = s.to_lowercase();
    if kucuk.contains("0x80070020") || kucuk.contains("0x80270028") || kucuk.contains("sharing violation") || kucuk.contains("in use") || kucuk.contains("kullanımda") {
        tf!("file in use: {s}", "dosya kullanımda: {s}")
    } else {
        s
    }
}

/// Plandaki bütün kalemleri Geri Dönüşüm Kutusu'na taşır. Taşınamayanlar (kullanımda,
/// izin yok) hata listesinde döner; kalıcı silme denenmez.
pub fn uygula_plan(plan: &SilmePlani) -> SilmeSonucu {
    let mut sonuc = SilmeSonucu::default();
    let iptal = AtomicBool::new(false);
    for k in &plan.kalemler {
        if k.icerik {
            let oku = match fs::read_dir(&k.yol) {
                Ok(r) => r,
                Err(e) => {
                    sonuc.hatalar.push((k.yol.clone(), tf!("could not read folder: {e}", "klasör okunamadı: {e}")));
                    continue;
                }
            };
            for giris in oku {
                let Ok(giris) = giris else { continue };
                let cocuk = giris.path();
                match trash::delete(&cocuk) {
                    Ok(()) => {
                        let (b, d) = boyut_topla(&cocuk, &iptal);
                        sonuc.tasinan += 1;
                        sonuc.tasinan_dosya += d;
                        sonuc.tasinan_boyut += b;
                    }
                    Err(e) => sonuc.hatalar.push((cocuk, hata_yazi(e))),
                }
            }
        } else {
            match trash::delete(&k.yol) {
                Ok(()) => {
                    sonuc.tasinan += 1;
                    sonuc.tasinan_dosya += k.dosya;
                    sonuc.tasinan_boyut += k.boyut;
                }
                Err(e) => sonuc.hatalar.push((k.yol.clone(), hata_yazi(e))),
            }
        }
    }
    sonuc
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::test_veri::gecici;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn plan_dosya_ve_klasor_sayar() {
        let g = gecici("sil_plan");
        let kok = g.yol();
        fs::create_dir_all(kok.join("kutu/ic")).unwrap();
        fs::write(kok.join("dosya.txt"), vec![0u8; 10]).unwrap();
        fs::write(kok.join("kutu/a.bin"), vec![0u8; 100]).unwrap();
        fs::write(kok.join("kutu/ic/b.bin"), vec![0u8; 200]).unwrap();
        let iptal = AtomicBool::new(false);
        let p = plan_ile(&[(kok.join("dosya.txt"), false), (kok.join("kutu"), false)], &iptal);
        assert_eq!(p.kalemler.len(), 2);
        assert_eq!(p.dosya, 3);
        assert_eq!(p.boyut, 310);
        let p2 = plan_ile(&[(kok.join("kutu"), true)], &iptal);
        assert_eq!(p2.kalemler.len(), 1);
        assert!(p2.kalemler[0].icerik);
        assert_eq!(p2.dosya, 2);
        assert_eq!(p2.boyut, 300);
        let bos = uygula_plan(&SilmePlani::default());
        assert_eq!(bos.tasinan, 0);
        assert!(bos.hatalar.is_empty());
    }
}
