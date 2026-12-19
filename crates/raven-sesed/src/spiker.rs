//! Sessizlik algılama ve konuşma bölgeleri. 20 ms'lik pencerelerin 10 ms'de bir RMS seviyesi
//! (dBFS) eşiğe göre konuşma/sessiz sayılır; kısa boşluklar birleştirilir, çok kısa konuşmalar atılır.

use crate::HIZ;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aralik {
    pub bas: f64,
    pub son: f64,
}

impl Aralik {
    pub fn sure(&self) -> f64 {
        (self.son - self.bas).max(0.0)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AlgilamaAyar {
    /// Bu dBFS'in üstü konuşma sayılır.
    pub esik_db: f32,
    /// Bundan kısa sessizlikler konuşma arasında kaybolur (birleştirilir).
    pub min_sessiz_sn: f64,
    /// Bundan kısa konuşma parçaları atılır.
    pub min_konusma_sn: f64,
}

impl Default for AlgilamaAyar {
    fn default() -> Self {
        AlgilamaAyar { esik_db: -40.0, min_sessiz_sn: 0.3, min_konusma_sn: 0.1 }
    }
}

const PENCERE_MS: usize = 20;
const ATLA_MS: usize = 10;

fn pencere_ornek() -> usize {
    PENCERE_MS * HIZ as usize / 1000
}
fn atla_ornek() -> usize {
    ATLA_MS * HIZ as usize / 1000
}

#[inline]
fn enerji(ornekler: &[f32], i: usize) -> f64 {
    let l = ornekler[2 * i] as f64;
    let r = ornekler[2 * i + 1] as f64;
    l * l + r * r
}

fn db(guc: f64) -> f64 {
    if guc <= 1e-24 {
        -120.0
    } else {
        20.0 * guc.sqrt().log10()
    }
}

/// Her 10 ms'de bir 20 ms'lik pencerenin RMS ses seviyesi (dBFS).
pub fn pencere_db(ornekler: &[f32]) -> Vec<f64> {
    let kare = ornekler.len() / 2;
    let pencere = pencere_ornek();
    let atla = atla_ornek();
    if kare == 0 {
        return Vec::new();
    }
    if kare < pencere {
        let guc: f64 = (0..kare).map(|i| enerji(ornekler, i)).sum::<f64>() / (2.0 * kare as f64);
        return vec![db(guc)];
    }
    let mut sonuc = Vec::with_capacity((kare - pencere) / atla + 1);
    let mut toplam: f64 = (0..pencere).map(|i| enerji(ornekler, i)).sum();
    sonuc.push(db(toplam / (2.0 * pencere as f64)));
    let mut bas = 0usize;
    loop {
        let yeni = bas + atla;
        if yeni + pencere > kare {
            break;
        }
        for k in 0..atla {
            toplam -= enerji(ornekler, bas + k);
            toplam += enerji(ornekler, yeni + pencere - atla + k);
        }
        bas = yeni;
        sonuc.push(db(toplam / (2.0 * pencere as f64)));
    }
    sonuc
}

/// Etkin (eşik üstü) pencere koşuları: her koşu (ilk_pencere, son_pencere) ve saniye karşılığı.
fn kosular(ornekler: &[f32], esik_db: f32) -> Vec<Aralik> {
    let kare = ornekler.len() / 2;
    let pencere = pencere_ornek();
    let atla = atla_ornek();
    let toplam_sn = kare as f64 / HIZ as f64;
    let dbler = pencere_db(ornekler);
    let mut ham: Vec<Aralik> = Vec::new();
    let mut bas: Option<usize> = None;
    for (i, &d) in dbler.iter().enumerate() {
        if d > esik_db as f64 {
            if bas.is_none() {
                bas = Some(i);
            }
        } else if let Some(b) = bas.take() {
            let son_i = i - 1;
            ham.push(Aralik {
                bas: (b * atla) as f64 / HIZ as f64,
                son: ((son_i * atla + pencere) as f64 / HIZ as f64).min(toplam_sn),
            });
        }
    }
    if let Some(b) = bas {
        let son_i = dbler.len() - 1;
        ham.push(Aralik {
            bas: (b * atla) as f64 / HIZ as f64,
            son: ((son_i * atla + pencere) as f64 / HIZ as f64).min(toplam_sn),
        });
    }
    ham
}

/// Konuşma bölgeleri: kısa sessizlikler birleştirilir, kısa konuşmalar atılır.
pub fn konusma_bolgeleri(ornekler: &[f32], ayar: AlgilamaAyar) -> Vec<Aralik> {
    let ham = kosular(ornekler, ayar.esik_db);
    let mut birlesik: Vec<Aralik> = Vec::new();
    for a in ham {
        if let Some(son) = birlesik.last_mut() {
            if a.bas - son.son <= ayar.min_sessiz_sn {
                son.son = son.son.max(a.son);
                continue;
            }
        }
        birlesik.push(a);
    }
    birlesik.into_iter().filter(|a| a.sure() >= ayar.min_konusma_sn).collect()
}

/// Baş/son sessizliği kırpmak için ilk ve son konuşma örneği (kare sınırı): (bas_kare, son_kare).
/// Hiç konuşma yoksa (tam sessiz) None.
pub fn sessizlik_kirp_sinirlari(ornekler: &[f32], esik_db: f32) -> Option<(usize, usize)> {
    let kare = ornekler.len() / 2;
    let pencere = pencere_ornek();
    let atla = atla_ornek();
    let dbler = pencere_db(ornekler);
    let ilk = dbler.iter().position(|&d| d > esik_db as f64)?;
    let son = dbler.iter().rposition(|&d| d > esik_db as f64)?;
    let bas = (ilk * atla).min(kare);
    let bit = ((son * atla + pencere) as usize).min(kare);
    if bit > bas { Some((bas, bit)) } else { None }
}

#[cfg(test)]
mod test {
    use super::*;

    fn sessiz(sn: f64) -> Vec<f32> {
        vec![0f32; ((sn * HIZ as f64).round() as usize) * 2]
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

    fn birlestir(parcalar: &[Vec<f32>]) -> Vec<f32> {
        parcalar.iter().flat_map(|p| p.iter().copied()).collect()
    }

    #[test]
    fn iki_ton_arasi_kisa_bosluk_birlesir_uzun_bosluk_ayrilir() {
        let v = birlestir(&[sessiz(0.5), ton(1.0, 0.3, 300.0), sessiz(0.1), ton(1.0, 0.3, 300.0), sessiz(0.5)]);
        let ayar = AlgilamaAyar::default();
        let b = konusma_bolgeleri(&v, ayar);
        assert_eq!(b.len(), 1, "{b:?}");
        assert!((b[0].bas - 0.5).abs() < 0.03, "bas {}", b[0].bas);
        assert!((b[0].son - 2.6).abs() < 0.03, "son {}", b[0].son);
        // Uzun boşluk ayırır.
        let v2 = birlestir(&[ton(0.5, 0.3, 300.0), sessiz(0.6), ton(0.5, 0.3, 300.0)]);
        let b2 = konusma_bolgeleri(&v2, ayar);
        assert_eq!(b2.len(), 2, "{b2:?}");
    }

    #[test]
    fn kisik_ton_konusma_sayilmaz_esik_altinda() {
        // Genlik 0.002 ~ -54 dBFS, -40 eşiğinin altında.
        let v = birlestir(&[sessiz(0.2), ton(0.5, 0.002, 300.0), sessiz(0.2)]);
        let b = konusma_bolgeleri(&v, AlgilamaAyar::default());
        assert!(b.is_empty(), "{b:?}");
        assert!(sessizlik_kirp_sinirlari(&v, -40.0).is_none());
    }

    #[test]
    fn sessizlik_kirpma_sinirlari_dogru() {
        let v = birlestir(&[sessiz(0.5), ton(1.0, 0.3, 300.0), sessiz(0.5)]);
        let (a, b) = sessizlik_kirp_sinirlari(&v, -40.0).expect("konuşma var");
        let bas_sn = a as f64 / HIZ as f64;
        let son_sn = b as f64 / HIZ as f64;
        assert!((bas_sn - 0.5).abs() < 0.03, "bas {bas_sn}");
        assert!((son_sn - 1.5).abs() < 0.03, "son {son_sn}");
    }
}
