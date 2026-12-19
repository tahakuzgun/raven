//! Programın içine gömülü Rust sahneleri (uyku videosunun özel anları ve açılıştaki kuzgun).

use raven_model::degerlendir::{duzlestir, yol_coz};
use raven_sahne::{Boya, Cizim, Girdi, Hiza, Karisim, Maske, Mat, Renk, rastgele, renk, ss, titre};

pub const ADLAR: [&str; 9] = ["kuzgun", "telgraf", "supurme", "lombar", "karagoz", "mac_saha", "mac_kale", "mac_kafa", "mac_serit"];

pub fn gomulu(ad: &str, g: &Girdi) -> Option<Vec<Cizim>> {
    Some(match ad {
        "kuzgun" => kuzgun(g),
        "telgraf" => telgraf(g),
        "supurme" => supurme(g),
        "lombar" => lombar(g),
        "karagoz" => karagoz(g),
        "mac_saha" | "mac_kale" | "mac_kafa" | "mac_serit" => crate::mac::ciz(ad, g),
        _ => return None,
    })
}

fn sayi(g: &Girdi, ad: &str, yoksa: f64) -> f32 {
    g.ayar.get(ad).and_then(|v| v.as_f64()).unwrap_or(yoksa) as f32
}

fn dortgen(mat: Mat, w: f32, h: f32, c: Renk, opaklik: f32, karisim: Karisim) -> Cizim {
    Cizim::Dortgen { mat, boyut: [w, h], boya: Boya::Renk(c), opaklik, karisim, maske: None }
}

fn alfa(c: Renk, a: f32) -> Renk {
    [c[0], c[1], c[2], a]
}

// ───── pencereden geçen telgraf telleri ve direği ─────
fn telgraf(g: &Girdi) -> Vec<Cizim> {
    const ARA: f64 = 3.9;
    let t = g.suren;
    let faz = (t % ARA) / ARA;
    let direk_x = (1250.0 - faz * ARA * 640.0) as f32;
    let mut teller = Vec::new();
    for (i, y) in [190.0f32, 232.0, 268.0].into_iter().enumerate() {
        let u = ((faz + 0.02 * i as f64) % 1.0) as f32;
        let sark = 34.0 * 4.0 * u * (1.0 - u);
        let (p0, p1, p2) = ((200.0, y + sark), (720.0, y + sark + 9.0), (1240.0, y + sark - 3.0));
        let nokta = |s: f32| ((1.0 - s) * (1.0 - s) * p0.0 + 2.0 * (1.0 - s) * s * p1.0 + s * s * p2.0, (1.0 - s) * (1.0 - s) * p0.1 + 2.0 * (1.0 - s) * s * p1.1 + s * s * p2.1);
        for j in 0..32 {
            let (a, b) = (nokta(j as f32 / 32.0), nokta((j + 1) as f32 / 32.0));
            teller.push([a.0, a.1, b.0, b.1, 1.5, 1.0]);
        }
    }
    let mut v = vec![Cizim::Cizgiler { mat: Mat::BIRIM, parcalar: teller, renk: renk("#03060f"), opaklik: 0.42, karisim: Karisim::Normal, tek_ortu: true }];
    if direk_x > 150.0 && direk_x < 1280.0 {
        let koyu = renk("#02040a");
        let x = direk_x - 26.0;
        let mut direk = vec![dortgen(Mat::otele(x + 26.0, 120.0), 17.0, 560.0, koyu, 1.0, Karisim::Normal)];
        for y in [188.0, 230.0, 266.0] {
            direk.push(dortgen(Mat::otele(x, y - 3.0), 70.0, 6.0, koyu, 1.0, Karisim::Normal));
        }
        v.push(Cizim::Grup { icerik: direk, opaklik: 0.9, karisim: Karisim::Normal, parlaklik: 1.0, bulanik: 3.0, taban: None, kirp: None });
    }
    v
}

// ───── ışıkları sönmüş kompartımandan geçen ışık süpürmesi ─────
fn supurme(g: &Girdi) -> Vec<Cizim> {
    let sup = (g.t - sayi(g, "an", 0.0) as f64 - 6.0) % 37.0 / 2.4;
    if !(0.0..=1.0).contains(&sup) {
        return vec![];
    }
    let m = 120.0 - sup as f32 * 170.0;
    let duraklar = vec![[(m - 22.0) / 100.0, 0.0], [(m - 5.0) / 100.0, 1.0], [(m + 2.0) / 100.0, 0.0], [(m + 9.0) / 100.0, 1.0], [(m + 24.0) / 100.0, 0.0]];
    let kaynak = g.ayar.get("kaynak").and_then(|v| v.as_str()).unwrap_or("c_supur.png").to_string();
    vec![Cizim::Resim {
        kaynak,
        mat: Mat::BIRIM,
        boyut: [g.genislik, g.yukseklik],
        opaklik: 0.45 * (std::f64::consts::PI * sup).sin() as f32,
        karisim: Karisim::Ekran,
        maske: Some(Maske::Dogru { aci: 102.0, duraklar }),
        ikinci: None,
    }]
}

// ───── gemi lombarından görünen yalpalayan deniz ─────
fn lombar(g: &Girdi) -> Vec<Cizim> {
    let t = g.suren;
    let (cx, cy, r) = (sayi(g, "cx", 960.0), sayi(g, "cy", 540.0), sayi(g, "r", 200.0));
    let yat = (5.5 * (t * 0.52).sin() + 1.5 * (t * 1.17).sin()) as f32;
    let ufuk = cy + 0.34 * r * (t * 0.52 + 1.4).sin() as f32;
    let d = Mat::otele(cx, ufuk).carp(Mat::dondur(yat));
    let mut v = vec![
        Cizim::Dortgen {
            mat: d.carp(Mat::otele(-2.0 * r, -3.0 * r)),
            boyut: [4.0 * r, 3.0 * r],
            boya: Boya::Gecis { p0: [0.0, r], p1: [0.0, 3.0 * r], duraklar: vec![(0.0, renk("#070c1c")), (1.0, renk("#1b2742"))] },
            opaklik: 1.0,
            karisim: Karisim::Normal,
            maske: None,
        },
        dortgen(d.carp(Mat::otele(-2.0 * r, 0.0)), 4.0 * r, 3.0 * r, renk("#060b17"), 1.0, Karisim::Normal),
    ];
    let yildiz = [190.0 / 255.0, 205.0 / 255.0, 240.0 / 255.0, 1.0];
    for i in 0..70 {
        let z = |a: &str| rastgele(&format!("k-{a}{i}"));
        let al = 0.25 + 0.5 * z("a") * (0.6 + 0.4 * (t * (0.7 + z("h")) + i as f64).sin());
        let m = d.carp(Mat::otele(((z("x") - 0.5) * 3.0) as f32 * r, -(z("y") as f32) * 2.0 * r - 8.0));
        v.push(dortgen(m, 1.6, 1.6, yildiz, al as f32, Karisim::Normal));
    }
    let dalga = [120.0 / 255.0, 145.0 / 255.0, 190.0 / 255.0, 1.0];
    for i in 0..90 {
        let z = |a: &str| rastgele(&format!("k-{a}{i}"));
        let y = 3.0 + (z("d").powf(1.6) * 1.6) as f32 * r;
        let x = ((z("e") * 4.0) as f32 * r + t as f32 * (6.0 + y * 0.12)) % (4.0 * r) - 2.0 * r;
        let al = 0.22 * (t * 1.3 + i as f64 * 2.1).sin().max(0.0);
        v.push(dortgen(d.carp(Mat::otele(x, y)), 6.0 + y * 0.12, 1.4, dalga, al as f32, Karisim::Normal));
    }
    v
}

// ───── Karagöz perdesi ─────
fn karagoz(g: &Girdi) -> Vec<Cizim> {
    let t = g.suren;
    let al = |ad: &str, i: usize| g.ayar.get(ad).and_then(|v| v.get(i)).and_then(|v| v.as_f64()).unwrap_or(100.0) as f32;
    let (px, py, pw, ph) = (al("perde", 0), al("perde", 1), al("perde", 2), al("perde", 3));
    let sira = (t / 4.6).floor() as i64 % 2;
    let konus = |kim: i64| {
        if sira != kim {
            return 0.0;
        }
        ((t * 5.2).sin().abs() * ss(0.0, 0.6, t % 4.6) * (1.0 - ss(3.6, 4.6, t % 4.6))) as f32
    };
    let kx = pw * (0.30 + 0.07 * (t * 0.23).sin() + 0.025 * (t * 0.71).sin()) as f32;
    let hx = pw * (0.70 + 0.07 * (t * 0.19 + 2.0).sin() + 0.02 * (t * 0.83).sin()) as f32;
    let mum = g.ayar.get("sonme").and_then(|v| v.as_f64()).map_or(1.0, |s| 1.0 - ss(s, s + 6.0, t)) as f32;
    let perde = Mat::otele(px, py);
    let boy = ph / 640.0;
    let kukla = |ad: &str, anahtar: &str, x: f32, y: f32, egim: f32| {
        let (w, h) = (al(anahtar, 0) * boy, al(anahtar, 1) * boy);
        Cizim::Resim {
            kaynak: ad.into(),
            mat: perde.carp(Mat::otele(x - w / 2.0, y - h)).carp(Mat::merkezli(w / 2.0, h, Mat::dondur(egim))),
            boyut: [w, h],
            opaklik: 1.0,
            karisim: Karisim::Carp,
            maske: None,
            ikinci: None,
        }
    };
    let k = konus(0);
    let h = konus(1);
    let mut v = vec![Cizim::Grup {
        icerik: vec![
            kukla("karagoz.png", "k", kx, ph - 6.0 - 9.0 * k, 2.0 * (t * 0.9).sin() as f32 + 5.0 * k),
            kukla("hacivat.png", "h", hx, ph - 6.0 - 9.0 * h, 1.5 * (t * 0.8 + 1.0).sin() as f32 - 5.0 * h),
        ],
        opaklik: 1.0,
        karisim: Karisim::Carp,
        parlaklik: 1.0,
        bulanik: 0.0,
        taban: Some([1.0, 1.0, 1.0, 1.0]),
        kirp: Some((perde, [pw, ph])),
    }];
    let r2 = std::f32::consts::SQRT_2;
    v.push(Cizim::Dortgen {
        mat: perde,
        boyut: [pw, ph],
        boya: Boya::Renk([30.0 / 255.0, 14.0 / 255.0, 4.0 / 255.0, 0.45]),
        opaklik: 0.7 + 0.3 * titre(t, 1.0) as f32,
        karisim: Karisim::Carp,
        maske: Some(Maske::Daire { merkez: [pw * 0.5, ph * 0.62], yaricap: [pw * 0.5 * r2, ph * 0.62 * r2], duraklar: vec![[0.3, 0.0], [1.0, 1.0]] }),
    });
    v.push(dortgen(perde, pw, ph, renk("#0a0603"), 0.12 * (1.0 - titre(t * 0.6, 5.0) as f32) + 0.85 * (1.0 - mum), Karisim::Normal));
    v
}

// ───── kuzgun: kurgu şeritlerinden kurulan kuş ─────

const GOVDE: &str = "M940 282 C928 246 874 208 778 202 C754 174 706 168 668 186 C630 204 608 234 588 270 C546 336 450 386 380 442 C300 508 226 576 118 672 L156 676 L132 708 C236 668 330 616 412 566 C470 592 540 584 602 548 C672 508 718 452 728 388 L752 398 C746 382 746 374 744 362 L768 368 C760 352 758 344 756 334 L780 336 C774 322 772 312 770 300 C786 292 800 286 814 284 C858 290 904 288 940 282 Z";
/// Ağır kuzgun gagası: üst ve alt çene.
const UST_GAGA: &str = "M940 282 C928 246 874 208 778 202 C792 220 800 240 802 252 C850 254 896 266 934 278 Z";
const ALT_GAGA: &str = "M802 252 C850 254 896 266 934 278 C904 288 858 290 814 284 C806 276 802 264 802 252 Z";
const KIL: &str = "M788 214 C810 218 828 226 842 238 M786 224 C802 228 814 234 822 242";
const KANAT: &str = "M642 292 C566 322 478 396 414 460 C344 532 262 604 168 660 L262 632 L238 660 L322 614 L308 640 L392 588 C474 542 560 474 612 412 C652 364 668 316 642 292 Z";
const AYAKLAR: &str = "M552 566 L566 636 L610 650 M566 636 L540 654 M566 636 L578 662 M482 582 L490 636 L532 650 M490 636 L466 654 M490 636 L500 662";
const TUNEK: &str = "M380 656 L700 656";

/// Yatay çizginin çokgen içinde kalan aralıkları.
fn aralikler(hat: &[[f32; 2]], y: f32) -> Vec<(f32, f32)> {
    let mut x: Vec<f32> = hat
        .windows(2)
        .filter(|w| (w[0][1] > y) != (w[1][1] > y))
        .map(|w| w[0][0] + (y - w[0][1]) / (w[1][1] - w[0][1]) * (w[1][0] - w[0][0]))
        .collect();
    x.sort_by(f32::total_cmp);
    x.chunks_exact(2).map(|c| (c[0], c[1])).collect()
}

/// Kuzgun, çizelgedeki klipler gibi sağdan gelen şeritlerle kurulur; oynatma çizgisi geçtikçe şeritler
/// tek parça kuşa dönüşür, göz açılır. `ayar.kapanis` doluysa sonunda sağdan sola silinip altındakini gösterir.
fn kuzgun(g: &Girdi) -> Vec<Cizim> {
    let t = g.t;
    let (gw, gh) = (g.genislik, g.yukseklik);
    let kapat = g.ayar.get("kapanis").is_some();
    let sil = if kapat { ss(3.25, 4.15, t) as f32 } else { 0.0 };
    // Kuş 1000x720'lik tasarım alanında çizilir, ekranın ortasına oturtulur.
    let olcek = (gh / 900.0).min(gw / 1100.0);
    let m = Mat::otele(gw / 2.0 - 505.0 * olcek, gh / 2.0 - 450.0 * olcek).carp(Mat::olcekle(olcek, olcek));
    let kenar = gw * (1.0 - sil);
    let zemin = g.ayar.get("zemin").and_then(|v| v.as_str()).unwrap_or("#0a0b12");
    // İkon için: gözü büyütme oranı (1 = olağan, büyükse rengi de açılır).
    let goz_olcek = g.ayar.get("goz").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
    let mut v = vec![Cizim::Dortgen { mat: Mat::BIRIM, boyut: [kenar, gh], boya: Boya::Renk(renk(zemin)), opaklik: 1.0, karisim: Karisim::Normal, maske: None }];

    // Oynatma çizgisi (tasarım koordinatı).
    let bas = 60.0 + ss(1.25, 2.05, t) as f32 * 920.0;
    let govde = yol_coz(GOVDE);
    let hat = duzlestir(&govde).into_iter().next().unwrap_or_default();

    // Şeritler: çizginin sağında kalanlar.
    let renkler = [renk("#5b4bd1"), renk("#2f9e93"), renk("#33406e"), renk("#7a5cc9"), renk("#1f6f7a")];
    let mut serit = Vec::new();
    let aralik = 14.0;
    let mut y = 160.0;
    let mut sira = 0;
    while y < 712.0 {
        for (j, (x0, x1)) in aralikler(&hat, y + 5.0).into_iter().enumerate() {
            let mut x = x0;
            let mut k = 0;
            while x < x1 - 1.0 {
                let z = |a: &str| rastgele(&format!("s{sira}-{j}-{k}-{a}")) as f32;
                let boy = (46.0 + 150.0 * z("b")).min(x1 - x);
                let basla = 0.05 + 0.55 * z("g") as f64 + (sira as f64) * 0.008;
                let u = ss(basla, basla + 0.55, t) as f32;
                let gel = (1.0 - u) * (1.0 - u) * (500.0 + 700.0 * z("u"));
                if u > 0.0 && x + boy + gel > bas {
                    let sol = (x + gel).max(bas);
                    let c = renkler[(z("r") * renkler.len() as f32) as usize % renkler.len()];
                    serit.push(dortgen(m.carp(Mat::otele(sol, y)), (x + boy + gel - sol - 3.0).max(1.0), 10.0, c, ss(0.0, 0.35, u as f64) as f32, Karisim::Normal));
                }
                x += boy;
                k += 1;
            }
        }
        y += aralik;
        sira += 1;
    }

    // Boş kurgu izleri: şeritlerin üstünde aktığı ince çizgiler.
    let iz_al = (ss(0.0, 0.3, t) * (1.0 - ss(1.3, 1.9, t))) as f32;
    if iz_al > 0.001 {
        for i in 0..40 {
            v.push(dortgen(m.carp(Mat::otele(60.0, 160.0 + i as f32 * aralik + 12.0)), 920.0, 1.0, renk("#1b1f30"), iz_al, Karisim::Normal));
        }
    }
    v.append(&mut serit);

    // Çizginin solunda tek parça kuş.
    if t > 1.25 {
        let parlama = ((t - 1.4) * 0.55) as f32;
        let mut kus = vec![
            Cizim::Yol { mat: m, komutlar: yol_coz(TUNEK), dolgu: None, cizgi: Some((Boya::Renk(renk("#2a3047")), 10.0, true)), opaklik: 1.0, karisim: Karisim::Normal },
            Cizim::Yol { mat: m, komutlar: yol_coz(AYAKLAR), dolgu: None, cizgi: Some((Boya::Renk(renk("#6a7191")), 9.0, true)), opaklik: 1.0, karisim: Karisim::Normal },
            Cizim::Yol {
                mat: m,
                komutlar: govde.clone(),
                dolgu: Some(Boya::Gecis { p0: [880.0, 160.0], p1: [160.0, 700.0], duraklar: vec![(0.0, renk("#2c2a55")), (0.35, renk("#171d3c")), (0.7, renk("#10333d")), (1.0, renk("#14162a"))] }),
                cizgi: Some((Boya::Gecis { p0: [160.0, 700.0], p1: [880.0, 160.0], duraklar: vec![(0.0, renk("#2f9e93")), (1.0, renk("#8b76ee"))] }, 3.0, true)),
                opaklik: 1.0,
                karisim: Karisim::Normal,
            },
            // Tüylerin yanardöner parlaması: gövdenin üstünden geçer.
            Cizim::Yol {
                mat: m,
                komutlar: govde,
                dolgu: Some(Boya::DaireGecis { merkez: [780.0 - 620.0 * parlama, 220.0 + 380.0 * parlama], yaricap: [210.0, 150.0], duraklar: vec![(0.0, renk("#3ad6c0aa")), (0.5, renk("#6a4fd044")), (1.0, renk("#00000000"))] }),
                cizgi: None,
                opaklik: 1.0,
                karisim: Karisim::Ekran,
            },
            Cizim::Yol {
                mat: m,
                komutlar: yol_coz(KANAT),
                dolgu: Some(Boya::Gecis { p0: [640.0, 300.0], p1: [200.0, 660.0], duraklar: vec![(0.0, renk("#3b3478")), (0.5, renk("#173a4c")), (1.0, renk("#0d101f"))] }),
                cizgi: Some((Boya::Renk(renk("#5562a8")), 2.0, true)),
                opaklik: 1.0,
                karisim: Karisim::Normal,
            },
            Cizim::Yol { mat: m, komutlar: yol_coz(UST_GAGA), dolgu: Some(Boya::Gecis { p0: [840.0, 205.0], p1: [860.0, 270.0], duraklar: vec![(0.0, renk("#3a3f66")), (1.0, renk("#0e1020"))] }), cizgi: Some((Boya::Renk(renk("#7d88c4")), 2.5, true)), opaklik: 1.0, karisim: Karisim::Normal },
            Cizim::Yol { mat: m, komutlar: yol_coz(ALT_GAGA), dolgu: Some(Boya::Renk(renk("#0c0e1b"))), cizgi: Some((Boya::Renk(renk("#4c558a")), 2.0, true)), opaklik: 1.0, karisim: Karisim::Normal },
            Cizim::Yol { mat: m, komutlar: yol_coz(KIL), dolgu: None, cizgi: Some((Boya::Renk(renk("#8a90c8")), 2.0, true)), opaklik: 0.8, karisim: Karisim::Normal },
        ];
        // Göz: çizgi geçince açılır, bir kez kırpar.
        let acik = (ss(1.95, 2.1, t) * (1.0 - ss(2.28, 2.34, t) * (1.0 - ss(2.36, 2.44, t)))) as f32;
        if acik > 0.02 {
            let goz = |r: f32, c: &str| Cizim::Noktalar { mat: m.carp(Mat::otele(740.0, 222.0)).carp(Mat::olcekle(goz_olcek, acik * goz_olcek)), noktalar: vec![[0.0, 0.0, r, renk(c)[0], renk(c)[1], renk(c)[2], 1.0]], karisim: Karisim::Normal };
            kus.push(goz(15.0, "#05060b"));
            kus.push(goz(11.0, if goz_olcek > 1.0 { "#ffd45a" } else { "#ffb347" }));
            kus.push(goz(5.0, "#140d05"));
            kus.push(Cizim::Noktalar { mat: m, noktalar: vec![[740.0 + 4.0 * goz_olcek, 222.0 - 4.0 * goz_olcek, 2.4 * acik * goz_olcek, 1.0, 0.97, 0.9, 1.0]], karisim: Karisim::Normal });
        }
        let kirp = (m.carp(Mat::otele(0.0, 0.0)), [bas, 820.0]);
        v.push(Cizim::Grup { icerik: kus, opaklik: 1.0, karisim: Karisim::Normal, parlaklik: 1.0, bulanik: 0.0, taban: None, kirp: Some(kirp) });

        // Adı da çizgi açar.
        let ad = Cizim::Yazi { mat: m.carp(Mat::otele(512.0, 760.0)), metin: "R A V E N   S T U D I O".into(), font: "bahnschrift".into(), boyut: 50.0, boya: Boya::Renk(renk("#e8e9f4")), hiza: Hiza::Orta, opaklik: 1.0, karisim: Karisim::Normal };
        v.push(Cizim::Grup { icerik: vec![ad], opaklik: 1.0, karisim: Karisim::Normal, parlaklik: 1.0, bulanik: 0.0, taban: None, kirp: Some((m.carp(Mat::otele(0.0, 720.0)), [bas, 120.0])) });
    }

    // Oynatma çizgisinin kendisi.
    let cizgi_al = (ss(0.15, 0.4, t) * (1.0 - ss(2.0, 2.2, t))) as f32;
    if cizgi_al > 0.001 {
        v.push(dortgen(m.carp(Mat::otele(bas - 1.5, 130.0)), 3.0, 640.0, renk("#ffb347"), cizgi_al, Karisim::Normal));
        v.push(Cizim::Yol { mat: m.carp(Mat::otele(bas, 130.0)), komutlar: yol_coz("M-13 -18 L13 -18 L13 -6 L0 8 L-13 -6 Z"), dolgu: Some(Boya::Renk(renk("#ffb347"))), cizgi: None, opaklik: cizgi_al, karisim: Karisim::Normal });
    }
    if sil > 0.0 {
        // Kapanış: ekran sağdan sola kesilir; kesim kenarında aynı oynatma çizgisi.
        let icerik = v.split_off(1);
        v.push(Cizim::Grup { icerik, opaklik: 1.0, karisim: Karisim::Normal, parlaklik: 1.0, bulanik: 0.0, taban: None, kirp: Some((Mat::BIRIM, [kenar, gh])) });
        v.push(dortgen(Mat::otele(kenar - 3.0, 0.0), 3.0, gh, alfa(renk("#ffb347"), 1.0), 1.0 - ss(0.9, 1.0, sil as f64) as f32, Karisim::Normal));
    }
    v
}
