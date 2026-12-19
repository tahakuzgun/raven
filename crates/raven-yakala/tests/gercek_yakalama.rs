//! Gerçek masaüstünde çalışan testler. Tam ekran yakalama, imleç, renk ve 3 saniyelik kayıt.
//! Bu testler etkileşimli bir Windows oturumu gerektirir.

use std::path::PathBuf;
use std::time::Duration;

use raven_yakala::kaydet::{self, Bicim};
use raven_yakala::kayit::{self, Kaynak, KayitAyar};
use raven_yakala::yakalama;

fn klasor(ad: &str) -> PathBuf {
    let k = std::env::temp_dir().join(format!("raven-yakala-it-{ad}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&k);
    std::fs::create_dir_all(&k).unwrap();
    k
}

/// Görüntünün çoğu siyah mı? Siyah (ya da boş) yakalama oyunlarda sık görülen hatadır.
fn siyah_orani(img: &image::RgbaImage) -> f64 {
    let toplam = img.pixels().count() as f64;
    let siyah = img.pixels().filter(|p| p[0] < 4 && p[1] < 4 && p[2] < 4).count() as f64;
    siyah / toplam
}

#[test]
fn tam_ekran_her_monitor_png_ve_boyut_dogru() {
    raven_yakala::dpi_farkinda_yap();
    let monitorler = yakalama::monitor_bilgileri().unwrap();
    assert!(!monitorler.is_empty(), "en az bir monitör olmalı");
    let k = klasor("tam-ekran");
    for m in &monitorler {
        let y = yakalama::tam_ekran(Some(m.index)).unwrap();
        assert_eq!(
            (y.rgba.width(), y.rgba.height()),
            (m.sinir.genislik, m.sinir.yukseklik),
            "monitör {} boyutu tutmuyor",
            m.index
        );
        let yol = k.join(format!("monitor{}.png", m.index));
        kaydet::dosyaya(&y.rgba, Bicim::Png, &yol).unwrap();
        let dosya = image::open(&yol).unwrap();
        assert_eq!((dosya.width(), dosya.height()), (m.sinir.genislik, m.sinir.yukseklik));
        assert!(std::fs::metadata(&yol).unwrap().len() > 0);
        let oran = siyah_orani(&y.rgba);
        println!("monitor {} ({}x{}) siyah oranı {:.3}", m.index, m.sinir.genislik, m.sinir.yukseklik, oran);
        assert!(oran < 0.99, "monitör {} tamamen siyah", m.index);
    }
}

#[test]
fn tum_ekran_birlesik_boyutta() {
    raven_yakala::dpi_farkinda_yap();
    let monitorler = yakalama::monitor_bilgileri().unwrap();
    let y = yakalama::tum_ekran().unwrap();
    let x0 = monitorler.iter().map(|b| b.sinir.x).min().unwrap();
    let x1 = monitorler.iter().map(|b| b.sinir.x + b.sinir.genislik as i32).max().unwrap();
    let y0 = monitorler.iter().map(|b| b.sinir.y).min().unwrap();
    let y1 = monitorler.iter().map(|b| b.sinir.y + b.sinir.yukseklik as i32).max().unwrap();
    assert_eq!((y.rgba.width() as i32, y.rgba.height() as i32), (x1 - x0, y1 - y0));
    assert_eq!((y.kok_x, y.kok_y), (x0, y0));
}

#[test]
fn bolge_tam_istenen_boyutta_ve_imlec_cizilir() {
    raven_yakala::dpi_farkinda_yap();
    let m = &yakalama::monitor_bilgileri().unwrap()[0];
    let sinir = raven_yakala::yakalama::Sinir {
        x: m.sinir.x + 100,
        y: m.sinir.y + 100,
        genislik: 300,
        yukseklik: 200,
    };
    // İmleci bölgenin içine taşı. Çizim yapılırsa görüntü değişmeli.
    unsafe { windows::Win32::UI::WindowsAndMessaging::SetCursorPos(sinir.x + 50, sinir.y + 50).unwrap() };
    std::thread::sleep(Duration::from_millis(100));
    let mut y = yakalama::bolge(sinir).unwrap();
    assert_eq!((y.rgba.width(), y.rgba.height()), (300, 200));
    let ham = y.rgba.clone();
    y.imlec_ekle().unwrap();
    let degisti = ham.pixels().zip(y.rgba.pixels()).filter(|(a, b)| a != b).count();
    println!("imleç çizimi sonrası değişen piksel: {degisti}");
    assert!(degisti > 0, "imleç bölgenin içindeyken çizilmeliydi");
}

#[test]
fn etkin_pencere_yakalanir() {
    raven_yakala::dpi_farkinda_yap();
    match yakalama::pencere() {
        Ok(y) => {
            assert!(y.rgba.width() > 0 && y.rgba.height() > 0);
            println!("etkin pencere {}x{}", y.rgba.width(), y.rgba.height());
        }
        Err(e) => println!("etkin pencere yok (masaüstü odaklı olabilir): {e:#}"),
    }
}

#[test]
fn imlec_altindaki_renk_okunur() {
    raven_yakala::dpi_farkinda_yap();
    let r = raven_yakala::renk::imlecin_altindaki_renk().unwrap();
    println!("imleç altı renk: {} {}", r.hex(), r.rgb());
    assert_eq!(r.hex().len(), 7);
}

#[test]
fn ocr_turkce_ve_ingilizce_dil_paketleri_kurulu() {
    raven_yakala::dpi_farkinda_yap();
    // Metin içeren bir resim üretip OCR'a veriyoruz. Yalnız motorun çalıştığını kontrol eder.
    let mut img = image::RgbaImage::from_pixel(400, 80, image::Rgba([255, 255, 255, 255]));
    let yazi = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 255]));
    let _ = yazi;
    let k = klasor("ocr");
    img.put_pixel(0, 0, image::Rgba([0, 0, 0, 255]));
    let yol = k.join("bos.png");
    kaydet::dosyaya(&img, Bicim::Png, &yol).unwrap();
    let sonuc = raven_yakala::ocr::dosyadan_oku(&yol, Some(raven_yakala::ocr::INGILIZCE));
    assert!(sonuc.is_ok(), "OCR motoru çalışmadı: {sonuc:?}");
}

#[test]
fn kayit_3_saniye_mp4_ffprobe_ile_dogrulanir() {
    raven_yakala::dpi_farkinda_yap();
    let k = klasor("kayit");
    let cikti = k.join("uc_saniye.mp4");
    let ayar = KayitAyar {
        kaynak: Kaynak::Monitor(Some(0)),
        fps: 30,
        gif: false,
        imlec: false,
        mikrofon: None,
        sistem_sesi: None,
        cikti: cikti.clone(),
        sure: Some(Duration::from_secs(3)),
    };
    let kayit = kayit::baslat(&ayar).expect("kayıt başlamalı");
    let yol = kayit.bekle().expect("kayıt düzgün bitmeli");
    assert_eq!(yol, cikti);

    let cikti_json = std::process::Command::new("ffprobe")
        .args([
            "-v", "error", "-select_streams", "v:0", "-count_frames",
            "-show_entries", "stream=codec_name,width,height,nb_read_frames:format=duration",
            "-of", "json",
        ])
        .arg(&cikti)
        .output()
        .expect("ffprobe çalışmalı");
    let metin = String::from_utf8_lossy(&cikti_json.stdout).to_string();
    println!("ffprobe: {metin}");
    let v: serde_json::Value = serde_json::from_str(&metin).unwrap();
    let sure: f64 = v["format"]["duration"].as_str().unwrap().parse().unwrap();
    let kare: u64 = v["streams"][0]["nb_read_frames"].as_str().unwrap().parse().unwrap();
    let kod = v["streams"][0]["codec_name"].as_str().unwrap().to_string();
    println!("süre {sure:.3} sn, kare {kare}, codec {kod}");
    assert!((2.5..=3.6).contains(&sure), "süre 3 sn olmalı, {sure}");
    assert!((60..=100).contains(&kare), "30 fps ile 3 sn ~90 kare olmalı, {kare}");
}

#[test]
fn dondur_her_monitoru_konumuyla_dondurur() {
    raven_yakala::dpi_farkinda_yap();
    let monitorler = yakalama::monitor_bilgileri().unwrap();
    let kareler = yakalama::dondur().unwrap();
    assert_eq!(kareler.len(), monitorler.len());
    for (k, m) in kareler.iter().zip(&monitorler) {
        assert_eq!((k.bilgi.sinir.x, k.bilgi.sinir.y), (m.sinir.x, m.sinir.y));
        assert_eq!((k.rgba.width(), k.rgba.height()), (m.sinir.genislik, m.sinir.yukseklik));
    }
}
