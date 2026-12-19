//! Çok düzeyli dalga biçimi tepe önbelleği: her yakınlaştırma düzeyi için kova başına en küçük/en büyük
//! örnek. Yakınlaştırma/kaydırma yalnız görünen aralığın kovalarını okur, uzun dosyada da hızlıdır.

use anyhow::Result;
use std::path::Path;

/// En alt düzeyde saniyedeki kova sayısı.
pub const TABAN_HZ: u32 = 4000;

struct Seviye {
    alt: Vec<f32>,
    ust: Vec<f32>,
    /// Bir kovanın saniye cinsinden süresi.
    kova_sn: f64,
}

pub struct TepeOnbellek {
    seviyeler: Vec<Seviye>,
    pub sure: f64,
}

impl TepeOnbellek {
    /// Ses dosyasının (video olsa da ses izinin) tepe önbelleğini kurar.
    pub fn ac(yol: &Path) -> Result<TepeOnbellek> {
        let sure = raven_ses::sure(yol).unwrap_or(0.0);
        let tepe = raven_ses::dalga_tepe(yol, TABAN_HZ)?;
        let gercek_sure = if sure > 0.0 { sure } else { tepe.len() as f64 / TABAN_HZ as f64 };
        Ok(Self::hazir(tepe, TABAN_HZ, gercek_sure))
    }

    /// 48 kHz stereo örneklerden (editördeki güncel tampon) önbellek kurar.
    pub fn orneklerden(ornekler: &[f32], taban_hz: u32) -> TepeOnbellek {
        let taban_hz = taban_hz.max(1);
        let kare = ornekler.len() / 2;
        let kova_kare = (48_000 / taban_hz).max(1) as usize;
        let kova_sayisi = (kare + kova_kare - 1) / kova_kare;
        let mut tepe = vec![[0f32; 2]; kova_sayisi];
        let mut dolu = vec![false; kova_sayisi];
        for (i, o) in ornekler.chunks_exact(2).enumerate() {
            let k = i / kova_kare;
            let alt = o[0].min(o[1]);
            let ust = o[0].max(o[1]);
            if !dolu[k] {
                tepe[k] = [alt, ust];
                dolu[k] = true;
            } else {
                tepe[k][0] = tepe[k][0].min(alt);
                tepe[k][1] = tepe[k][1].max(ust);
            }
        }
        let sure = kare as f64 / 48_000.0;
        Self::hazir(tepe, taban_hz, sure)
    }

    /// Alt düzey tepe dizisinden üst düzeyleri (ikili birleştirme) üretir.
    pub fn hazir(tepe: Vec<[f32; 2]>, taban_hz: u32, sure: f64) -> TepeOnbellek {
        let taban_hz = taban_hz.max(1);
        let alt: Vec<f32> = tepe.iter().map(|t| t[0]).collect();
        let ust: Vec<f32> = tepe.iter().map(|t| t[1]).collect();
        let mut seviyeler = vec![Seviye { alt, ust, kova_sn: 1.0 / taban_hz as f64 }];
        while seviyeler.last().is_some_and(|s| s.alt.len() > 64) && seviyeler.len() < 32 {
            let onceki = seviyeler.last().unwrap();
            let yeni_uzunluk = (onceki.alt.len() + 1) / 2;
            let mut a = Vec::with_capacity(yeni_uzunluk);
            let mut u = Vec::with_capacity(yeni_uzunluk);
            for i in 0..yeni_uzunluk {
                let j = 2 * i;
                let mut mn = onceki.alt[j];
                let mut mx = onceki.ust[j];
                if j + 1 < onceki.alt.len() {
                    mn = mn.min(onceki.alt[j + 1]);
                    mx = mx.max(onceki.ust[j + 1]);
                }
                a.push(mn);
                u.push(mx);
            }
            let kova_sn = onceki.kova_sn * 2.0;
            seviyeler.push(Seviye { alt: a, ust: u, kova_sn });
        }
        TepeOnbellek { seviyeler, sure: sure.max(0.0) }
    }

    pub fn seviye_sayisi(&self) -> usize {
        self.seviyeler.len()
    }

    pub fn kova_sn(&self, seviye: usize) -> f64 {
        self.seviyeler.get(seviye).map(|s| s.kova_sn).unwrap_or(0.0)
    }

    /// En üst düzeyin (tüm dosyanın) en küçük/en büyük değeri.
    pub fn toplam_tepe(&self) -> (f32, f32) {
        match self.seviyeler.last() {
            Some(s) => {
                let mn = s.alt.iter().copied().fold(0f32, f32::min);
                let mx = s.ust.iter().copied().fold(0f32, f32::max);
                (mn, mx)
            }
            None => (0.0, 0.0),
        }
    }

    /// [bas_sn, son_sn] aralığını `genislik` sütuna indirger. Her sütun (en küçük, en büyük).
    /// Yakınlaştırma düzeyi, kova süresi sütun süresini aşmayacak şekilde seçilir.
    pub fn tepe(&self, bas_sn: f64, son_sn: f64, genislik: usize) -> Vec<(f32, f32)> {
        if genislik == 0 {
            return Vec::new();
        }
        let bas = bas_sn.clamp(0.0, self.sure);
        let son = son_sn.clamp(0.0, self.sure);
        if !(son > bas) || self.seviyeler.is_empty() {
            return vec![(0.0, 0.0); genislik];
        }
        let hedef_kova = (son - bas) / genislik as f64;
        let mut secilen = 0usize;
        for (i, s) in self.seviyeler.iter().enumerate() {
            if s.kova_sn <= hedef_kova * 1.0000001 {
                secilen = i;
            } else {
                break;
            }
        }
        let seviye = &self.seviyeler[secilen];
        let len = seviye.alt.len();
        let mut sonuc = Vec::with_capacity(genislik);
        for j in 0..genislik {
            let t0 = bas + (son - bas) * j as f64 / genislik as f64;
            let t1 = bas + (son - bas) * (j + 1) as f64 / genislik as f64;
            let i0 = (t0 / seviye.kova_sn).floor() as usize;
            let mut i1 = (t1 / seviye.kova_sn).ceil() as usize;
            if i0 >= len {
                sonuc.push((0.0, 0.0));
                continue;
            }
            if i1 <= i0 {
                i1 = i0 + 1;
            }
            let i1 = i1.min(len);
            let mut mn = f32::INFINITY;
            let mut mx = f32::NEG_INFINITY;
            for i in i0..i1 {
                mn = mn.min(seviye.alt[i]);
                mx = mx.max(seviye.ust[i]);
            }
            if !mn.is_finite() || !mx.is_finite() {
                sonuc.push((0.0, 0.0));
            } else {
                sonuc.push((mn, mx));
            }
        }
        sonuc
    }
}

#[cfg(test)]
mod test {
    use super::*;

    fn tepe_listesi(n: usize, f: impl Fn(usize) -> [f32; 2]) -> Vec<[f32; 2]> {
        (0..n).map(f).collect()
    }

    #[test]
    fn cok_duzeyli_onbellek_tepe_korur() {
        // 1024 kova: her 4 kovada bir darbe; üst düzeylerde de görünmeli.
        let tepe = tepe_listesi(1024, |i| {
            if i % 4 == 0 { [-0.9, 0.5] } else { [-0.1, 0.2] }
        });
        let onb = TepeOnbellek::hazir(tepe, 1000, 1.024);
        assert!(onb.seviye_sayisi() >= 4, "seviye {}", onb.seviye_sayisi());
        assert!((onb.kova_sn(1) - 0.002).abs() < 1e-12);
        let (mn, mx) = onb.toplam_tepe();
        assert!((mn - (-0.9)).abs() < 1e-6 && (mx - 0.5).abs() < 1e-6, "{mn} {mx}");
        // Tam görünüm, 8 sütun: her sütunda darbe bulunmalı.
        let s = onb.tepe(0.0, 1.024, 8);
        assert_eq!(s.len(), 8);
        assert!(s.iter().all(|(a, b)| (*a - (-0.9)).abs() < 1e-6 && (*b - 0.5).abs() < 1e-6), "{s:?}");
    }

    #[test]
    fn yakinlastirinca_alt_duzey_seciliyor() {
        let tepe = tepe_listesi(4000, |i| [if i == 1234 { -1.0 } else { 0.0 }, if i == 2000 { 1.0 } else { 0.0 }]);
        let onb = TepeOnbellek::hazir(tepe, 1000, 4.0);
        // 0.2 sn genişlik, 400 sütun: darbe 1.234 sn'de, taban düzeyi (0.001 sn) kullanılmalı.
        let s = onb.tepe(1.1, 1.3, 400);
        assert!(s.iter().any(|(a, _)| *a <= -0.99), "darbe görünmeli");
        // Darbe yalnız doğru sütunda yükselmeli.
        let liar = onb.tepe(0.0, 0.5, 50); // 0.001 sn'lik kova, 50 sütun => 0.01 sn/sütun; 1.234 sn dışarıda
        assert!(liar.iter().all(|(a, b)| a.abs() < 1e-6 && b.abs() < 1e-6), "{liar:?}");
        // 4.0 sn tam görünüm 10 sütun: seviye seçimi yukarıda olmalı, tepe 1.0 ve -1.0 korunur.
        let tam = onb.tepe(0.0, 4.0, 10);
        let mn = tam.iter().map(|x| x.0).fold(0f32, f32::min);
        let mx = tam.iter().map(|x| x.1).fold(0f32, f32::max);
        assert_eq!(mn, -1.0);
        assert_eq!(mx, 1.0);
    }

    #[test]
    fn orneklerden_onbellek_dogru_kovalara_boler() {
        // 0.1 sn 48 kHz: 4800 kare, 10 kova (480 kare = 10 ms).
        let mut v = vec![0f32; 4800 * 2];
        for (i, o) in v.chunks_exact_mut(2).enumerate() {
            if i == 1000 {
                o[0] = 0.8;
                o[1] = -0.4;
            }
        }
        let onb = TepeOnbellek::orneklerden(&v, 100);
        assert!((onb.sure - 0.1).abs() < 1e-9);
        let (mn, mx) = onb.toplam_tepe();
        assert!((mn - (-0.4)).abs() < 1e-6 && (mx - 0.8).abs() < 1e-6, "{mn} {mx}");
        let s = onb.tepe(0.0, 0.1, 10);
        assert_eq!(s[2], (-0.4, 0.8), "darbe 2. kovaya düşmeli: {s:?}");
    }

    #[test]
    fn bos_aralik_sifir_doner() {
        let onb = TepeOnbellek::hazir(tepe_listesi(10, |_| [0.0, 0.0]), 1000, 0.01);
        let s = onb.tepe(0.005, 0.005, 4);
        assert_eq!(s.len(), 4);
        assert!(s.iter().all(|&(a, b)| a == 0.0 && b == 0.0));
    }
}
