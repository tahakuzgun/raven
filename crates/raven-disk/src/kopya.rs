//! Kopya dosya bulucu: fclones/czkawka yöntemiyle önce boyuta göre gruplar, sonra ilk
//! 64 KB'ın blake3 özetine bakar, en son aynı kalanların tamamını hash'ler.

use raven_dil::t;
use crate::tarama::baglanti_mi;
use anyhow::{Result, bail};
use rayon::prelude::*;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const ILK_PARCA: u64 = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KopyaGrubu {
    pub boyut: u64,
    pub hash: String,
    pub dosyalar: Vec<PathBuf>,
}

impl KopyaGrubu {
    /// İlk dosya dışındakiler silinirse kazanılan yer.
    pub fn kazanc(&self) -> u64 {
        self.boyut.saturating_mul((self.dosyalar.len() as u64).saturating_sub(1))
    }
}

#[derive(Debug, Default)]
pub struct KopyaSayac {
    dosya: AtomicU64,
    boyut: AtomicU64,
    aday: AtomicU64,
    hashlenen: AtomicU64,
    hata: AtomicU64,
    asama: Mutex<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KopyaAnlik {
    pub dosya: u64,
    pub boyut: u64,
    pub aday: u64,
    pub hashlenen: u64,
    pub hata: u64,
    pub asama: String,
}

impl KopyaSayac {
    pub fn yeni() -> Self {
        Self::default()
    }

    fn asama_koy(&self, s: &str) {
        if let Ok(mut g) = self.asama.lock() {
            *g = s.to_string();
        }
    }

    pub fn anlik(&self) -> KopyaAnlik {
        KopyaAnlik {
            dosya: self.dosya.load(Ordering::Relaxed),
            boyut: self.boyut.load(Ordering::Relaxed),
            aday: self.aday.load(Ordering::Relaxed),
            hashlenen: self.hashlenen.load(Ordering::Relaxed),
            hata: self.hata.load(Ordering::Relaxed),
            asama: self.asama.lock().map(|g| g.clone()).unwrap_or_default(),
        }
    }
}

struct GezDurum<'a> {
    sayac: &'a KopyaSayac,
    iptal: &'a AtomicBool,
}

fn dosyalari_gez(dir: &Path, durum: &GezDurum) -> Vec<(u64, PathBuf)> {
    if durum.iptal.load(Ordering::Relaxed) {
        return Vec::new();
    }
    let Ok(oku) = fs::read_dir(dir) else {
        durum.sayac.hata.fetch_add(1, Ordering::Relaxed);
        return Vec::new();
    };
    let mut altlar = Vec::new();
    let mut yerel = Vec::new();
    for giris in oku {
        if durum.iptal.load(Ordering::Relaxed) {
            break;
        }
        let Ok(giris) = giris else {
            durum.sayac.hata.fetch_add(1, Ordering::Relaxed);
            continue;
        };
        let Ok(md) = giris.metadata() else {
            durum.sayac.hata.fetch_add(1, Ordering::Relaxed);
            continue;
        };
        if baglanti_mi(&md) {
            continue;
        }
        if md.is_dir() {
            altlar.push(giris.path());
        } else if md.is_file() {
            let b = md.len();
            if b > 0 {
                yerel.push((b, giris.path()));
                durum.sayac.dosya.fetch_add(1, Ordering::Relaxed);
                durum.sayac.boyut.fetch_add(b, Ordering::Relaxed);
            }
        }
    }
    let parcalar: Vec<Vec<(u64, PathBuf)>> = altlar.into_par_iter().map(|y| dosyalari_gez(&y, durum)).collect();
    for p in parcalar {
        yerel.extend(p);
    }
    yerel
}

fn ilk64_hash(yol: &Path) -> io::Result<[u8; 32]> {
    let mut f = File::open(yol)?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut h = blake3::Hasher::new();
    let mut toplam = 0u64;
    while toplam < ILK_PARCA {
        let istenen = ((ILK_PARCA - toplam) as usize).min(buf.len());
        let n = f.read(&mut buf[..istenen])?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        toplam += n as u64;
    }
    Ok(*h.finalize().as_bytes())
}

fn tam_hash(yol: &Path) -> io::Result<[u8; 32]> {
    let mut f = File::open(yol)?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut h = blake3::Hasher::new();
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(*h.finalize().as_bytes())
}

fn hex(b: &[u8; 32]) -> String {
    let mut s = String::with_capacity(64);
    for x in b {
        use std::fmt::Write;
        let _ = write!(&mut s, "{x:02x}");
    }
    s
}

/// Kopya grupları: her grupta en az iki dosya, ilk dosya tutulacak varsayılan kopyadır.
pub fn bul(kok: &Path) -> Result<Vec<KopyaGrubu>> {
    bul_ile(kok, &KopyaSayac::yeni(), &AtomicBool::new(false))
}

pub fn bul_ile(kok: &Path, sayac: &KopyaSayac, iptal: &AtomicBool) -> Result<Vec<KopyaGrubu>> {
    let kok = std::path::absolute(kok)?;
    let md = fs::symlink_metadata(&kok).map_err(|e| anyhow::anyhow!(t!("could not read path: {} ({e})", "yol okunamadı: {} ({e})", kok.display())))?;
    if !md.is_dir() {
        bail!(t!("not a folder: {}", "klasör değil: {}", kok.display()));
    }
    sayac.asama_koy(t!("scanning files", "dosyalar taranıyor"));
    let durum = GezDurum { sayac, iptal };
    let dosyalar = dosyalari_gez(&kok, &durum);
    if iptal.load(Ordering::Relaxed) {
        bail!(t!("Cancelled", "iptal edildi"));
    }

    sayac.asama_koy(t!("grouping by size", "boyuta göre gruplanıyor"));
    let mut boyut_gruplari: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for (b, p) in dosyalar {
        boyut_gruplari.entry(b).or_default().push(p);
    }
    let adaylar: Vec<(u64, Vec<PathBuf>)> = boyut_gruplari.into_iter().filter(|(_, v)| v.len() >= 2).collect();
    if adaylar.is_empty() {
        return Ok(Vec::new());
    }
    sayac.aday.store(adaylar.iter().map(|(_, v)| v.len() as u64).sum(), Ordering::Relaxed);

    sayac.asama_koy("ilk 64 KB hash");
    let ilk_sonuc: Vec<(u64, Vec<PathBuf>)> = adaylar
        .into_par_iter()
        .flat_map(|(boyut, yollar)| {
            let mut gruplar: HashMap<[u8; 32], Vec<PathBuf>> = HashMap::new();
            for yol in yollar {
                if iptal.load(Ordering::Relaxed) {
                    continue;
                }
                match ilk64_hash(&yol) {
                    Ok(h) => gruplar.entry(h).or_default().push(yol),
                    Err(_) => {
                        sayac.hata.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
            gruplar.into_values().filter(|v| v.len() >= 2).map(|v| (boyut, v)).collect::<Vec<_>>()
        })
        .collect();
    if iptal.load(Ordering::Relaxed) {
        bail!(t!("Cancelled", "iptal edildi"));
    }
    if ilk_sonuc.is_empty() {
        return Ok(Vec::new());
    }

    sayac.asama_koy("tam hash");
    let tam_sonuc: Vec<KopyaGrubu> = ilk_sonuc
        .into_par_iter()
        .flat_map(|(boyut, yollar)| {
            let mut gruplar: HashMap<[u8; 32], Vec<PathBuf>> = HashMap::new();
            for yol in yollar {
                if iptal.load(Ordering::Relaxed) {
                    continue;
                }
                sayac.hashlenen.fetch_add(1, Ordering::Relaxed);
                match tam_hash(&yol) {
                    Ok(h) => gruplar.entry(h).or_default().push(yol),
                    Err(_) => {
                        sayac.hata.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
            gruplar
                .into_iter()
                .filter(|(_, v)| v.len() >= 2)
                .map(|(h, mut dosyalar)| {
                    dosyalar.sort();
                    KopyaGrubu { boyut, hash: hex(&h), dosyalar }
                })
                .collect::<Vec<_>>()
        })
        .collect();
    if iptal.load(Ordering::Relaxed) {
        bail!(t!("Cancelled", "iptal edildi"));
    }
    let mut v = tam_sonuc;
    v.sort_by(|a, b| b.kazanc().cmp(&a.kazanc()).then(b.boyut.cmp(&a.boyut)).then(a.dosyalar[0].cmp(&b.dosyalar[0])));
    Ok(v)
}

#[cfg(test)]
mod testler {
    use super::*;
    use crate::test_veri::gecici;

    #[test]
    fn kopya_gruplama_asamalari() {
        let g = gecici("kopya");
        let kok = g.yol();
        std::fs::create_dir_all(kok.join("alt")).unwrap();
        let buyuk: Vec<u8> = vec![1u8; 70000];
        std::fs::write(kok.join("a.bin"), &buyuk).unwrap();
        std::fs::write(kok.join("alt/b.bin"), &buyuk).unwrap();
        // İlk 64 KB aynı, sonu farklı: tam hash ayırmalı.
        let mut farkli = buyuk.clone();
        farkli[69999] = 2;
        std::fs::write(kok.join("c.bin"), &farkli).unwrap();
        // Aynı boyut, içerik farklı: ilk 64 KB hash ayırmalı.
        std::fs::write(kok.join("d.bin"), vec![3u8; 100]).unwrap();
        std::fs::write(kok.join("e.bin"), vec![4u8; 100]).unwrap();
        // Küçük kopyalar.
        std::fs::write(kok.join("f.txt"), b"merhaba dunya").unwrap();
        std::fs::write(kok.join("alt/g.txt"), b"merhaba dunya").unwrap();
        // Boş dosyalar listelenmez.
        std::fs::write(kok.join("bos1"), []).unwrap();
        std::fs::write(kok.join("bos2"), []).unwrap();

        let sayac = KopyaSayac::yeni();
        let gruplar = bul_ile(&kok, &sayac, &AtomicBool::new(false)).unwrap();
        assert_eq!(gruplar.len(), 2, "{gruplar:?}");
        assert_eq!(gruplar[0].boyut, 70000);
        assert_eq!(gruplar[0].dosyalar.len(), 2);
        assert_eq!(gruplar[0].kazanc(), 70000);
        assert_eq!(gruplar[0].hash.len(), 64);
        assert!(gruplar[0].dosyalar.iter().all(|p| p.file_name().unwrap() != "c.bin"));
        assert_eq!(gruplar[1].dosyalar.len(), 2);
        let anlik = sayac.anlik();
        assert!(anlik.dosya >= 7);
        assert!(anlik.aday >= 2);
        assert!(anlik.hashlenen >= 2);
        assert!(!anlik.asama.is_empty());
    }

    #[test]
    fn kopya_yoksa_bos() {
        let g = gecici("kopya_bos");
        let kok = g.yol();
        std::fs::write(kok.join("a"), b"bir").unwrap();
        std::fs::write(kok.join("b"), b"iki").unwrap();
        assert!(bul(&kok).unwrap().is_empty());
        assert!(bul(&kok.join("olmayan")).is_err());
    }
}
