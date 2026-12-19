//! Ses motoru testleri. Test tonları ffmpeg ile geçici klasöre üretilir ve testten sonra silinir.
//! Çalma testi yalnız tamamen sessiz çalışır (seviye 0): hoparlörden ses çıkmaz.

use raven_model::{SesIzi, SesKlip};
use raven_ses::{SesMotoru, dalga, karisim_yaz, sure};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Her geçici dosya için benzersiz ad (testler paralel çalışır).
static SAYAC: AtomicUsize = AtomicUsize::new(0);

const HZ: f64 = 48_000.0;

/// Test sonunda silinecek dosyalar.
struct Gecici(Vec<PathBuf>);

impl Drop for Gecici {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

fn gecici(g: &mut Gecici, ad: &str) -> PathBuf {
    let n = SAYAC.fetch_add(1, Ordering::Relaxed);
    let p = std::env::temp_dir().join(format!("raven_ses_test_{}_{n}_{ad}", std::process::id()));
    g.0.push(p.clone());
    p
}

/// ffmpeg ile `ifade` (lavfi) kaynağından `sn` saniyelik dosya üretir.
fn ton_uret(yol: &Path, ifade: &str, sn: &str, codec: &str) {
    let durum = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-nostdin", "-f", "lavfi", "-i", ifade, "-t", sn, "-ar", "48000", "-ac", "2", "-c:a", codec])
        .arg(yol)
        .stdin(Stdio::null())
        .creation_flags(0x0800_0000)
        .status()
        .expect("ffmpeg çalıştırılamadı");
    assert!(durum.success(), "ton üretilemedi");
}

/// Genlik 0.5, 440 Hz sinüs (f32, kayıpsız).
fn sinus(g: &mut Gecici, ad: &str, sn: &str) -> PathBuf {
    let p = gecici(g, ad);
    ton_uret(&p, "aevalsrc=0.5*sin(2*PI*440*t):s=48000:c=stereo", sn, "pcm_f32le");
    p
}

/// İlk saniye sessiz, sonra genlik 0.5 sinüs.
fn gecikmeli_sinus(g: &mut Gecici, ad: &str, sn: &str) -> PathBuf {
    let p = gecici(g, ad);
    ton_uret(&p, "aevalsrc=0.5*sin(2*PI*440*t)*gte(t\\,1):s=48000:c=stereo", sn, "pcm_f32le");
    p
}

fn klip(bas: f64, sure: f64) -> SesKlip {
    SesKlip { kaynak: "t".into(), bas, sure, ofset: 0.0, seviye: 1.0, giris: 0.0, cikis: 0.0, dongu: false }
}

fn iz(seviye: f32, klipler: Vec<SesKlip>) -> SesIzi {
    SesIzi { ad: "iz".into(), seviye, sessiz: false, klipler }
}

fn coz(p: &Path) -> impl Fn(&str) -> Option<PathBuf> + use<> {
    let p = p.to_path_buf();
    move |_: &str| Some(p.clone())
}

/// Karışımı WAV olarak yazar, geri okur. Dönen: bilgi ve stereo kareler (-1..1).
fn yaz_oku(g: &mut Gecici, izler: &[SesIzi], c: &dyn Fn(&str) -> Option<PathBuf>, bas: f64, sn: f64) -> (raven_ses::KarisimBilgi, Vec<[f32; 2]>) {
    let cikti = gecici(g, "karisim.wav");
    let bilgi = karisim_yaz(izler, c, bas, sn, &cikti).expect("karışım yazılamadı");
    (bilgi, wav_oku(&cikti))
}

/// Bizim yazdığımız 48 kHz stereo 16 bit WAV'ı okur (44 baytlık başlık).
fn wav_oku(yol: &Path) -> Vec<[f32; 2]> {
    let b = std::fs::read(yol).expect("WAV okunamadı");
    assert_eq!(&b[0..4], b"RIFF");
    assert_eq!(&b[8..12], b"WAVE");
    assert_eq!(u32::from_le_bytes([b[24], b[25], b[26], b[27]]), 48_000, "örnek hızı");
    assert_eq!(u16::from_le_bytes([b[22], b[23]]), 2, "kanal sayısı");
    assert_eq!(&b[36..40], b"data");
    let n = u32::from_le_bytes([b[40], b[41], b[42], b[43]]) as usize;
    b[44..44 + n]
        .chunks_exact(4)
        .map(|c| [i16::from_le_bytes([c[0], c[1]]) as f32 / 32767.0, i16::from_le_bytes([c[2], c[3]]) as f32 / 32767.0])
        .collect()
}

/// [a, b) saniye aralığındaki en büyük mutlak değer.
fn tepe(v: &[[f32; 2]], a: f64, b: f64) -> f32 {
    let (s, e) = ((a * HZ) as usize, ((b * HZ) as usize).min(v.len()));
    v[s..e].iter().flat_map(|k| k.iter()).fold(0f32, |m, x| m.max(x.abs()))
}

#[test]
fn sure_ve_hatalar() {
    let mut g = Gecici(vec![]);
    let p = sinus(&mut g, "sure.wav", "2");
    let s = sure(&p).expect("süre okunamadı");
    assert!((s - 2.0).abs() < 0.01, "süre {s}");
    assert!(sure(&gecici(&mut g, "yok.wav")).is_err());
    assert!(dalga(&gecici(&mut g, "yok.wav"), 10).is_err());
    assert!(dalga(&p, 0).is_err());
}

#[test]
fn uzunluk_ve_seviye() {
    let mut g = Gecici(vec![]);
    let p = sinus(&mut g, "ton.wav", "3");
    let izler = [iz(1.0, vec![klip(0.0, 2.0)])];
    let (bilgi, v) = yaz_oku(&mut g, &izler, &coz(&p), 0.0, 2.0);
    assert_eq!(v.len(), 96_000, "2 sn = 96000 kare");
    assert!((bilgi.tepe - 0.5).abs() < 0.002, "tepe {}", bilgi.tepe);
    assert!((bilgi.rms - 0.3536).abs() < 0.005, "rms {}", bilgi.rms);
    assert_eq!(bilgi.kirpilan, 0);
    assert!(bilgi.sessizlikler.is_empty());
}

#[test]
fn iz_ve_klip_seviyesi_carpar() {
    let mut g = Gecici(vec![]);
    let p = sinus(&mut g, "ton.wav", "2");
    let mut k = klip(0.0, 2.0);
    k.seviye = 0.5;
    let (bilgi, _) = yaz_oku(&mut g, &[iz(0.5, vec![k])], &coz(&p), 0.0, 2.0);
    assert!((bilgi.tepe - 0.125).abs() < 0.002, "tepe {}", bilgi.tepe);
}

#[test]
fn toplama_ve_kirpma() {
    let mut g = Gecici(vec![]);
    let p = sinus(&mut g, "ton.wav", "2");
    let izler = [iz(1.0, vec![klip(0.0, 2.0)]), iz(1.0, vec![klip(0.0, 2.0)]), iz(1.0, vec![klip(0.0, 2.0)])];
    let (bilgi, v) = yaz_oku(&mut g, &izler, &coz(&p), 0.0, 2.0);
    // Üç toplam 1.5 genlik: tepe 1.0'a kırpılır; 1.5 sin > 1 olan örnekler %53,5 (sinüs > 2/3).
    assert!((bilgi.tepe - 1.0).abs() < 0.002, "tepe {}", bilgi.tepe);
    assert!(bilgi.kirpilan > 98_000 && bilgi.kirpilan < 108_000, "kırpılan {}", bilgi.kirpilan);
    assert!(v.iter().flatten().all(|x| x.abs() <= 1.0));
}

#[test]
fn sessiz_iz_ve_sessizlik_araligi() {
    let mut g = Gecici(vec![]);
    let p = sinus(&mut g, "ton.wav", "4");
    let mut sessiz = iz(1.0, vec![klip(0.0, 3.0)]);
    sessiz.sessiz = true;
    let (bilgi, v) = yaz_oku(&mut g, &[sessiz], &coz(&p), 0.0, 3.0);
    assert_eq!(tepe(&v, 0.0, 3.0), 0.0);
    assert_eq!(bilgi.sessizlikler.len(), 1);
    assert!(bilgi.sessizlikler[0].0.abs() < 1e-9 && (bilgi.sessizlikler[0].1 - 3.0).abs() < 1e-9);
}

#[test]
fn baslangic_sessizligi_raporlanir() {
    let mut g = Gecici(vec![]);
    let p = sinus(&mut g, "ton.wav", "2");
    // Klip 3. saniyede başlıyor: ilk 3 sn sessiz (2 sn'den uzun), sonra 1 sn ton.
    let (bilgi, v) = yaz_oku(&mut g, &[iz(1.0, vec![klip(3.0, 1.0)])], &coz(&p), 0.0, 4.0);
    assert_eq!(tepe(&v, 0.0, 3.0), 0.0);
    assert!((tepe(&v, 3.0, 4.0) - 0.5).abs() < 0.002);
    assert_eq!(bilgi.sessizlikler.len(), 1, "{:?}", bilgi.sessizlikler);
    // Sinüsün ilk karesi tam 0: aralık bir örnek fazla uzayabilir, bu yüzden tolerans var.
    assert!(bilgi.sessizlikler[0].0.abs() < 1e-3 && (bilgi.sessizlikler[0].1 - 3.0).abs() < 1e-3);
}

#[test]
fn dosya_ofseti_ve_karisim_baslangici() {
    let mut g = Gecici(vec![]);
    let p = gecikmeli_sinus(&mut g, "gec.wav", "3");
    // Ofset 0: dosyanın ilk saniyesi sessiz.
    let (_, v0) = yaz_oku(&mut g, &[iz(1.0, vec![klip(0.0, 1.0)])], &coz(&p), 0.0, 1.0);
    assert_eq!(tepe(&v0, 0.0, 1.0), 0.0);
    // Ofset 1: ton hemen başlar.
    let mut k = klip(0.0, 1.0);
    k.ofset = 1.0;
    let (_, v1) = yaz_oku(&mut g, &[iz(1.0, vec![k])], &coz(&p), 0.0, 1.0);
    assert!((tepe(&v1, 0.0, 1.0) - 0.5).abs() < 0.002);
    // Karışım 1. saniyeden alınırsa, ofset 0 klip ton verir.
    let (_, v2) = yaz_oku(&mut g, &[iz(1.0, vec![klip(0.0, 3.0)])], &coz(&p), 1.0, 1.0);
    assert!((tepe(&v2, 0.0, 1.0) - 0.5).abs() < 0.002);
}

#[test]
fn giris_ve_cikis_gecisi() {
    let mut g = Gecici(vec![]);
    let p = sinus(&mut g, "ton.wav", "3");
    let mut k = klip(0.0, 2.0);
    k.giris = 1.0;
    k.cikis = 1.0;
    let (_, v) = yaz_oku(&mut g, &[iz(1.0, vec![k])], &coz(&p), 0.0, 2.0);
    // Giriş: t=0'da sessiz, t=0.5'te yarı genlik (0.25). Ton 0.5 genlik olduğu için tepeler 0.25 civarı.
    assert!(tepe(&v, 0.0, 0.002) < 0.01, "giriş başı {}", tepe(&v, 0.0, 0.002));
    assert!((tepe(&v, 0.49, 0.51) - 0.25).abs() < 0.01, "giriş ortası {}", tepe(&v, 0.49, 0.51));
    // Çıkış: sona doğru azalır; t=1.0'da tam genlik, son 5 ms'de neredeyse sessiz.
    assert!((tepe(&v, 0.99, 1.01) - 0.5).abs() < 0.01);
    assert!(tepe(&v, 1.995, 2.0) < 0.01, "çıkış sonu {}", tepe(&v, 1.995, 2.0));
}

#[test]
fn kisa_dongu_onbellekten() {
    let mut g = Gecici(vec![]);
    let p = sinus(&mut g, "dongu.wav", "1");
    let mut k = klip(0.0, 3.0);
    k.dongu = true;
    let (_, v) = yaz_oku(&mut g, &[iz(1.0, vec![k])], &coz(&p), 0.0, 3.0);
    assert_eq!(v.len(), 144_000);
    // 440 Hz bir saniyede tam 440 döngü: her saniye birebir aynı olmalı.
    let fark = (0..4800).map(|i| v[i].iter().zip(v[48_000 + i].iter()).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max)).fold(0f32, f32::max);
    assert!(fark < 0.002, "döngü farkı {fark}");
    assert!((tepe(&v, 2.0, 3.0) - 0.5).abs() < 0.002);
}

#[test]
fn uzun_dongu_akistan() {
    let mut g = Gecici(vec![]);
    // 121 sn: önbellek sınırının (120 sn) üstünde, akışla ve dosya sonunda başa sararak okunur.
    let p = gecici(&mut g, "uzun.wav");
    ton_uret(&p, "aevalsrc=0.5*sin(2*PI*440*t):s=48000:c=stereo", "121", "pcm_s16le");
    let mut k = klip(0.0, 123.0);
    k.dongu = true;
    let (_, v) = yaz_oku(&mut g, &[iz(1.0, vec![k])], &coz(&p), 0.0, 123.0);
    assert_eq!(v.len(), 123 * 48_000);
    let fark = (0..4800).map(|i| v[i].iter().zip(v[121 * 48_000 + i].iter()).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max)).fold(0f32, f32::max);
    assert!(fark < 0.002, "sarma farkı {fark}");
}

#[test]
fn eksik_dosya_sessiz_gecer() {
    let mut g = Gecici(vec![]);
    let yok = gecici(&mut g, "yok.wav");
    let (bilgi, v) = yaz_oku(&mut g, &[iz(1.0, vec![klip(0.0, 1.0)])], &coz(&yok), 0.0, 1.0);
    assert_eq!(v.len(), 48_000);
    assert_eq!(tepe(&v, 0.0, 1.0), 0.0);
    assert_eq!(bilgi.kirpilan, 0);
    let (_, v2) = yaz_oku(&mut g, &[iz(1.0, vec![klip(0.0, 1.0)])], &|_: &str| None::<PathBuf>, 0.0, 1.0);
    assert_eq!(tepe(&v2, 0.0, 1.0), 0.0);
}

#[test]
fn dalga_kovalari() {
    let mut g = Gecici(vec![]);
    let p = gecikmeli_sinus(&mut g, "dalga.wav", "3");
    let d = dalga(&p, 10).expect("dalga çıkarılamadı");
    assert!((d.len() as i64 - 30).abs() <= 1, "kova sayısı {}", d.len());
    assert!(d[..8].iter().all(|&x| x < 0.001), "ilk saniye sessiz olmalı: {:?}", &d[..8]);
    assert!(d[12..26].iter().all(|&x| (x - 0.5).abs() < 0.02), "ton kovaları: {:?}", &d[12..26]);
}

#[test]
fn oynatici_saat_sessiz() {
    // Seviye 0: çıkış tamamen sessizdir. Yalnız saatin ilerlediği ve atlamanın çalıştığı sınanır.
    let mut g = Gecici(vec![]);
    let p = sinus(&mut g, "ton.wav", "5");
    let mut motor = match SesMotoru::yeni() {
        Ok(m) => m,
        Err(e) => {
            eprintln!("ses aygıtı yok, çalma testi atlandı: {e:#}");
            return;
        }
    };
    motor.yukle(vec![iz(0.0, vec![klip(0.0, 5.0)])], std::sync::Arc::new(coz(&p)));
    motor.oynat(1.0);
    assert!(motor.oynuyor());
    // ffmpeg açılışı makinede ~1 sn sürebilir: konum ilerleyene kadar beklenir (en çok 10 sn).
    let baslangic = std::time::Instant::now();
    while motor.konum() < 1.05 && baslangic.elapsed() < std::time::Duration::from_secs(10) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(motor.konum() >= 1.05, "konum ilerlemedi: {}", motor.konum());
    let k1 = motor.konum();
    std::thread::sleep(std::time::Duration::from_millis(600));
    let k2 = motor.konum();
    // Saat gerçek zamanda ilerler (aygıt hızı ne olursa olsun).
    assert!(((k2 - k1) - 0.6).abs() < 0.1, "ilerleme {}", k2 - k1);
    motor.durdur();
    std::thread::sleep(std::time::Duration::from_millis(100));
    let d = motor.konum();
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!((motor.konum() - d).abs() < 0.001, "durunca konum donmalı");
    assert!(!motor.oynuyor());
    assert_eq!(motor.seviye(), [0.0, 0.0]);
}

#[test]
fn motor_gonderilebilir() {
    fn gonderilebilir<T: Send>() {}
    gonderilebilir::<SesMotoru>();
}
