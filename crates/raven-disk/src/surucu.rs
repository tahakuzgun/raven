//! Windows sürücüleri: harf, ad, toplam ve boş alan. Doğrudan kernel32 çağrılır, ek paket yok.

use raven_dil::t;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct Surucu {
    pub kok: PathBuf,
    pub harf: char,
    pub ad: String,
    pub toplam: u64,
    pub bos: u64,
    pub cikarilabilir: bool,
    pub ag: bool,
}

impl Surucu {
    pub fn dolu(&self) -> u64 {
        self.toplam.saturating_sub(self.bos)
    }
    pub fn oran(&self) -> f32 {
        if self.toplam == 0 { 0.0 } else { self.dolu() as f32 / self.toplam as f32 }
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLogicalDrives() -> u32;
    fn GetDriveTypeW(kok: *const u16) -> u32;
    fn GetDiskFreeSpaceExW(kok: *const u16, kullaniciya_bos: *mut u64, toplam: *mut u64, toplam_bos: *mut u64) -> i32;
    fn GetVolumeInformationW(kok: *const u16, ad: *mut u16, ad_uzunluk: u32, seri: *mut u32, en_uzun: *mut u32, bayrak: *mut u32, fs: *mut u16, fs_uzunluk: u32) -> i32;
}

/// Bağlı sabit, çıkarılabilir ve ağ sürücülerini harf sırasıyla döndürür.
#[cfg(windows)]
pub fn listele() -> Vec<Surucu> {
    let mut v = Vec::new();
    let maske = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if maske & (1 << i) == 0 {
            continue;
        }
        let harf = (b'A' + i as u8) as char;
        let kok = format!("{harf}:\\");
        let genis: Vec<u16> = kok.encode_utf16().chain(std::iter::once(0)).collect();
        let tur = unsafe { GetDriveTypeW(genis.as_ptr()) };
        // 2 çıkarılabilir, 3 sabit, 4 ağ. CD ve bilinmeyenler atlanır.
        if !matches!(tur, 2..=4) {
            continue;
        }
        let (mut bos, mut toplam, mut toplam_bos) = (0u64, 0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(genis.as_ptr(), &mut bos, &mut toplam, &mut toplam_bos) } == 0 || toplam == 0 {
            continue;
        }
        let mut ad = [0u16; 261];
        let ok = unsafe { GetVolumeInformationW(genis.as_ptr(), ad.as_mut_ptr(), ad.len() as u32, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), 0) };
        let mut ad = if ok != 0 {
            let n = ad.iter().position(|c| *c == 0).unwrap_or(0);
            String::from_utf16_lossy(&ad[..n])
        } else {
            String::new()
        };
        if ad.trim().is_empty() {
            ad = match tur {
                2 => t!("Removable disk", "Çıkarılabilir disk").into(),
                4 => t!("Network drive", "Ağ sürücüsü").into(),
                _ => t!("Local disk", "Yerel disk").into(),
            };
        }
        v.push(Surucu { kok: PathBuf::from(kok), harf, ad, toplam, bos: toplam_bos, cikarilabilir: tur == 2, ag: tur == 4 });
    }
    v
}

#[cfg(not(windows))]
pub fn listele() -> Vec<Surucu> {
    Vec::new()
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn c_surucusu_okunur() {
        let v = listele();
        if cfg!(windows) {
            let c = v.iter().find(|s| s.harf == 'C').expect("C: yok");
            assert!(c.toplam > 0 && c.bos <= c.toplam);
            assert!((0.0..=1.0).contains(&c.oran()));
        }
    }
}
