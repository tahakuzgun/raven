//! Çözücü seçimi: önce symphonia (süreçsiz, anlık atlama), açamazsa ffmpeg. Karışım, önbellek, süre ve
//! dalga buradan geçer. Her yol stereo ve istenen hızda örnek verir.

use crate::ffmpeg::{self, Akis};
use crate::sym::{self, SymAkis};
use anyhow::{Context, Result, bail};
use std::path::Path;

/// Dalga taraması için örnek hızı. Tepe değeri için yeterli.
const DALGA_HZ: u32 = 8_000;

/// Açık bir ses kaynağı: symphonia ya da ffmpeg.
pub enum Kaynak {
    Sym(SymAkis),
    Ff(Akis),
}

impl Kaynak {
    /// `yol` dosyasını `saniye` anından, stereo `hiz` hızında açar. Önce symphonia, olmazsa ffmpeg.
    pub fn ac(yol: &Path, saniye: f64, hiz: u32) -> Option<Kaynak> {
        SymAkis::ac(yol, saniye, hiz)
            .map(Kaynak::Sym)
            .or_else(|| Akis::ac(yol, saniye, 2, hiz).map(Kaynak::Ff))
    }

    /// `hedef`i stereo örneklerle doldurur. Dönen: yazılan örnek sayısı. 0 ise akış bitti.
    pub fn oku(&mut self, hedef: &mut [f32]) -> usize {
        match self {
            Kaynak::Sym(s) => s.oku(hedef),
            Kaynak::Ff(a) => a.oku(hedef),
        }
    }
}

/// Dosyayı baştan sona tek seferde (stereo, 48 kHz) belleğe alır. `ust_kare`'ye ulaşırsa ya da
/// çözülemezse None: çağıran bu durumda dosyayı akışla okur.
pub fn tumunu_oku(yol: &Path, ust_kare: usize) -> Option<Vec<f32>> {
    let mut kaynak = Kaynak::ac(yol, 0.0, crate::HIZ)?;
    let mut tum = Vec::new();
    let mut tampon = vec![0f32; 8192];
    loop {
        let n = kaynak.oku(&mut tampon);
        if n == 0 {
            break;
        }
        tum.extend_from_slice(&tampon[..n]);
        if tum.len() >= ust_kare * 2 {
            return None;
        }
    }
    Some(tum)
}

/// Dosyanın süresi (saniye). Önce symphonia (kare sayısından), olmazsa ffprobe.
pub fn sure(yol: &Path) -> Result<f64> {
    if !yol.is_file() {
        bail!("ses dosyası yok: {}", yol.display());
    }
    match sym::sure(yol) {
        Some(s) => Ok(s),
        None => ffmpeg::ffprobe_sure(yol),
    }
}

/// Dosyanın dalga biçimi: her `1/saniyede` saniyelik kovada en büyük mutlak değer (iki kanalın büyüğü).
pub fn dalga(yol: &Path, saniyede: u32) -> Result<Vec<f32>> {
    if saniyede == 0 {
        bail!("saniyede 0 olamaz");
    }
    if !yol.is_file() {
        bail!("ses dosyası yok: {}", yol.display());
    }
    let mut kaynak = Kaynak::ac(yol, 0.0, DALGA_HZ).context("ses çözülemedi")?;
    let mut tampon = vec![0f32; 4096];
    let mut kovalar: Vec<f32> = Vec::new();
    let mut kare: u64 = 0;
    loop {
        let n = kaynak.oku(&mut tampon);
        if n == 0 {
            break;
        }
        for ornek in tampon[..n].chunks_exact(2) {
            let kova = (kare * saniyede as u64 / DALGA_HZ as u64) as usize;
            if kovalar.len() <= kova {
                kovalar.resize(kova + 1, 0.0);
            }
            kovalar[kova] = kovalar[kova].max(ornek[0].abs()).max(ornek[1].abs());
            kare += 1;
        }
    }
    if kare == 0 {
        bail!("ses çözülemedi: {}", yol.display());
    }
    Ok(kovalar)
}

/// Dosyanın tüm sesini 48 kHz stereo (örnek başına iki f32) olarak belleğe okur.
pub fn ornekler(yol: &Path) -> Result<Vec<f32>> {
    if !yol.is_file() {
        bail!("ses dosyası yok: {}", yol.display());
    }
    let mut kaynak = Kaynak::ac(yol, 0.0, crate::HIZ).context("ses çözülemedi")?;
    let mut tum = Vec::new();
    let mut tampon = vec![0f32; 8192];
    loop {
        let n = kaynak.oku(&mut tampon);
        if n == 0 {
            break;
        }
        tum.extend_from_slice(&tampon[..n]);
    }
    if tum.is_empty() {
        bail!("ses çözülemedi: {}", yol.display());
    }
    Ok(tum)
}

/// Dosyanın `bas` saniyesinden başlayan `sure` saniyelik bölümünü 48 kHz stereo örneklerle döner.
/// Dosya kısa kalırsa elde olan kadarını verir.
pub fn aralik_oku(yol: &Path, bas: f64, sure: f64) -> Result<Vec<f32>> {
    if !yol.is_file() {
        bail!("ses dosyası yok: {}", yol.display());
    }
    if !bas.is_finite() || bas < 0.0 {
        bail!("başlangıç negatif olamaz: {bas}");
    }
    if !sure.is_finite() || sure <= 0.0 {
        bail!("süre sıfırdan büyük olmalı: {sure}");
    }
    let istenen = (sure * crate::HIZ as f64).round() as usize * 2;
    let mut kaynak = Kaynak::ac(yol, bas, crate::HIZ).context("ses çözülemedi")?;
    let mut tum = Vec::with_capacity(istenen.min(1 << 24));
    let mut tampon = vec![0f32; 8192];
    while tum.len() < istenen {
        let kalan = (istenen - tum.len()).min(tampon.len());
        let n = kaynak.oku(&mut tampon[..kalan]);
        if n == 0 {
            break;
        }
        tum.extend_from_slice(&tampon[..n]);
    }
    if tum.is_empty() {
        bail!("ses çözülemedi: {}", yol.display());
    }
    Ok(tum)
}

/// Dosyanın dalga biçimi: her `1/saniyede` saniyelik kovada (en küçük, en büyük) örnek değeri.
pub fn dalga_tepe(yol: &Path, saniyede: u32) -> Result<Vec<[f32; 2]>> {
    if saniyede == 0 || saniyede > DALGA_HZ {
        bail!("saniyede 1..{DALGA_HZ} olmalı: {saniyede}");
    }
    if !yol.is_file() {
        bail!("ses dosyası yok: {}", yol.display());
    }
    let mut kaynak = Kaynak::ac(yol, 0.0, DALGA_HZ).context("ses çözülemedi")?;
    let mut tampon = vec![0f32; 4096];
    let mut kovalar: Vec<[f32; 2]> = Vec::new();
    let mut kare: u64 = 0;
    loop {
        let n = kaynak.oku(&mut tampon);
        if n == 0 {
            break;
        }
        for ornek in tampon[..n].chunks_exact(2) {
            let kova = (kare * saniyede as u64 / DALGA_HZ as u64) as usize;
            if kovalar.len() <= kova {
                kovalar.resize(kova + 1, [0.0, 0.0]);
            }
            let alt = ornek[0].min(ornek[1]);
            let ust = ornek[0].max(ornek[1]);
            kovalar[kova][0] = kovalar[kova][0].min(alt);
            kovalar[kova][1] = kovalar[kova][1].max(ust);
            kare += 1;
        }
    }
    if kare == 0 {
        bail!("ses çözülemedi: {}", yol.display());
    }
    Ok(kovalar)
}

#[cfg(test)]
mod test {
    use super::*;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    static SAYAC: AtomicUsize = AtomicUsize::new(0);

    /// Test sonunda silinen geçici dosya.
    struct Gecici(PathBuf);

    impl Drop for Gecici {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    /// ffmpeg ile `ifade` kaynağından `sn` saniyelik dosya üretir (test verisi).
    fn uret(ad: &str, ifade: &str, sn: &str, ek: &[&str]) -> Gecici {
        let n = SAYAC.fetch_add(1, Ordering::Relaxed);
        let yol = std::env::temp_dir().join(format!("raven_ses_kaynak_{}_{n}_{ad}", std::process::id()));
        let mut c = Command::new("ffmpeg");
        // `-t` çıktı seçeneği: girdilerden sonra gelir, sonsuz girdi (aevalsrc) bunu da kısıtlar.
        c.args(["-v", "error", "-y", "-nostdin", "-f", "lavfi", "-i", ifade]).args(ek).args(["-t", sn]).arg(&yol).stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        assert!(c.status().expect("ffmpeg çalıştırılamadı").success(), "test verisi üretilemedi");
        Gecici(yol)
    }

    fn tepe(v: &[f32]) -> f32 {
        v.iter().fold(0f32, |m, x| m.max(x.abs()))
    }

    #[test]
    fn mono_iki_kanala_yayilir_kazancla() {
        let g = uret("mono.wav", "aevalsrc=0.5*sin(2*PI*440*t):s=48000:c=mono", "1", &["-c:a", "pcm_f32le"]);
        let mut k = Kaynak::ac(&g.0, 0.0, 48_000).expect("açılamadı");
        assert!(matches!(k, Kaynak::Sym(_)), "symphonia ile açılmalıydı");
        let mut v = vec![0f32; 96_000];
        let n = k.oku(&mut v);
        assert_eq!(n, 96_000);
        // Mono 0.5 genlik -> iki kanalda 0.5 * 0.7071 (ffmpeg -ac 2 ile aynı seviye).
        assert!((tepe(&v) - 0.5 * std::f32::consts::FRAC_1_SQRT_2).abs() < 0.002, "tepe {}", tepe(&v));
        assert!((v[0] - v[1]).abs() < 1e-6 || v[0] == 0.0, "iki kanal aynı olmalı");
    }

    #[test]
    fn kesin_atlama_44k_yeniden_ornekleme() {
        // 44.1 kHz kaynak, 48 kHz çıkış: 2.5 sn'den atlama, baştan okunup 2.5 sn'deki karelerle birebir aynı.
        let g = uret("atla.wav", "aevalsrc=0.5*sin(2*PI*440*t):s=44100:c=stereo", "4", &["-c:a", "pcm_f32le"]);
        let adim = 120_000usize; // 2.5 sn * 48000
        let mut bas = Kaynak::ac(&g.0, 0.0, 48_000).expect("açılamadı");
        let mut hepsi = vec![0f32; (adim + 4800) * 2];
        let mut dolu = 0;
        while dolu < hepsi.len() {
            let n = bas.oku(&mut hepsi[dolu..]);
            if n == 0 {
                break;
            }
            dolu += n;
        }
        let mut atla = Kaynak::ac(&g.0, 2.5, 48_000).expect("atlama açılamadı");
        let mut v = vec![0f32; 4800 * 2];
        assert_eq!(atla.oku(&mut v), v.len());
        let fark = v.iter().zip(&hepsi[adim * 2..]).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
        assert!(fark < 1e-5, "atlama farkı {fark}");
    }

    #[test]
    fn mp4_video_iceren_dosyanin_ses_izi() {
        let g = uret(
            "video.mp4",
            "aevalsrc=0.5*sin(2*PI*440*t):s=48000:c=stereo",
            "2",
            &["-f", "lavfi", "-i", "testsrc=s=64x64:d=2", "-map", "0:a", "-map", "1:v", "-c:a", "aac", "-c:v", "mpeg4"],
        );
        let mut k = Kaynak::ac(&g.0, 0.0, 48_000).expect("mp4 açılamadı");
        assert!(matches!(k, Kaynak::Sym(_)), "mp4 symphonia ile açılmalıydı");
        let mut v = vec![0f32; 48_000 * 2];
        assert_eq!(k.oku(&mut v), v.len());
        assert!((tepe(&v) - 0.5).abs() < 0.08, "aac tepe {}", tepe(&v));
        let s = sure(&g.0).expect("süre");
        assert!((s - 2.0).abs() < 0.05, "mp4 süre {s}");
    }

    #[test]
    fn sure_ve_dalga_symphonia_ile() {
        let g = uret("sure.wav", "aevalsrc=0.5*sin(2*PI*440*t):s=48000:c=stereo", "2", &["-c:a", "pcm_f32le"]);
        assert!((sure(&g.0).expect("süre") - 2.0).abs() < 1e-3);
        let d = dalga(&g.0, 10).expect("dalga");
        assert!((d.len() as i64 - 20).abs() <= 1 && d[3..15].iter().all(|x| (x - 0.5).abs() < 0.02), "{d:?}");
    }

    /// Yeni konuma atlayıp ilk bloğu okumak 100 ms'den kısa sürmeli (ffmpeg yolunda ~800 ms'ydi).
    fn atlama_suresi(ad: &str, ek: &[&str]) {
        let g = uret(ad, "aevalsrc=0.5*sin(2*PI*440*t):s=48000:c=stereo", "60", ek);
        let mut blok = vec![0f32; 960];
        let t0 = Instant::now();
        let mut k = Kaynak::ac(&g.0, 40.0, 48_000).expect("atlama açılamadı");
        assert_eq!(k.oku(&mut blok), 960);
        let sure_ms = t0.elapsed().as_millis();
        assert!(sure_ms < 100, "{ad}: atlama + ilk blok {sure_ms} ms");
        assert!(tepe(&blok) > 0.4, "atlanan yerde ses olmalı");
    }

    #[test]
    fn atlama_hizi_wav() {
        atlama_suresi("hiz.wav", &["-c:a", "pcm_f32le"]);
    }

    #[test]
    fn atlama_hizi_mp3() {
        atlama_suresi("hiz.mp3", &["-c:a", "libmp3lame", "-b:a", "128k"]);
    }

    #[test]
    fn ornekler_aralik_ve_dalga_tepe() {
        let g = uret("sec.wav", "aevalsrc=0.5*sin(2*PI*440*t):s=48000:c=stereo", "2", &["-c:a", "pcm_f32le"]);
        let tum = ornekler(&g.0).expect("örnekler");
        assert_eq!(tum.len(), 2 * 48_000 * 2);
        assert!((tepe(&tum) - 0.5).abs() < 0.01, "tepe {}", tepe(&tum));
        let ara = aralik_oku(&g.0, 0.5, 0.25).expect("aralık");
        assert_eq!(ara.len(), 12_000 * 2, "aralık uzunluğu");
        assert!((tepe(&ara) - 0.5).abs() < 0.01, "aralık tepe {}", tepe(&ara));
        assert!(aralik_oku(&g.0, -1.0, 0.5).is_err());
        assert!(aralik_oku(&g.0, 0.0, 0.0).is_err());
        let dt = dalga_tepe(&g.0, 10).expect("dalga tepe");
        assert!((dt.len() as i64 - 20).abs() <= 1, "kova {}", dt.len());
        assert!(dt[3..15].iter().all(|t| (t[0] + 0.5).abs() < 0.02 && (t[1] - 0.5).abs() < 0.02), "{dt:?}");
        assert!(dalga_tepe(&g.0, 0).is_err());
    }
}
