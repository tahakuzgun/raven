//! EBU R128 / ITU-R BS.1770-4 entegre ses yüksekliği (LUFS). K-ağırlık süzgeci 48 kHz katsayılarıyla
//! çalışır; editör örnekleri zaten 48 kHz stereo gelir.

use raven_dil::{t, tf};
use anyhow::{Result, bail};

/// 48 kHz için BS.1770 K-ağırlık süzgeci: raf (stage 1) + yüksek geçiren (stage 2).
const RAF_B: [f64; 3] = [1.535_124_859_586_97, -2.691_696_189_406_38, 1.198_392_810_852_85];
const RAF_A: [f64; 3] = [1.0, -1.690_659_293_182_41, 0.732_480_774_215_85];
const HP_B: [f64; 3] = [1.0, -2.0, 1.0];
const HP_A: [f64; 3] = [1.0, -1.990_047_454_833_98, 0.990_072_250_366_21];

/// 400 ms blok, 100 ms atlama (75% örtüşme).
const BLOK_SN: f64 = 0.4;
const ATLA_SN: f64 = 0.1;
const MUTLAK_ESIK: f64 = -70.0;

struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    fn yeni(b: [f64; 3], a: [f64; 3]) -> Self {
        Biquad { b0: b[0], b1: b[1], b2: b[2], a1: a[1], a2: a[2], z1: 0.0, z2: 0.0 }
    }
    fn isle(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

struct Kanal {
    raf: Biquad,
    hp: Biquad,
}

impl Kanal {
    fn yeni() -> Self {
        Kanal { raf: Biquad::yeni(RAF_B, RAF_A), hp: Biquad::yeni(HP_B, HP_A) }
    }
    fn isle(&mut self, x: f64) -> f64 {
        let y = self.raf.isle(x);
        self.hp.isle(y)
    }
}

fn gurultu(guc: f64) -> f64 {
    -0.691 + 10.0 * guc.log10()
}

/// Entegre ses yüksekliği (LUFS), kapılama -70 LUFS ve göreli -10 LU ile.
/// `ornekler` 48 kHz stereo (araya örnek) f32.
pub fn entegre_lufs(ornekler: &[f32]) -> Result<f64> {
    let kare = ornekler.len() / 2;
    if kare == 0 {
        bail!(t!("silent audio: LUFS cannot be measured", "sessiz ses: LUFS ölçülemez"));
    }
    let hiz = 48_000usize;
    let (mut sol, mut sag) = (Kanal::yeni(), Kanal::yeni());
    // Kare başına toplam enerji (sol^2 + sağ^2).
    let mut enerji = Vec::with_capacity(kare);
    for o in ornekler.chunks_exact(2) {
        let l = sol.isle(o[0] as f64);
        let r = sag.isle(o[1] as f64);
        enerji.push(l * l + r * r);
    }
    let blok = (BLOK_SN * hiz as f64).round() as usize;
    let atla = (ATLA_SN * hiz as f64).round() as usize;
    // Kayan toplamla blok ortalama güçleri.
    let mut guc_listesi: Vec<f64> = Vec::new();
    if kare < blok {
        let toplam: f64 = enerji.iter().sum();
        let g = toplam / kare as f64;
        if g > 0.0 {
            guc_listesi.push(g);
        }
    } else {
        let mut toplam: f64 = enerji[..blok].iter().sum();
        let mut bas = 0usize;
        loop {
            guc_listesi.push(toplam / blok as f64);
            let sonra = bas + atla;
            if sonra + blok > kare {
                break;
            }
            let cikan: f64 = enerji[bas..bas + atla].iter().sum();
            let giren: f64 = enerji[bas + blok..bas + blok + atla].iter().sum();
            toplam = toplam - cikan + giren;
            bas = sonra;
        }
    }
    let mut ilk: Vec<f64> = guc_listesi
        .into_iter()
        .filter(|&g| g > 0.0 && gurultu(g) > MUTLAK_ESIK)
        .collect();
    if ilk.is_empty() {
        bail!(t!("audio is very quiet: below -70 LUFS, cannot be measured", "ses çok sessiz: -70 LUFS altında, ölçülemez"));
    }
    let ort1 = ilk.iter().sum::<f64>() / ilk.len() as f64;
    let goreli = gurultu(ort1) - 10.0;
    ilk.retain(|&g| gurultu(g) > goreli);
    if ilk.is_empty() {
        bail!(t!("no measurable block", "ölçülebilir blok yok"));
    }
    let ort2 = ilk.iter().sum::<f64>() / ilk.len() as f64;
    Ok(gurultu(ort2))
}

/// Anlık (400 ms pencerede, atlama yok) ortalama gücün LUFS karşılığı; test yardımcısı.
pub fn basit_lufs(ornekler: &[f32]) -> f64 {
    if ornekler.is_empty() {
        return f64::NEG_INFINITY;
    }
    let guc = ornekler.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / (ornekler.len() / 2) as f64;
    if guc > 0.0 { gurultu(guc) } else { f64::NEG_INFINITY }
}

/// Örnek tepe değeri (dBFS).
pub fn tepe_db(ornekler: &[f32]) -> f64 {
    let tepe = ornekler.iter().fold(0f32, |m, x| m.max(x.abs()));
    if tepe <= 0.0 { -120.0 } else { 20.0 * (tepe as f64).log10() }
}

/// Örnekleri `db` kazançla çarpar.
pub fn kazanc_uygula(ornekler: &mut [f32], db: f32) {
    let k = 10f32.powf(db / 20.0);
    for x in ornekler.iter_mut() {
        *x *= k;
    }
}

#[derive(Debug, Clone)]
pub struct NormalizeBilgi {
    pub once_lufs: f64,
    pub sonra_lufs: f64,
    pub kazanc_db: f64,
    pub tepe_db: f64,
}

/// Entegre yüksekliği `hedef` LUFS'e getirecek kazancı uygular ve yeniden ölçer.
pub fn normalize_et(ornekler: &mut [f32], hedef: f64) -> Result<NormalizeBilgi> {
    if !hedef.is_finite() || !(-70.0..=0.0).contains(&hedef) {
        bail!(tf!("LUFS target must be between -70 and 0: {hedef}", "LUFS hedefi -70..0 arasında olmalı: {hedef}"));
    }
    let once = entegre_lufs(ornekler)?;
    let kazanc = (hedef - once) as f32;
    kazanc_uygula(ornekler, kazanc);
    let sonra = entegre_lufs(ornekler).unwrap_or(hedef);
    Ok(NormalizeBilgi { once_lufs: once, sonra_lufs: sonra, kazanc_db: kazanc as f64, tepe_db: tepe_db(ornekler) })
}

#[cfg(test)]
mod test {
    use super::*;

    fn sinus(genlik: f32, hz: f32, sn: f32) -> Vec<f32> {
        let n = (sn * 48_000.0) as usize;
        let mut v = Vec::with_capacity(n * 2);
        for i in 0..n {
            let x = genlik * (2.0 * std::f32::consts::PI * hz * i as f32 / 48_000.0).sin();
            v.push(x);
            v.push(x);
        }
        v
    }

    #[test]
    fn bilinen_sinus_lufs() {
        // 997 Hz stereo, tepe 0.5: ffmpeg ebur128 aynı sinyal için -6.0 LUFS veriyor (ölçüm -6.02).
        let v = sinus(0.5, 997.0, 3.0);
        let l = entegre_lufs(&v).expect("ölçüm");
        assert!((l - (-6.02)).abs() < 0.15, "LUFS {l}");
        // Genlik yarısı (-6 dB) yüksekliği 6 LU düşürmeli.
        let v2 = sinus(0.25, 997.0, 3.0);
        let l2 = entegre_lufs(&v2).expect("ölçüm");
        assert!((l - l2 - 6.02).abs() < 0.1, "fark {}", l - l2);
        // Tepe 0.1 (ffmpeg: -20.0 LUFS).
        let l3 = entegre_lufs(&sinus(0.1, 997.0, 3.0)).expect("ölçüm");
        assert!((l3 - (-20.0)).abs() < 0.1, "LUFS {l3}");
    }

    #[test]
    fn normalize_hedefe_goturur() {
        let mut v = sinus(0.1, 997.0, 2.0);
        let b = normalize_et(&mut v, -14.0).expect("normalize");
        assert!((b.sonra_lufs - (-14.0)).abs() < 0.05, "sonra {}", b.sonra_lufs);
        assert!(b.kazanc_db > 0.0);
        assert!((b.once_lufs - (-20.0)).abs() < 0.2, "önce {}", b.once_lufs);
    }

    #[test]
    fn cok_sessiz_sinyal_hata() {
        let v = vec![0f32; 48_000 * 2];
        assert!(entegre_lufs(&v).is_err());
    }
}
