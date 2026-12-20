//! Görsel paneli ve komut satırının paylaştığı iş kolları: arka plan iş parçacığında
//! rayon ile çok çekirdek çalışır, ilerleme ve sonuçları paylaşılan duruma yazar.

use raven_dil::t;
use crate::anahtarla;
use crate::donustur::{self, DonusturAyar};
use crate::kes::{self, KesAyar};
use crate::resim;
use crate::sikistir::{self, SikistirmaAyar};
use anyhow::{Result, bail};
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IslemTuru {
    Sikistir,
    Donustur,
    Anahtarla,
    Kes,
}

impl IslemTuru {
    pub fn ad(self) -> &'static str {
        match self {
            IslemTuru::Sikistir => t!("Compress", "Sıkıştır"),
            IslemTuru::Donustur => t!("Convert", "Dönüştür"),
            IslemTuru::Anahtarla => t!("Key out", "Anahtarla"),
            IslemTuru::Kes => t!("Cut page", "Sayfa kes"),
        }
    }
    pub fn hepsi() -> [IslemTuru; 4] {
        [IslemTuru::Sikistir, IslemTuru::Donustur, IslemTuru::Anahtarla, IslemTuru::Kes]
    }
}

#[derive(Clone, Debug)]
pub struct IsAyar {
    pub tur: IslemTuru,
    pub dosyalar: Vec<PathBuf>,
    pub cikti_klasor: PathBuf,
    pub sikistirma: SikistirmaAyar,
    pub donustur: DonusturAyar,
    pub anahtar_kirp: bool,
    pub anahtar_onek: String,
    pub kes: KesAyar,
}

impl Default for IsAyar {
    fn default() -> Self {
        Self {
            tur: IslemTuru::Sikistir,
            dosyalar: Vec::new(),
            cikti_klasor: PathBuf::from("gorsel_cikti"),
            sikistirma: SikistirmaAyar::default(),
            donustur: DonusturAyar::default(),
            anahtar_kirp: true,
            anahtar_onek: String::new(),
            kes: KesAyar::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct IsSonuc {
    pub kaynak: PathBuf,
    pub cikti: Option<PathBuf>,
    pub ozet: String,
    pub kesik: bool,
    pub hata: Option<String>,
}

impl IsSonuc {
    pub fn hata(kaynak: PathBuf, mesaj: String) -> Self {
        Self { kaynak, cikti: None, ozet: String::new(), kesik: false, hata: Some(mesaj) }
    }
    /// Listede gösterilecek yol ve başlık.
    pub fn baslik(&self) -> String {
        let y = self.cikti.as_deref().unwrap_or(&self.kaynak);
        y.file_name().and_then(|s| s.to_str()).unwrap_or("dosya").to_string()
    }
}

#[derive(Clone, Debug, Default)]
pub struct IsAnlik {
    pub calisiyor: bool,
    pub toplam: usize,
    pub biten: usize,
    pub sonuclar: Vec<IsSonuc>,
    pub hata: Option<String>,
}

#[cfg(feature = "panel")]
type Uyandir = Option<(egui::Context, u64)>;
#[cfg(not(feature = "panel"))]
type Uyandir = ();

#[derive(Clone)]
struct Paylasim {
    durum: Arc<Mutex<IsAnlik>>,
    ctx: Arc<Mutex<Uyandir>>,
    iptal: Arc<AtomicBool>,
}

fn uyandir(ctx: &Mutex<Uyandir>) {
    #[cfg(feature = "panel")]
    if let Some((c, kare)) = ctx.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        if c.cumulative_pass_nr() <= kare.saturating_add(1) {
            c.request_repaint();
        }
    }
    #[cfg(not(feature = "panel"))]
    let _ = ctx;
}

fn uyandir_bir_kez(ctx: &Mutex<Uyandir>) {
    #[cfg(feature = "panel")]
    if let Some((c, _)) = ctx.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        c.request_repaint();
    }
    #[cfg(not(feature = "panel"))]
    let _ = ctx;
}

impl Paylasim {
    fn kaydet(&self, s: IsSonuc) {
        let mut d = self.durum.lock().unwrap_or_else(|e| e.into_inner());
        d.sonuclar.push(s);
    }
    fn ekle(&self, s: IsSonuc) {
        {
            let mut d = self.durum.lock().unwrap_or_else(|e| e.into_inner());
            d.sonuclar.push(s);
            d.biten += 1;
        }
        uyandir(&self.ctx);
    }
    fn hata_koy(&self, mesaj: String) {
        {
            let mut d = self.durum.lock().unwrap_or_else(|e| e.into_inner());
            d.hata = Some(mesaj);
        }
        uyandir(&self.ctx);
    }
    fn ilerle(&self) {
        {
            let mut d = self.durum.lock().unwrap_or_else(|e| e.into_inner());
            d.biten += 1;
        }
        uyandir(&self.ctx);
    }
    fn bitir(&self) {
        {
            let mut d = self.durum.lock().unwrap_or_else(|e| e.into_inner());
            d.calisiyor = false;
            if self.iptal.load(Ordering::Relaxed) && d.hata.is_none() {
                d.hata = Some("iptal edildi".into());
            }
        }
        uyandir_bir_kez(&self.ctx);
    }
}

pub struct IsKolu {
    paylasim: Arc<Paylasim>,
    _is: Option<JoinHandle<()>>,
}

impl IsKolu {
    pub fn anlik(&self) -> IsAnlik {
        self.paylasim.durum.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    #[cfg(feature = "panel")]
    pub fn ctx_koy(&self, ctx: egui::Context) {
        let kare = ctx.cumulative_pass_nr();
        let mut g = self.paylasim.ctx.lock().unwrap_or_else(|e| e.into_inner());
        *g = Some((ctx, kare));
    }
    pub fn iptal(&self) {
        self.paylasim.iptal.store(true, Ordering::SeqCst);
    }
}

impl Drop for IsKolu {
    fn drop(&mut self) {
        self.paylasim.iptal.store(true, Ordering::SeqCst);
    }
}

fn dosya_adi(yol: &Path) -> String {
    yol.file_name().and_then(|s| s.to_str()).unwrap_or("resim").to_string()
}

fn kok(yol: &Path) -> String {
    yol.file_stem().and_then(|s| s.to_str()).unwrap_or("resim").to_string()
}

fn genislet(ayar: &IsAyar) -> Result<Vec<PathBuf>> {
    if ayar.dosyalar.is_empty() {
        bail!(t!("no file or folder: drag and drop", "dosya ya da klasör yok: sürükleyip bırak"));
    }
    let girdiler: Vec<String> = ayar.dosyalar.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    resim::yollari_topla(&girdiler)
}

/// İşi arka plan iş parçacığında başlatır.
pub fn basla(ayar: IsAyar) -> IsKolu {
    let paylasim = Arc::new(Paylasim {
        durum: Arc::new(Mutex::new(IsAnlik { calisiyor: true, ..Default::default() })),
        ctx: Arc::new(Mutex::new(Uyandir::default())),
        iptal: Arc::new(AtomicBool::new(false)),
    });
    let p2 = paylasim.clone();
    let is = std::thread::spawn(move || {
        if let Err(e) = calistir(&ayar, &p2) {
            p2.hata_koy(format!("{e:#}"));
        }
        p2.bitir();
    });
    IsKolu { paylasim, _is: Some(is) }
}

fn calistir(ayar: &IsAyar, p: &Paylasim) -> Result<()> {
    let dosyalar = genislet(ayar)?;
    match ayar.tur {
        IslemTuru::Sikistir => {
            let pngler: Vec<PathBuf> = dosyalar
                .into_iter()
                .filter(|y| y.extension().and_then(|s| s.to_str()).map(|s| s.eq_ignore_ascii_case("png")).unwrap_or(false))
                .collect();
            if pngler.is_empty() {
                bail!(t!("no PNG file to compress", "sıkıştırılacak PNG dosyası yok"));
            }
            {
                let mut d = p.durum.lock().unwrap_or_else(|e| e.into_inner());
                d.toplam = pngler.len();
            }
            pngler.par_iter().for_each(|kaynak| {
                if p.iptal.load(Ordering::Relaxed) {
                    return;
                }
                let hedef = resim::cakismayan_yol(ayar.cikti_klasor.join(dosya_adi(kaynak)), kaynak);
                let sonuc = sikistir::sikistir_dosya(kaynak, &hedef, &ayar.sikistirma);
                let s = match sonuc {
                    Ok(x) => IsSonuc {
                        kaynak: kaynak.clone(),
                        cikti: Some(x.cikti),
                        ozet: t!("{} -> {} bytes (%{:.1} saved)", "{} -> {} bayt (%{:.1} kazanç)", x.once, x.sonra, x.kazanc),
                        kesik: false,
                        hata: None,
                    },
                    Err(e) => IsSonuc::hata(kaynak.clone(), format!("{e:#}")),
                };
                p.ekle(s);
            });
            Ok(())
        }
        IslemTuru::Donustur => {
            if dosyalar.is_empty() {
                bail!(t!("no image to convert", "dönüştürülecek resim yok"));
            }
            {
                let mut d = p.durum.lock().unwrap_or_else(|e| e.into_inner());
                d.toplam = dosyalar.len();
            }
            dosyalar.par_iter().for_each(|kaynak| {
                if p.iptal.load(Ordering::Relaxed) {
                    return;
                }
                let ad = format!("{}.{}", kok(kaynak), ayar.donustur.bicim.uzanti());
                let hedef = resim::cakismayan_yol(ayar.cikti_klasor.join(ad), kaynak);
                let sonuc = donustur::donustur_dosya(kaynak, &hedef, &ayar.donustur);
                let s = match sonuc {
                    Ok(x) => IsSonuc {
                        kaynak: kaynak.clone(),
                        cikti: Some(x.cikti),
                        ozet: format!(
                            "{}x{} -> {}x{} {} ({} bayt)",
                            x.once_boyut[0], x.once_boyut[1], x.sonra_boyut[0], x.sonra_boyut[1], x.bicim.ad(), x.bayt
                        ),
                        kesik: false,
                        hata: None,
                    },
                    Err(e) => IsSonuc::hata(kaynak.clone(), format!("{e:#}")),
                };
                p.ekle(s);
            });
            Ok(())
        }
        IslemTuru::Anahtarla => {
            if dosyalar.is_empty() {
                bail!("anahtarlanacak resim yok");
            }
            {
                let mut d = p.durum.lock().unwrap_or_else(|e| e.into_inner());
                d.toplam = dosyalar.len();
            }
            dosyalar.par_iter().for_each(|kaynak| {
                if p.iptal.load(Ordering::Relaxed) {
                    return;
                }
                let ad = format!("{}{}.png", ayar.anahtar_onek, kok(kaynak));
                let hedef = resim::cakismayan_yol(ayar.cikti_klasor.join(ad), kaynak);
                let sonuc = anahtarla::dosya_anahtarla(kaynak, &hedef, ayar.anahtar_kirp);
                let s = match sonuc {
                    Ok(x) => IsSonuc {
                        kaynak: kaynak.clone(),
                        cikti: Some(x.cikti),
                        ozet: format!(
                            "{}x{} -> {}x{}, magenta {} -> {}",
                            x.once_boyut[0], x.once_boyut[1], x.sonra_boyut[0], x.sonra_boyut[1], x.magenta_once, x.magenta_sonra
                        ),
                        kesik: false,
                        hata: None,
                    },
                    Err(e) => IsSonuc::hata(kaynak.clone(), format!("{e:#}")),
                };
                p.ekle(s);
            });
            Ok(())
        }
        IslemTuru::Kes => {
            if dosyalar.is_empty() {
                bail!("kesilecek sayfa yok");
            }
            {
                let mut d = p.durum.lock().unwrap_or_else(|e| e.into_inner());
                d.toplam = dosyalar.len();
            }
            let mut no = 1u32;
            for sayfa in &dosyalar {
                if p.iptal.load(Ordering::Relaxed) {
                    break;
                }
                match kes::sayfa_kes(sayfa, &ayar.cikti_klasor, &ayar.kes, no) {
                    Ok(figurlar) => {
                        no += figurlar.len() as u32;
                        for f in figurlar {
                            let ozet = if f.kesik {
                                t!(
                                    "{}x{} CUT OFF: {}", "{}x{} KESİK: {}",
                                    f.boyut[0],
                                    f.boyut[1],
                                    f.kesikler.iter().map(|k| format!("{} ({} px)", k.yer, k.uzunluk)).collect::<Vec<_>>().join("; ")
                                )
                            } else {
                                t!("{}x{} intact", "{}x{} sağlam", f.boyut[0], f.boyut[1])
                            };
                            p.kaydet(IsSonuc { kaynak: f.kaynak, cikti: Some(f.dosya), ozet, kesik: f.kesik, hata: None });
                        }
                    }
                    Err(e) => p.kaydet(IsSonuc::hata(sayfa.clone(), format!("{e:#}"))),
                }
                // Bir sayfadaki tüm figürler tek ilerleme adımı sayılır.
                p.ilerle();
            }
            Ok(())
        }
    }
}

/// İş bitene kadar bekler (testler ve güvenilir kapanış için).
pub fn bitmesini_bekle(kol: &IsKolu) -> IsAnlik {
    let mut an = kol.anlik();
    while an.calisiyor {
        std::thread::sleep(std::time::Duration::from_millis(10));
        an = kol.anlik();
    }
    an
}

#[cfg(test)]
mod testler {
    use super::*;
    use image::RgbaImage;

    fn gecici(ad: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("raven_gorsel_is_{}_{}", std::process::id(), ad));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn bos_girdi_hatasi() {
        let kol = basla(IsAyar::default());
        let an = bitmesini_bekle(&kol);
        assert!(!an.calisiyor);
        assert!(an.hata.as_deref().unwrap_or("").contains("no file or folder"));
        assert!(an.sonuclar.is_empty());
    }

    #[test]
    fn toplu_sikistirma_sonuc_ve_ilerleme() {
        let d = gecici("sik");
        let girdi = d.join("girdi");
        std::fs::create_dir_all(&girdi).unwrap();
        for i in 0..2 {
            let img = RgbaImage::from_pixel(32, 32, image::Rgba([i * 100, 0, 255 - i * 100, 255]));
            img.save(girdi.join(format!("a{i}.png"))).unwrap();
        }
        let cikti = d.join("cikti");
        let ayar = IsAyar {
            tur: IslemTuru::Sikistir,
            dosyalar: vec![girdi],
            cikti_klasor: cikti.clone(),
            ..Default::default()
        };
        let kol = basla(ayar);
        let an = bitmesini_bekle(&kol);
        assert!(an.hata.is_none(), "hata: {:?}", an.hata);
        assert_eq!(an.toplam, 2);
        assert_eq!(an.biten, 2);
        assert_eq!(an.sonuclar.len(), 2);
        assert!(an.sonuclar.iter().all(|s| s.hata.is_none() && s.cikti.as_ref().is_some_and(|p| p.exists())));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn anahtarlama_isi_magenta_sifir_raporlar() {
        let d = gecici("anahtar");
        let girdi = d.join("magenta.png");
        let mut img = RgbaImage::from_pixel(80, 80, image::Rgba([255, 0, 255, 255]));
        for y in 20..60 {
            for x in 20..60 {
                let kenar = y == 20 || y == 59 || x == 20 || x == 59;
                let renk = if kenar { [10, 10, 10, 255] } else { [220, 100, 40, 255] };
                img.put_pixel(x, y, image::Rgba(renk));
            }
        }
        img.save(&girdi).unwrap();
        let cikti = d.join("cikti");
        let ayar = IsAyar {
            tur: IslemTuru::Anahtarla,
            dosyalar: vec![girdi],
            cikti_klasor: cikti.clone(),
            ..Default::default()
        };
        let kol = basla(ayar);
        let an = bitmesini_bekle(&kol);
        assert!(an.hata.is_none(), "hata: {:?}", an.hata);
        assert_eq!(an.sonuclar.len(), 1);
        let s = &an.sonuclar[0];
        assert!(s.ozet.contains("magenta") && s.ozet.ends_with("-> 0"), "özet: {}", s.ozet);
        let hedef = s.cikti.as_ref().expect("çıktı yolu");
        let geri = image::open(hedef).unwrap().to_rgba8();
        assert_eq!(crate::anahtarla::magenta_say_ham(&geri), 0);
        let _ = std::fs::remove_dir_all(&d);
    }
}
