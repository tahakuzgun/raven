//! Yıkıcı olmayan düzenleme belgesi: kaynak dosyaya dokunulmaz, değişiklikler bellek tamponunda
//! tutulur, her düzenlemeden önce anlık görüntü alınır (geri al / yinele).

use raven_dil::{t, tf};
use crate::lufs::{self, NormalizeBilgi};
use anyhow::{Result, bail};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

pub const HIZ: usize = 48_000;
/// Geri al için tutulan en fazla anlık görüntü.
const GECMIS_SINIR: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Egri {
    Lineer,
    Ustel,
    Logaritmik,
    SEgri,
}

impl Egri {
    pub fn ad(self) -> &'static str {
        match self {
            Egri::Lineer => t!("Linear", "Lineer"),
            Egri::Ustel => t!("Exponential", "Üstel"),
            Egri::Logaritmik => t!("Logarithmic", "Logaritmik"),
            Egri::SEgri => t!("S-curve", "S-eğri"),
        }
    }
    pub fn hepsi() -> [Egri; 4] {
        [Egri::Lineer, Egri::Ustel, Egri::Logaritmik, Egri::SEgri]
    }
}

/// Fade eğrisi değeri: t=0'da 0, t=1'de 1, arada artan.
pub fn egri_degeri(egri: Egri, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    match egri {
        Egri::Lineer => t,
        // Yavaş başlar, hızlı biter.
        Egri::Ustel => t * t,
        // Hızlı başlar, yavaş biter.
        Egri::Logaritmik => t.sqrt(),
        Egri::SEgri => t * t * (3.0 - 2.0 * t),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FadeTuru {
    Giris,
    Cikis,
}

impl FadeTuru {
    pub fn ad(self) -> &'static str {
        match self {
            FadeTuru::Giris => t!("Fade in", "Fade in"),
            FadeTuru::Cikis => t!("Fade out", "Fade out"),
        }
    }
}

/// Fade uygular: girişte 0 -> 1, çıkışta 1 -> 0, seçilen eğriyle.
pub fn fade_uygula(ornekler: &mut [f32], tur: FadeTuru, egri: Egri) {
    let kare = ornekler.len() / 2;
    if kare == 0 {
        return;
    }
    let son = (kare - 1).max(1) as f32;
    for i in 0..kare {
        let t = i as f32 / son;
        let g = match tur {
            FadeTuru::Giris => egri_degeri(egri, t),
            FadeTuru::Cikis => 1.0 - egri_degeri(egri, t),
        };
        ornekler[2 * i] *= g;
        ornekler[2 * i + 1] *= g;
    }
}

#[derive(Debug, Clone)]
pub struct LimiterBilgi {
    pub once_tepe_db: f64,
    pub sonra_tepe_db: f64,
    pub etkilenen_kare: usize,
}

/// Tepe sınırlayıcı: 2 ms ileri bakış, 50 ms bırakma. Eşik altındaki örnekler değişmez,
/// çıkış tepesi eşiği aşmaz.
pub fn sinirla_ornekler(ornekler: &mut [f32], esik_db: f32) -> LimiterBilgi {
    let kare = ornekler.len() / 2;
    let esik = 10f32.powf(esik_db / 20.0);
    let once_tepe_db = lufs::tepe_db(ornekler);
    if kare == 0 {
        return LimiterBilgi { once_tepe_db, sonra_tepe_db: once_tepe_db, etkilenen_kare: 0 };
    }
    let ileri = ((0.002 * HIZ as f32) as usize).max(1);
    let mut gerek: Vec<f32> = Vec::with_capacity(kare);
    for o in ornekler.chunks_exact(2) {
        let tepe = o[0].abs().max(o[1].abs());
        gerek.push(if tepe > esik { esik / tepe } else { 1.0 });
    }
    // target[i] = gerek[i..=i+ileri] içindeki en küçük kazanç (monoton kuyruk).
    let mut hedef = vec![1f32; kare];
    let mut kuyruk: VecDeque<usize> = VecDeque::new();
    for i in (0..kare).rev() {
        while kuyruk.back().is_some_and(|&j| gerek[j] >= gerek[i]) {
            kuyruk.pop_back();
        }
        kuyruk.push_back(i);
        while kuyruk.front().is_some_and(|&j| j > i + ileri) {
            kuyruk.pop_front();
        }
        hedef[i] = gerek[*kuyruk.front().unwrap()];
    }
    let birakma = 1.0 - (-1.0f32 / (0.050 * HIZ as f32)).exp();
    let mut g = 1.0f32;
    let mut etkilenen = 0usize;
    for i in 0..kare {
        let t = hedef[i];
        if t < g {
            g = t;
        } else {
            g += (t - g) * birakma;
            if g > t {
                g = t;
            }
        }
        if g < 0.999_999 {
            etkilenen += 1;
        }
        ornekler[2 * i] *= g;
        ornekler[2 * i + 1] *= g;
    }
    LimiterBilgi { once_tepe_db, sonra_tepe_db: lufs::tepe_db(ornekler), etkilenen_kare: etkilenen }
}

#[derive(Clone)]
struct Gecmis {
    ornekler: Vec<f32>,
    secim: Option<(usize, usize)>,
    pano: Vec<f32>,
    etiket: String,
}

/// Açık ses belgesi. `ornekler`: 48 kHz stereo, araya örnek.
#[derive(Clone)]
pub struct Belge {
    pub kaynak: Option<PathBuf>,
    pub ad: String,
    pub ornekler: Vec<f32>,
    /// Seçim, kare (örnek çifti) aralığı: (bas, son).
    pub secim: Option<(usize, usize)>,
    pub pano: Vec<f32>,
    gecmis: std::collections::VecDeque<Gecmis>,
    gelecek: Vec<Gecmis>,
}

impl Belge {
    pub fn yeni(kaynak: Option<PathBuf>, ornekler: Vec<f32>) -> Belge {
        let ad = kaynak.as_ref().and_then(|p| p.file_name()).and_then(|s| s.to_str()).unwrap_or("ses").to_string();
        Belge { kaynak, ad, ornekler, secim: None, pano: Vec::new(), gecmis: VecDeque::new(), gelecek: Vec::new() }
    }

    pub fn dosyadan(yol: &Path) -> Result<Belge> {
        let ornekler = raven_ses::ornekler(yol)?;
        Ok(Belge::yeni(Some(yol.to_path_buf()), ornekler))
    }

    pub fn kare_sayisi(&self) -> usize {
        self.ornekler.len() / 2
    }

    pub fn sure(&self) -> f64 {
        self.kare_sayisi() as f64 / HIZ as f64
    }

    pub fn sn_den_kare(sn: f64) -> usize {
        if !sn.is_finite() || sn <= 0.0 { 0 } else { (sn * HIZ as f64).round() as usize }
    }

    pub fn kare_den_sn(kare: usize) -> f64 {
        kare as f64 / HIZ as f64
    }

    /// Seçimi saniyeden kareye çevirir; sıralar, sınırlar.
    pub fn secim_kur_sn(&mut self, a: f64, b: f64) {
        let k1 = Self::sn_den_kare(a.min(b)).min(self.kare_sayisi());
        let k2 = Self::sn_den_kare(a.max(b)).min(self.kare_sayisi());
        self.secim = if k2 > k1 { Some((k1, k2)) } else { None };
    }

    pub fn secim_kur_kare(&mut self, a: usize, b: usize) {
        let son = self.kare_sayisi();
        let k1 = a.min(b).min(son);
        let k2 = a.max(b).min(son);
        self.secim = if k2 > k1 { Some((k1, k2)) } else { None };
    }

    pub fn secim_temizle(&mut self) {
        self.secim = None;
    }

    /// Geçerli (sınırlanmış) seçim.
    pub fn secim_aralik(&self) -> Option<(usize, usize)> {
        let (a, b) = self.secim?;
        let son = self.kare_sayisi();
        let a = a.min(son);
        let b = b.min(son);
        if b > a { Some((a, b)) } else { None }
    }

    pub fn secim_sn(&self) -> Option<(f64, f64)> {
        self.secim_aralik().map(|(a, b)| (Self::kare_den_sn(a), Self::kare_den_sn(b)))
    }

    pub fn geri_var(&self) -> bool {
        !self.gecmis.is_empty()
    }
    pub fn yinele_var(&self) -> bool {
        !self.gelecek.is_empty()
    }

    fn anlik(&self, etiket: &str) -> Gecmis {
        Gecmis { ornekler: self.ornekler.clone(), secim: self.secim, pano: self.pano.clone(), etiket: etiket.to_string() }
    }

    fn kaydet(&mut self, etiket: &str) {
        let an = self.anlik(etiket);
        if self.gecmis.len() >= GECMIS_SINIR {
            self.gecmis.pop_front();
        }
        self.gecmis.push_back(an);
        self.gelecek.clear();
    }

    pub fn geri_al(&mut self) -> Option<String> {
        let g = self.gecmis.pop_back()?;
        let simdi = self.anlik(&g.etiket);
        self.gelecek.push(simdi);
        self.ornekler = g.ornekler;
        self.secim = g.secim;
        self.pano = g.pano;
        Some(g.etiket)
    }

    pub fn yinele(&mut self) -> Option<String> {
        let g = self.gelecek.pop()?;
        let simdi = self.anlik(&g.etiket);
        self.gecmis.push_back(simdi);
        self.ornekler = g.ornekler;
        self.secim = g.secim;
        self.pano = g.pano;
        Some(g.etiket)
    }

    fn kes_aralik(&mut self, bas: usize, son: usize) {
        let son = son.min(self.kare_sayisi());
        if bas >= son {
            return;
        }
        self.ornekler.drain(bas * 2..son * 2);
    }

    fn ekle_aralik(&mut self, poz: usize, parca: &[f32]) {
        let poz = poz.min(self.kare_sayisi());
        let parca: Vec<f32> = parca.to_vec();
        self.ornekler.splice(poz * 2..poz * 2, parca);
    }

    /// Seçimi panoya kopyalar (geçmişi değiştirmez).
    pub fn kopyala(&mut self) -> Result<()> {
        let (a, b) = self.secim_aralik().ok_or_else(|| anyhow::anyhow!(t!("no selection", "seçim yok")))?;
        self.pano = self.ornekler[a * 2..b * 2].to_vec();
        Ok(())
    }

    pub fn kes(&mut self) -> Result<()> {
        let (a, b) = self.secim_aralik().ok_or_else(|| anyhow::anyhow!(t!("no selection", "seçim yok")))?;
        self.kaydet("kes");
        self.pano = self.ornekler[a * 2..b * 2].to_vec();
        self.kes_aralik(a, b);
        self.secim = None;
        Ok(())
    }

    pub fn sil(&mut self) -> Result<()> {
        let (a, b) = self.secim_aralik().ok_or_else(|| anyhow::anyhow!(t!("no selection", "seçim yok")))?;
        self.kaydet("sil");
        self.kes_aralik(a, b);
        self.secim = None;
        Ok(())
    }

    /// Panoyu `poz_kare` konumuna yapıştırır, yapıştırılanı seçer.
    pub fn yapistir(&mut self, poz_kare: usize) -> Result<()> {
        if self.pano.is_empty() {
            bail!(t!("clipboard is empty", "pano boş"));
        }
        self.kaydet(t!("paste", "yapıştır"));
        let kare = self.pano.len() / 2;
        let poz = poz_kare.min(self.kare_sayisi());
        let parca = self.pano.clone();
        self.ekle_aralik(poz, &parca);
        self.secim = Some((poz, poz + kare));
        Ok(())
    }

    /// `poz_kare` konumuna `sure_sn` saniyelik sessizlik ekler.
    pub fn sessizlik_ekle(&mut self, poz_kare: usize, sure_sn: f64) -> Result<()> {
        let kare = Self::sn_den_kare(sure_sn);
        if kare == 0 {
            bail!(t!("silence duration must be greater than zero", "sessizlik süresi sıfırdan büyük olmalı"));
        }
        self.kaydet("sessizlik ekle");
        let poz = poz_kare.min(self.kare_sayisi());
        self.ekle_aralik(poz, &vec![0f32; kare * 2]);
        self.secim = Some((poz, poz + kare));
        Ok(())
    }

    /// `bas..son` kare aralığına fade uygular.
    pub fn fade_kare(&mut self, bas: usize, son: usize, tur: FadeTuru, egri: Egri) -> Result<()> {
        let son = son.min(self.kare_sayisi());
        if son <= bas {
            bail!(t!("empty range for fade", "fade için boş aralık"));
        }
        self.kaydet("fade");
        fade_uygula(&mut self.ornekler[bas * 2..son * 2], tur, egri);
        Ok(())
    }

    /// Seçime fade uygular.
    pub fn fade_secim(&mut self, tur: FadeTuru, egri: Egri) -> Result<()> {
        let (a, b) = self.secim_aralik().ok_or_else(|| anyhow::anyhow!(t!("make a selection for fade", "fade için seçim yap")))?;
        self.fade_kare(a, b, tur, egri)
    }

    pub fn kazanc_kare(&mut self, bas: usize, son: usize, db: f32) -> Result<()> {
        let son = son.min(self.kare_sayisi());
        if son <= bas {
            bail!(t!("empty range for gain", "kazanç için boş aralık"));
        }
        if !db.is_finite() {
            bail!(tf!("invalid gain: {db}", "kazanç geçersiz: {db}"));
        }
        self.kaydet(t!("gain", "kazanç"));
        let k = 10f32.powf(db / 20.0);
        for x in &mut self.ornekler[bas * 2..son * 2] {
            *x *= k;
        }
        Ok(())
    }

    pub fn kazanc_secim(&mut self, db: f32) -> Result<()> {
        let (a, b) = self.secim_aralik().ok_or_else(|| anyhow::anyhow!(t!("make a selection for gain", "kazanç için seçim yap")))?;
        self.kazanc_kare(a, b, db)
    }

    /// LUFS'e normalleştirir: seçim varsa seçim, yoksa tüm belge.
    pub fn normallestir(&mut self, hedef_lufs: f64) -> Result<NormalizeBilgi> {
        let (a, b) = self.secim_aralik().unwrap_or((0, self.kare_sayisi()));
        if b <= a {
            bail!(t!("document is empty", "belge boş"));
        }
        // Önce ölçüm ve hedef denetimi: hata olursa geçmiş kirletilmesin.
        if !hedef_lufs.is_finite() || !(-70.0..=0.0).contains(&hedef_lufs) {
            bail!(tf!("LUFS target must be between -70 and 0: {hedef_lufs}", "LUFS hedefi -70..0 arasında olmalı: {hedef_lufs}"));
        }
        let _ = lufs::entegre_lufs(&self.ornekler[a * 2..b * 2])?;
        self.kaydet(t!("normalize", "normalleştir"));
        lufs::normalize_et(&mut self.ornekler[a * 2..b * 2], hedef_lufs)
    }

    /// Tepe sınırlama: seçim varsa seçim, yoksa tüm belge.
    pub fn tepe_sinirla(&mut self, esik_db: f32) -> Result<LimiterBilgi> {
        let (a, b) = self.secim_aralik().unwrap_or((0, self.kare_sayisi()));
        if b <= a {
            bail!(t!("document is empty", "belge boş"));
        }
        self.kaydet(t!("limit peaks", "tepe sınırla"));
        Ok(sinirla_ornekler(&mut self.ornekler[a * 2..b * 2], esik_db))
    }

    /// Hızı perdeyi koruyarak değiştirir (ffmpeg atempo). Seçim varsa yalnız seçim.
    pub fn hiz_degistir(&mut self, oran: f32) -> Result<()> {
        if !(oran > 0.0) || !oran.is_finite() {
            bail!(tf!("speed ratio must be greater than zero: {oran}", "hız oranı sıfırdan büyük olmalı: {oran}"));
        }
        if (oran - 1.0).abs() < 1e-6 {
            return Ok(());
        }
        let (a, b) = self.secim_aralik().unwrap_or((0, self.kare_sayisi()));
        if b <= a {
            bail!(t!("document is empty", "belge boş"));
        }
        let parca = ffmpeg_ile_hizla(&self.ornekler[a * 2..b * 2], oran)?;
        let yeni_kare = parca.len() / 2;
        self.kaydet(t!("speed", "hız"));
        self.ornekler.splice(a * 2..b * 2, parca);
        if self.secim_aralik().is_some() {
            self.secim = Some((a, a + yeni_kare));
        }
        Ok(())
    }

    /// Seçime (yoksa bütün belgeye) ffmpeg süzgeci uygular; geri alınabilir.
    pub fn suzgec_uygula(&mut self, af: &str, etiket: &str) -> Result<()> {
        let (a, b) = self.secim_aralik().unwrap_or((0, self.kare_sayisi()));
        if b <= a {
            bail!(t!("document is empty", "belge boş"));
        }
        let parca = crate::ffmpeg::suzgec(&self.ornekler[a * 2..b * 2], af)?;
        let yeni_kare = parca.len() / 2;
        self.kaydet(etiket);
        self.ornekler.splice(a * 2..b * 2, parca);
        if self.secim_aralik().is_some() {
            self.secim = Some((a, a + yeni_kare));
        }
        Ok(())
    }

    /// 16 bit WAV olarak yazar (48 kHz stereo).
    pub fn wav_yaz(&self, yol: &Path) -> Result<()> {
        crate::ffmpeg::wav_yaz(yol, &self.ornekler, crate::HIZ)
    }

    /// Güncel tampondan dalga önbelleği.
    pub fn dalga(&self) -> crate::dalga::TepeOnbellek {
        crate::dalga::TepeOnbellek::orneklerden(&self.ornekler, crate::dalga::TABAN_HZ)
    }
}

fn ffmpeg_ile_hizla(ornekler: &[f32], oran: f32) -> Result<Vec<f32>> {
    crate::ffmpeg::atempo(ornekler, oran)
}

#[cfg(test)]
mod test {
    use super::*;

    fn parca(kare: usize, f: impl Fn(usize) -> f32) -> Vec<f32> {
        let mut v = Vec::with_capacity(kare * 2);
        for i in 0..kare {
            let x = f(i);
            v.push(x);
            v.push(x);
        }
        v
    }

    #[test]
    fn fade_egrileri_uc_degerleri_ve_artanlik() {
        for e in Egri::hepsi() {
            assert_eq!(egri_degeri(e, 0.0), 0.0, "{:?}", e);
            assert!((egri_degeri(e, 1.0) - 1.0).abs() < 1e-6, "{:?}", e);
            let mut once = 0.0;
            for i in 0..=20 {
                let v = egri_degeri(e, i as f32 / 20.0);
                assert!(v >= once - 1e-6, "{:?} azaldı", e);
                once = v;
            }
        }
        assert!((egri_degeri(Egri::Lineer, 0.5) - 0.5).abs() < 1e-6);
        assert!((egri_degeri(Egri::Ustel, 0.5) - 0.25).abs() < 1e-6);
        assert!((egri_degeri(Egri::Logaritmik, 0.5) - 0.5f32.sqrt()).abs() < 1e-6);
        assert!((egri_degeri(Egri::SEgri, 0.5) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn fade_uygulamasi_uc_ve_tepe() {
        let mut v = parca(101, |_| 1.0);
        fade_uygula(&mut v, FadeTuru::Giris, Egri::Lineer);
        assert_eq!(v[0], 0.0);
        assert!((v[2 * 50] - 0.5).abs() < 1e-5);
        assert!((v[2 * 100] - 1.0).abs() < 1e-5);
        let mut v2 = parca(101, |_| 1.0);
        fade_uygula(&mut v2, FadeTuru::Cikis, Egri::Lineer);
        assert!((v2[0] - 1.0).abs() < 1e-5);
        assert!((v2[2 * 50] - 0.5).abs() < 1e-5);
        assert_eq!(v2[2 * 100], 0.0);
    }

    #[test]
    fn kes_kopyala_yapistir_sil_ve_geri_al() {
        let mut b = Belge::yeni(None, parca(1000, |i| i as f32));
        assert_eq!(b.kare_sayisi(), 1000);
        b.secim_kur_kare(100, 200);
        b.sil().unwrap();
        assert_eq!(b.kare_sayisi(), 900);
        // 99'dan sonra 200 gelmeli.
        assert_eq!(b.ornekler[2 * 99], 99.0);
        assert_eq!(b.ornekler[2 * 100], 200.0);
        b.geri_al().unwrap();
        assert_eq!(b.kare_sayisi(), 1000);
        assert_eq!(b.ornekler[2 * 100], 100.0);
        // Kes + yapıştır.
        b.secim_kur_kare(100, 200);
        b.kes().unwrap();
        assert_eq!(b.kare_sayisi(), 900);
        assert_eq!(b.pano.len() / 2, 100);
        b.secim_kur_kare(300, 300);
        b.yapistir(300).unwrap();
        assert_eq!(b.kare_sayisi(), 1000);
        assert_eq!(b.secim_aralik(), Some((300, 400)));
        assert_eq!(b.ornekler[2 * 300], 100.0);
        assert_eq!(b.ornekler[2 * 399], 199.0);
        // Sınır: belge sonuna yapıştır.
        b.secim_kur_kare(0, 10);
        b.kopyala().unwrap();
        b.yapistir(100_000).unwrap();
        assert_eq!(b.kare_sayisi(), 1010);
        assert_eq!(b.secim_aralik(), Some((1000, 1010)));
        // Yinele: geri al sonra yinele aynı duruma döner.
        b.geri_al().unwrap();
        assert_eq!(b.kare_sayisi(), 1000);
        b.yinele().unwrap();
        assert_eq!(b.kare_sayisi(), 1010);
    }

    #[test]
    fn sessizlik_ekle_ve_secim_sinirlari() {
        let mut b = Belge::yeni(None, parca(480, |_| 0.5));
        b.sessizlik_ekle(200, 1.0).unwrap();
        assert_eq!(b.kare_sayisi(), 480 + 48_000);
        assert_eq!(b.ornekler[2 * 200], 0.0);
        assert_eq!(b.ornekler[2 * 150], 0.5);
        assert_eq!(b.secim_aralik(), Some((200, 200 + 48_000)));
        b.secim_kur_sn(10.0, -5.0);
        assert_eq!(b.secim_aralik(), Some((0, 48_480)));
        b.secim_kur_sn(0.0, 0.0);
        assert_eq!(b.secim_aralik(), None);
        b.secim_kur_kare(500, 10);
        assert_eq!(b.secim_aralik(), Some((10, 500)));
    }

    #[test]
    fn kazanc_ve_sinirlama() {
        let mut b = Belge::yeni(None, parca(4800, |_| 0.5));
        b.kazanc_kare(0, 4800, 6.0206).unwrap();
        assert!((b.ornekler[0] - 1.0).abs() < 1e-3);
        // Kırpılacak kadar büyük tepe: sınırlayıcı -6 dB'ye indirir.
        let mut v = parca(9600, |i| if i % 4800 == 100 { 2.0 } else { 0.05 });
        let bilgi = sinirla_ornekler(&mut v, -6.0);
        let tepe = v.iter().fold(0f32, |m, x| m.max(x.abs()));
        let esik = 10f32.powf(-6.0 / 20.0);
        assert!(tepe <= esik + 1e-4, "tepe {tepe} eşik {esik}");
        assert!(bilgi.once_tepe_db > 5.0 && bilgi.sonra_tepe_db <= -5.9);
        assert!(bilgi.etkilenen_kare > 0);
        // Eşik altındaki küçük örnek (0.05) hiç değişmemeli.
        assert_eq!(v[0], 0.05);
        assert_eq!(v[2], 0.05);
        // Bırakma sonrası ses geri yükselmeli (ilk örnekten 0.5 sn sonra; bırakma yumuşak).
        let mut v2 = parca(48_000, |i| if i < 100 { 2.0 } else { 0.1 });
        sinirla_ornekler(&mut v2, -6.0);
        assert!((v2[2 * 47_000] - 0.1).abs() < 1e-3, "{}", v2[2 * 47_000]);
    }

    #[test]
    fn normallestirme_belge_uzerinde() {
        let sn = 2.0f32;
        let n = (sn * HIZ as f32) as usize;
        let mut v = Vec::with_capacity(n * 2);
        for i in 0..n {
            let x = 0.1 * (2.0 * std::f32::consts::PI * 997.0 * i as f32 / HIZ as f32).sin();
            v.push(x);
            v.push(x);
        }
        let mut b = Belge::yeni(None, v);
        let bilgi = b.normallestir(-14.0).unwrap();
        assert!((bilgi.sonra_lufs - (-14.0)).abs() < 0.05, "sonra {}", bilgi.sonra_lufs);
        assert!(bilgi.kazanc_db > 0.0);
        // Geri al önceki kazancı döndürür.
        let tepe_once = bilgi.tepe_db;
        b.geri_al().unwrap();
        let tepe_geri = crate::lufs::tepe_db(&b.ornekler);
        assert!((tepe_once - tepe_geri - bilgi.kazanc_db).abs() < 0.05, "{tepe_once} {tepe_geri}");
    }

    #[test]
    fn hiz_perde_korunarak_degisir() {
        let n = 48_000usize;
        let mut v = Vec::with_capacity(n * 2);
        for i in 0..n {
            let x = 0.3 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / HIZ as f32).sin();
            v.push(x);
            v.push(x);
        }
        let mut b = Belge::yeni(None, v);
        b.hiz_degistir(2.0).unwrap();
        assert!((b.sure() - 0.5).abs() < 0.06, "süre {}", b.sure());
        // 440 Hz perde korunmuş olmalı (sıfır geçiş sayısıyla kaba kontrol: 0.5 sn'de ~440/2*2 = 440 geçiş).
        let ornek: Vec<f32> = b.ornekler.iter().step_by(2).copied().collect();
        let gecis = ornek.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
        assert!((gecis as i32 - 440).abs() < 60, "geçiş {gecis}");
    }
}
