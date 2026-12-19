//! Karışım çekirdeği. Çizelgeden 48 kHz stereo blok üretir; çalma ve render bu kodu kullanır.
//! Her klip için açık bir ffmpeg akışı tutulur, sıradaki blok önceki blokla kesintisiz devam eder.

use crate::HIZ;
use crate::kaynak::{self, Kaynak};
use raven_model::SesIzi;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Klip başlamadan bu kadar kare (3 sn) önce ffmpeg açılır: başladığında süreç hazır olur.
const ONCEDEN: u64 = 3 * HIZ as u64;
/// Döngü dosyası bu süreden kısaysa tümüyle belleğe alınır.
const ONBELLEK_SN: usize = 120;
/// Bu kadar ileri atlama (kare) süreci yeniden açmak yerine okunup atılır. ffmpeg'in açılışı
/// makinede ~0,9 sn sürdüğü için kısa atlamalar anlık olsun diye.
const ILERI_SIN: u64 = 20 * HIZ as u64;

/// Dosya yolu -> tüm içerik (stereo). None: dosya uzun, akışla okunur.
pub type Onbellek = HashMap<PathBuf, Option<Arc<Vec<f32>>>>;

pub struct Karisici {
    parcalar: Vec<Parca>,
    tampon: Vec<f32>,
}

/// Bir izdeki bir klip, çalışmaya hazır hâlde.
struct Parca {
    yol: PathBuf,
    /// Proje karesi olarak başlangıç ve bitiş.
    bas: u64,
    bit: u64,
    /// `bas` anına karşılık gelen dosya karesi.
    ofset: u64,
    /// İz sesi x klip sesi.
    kazanc: f32,
    /// Giriş ve çıkış geçişleri (kare). 0 ise geçiş yok.
    giris: f64,
    cikis: f64,
    dongu: bool,
    onb: Option<Arc<Vec<f32>>>,
    akis: Option<Kol>,
    /// Okunamayan döngü: sessiz kalır.
    olu: bool,
}

/// Açık bir ffmpeg süreci. `ilk`: süreçin ilk örneğinin düştüğü proje karesi.
struct Kol {
    akis: Kaynak,
    ilk: u64,
    okunan: u64,
    /// Döngüsüz dosya bu proje karesinde bitti: bundan sonrası sessiz.
    bitis: Option<u64>,
}

impl Karisici {
    /// Hiçbir şey çalmayan boş karışım (sessizlik üretir).
    pub fn bos() -> Karisici {
        Karisici { parcalar: Vec::new(), tampon: Vec::new() }
    }

    /// Çizelgeyi karışıma hazırlar. Sessiz izler ve bulunamayan dosyalar atlanır.
    /// `onb` önbelleği ertelenmiş olarak paylaşılır: aynı döngü dosyası ikinci kez çözülmez.
    pub fn kur(izler: &[SesIzi], coz: &dyn Fn(&str) -> Option<PathBuf>, onb: &mut Onbellek) -> Karisici {
        let kare = |s: f64| (s * HIZ as f64).round() as u64;
        let mut parcalar = Vec::new();
        for iz in izler.iter().filter(|i| !i.sessiz) {
            for k in &iz.klipler {
                let Some(yol) = coz(&k.kaynak) else { continue };
                // Proje başının gerisine taşan kısım kesilir.
                let (mut bas, mut sure, mut ofset) = (k.bas, k.sure, k.ofset.max(0.0));
                if bas < 0.0 {
                    ofset -= bas;
                    sure += bas;
                    bas = 0.0;
                }
                if !(sure > 0.0) {
                    continue;
                }
                let mut p = Parca {
                    yol: yol.clone(),
                    bas: kare(bas),
                    bit: kare(bas + sure),
                    ofset: kare(ofset),
                    kazanc: iz.seviye * k.seviye,
                    giris: k.giris.max(0.0) as f64 * HIZ as f64,
                    cikis: k.cikis.max(0.0) as f64 * HIZ as f64,
                    dongu: k.dongu,
                    onb: None,
                    akis: None,
                    olu: false,
                };
                if k.dongu {
                    let g = onb
                        .entry(yol.clone())
                        .or_insert_with(|| kaynak::tumunu_oku(&yol, ONBELLEK_SN * HIZ as usize).map(Arc::new));
                    p.olu = g.as_ref().is_some_and(|v| v.is_empty());
                    p.onb = g.clone();
                }
                parcalar.push(p);
            }
        }
        parcalar.sort_by_key(|p| p.bas);
        Karisici { parcalar, tampon: Vec::new() }
    }

    /// `f0` karesinden başlayan `cikti` (stereo, kare başına 2 örnek) kadar karışım yazar.
    /// Dönen: 1.0'ı aşıp kırpılan örnek sayısı.
    pub fn blok_uret(&mut self, f0: u64, cikti: &mut [f32]) -> u64 {
        cikti.fill(0.0);
        let son = f0 + (cikti.len() / 2) as u64;
        self.tampon.resize(cikti.len(), 0.0);
        for p in &mut self.parcalar {
            if p.bit <= f0 {
                p.akis = None;
                continue;
            }
            if p.olu {
                continue;
            }
            // Yakında başlayacak klibin süreci önceden açılır, başlayınca hazır bekler.
            if p.onb.is_none() && p.akis.is_none() && p.bas >= f0 && p.bas < son + ONCEDEN {
                p.akis = p.kol_ac(p.bas, p.ofset);
            }
            if p.bas >= son {
                continue;
            }
            let s = p.bas.max(f0);
            let e = p.bit.min(son);
            let hedef = &mut self.tampon[..2 * (e - s) as usize];
            hedef.fill(0.0);
            p.doldur(s, hedef);
            let o = 2 * (s - f0) as usize;
            for (i, ornek) in hedef.chunks_exact(2).enumerate() {
                let g = p.kazanc * zarf(p, s + i as u64) as f32;
                cikti[o + 2 * i] += ornek[0] * g;
                cikti[o + 2 * i + 1] += ornek[1] * g;
            }
        }
        let mut kirpilan = 0;
        for x in cikti.iter_mut() {
            if x.abs() > 1.0 {
                kirpilan += 1;
                *x = x.clamp(-1.0, 1.0);
            }
        }
        kirpilan
    }
}

/// Klibin o andaki kazanç çarpanı: giriş ve çıkış geçişleri (0..1).
fn zarf(p: &Parca, fr: u64) -> f64 {
    let mut z = 1.0f64;
    if p.giris > 0.0 {
        z = z.min((fr - p.bas) as f64 / p.giris);
    }
    if p.cikis > 0.0 {
        z = z.min((p.bit - fr) as f64 / p.cikis);
    }
    z.max(0.0)
}

/// Süreçten `kadar` kareyi okuyup atar. Dosya bitmeden tamamlanırsa true.
fn ileri_sar(kol: &mut Kol, kadar: u64) -> bool {
    let mut kalan = kadar as usize * 2;
    let mut atik = [0f32; 4096];
    while kalan > 0 {
        let n = kol.akis.oku(&mut atik[..kalan.min(4096)]);
        if n == 0 {
            return false;
        }
        kol.okunan += (n / 2) as u64;
        kalan -= n;
    }
    true
}

impl Parca {
    /// `ilk` proje karesine düşecek, dosyanın `dosya_kare` karesinden başlayan süreç.
    fn kol_ac(&self, ilk: u64, dosya_kare: u64) -> Option<Kol> {
        let akis = Kaynak::ac(&self.yol, dosya_kare as f64 / HIZ as f64, HIZ)?;
        Some(Kol { akis, ilk, okunan: 0, bitis: None })
    }

    /// `s` proje karesinden başlayarak `hedef`i (stereo) doldurur. Eksik kalan kısım sessiz kalır.
    fn doldur(&mut self, s: u64, hedef: &mut [f32]) {
        if let Some(v) = &self.onb {
            let len = (v.len() / 2) as u64;
            let mut idx = (self.ofset + (s - self.bas)) % len;
            for ornek in hedef.chunks_exact_mut(2) {
                ornek[0] = v[2 * idx as usize];
                ornek[1] = v[2 * idx as usize + 1];
                idx = (idx + 1) % len;
            }
            return;
        }
        if matches!(&self.akis, Some(k) if k.bitis.is_some_and(|b| s >= b)) {
            return;
        }
        // Süreç sıradaki kareyle uyuşmuyorsa önce kısa bir ileri atlamayı okuyup atmayı dener;
        // o da olmazsa (geri atlama, uzak atlama, dosya sonu) süreç baştan açılır.
        let uyumlu = match self.akis.as_mut() {
            Some(k) if k.ilk + k.okunan == s => true,
            Some(k) => {
                let q = k.ilk + k.okunan;
                q < s && s - q <= ILERI_SIN && ileri_sar(k, s - q)
            }
            None => false,
        };
        if !uyumlu {
            self.akis = self.kol_ac(s, self.ofset + (s - self.bas));
        }
        let mut dolu = 0;
        let mut sarildi = false;
        while dolu < hedef.len() {
            let Some(kol) = self.akis.as_mut() else { return };
            let n = kol.akis.oku(&mut hedef[dolu..]);
            kol.okunan += (n / 2) as u64;
            dolu += n;
            if dolu >= hedef.len() {
                return;
            }
            if !self.dongu {
                kol.bitis = Some(kol.ilk + kol.okunan);
                return;
            }
            // Döngü dosyası bitti: dosyanın başına dönülür. Başa dönünce hiç veri gelmiyorsa dosya boştur.
            if sarildi && n == 0 {
                self.olu = true;
                return;
            }
            self.akis = self.kol_ac(s + (dolu / 2) as u64, 0);
            sarildi = true;
        }
    }
}
