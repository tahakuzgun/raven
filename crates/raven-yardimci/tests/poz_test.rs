use raven_yardimci::poz::{PozKarti, onbellek_temizle, oku};
use std::path::{Path, PathBuf};

fn veri(ad: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("veri").join(ad)
}

fn gecici(ad: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join("poz_test");
    std::fs::create_dir_all(&d).unwrap();
    d.join(format!("{}_{}", std::process::id(), ad))
}

fn kesikli_kopya(ad: &str, yeni: &str, kes: impl Fn(&mut image::RgbaImage)) -> (PathBuf, PozKarti) {
    let mut img = image::open(veri(ad)).expect("test resmi açılamadı").to_rgba8();
    kes(&mut img);
    let yol = gecici(yeni);
    img.save(&yol).expect("kesik kopya yazılamadı");
    let kart = oku(&yol).expect("poz kartı okunamadı");
    (yol, kart)
}

#[test]
fn saglam_cizimlerde_kesik_yok_ayak_yerinde() {
    onbellek_temizle();
    let beklenen = [
        ("s_ederson_tut.webp", true),
        ("s_emre_dur.webp", false),
        ("s_emre_el.webp", false),
        ("top.webp", true),
    ];
    for (ad, top) in beklenen {
        let k = oku(&veri(ad)).unwrap();
        assert!(k.kesikler.is_empty(), "{ad}: beklenmeyen kesik: {:?}", k.kesikler);
        let [x0, y0, x1, y1] = k.kutu;
        assert!(x0 < x1 && y0 < y1 && x1 <= k.boyut[0] && y1 <= k.boyut[1], "{ad}: kutu {:?}", k.kutu);
        assert!(k.ayak[0] >= x0 as f32 && k.ayak[0] <= x1 as f32, "{ad}: ayak x {:?}, kutu {:?}", k.ayak, k.kutu);
        assert!(k.ayak[1] >= y0 as f32 && k.ayak[1] <= y1 as f32, "{ad}: ayak y {:?}, kutu {:?}", k.ayak, k.kutu);
        assert!(k.ayak[1] >= y1 as f32 - 3.0, "{ad}: ayak dibe yakın değil: ayak {:?}, kutu {:?}", k.ayak, k.kutu);
        assert_eq!(k.oran, Some(1.0), "{ad}: oran");
        assert_eq!(k.top, top, "{ad}: top");
        assert!(k.uyarilar.is_empty(), "{ad}: uyarı {:?}", k.uyarilar);
        assert_eq!(k, oku(&veri(ad)).unwrap(), "{ad}: önbellek aynı kartı vermeli");
    }
}

#[test]
fn topu_ortadan_bolen_kesik() {
    let (yol, k) = kesikli_kopya("s_ederson_tut.webp", "ederson_top_kesik.png", |img| {
        for y in 385..400 {
            for x in 430..630 {
                img.put_pixel(x, y, image::Rgba([0, 0, 0, 0]));
            }
        }
    });
    assert!(!k.kesikler.is_empty(), "topu ortadan bölen kesik bulunmalı");
    let en_uzun = &k.kesikler[0];
    assert!(en_uzun.uzunluk >= 50, "kesik uzunluğu: {}", en_uzun.uzunluk);
    assert!(en_uzun.yer.starts_with("orta orta"), "yer yanlış: {}", en_uzun.yer);
    assert!(en_uzun.kutu[0] >= 420 && en_uzun.kutu[2] <= 640, "kutu topun dışında: {:?}", en_uzun.kutu);
    assert!(en_uzun.kutu[1] >= 360 && en_uzun.kutu[3] <= 420, "kesik yüksekliği yanlış: {:?}", en_uzun.kutu);
    assert!(k.kesikler.iter().any(|c| c.kutu[0] < 470), "topun sol yarısında kesik yok: {:?}", k.kesikler);
    assert!(k.kesikler.iter().any(|c| c.kutu[2] > 580), "topun sağ yarısında kesik yok: {:?}", k.kesikler);
    let _ = std::fs::remove_file(yol);
}

#[test]
fn eli_kesen_kesik() {
    let (yol, k) = kesikli_kopya("s_emre_el.webp", "emre_el_kesik.png", |img| {
        for y in 130..150 {
            for x in 85..240 {
                img.put_pixel(x, y, image::Rgba([0, 0, 0, 0]));
            }
        }
    });
    assert!(!k.kesikler.is_empty(), "eli kesen kesik bulunmalı");
    assert!(k.kesikler.iter().all(|c| c.yer.starts_with("sol üst")), "kesik sol üstte olmalı: {:?}", k.kesikler);
    for c in &k.kesikler {
        assert!(c.kutu[0] >= 80 && c.kutu[2] <= 250, "kesik elin dışında: {:?}", c.kutu);
        assert!(c.kutu[1] >= 120 && c.kutu[3] <= 160, "kesik yüksekliği yanlış: {:?}", c.kutu);
        assert!(c.yer.contains(", x %") && c.yer.contains(", y %"), "yer tarifi eksik: {}", c.yer);
    }
    let en_uzun = &k.kesikler[0];
    assert!(en_uzun.uzunluk >= 50, "kesik uzunluğu: {}", en_uzun.uzunluk);
    assert!(en_uzun.yer.starts_with("sol üst, x %15-"), "yer yanlış: {}", en_uzun.yer);
    assert!(en_uzun.yer.contains(", y %14-"), "yer yanlış: {}", en_uzun.yer);
    let _ = std::fs::remove_file(yol);
}

fn buyuk_kopya(ad: &str, en: u32, boy: u32, etiket: &str) -> (PathBuf, PozKarti) {
    let kucuk = image::open(veri(ad)).expect("test resmi açılamadı").to_rgba8();
    let buyuk = image::imageops::resize(&kucuk, en, boy, image::imageops::FilterType::Nearest);
    let yol = gecici(&format!("{etiket}_{ad}"));
    buyuk.save(&yol).expect("büyük kopya yazılamadı");
    let kart = oku(&yol).expect("poz kartı okunamadı");
    (yol, kart)
}

#[test]
fn sinav_kucuk_kopyalari() {
    onbellek_temizle();
    for ad in ["k0_s_kante_dur.png", "k0_s_kante_dus.png", "k0_saglam_kay.png", "k0_saglam_yatis.png"] {
        let k = oku(&veri(ad)).unwrap();
        assert!(k.kesikler.is_empty(), "{ad}: kesik olmamalı: {:?}", k.kesikler);
    }
    let k1 = oku(&veri("k1_top_yarim.png")).unwrap();
    assert!(k1.kesikler.is_empty(), "kaynak k1_top_yarim k0_saglam_kay ile aynı: {:?}", k1.kesikler);

    let k1d = oku(&veri("k1_top_yarim_duzeltilmis.png")).unwrap();
    assert!(!k1d.kesikler.is_empty(), "topun sol yarısı silinmiş kopyada kesik bulunmalı");
    assert!(k1d.kesikler.iter().any(|c| c.yer.starts_with("orta")), "kesik topun olduğu yerde olmalı: {:?}", k1d.kesikler);

    let k2 = oku(&veri("k2_el_kesik.png")).unwrap();
    assert!(!k2.kesikler.is_empty(), "uzanan el kesiklerinde kesik bulunmalı");
    assert!(k2.kesikler.iter().any(|c| c.yer.starts_with("sağ alt")), "kesik sağ altta olmalı: {:?}", k2.kesikler);

    let k3 = oku(&veri("k3_alt_kirpik.png")).unwrap();
    let alt = k3.kesikler.iter().find(|c| c.kutu[3] == k3.boyut[1] && c.yer.contains("alt")).expect("alt kenarda kesik bulunmalı");
    assert!(alt.yer.contains("y %100-100"), "alt kenar tarifi yanlış: {}", alt.yer);
    let kutu_en = (k3.kutu[2] - k3.kutu[0]) as f32;
    assert!(alt.uzunluk as f32 >= 0.30 * kutu_en, "alt kesik kutu eninin %30'undan geniş olmalı: {} / {}", alt.uzunluk, kutu_en);
}

#[test]
fn sinav_buyuk_kopyalar_kucultme() {
    onbellek_temizle();
    let mut silinecek = Vec::new();
    for (ad, en, boy, beklenen) in [
        ("k0_s_kante_dur.png", 1400, 1920, false),
        ("k0_s_kante_dus.png", 1400, 1920, false),
        ("k0_saglam_kay.png", 1400, 1920, false),
        ("k0_saglam_yatis.png", 1400, 1920, false),
        ("k1_top_yarim_duzeltilmis.png", 1400, 1920, true),
        ("k2_el_kesik.png", 1400, 1920, true),
        ("k3_alt_kirpik.png", 1400, 1536, true),
    ] {
        let (yol, kart) = buyuk_kopya(ad, en, boy, "buyuk");
        assert_eq!(kart.boyut, [en, boy], "{ad}: küçültmeden sonra boyut geri çevrilmeli");
        assert_eq!(!kart.kesikler.is_empty(), beklenen, "{ad}: kesik beklentisi tutmadı: {:?}", kart.kesikler);
        if ad == "k2_el_kesik.png" {
            assert!(kart.kesikler.iter().any(|c| c.yer.starts_with("sağ alt")), "büyük kopyada yer yanlış: {:?}", kart.kesikler);
        }
        if ad == "k3_alt_kirpik.png" {
            assert!(kart.kesikler.iter().any(|c| c.kutu[3] == boy && c.yer.contains("y %100-100")), "büyük kopyada alt kesik yanlış: {:?}", kart.kesikler);
        }
        silinecek.push(yol);
    }
    for y in silinecek {
        let _ = std::fs::remove_file(y);
    }
}

#[test]
fn yan_dosya_ve_ad_kurallari() {
    onbellek_temizle();
    let img = image::open(veri("s_emre_dur.webp")).unwrap().to_rgba8();
    let yatis = gecici("deneme_yatis.png");
    img.save(&yatis).unwrap();
    let k = oku(&yatis).unwrap();
    assert_eq!(k.oran, None, "yatis adında oran bilinmiyor olmalı");
    assert_eq!(k.top, false);
    assert!(k.uyarilar.iter().any(|u| u.contains("oran bilinmiyor") && u.contains("içine oran yaz")), "uyarı: {:?}", k.uyarilar);
    let _ = std::fs::remove_file(&yatis);

    let tut = gecici("deneme_tut.png");
    img.save(&tut).unwrap();
    let k = oku(&tut).unwrap();
    assert_eq!(k.top, true, "_tut adında top var sayılmalı");
    assert_eq!(k.oran, Some(1.0));
    let _ = std::fs::remove_file(&tut);

    let yanli = gecici("deneme_yatis_tut.png");
    img.save(&yanli).unwrap();
    let mut yans = yanli.as_os_str().to_owned();
    yans.push(".poz.json");
    let yans = PathBuf::from(yans);
    std::fs::write(&yans, r#"{ "oran": 0.34, "top": false, "not": "yere uzanmış, top yok" }"#).unwrap();
    let k = oku(&yanli).unwrap();
    assert_eq!(k.oran, Some(0.34), "yan dosyadaki oran okunmalı");
    assert_eq!(k.top, false, "yan dosyadaki top adı ezer");
    assert!(k.uyarilar.is_empty(), "yan dosya varken oran uyarısı olmamalı: {:?}", k.uyarilar);
    let _ = std::fs::remove_file(&yanli);
    let _ = std::fs::remove_file(&yans);
}
