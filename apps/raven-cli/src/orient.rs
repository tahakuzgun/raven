//! Orient Express uyku videosunu Studyo'dan katman katman Raven projesine aktarır. Sahne tarifi
//! `Studyo/motor25/veri.json`, hareketlerin kuralları motor25/motor.py ile aynı. Resim ve sesler kopyalanmaz.

use anyhow::{Context, Result};
use raven_model::{Anahtar, Anim, Davranis, Icerik, Kamera, Karisim, Katman, Maske, Ozellik, Proje, Sahne, SesIzi, SesKlip, Yumusatma};
use raven_sahne::ss;
use serde_json::{Value, json};
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

const W: f64 = 1920.0;
const H: f64 = 1080.0;
const S: f64 = W / 1672.0;
const GECIS: f64 = 5.0;

fn f(v: &Value, ad: &str) -> f64 {
    v.get(ad).and_then(Value::as_f64).unwrap_or(0.0)
}
fn fy(v: &Value, ad: &str, yoksa: f64) -> f64 {
    v.get(ad).and_then(Value::as_f64).unwrap_or(yoksa)
}
fn s<'a>(v: &'a Value, ad: &str) -> &'a str {
    v.get(ad).and_then(Value::as_str).unwrap_or("")
}
fn dizi<'a>(v: &'a Value, ad: &str) -> &'a [Value] {
    v.get(ad).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}
fn say(v: &Value, i: usize) -> f64 {
    v.get(i).and_then(Value::as_f64).unwrap_or(0.0)
}

fn sabit(v: f64) -> Anim {
    Anim::Sabit(v)
}
fn anahtar(t: f64, d: f64, e: Yumusatma) -> Anahtar {
    Anahtar { t, d, e }
}
fn dogrusal(noktalar: &[(f64, f64)]) -> Anim {
    Anim::Anahtarlar(noktalar.iter().map(|&(t, d)| anahtar(t, d, Yumusatma::Dogrusal)).collect())
}
/// İşlevi [bas, son] aralığında örnekleyip anahtar karelere döker.
fn ornekle(bas: f64, son: f64, adim: f64, fonk: impl Fn(f64) -> f64) -> Anim {
    let n = ((son - bas) / adim).ceil().max(1.0) as usize;
    let mut v: Vec<Anahtar> = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = (bas + i as f64 * adim).min(son);
        let d = (fonk(t) * 10000.0).round() / 10000.0;
        // Aynı değer süren noktalar atılır.
        if i < n && v.len() >= 2 && v[v.len() - 1].d == d && v[v.len() - 2].d == d {
            v.pop();
        }
        v.push(anahtar((t * 1000.0).round() / 1000.0, d, Yumusatma::Dogrusal));
    }
    Anim::Anahtarlar(v)
}

fn katman(id: &str, ad: &str, icerik: Icerik) -> Katman {
    Katman {
        id: id.into(),
        ad: ad.into(),
        gorunur: true,
        kilitli: false,
        x: sabit(0.0),
        y: sabit(0.0),
        olcek_x: sabit(1.0),
        olcek_y: sabit(1.0),
        donme: sabit(0.0),
        merkez: [0.0, 0.0],
        opaklik: sabit(1.0),
        karisim: Karisim::Normal,
        maske: None,
        ekran: false,
        davranislar: vec![],
        bagli: None,
        koy: None,
        icerik,
    }
}
fn resim(kaynak: &str) -> Icerik {
    Icerik::Resim { kaynak: kaynak.into(), w: 0.0, h: 0.0 }
}
fn dalga(ozellik: Ozellik, genlik: f64, hiz: f64, faz: f64) -> Davranis {
    Davranis::Dalga { ozellik, genlik, hiz, faz, pencere: None }
}
fn daire(x: f64, y: f64, rx: f64, ry: f64, duraklar: &[[f32; 2]]) -> Maske {
    Maske::Daire { merkez: [x as f32, y as f32], yaricap: [rx as f32, ry as f32], duraklar: duraklar.to_vec() }
}

/// Sahnenin katmanlarını biriktirirken benzersiz kimlik verir.
#[derive(Default)]
struct Liste(Vec<Katman>);
impl Liste {
    fn ekle(&mut self, ad: &str, icerik: Icerik) -> &mut Katman {
        let id = format!("k{}", self.0.len() + 1);
        self.0.push(katman(&id, ad, icerik));
        self.0.last_mut().expect("az önce eklendi")
    }
}

fn kamera(nokta: &[Value], adim: f64, carpan: f64) -> Kamera {
    Kamera { yol: nokta.iter().map(|n| [say(n, 0), say(n, 1), say(n, 2)]).collect(), adim, carpan, ..Kamera::default() }
}

fn alevler(l: &mut Liste, a: &Value, kaynak: &str, hiz: f64, adim: f64) {
    for (i, al) in dizi(a, "alev").iter().enumerate() {
        let (x, y, r, guc) = (say(al, 0), say(al, 1), say(al, 2), say(al, 3));
        let k = l.ekle(&format!("alev {}", i + 1), resim(kaynak));
        k.karisim = Karisim::Ekran;
        k.maske = Some(daire(x, y, r, r, &[[0.0, 1.0], [0.45, 0.45], [1.0, 0.0]]));
        k.opaklik = sabit(guc * 0.15);
        k.davranislar.push(Davranis::Alev { ozellik: Ozellik::Opaklik, genlik: guc * 0.85, hiz, i: i as f64 * adim });
    }
}

#[allow(clippy::too_many_arguments)]
fn buhar(l: &mut Liste, ad: &str, kayma: f64, tohum: &str, tur: &str, v: [f64; 9], karisim: Karisim, yassi: f64) {
    let [x, y, hx, hy, o0, o1, omur, n, guc] = v.map(|a| a as f32);
    let k = l.ekle(ad, Icerik::Buhar { kaynak: format!("buhar_{tur}.png"), x, y, hx, hy, o0, o1, omur, n: n as u32, guc, yassi: yassi as f32, tohum: tohum.into(), kayma: kayma as f32 });
    k.karisim = karisim;
}

fn disari(l: &mut Liste, d: &Value, ad: &str) {
    let n = |a: &str| f(d, a) as f32;
    l.ekle(ad, Icerik::Panorama { kaynak: s(d, "src").into(), w: n("w"), h: n("h"), ufuk_ic: n("ufukIc"), ufuk: n("ufuk"), olcek: n("olcek"), hiz: n("hiz"), x0: 0.0, faz: 0.0 });
    if !s(d, "renk").is_empty() {
        l.ekle(&format!("{ad} rengi"), Icerik::Duz { renk: s(d, "renk").into(), w: 0.0, h: 0.0 }).karisim = Karisim::Carp;
    }
    let karart = fy(d, "karart", 0.2);
    if karart > 0.0 {
        l.ekle(&format!("{ad} karartma"), Icerik::Duz { renk: "#01030a".into(), w: 0.0, h: 0.0 }).opaklik = sabit(karart);
    }
}

fn genel(a: &Value, ayar: &Value, sure: f64, son: f64) -> (Kamera, Vec<Katman>) {
    let mut l = Liste::default();
    let sallan = s(a, "sallan");
    let salla: Vec<f64> = s(ayar, "salla").split(',').filter_map(|v| v.trim().parse().ok()).collect();
    let mut k = kamera(dizi(a, "nokta"), 80.0, if sallan == "gemi" || salla.len() == 2 { 1.03 } else { 1.008 });
    if sallan == "tren" {
        k.davranislar.extend([dalga(Ozellik::X, 1.4, 2.1, 0.0), dalga(Ozellik::Y, 1.0, 4.3, 1.0)]);
    } else if sallan == "gemi" {
        k.davranislar.extend([dalga(Ozellik::Donme, 0.55, 0.62, 0.0), dalga(Ozellik::Donme, 0.15, 1.4, 0.0), dalga(Ozellik::Y, 5.0, 0.62, 1.2)]);
    }
    if let [a0, a1] = salla[..] {
        let pencere = Some([a0, a0 + 5.0, a1 - 6.0, a1]);
        for (ozellik, genlik, hiz, faz) in [(Ozellik::Donme, 0.75, 1.5, 0.0), (Ozellik::X, 5.0, 3.0, 0.0), (Ozellik::Y, 4.0, 1.5, 1.2)] {
            k.davranislar.push(Davranis::Dalga { ozellik, genlik, hiz, faz, pencere });
        }
    }
    let anlar: Vec<f64> = match ayar.get("tik") {
        Some(Value::String(t)) => t.split(',').filter_map(|v| v.trim().parse().ok()).collect(),
        Some(v) => v.as_f64().into_iter().collect(),
        None => vec![],
    };
    if let Some(d) = a.get("dis") {
        disari(&mut l, d, "dışarısı");
    }
    if let Some(d) = a.get("kayan") {
        let kt = l.ekle("kayan parça", Icerik::Resim { kaynak: s(d, "src").into(), w: f(d, "w") as f32, h: f(d, "h") as f32 });
        kt.x = dogrusal(&[(0.0, f(d, "x0")), (sure + GECIS, f(d, "x1"))]);
        kt.y = sabit(f(d, "y"));
    }
    if let Some(d) = a.get("dis2") {
        disari(&mut l, d, "yakın dışarısı");
    }
    let img = s(a, "img");
    if !img.is_empty() {
        l.ekle("ana çizim", resim(img));
    }
    if let Some(su) = a.get("su") {
        l.ekle("su", Icerik::Su { kaynak: img.into(), x0: fy(su, "x0", 0.0) as f32, x1: fy(su, "x1", W) as f32, y0: fy(su, "y0", 0.0) as f32, y1: fy(su, "y1", H) as f32, genlik: fy(su, "gen", 3.0) as f32, tam: false });
    }
    for tr in dizi(a, "tren") {
        l.ekle("geçen tren", resim(s(tr, "src"))).davranislar.push(Davranis::Tren { sol: f(tr, "sol"), sag: f(tr, "sag"), hiz: f(tr, "hiz"), bekle: f(tr, "bekle"), yon: f(tr, "yon") });
    }
    for (i, y) in dizi(a, "yuzen").iter().enumerate() {
        let kt = l.ekle("yüzen", resim(s(y, "src")));
        kt.davranislar.extend([Davranis::Surukle { ozellik: Ozellik::X, hiz: f(y, "vx"), en_cok: 240.0 }, dalga(Ozellik::Y, fy(y, "bob", 1.4), 1.1, i as f64 * 2.0)]);
    }
    let on = s(a, "on");
    let yay = s(a, "yay");
    if !on.is_empty() {
        if yay.is_empty() {
            l.ekle("ön plan", resim(on));
        } else {
            l.ekle("ön plan (iki poz)", Icerik::IkiPoz { a: on.into(), b: yay.into() });
        }
    }
    for n in dizi(a, "nefes") {
        let (x, y, rx, ry) = (say(n, 0), say(n, 1), say(n, 2), say(n, 3));
        let kt = l.ekle("nefes", resim(img));
        kt.merkez = [x as f32, (y + ry * 0.75) as f32];
        kt.olcek_x = sabit(1.0025);
        kt.olcek_y = sabit(1.009);
        kt.davranislar.extend([dalga(Ozellik::OlcekX, 0.0025, 2.0 * PI / 3.8, -PI / 2.0), dalga(Ozellik::OlcekY, 0.009, 2.0 * PI / 3.8, -PI / 2.0)]);
        kt.maske = Some(daire(x, y, rx, ry, &[[0.0, 1.0], [0.6, 1.0], [1.0, 0.0]]));
    }
    if let Some(ku) = a.get("kulak") {
        let kt = l.ekle("kulak", resim(s(ku, "src")));
        kt.merkez = [f(ku, "x") as f32, f(ku, "y") as f32];
        if !anlar.is_empty() {
            let acilar = anlar.clone();
            kt.donme = ornekle(0.0, anlar.iter().fold(0.0, |m: f64, &v| m.max(v)) + 1.0, 1.0 / 30.0, move |t| {
                acilar.iter().map(|an| t - an).filter(|u| *u > 0.0 && *u < 0.9).map(|u| -11.0 * (u * PI / 0.28).sin() * (-u * 3.2).exp()).sum()
            });
        }
    }
    if let Some(sa) = a.get("saat") {
        let u = f(sa, "uzun");
        let ibre = format!(
            "M-4 6 L-3.5 {a} Q-13 {b} -2.5 {c} L-1 {d} L1 {d} L2.5 {c} Q13 {b} 3.5 {a} L4 6 Z",
            a = -u * 0.58,
            b = -u * 0.68,
            c = -u * 0.78,
            d = -u
        );
        let daire_yolu = |r: f64| {
            let k = r * 0.5523;
            format!("M{r} 0 C{r} {k} {k} {r} 0 {r} C-{k} {r} -{r} {k} -{r} 0 C-{r} -{k} -{k} -{r} 0 -{r} C{k} -{r} {r} -{k} {r} 0 Z")
        };
        let sekil = |id: &str, ad: &str, yol: String, renk: &str| katman(id, ad, Icerik::Sekil { yol, dolgu: renk.into(), cizgi: String::new(), kalinlik: 0.0, kirp: sabit(1.0), kesik: None });
        let vuruslar = if anlar.is_empty() { vec![60.0, 120.0, 180.0, 240.0, 300.0] } else { anlar.clone() };
        let kt = l.ekle("yelkovan", Icerik::Grup { katmanlar: vec![sekil("ibre", "ibre", ibre, "#17130f"), sekil("mil", "mil", daire_yolu(11.0), "#1d1814"), sekil("mil_ici", "mil içi", daire_yolu(4.0), "#6a5636")] });
        kt.x = sabit(f(sa, "x"));
        kt.y = sabit(f(sa, "y"));
        let v2 = vuruslar.clone();
        kt.donme = ornekle(0.0, son, 1.0 / 15.0, move |t| 90.0 + v2.iter().map(|an| t - an).filter(|u| *u > 0.0).map(|u| 6.0 + 1.8 * (-u * 9.0).exp() * (u * 38.0).sin()).sum::<f64>());
    }
    if let Some(t) = a.get("toz") {
        l.ekle("toz", Icerik::Toz { x: f(t, "x") as f32, y: f(t, "y") as f32, w: f(t, "w") as f32, h: f(t, "h") as f32 });
    }
    let alev_kaynagi = if on.is_empty() { img } else { on };
    alevler(&mut l, a, alev_kaynagi, 0.85, 3.0);
    let tohum_adi = if img.is_empty() { on } else { img };
    for (i, b) in dizi(a, "buhar").iter().enumerate() {
        let karisim = match s(b, "karisim") {
            "normal" => Karisim::Normal,
            _ => Karisim::Ekran,
        };
        let v = ["x", "y", "hx", "hy", "o0", "o1", "omur", "n", "guc"].map(|ad| f(b, ad));
        buhar(&mut l, &format!("buhar {}", i + 1), 17.0 * (i + 1) as f64, &format!("{tohum_adi}-{i}"), s(b, "ad"), v, karisim, fy(b, "yassi", 1.0));
    }
    for ku in dizi(a, "kus") {
        let tur = s(ku, "tur");
        let kt = l.ekle("kuş", Icerik::Kus { kaynak: tur.into(), x: f(ku, "x") as f32, y: f(ku, "y") as f32, boy: f(ku, "boy") as f32, hiz: f(ku, "hiz") as f32, faz: f(ku, "faz") as f32, suzulur: tur != "kaz", tek_gecis: false });
        kt.opaklik = sabit(0.75);
    }
    if f(a, "yagmur") > 0.0 {
        l.ekle("yağmur", Icerik::Yagmur { guc: f(a, "yagmur") as f32 }).ekran = true;
    }
    (k, l.0)
}

fn kompartiman(ayar: &Value, kayma: f64) -> (Kamera, Vec<Katman>) {
    let lamba = if s(ayar, "lamba").is_empty() { "sonuk" } else { s(ayar, "lamba") };
    let an = f(ayar, "an");
    let yagmur = f(ayar, "yagmur");
    let mut k = kamera(&[], 70.0, 1.008);
    k.yol = vec![[1.01, 760.0, 520.0], [1.1, 620.0, 640.0], [1.14, 1250.0, 460.0], [1.04, 900.0, 520.0]];
    k.davranislar.extend([dalga(Ozellik::X, 1.5, 2.1, 0.0), dalga(Ozellik::Y, 1.1, 4.3, 1.0)]);
    // Lambanın gücü sahne saatine göre; anahtarlar süren saatte (kayma eklenir).
    let guc = move |yerel: f64| match lamba {
        "yanik" => 1.0,
        "sonuk" => 0.0,
        _ => {
            let kirpis = 1.0 - 0.35 * (-((yerel - an - 0.25) / 0.09).powi(2)).exp() - 0.45 * (-((yerel - an - 0.75) / 0.11).powi(2)).exp();
            ((1.0 - ss(an, an + 1.7, yerel)) * kirpis).max(0.0)
        }
    };
    let guc_anim = |carp: f64, ekle: f64| match lamba {
        "yanik" => sabit(ekle + carp),
        "sonuk" => sabit(ekle),
        _ => {
            let mut v = vec![anahtar(kayma, ekle + carp * guc(0.0), Yumusatma::Dogrusal)];
            if let Anim::Anahtarlar(a) = ornekle((an - 0.3).max(0.05), an + 1.8, 1.0 / 30.0, |t| ekle + carp * guc(t)) {
                v.extend(a.into_iter().map(|x| anahtar(x.t + kayma, x.d, x.e)));
            }
            Anim::Anahtarlar(v)
        }
    };
    let acik_olur = lamba != "sonuk";
    let mut l = Liste::default();
    l.ekle("gece", Icerik::Duz { renk: "#02030a".into(), w: 0.0, h: 0.0 }).ekran = true;
    let donem = (2676.0 * S) as f32;
    let s_ = S as f32;
    l.ekle("pencere dışı", Icerik::Panorama { kaynak: "c_dis.jpg".into(), w: donem, h: 753.0 * s_, ufuk_ic: 0.0, ufuk: -37.0 * s_, olcek: 1.0, hiz: 30.0, x0: 228.0 * s_, faz: 300.0 });
    l.ekle("yakın zemin", Icerik::Panorama { kaynak: "c_zemin.png".into(), w: donem, h: 753.0 * 0.255 * s_, ufuk_ic: 0.0, ufuk: (-37.0 + 753.0 * 0.745) * s_, olcek: 1.0, hiz: 430.0, x0: 228.0 * s_, faz: 0.0 });
    l.ekle("telgraf telleri ve direk", Icerik::Betik { ad: "telgraf".into(), ayar: Value::Null });
    l.ekle("cam karartma", Icerik::Duz { renk: "#01030a".into(), w: 0.0, h: 0.0 }).opaklik = guc_anim(0.34, 0.06);
    if yagmur > 0.0 {
        l.ekle("yağmur", Icerik::Yagmur { guc: (yagmur * 1.6) as f32 });
    }
    l.ekle("oda (karanlık)", resim("c_oda_koyu.png"));
    if acik_olur {
        l.ekle("oda (lambalı)", resim("c_oda_acik.png")).opaklik = guc_anim(1.0, 0.0);
        let mut alev = katman("alev_ic", "alev dokusu", resim("c_alev.png"));
        alev.opaklik = sabit(0.02);
        alev.davranislar.push(Davranis::Alev { ozellik: Ozellik::Opaklik, genlik: 0.17, hiz: 1.0, i: 3.0 });
        let g = l.ekle("lamba alevi", Icerik::Grup { katmanlar: vec![alev] });
        g.karisim = Karisim::Ekran;
        g.opaklik = guc_anim(1.0, 0.0);
    }
    if lamba != "yanik" {
        l.ekle("geçen ışık", Icerik::Betik { ad: "supurme".into(), ayar: json!({"an": if lamba == "sonuk" { 0.0 } else { an }, "kaynak": "c_supur.png"}) });
    }
    let asi = [(1505.0 * S) as f32, (324.0 * S) as f32];
    let salin = [dalga(Ozellik::Donme, 2.5, 2.35, 0.0), dalga(Ozellik::Donme, 0.7, 5.3, 0.0)];
    let kt = l.ekle("asılı saat", resim("c_saat_koyu.png"));
    kt.merkez = asi;
    kt.davranislar.extend(salin.clone());
    if acik_olur {
        let kt = l.ekle("asılı saat (lambalı)", resim("c_saat_acik.png"));
        kt.merkez = asi;
        kt.davranislar.extend(salin);
        kt.opaklik = guc_anim(1.0, 0.0);
    }
    (k, l.0)
}

fn harita(veri: &Value, ayar: &Value, sure: f64, son: f64) -> (Kamera, Vec<Katman>) {
    let mut k = kamera(&[], 65.0, 1.0);
    k.yol = vec![[1.01, 960.0, 540.0], [1.22, 760.0, 450.0], [1.2, 1220.0, 560.0], [1.15, 1700.0, 520.0], [1.18, 300.0, 420.0]];
    let (bas, hedef) = (f(ayar, "bas"), fy(ayar, "son", 1.2));
    let sure_ = (sure * 0.85).max(20.0);
    let ilerle = move |t: f64| bas + (hedef - bas) * ss(0.0, 1.0, t / sure_);
    let yol = |ad: &str| {
        dizi(&veri["harita"], ad)
            .iter()
            .enumerate()
            .map(|(i, n)| format!("{}{} {}", if i == 0 { "M" } else { "L" }, say(n, 0), say(n, 1)))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut l = Liste::default();
    l.ekle("harita", resim("harita.jpg"));
    let cizgi = |yol: String, kalinlik: f32, kirp: Anim, kesik: [f32; 2]| Icerik::Sekil { yol, dolgu: String::new(), cizgi: "#7c1f14".into(), kalinlik, kirp, kesik: Some(kesik) };
    l.ekle("kara yolu", cizgi(yol("kara"), 4.2, ornekle(0.0, son, 0.5, move |t| ilerle(t).min(1.0)), [100000.0, 0.0])).karisim = Karisim::Carp;
    if hedef > 1.0 {
        let kt = l.ekle("deniz yolu", cizgi(yol("deniz"), 3.4, sabit(1.0), [10.0, 11.0]));
        kt.karisim = Karisim::Carp;
        kt.opaklik = ornekle(0.0, son, 0.5, move |t| ((ilerle(t) - 1.0) * 5.0).clamp(0.0, 1.0));
    }
    let kt = l.ekle("mum ışığı", resim("harita.jpg"));
    kt.karisim = Karisim::Ekran;
    kt.maske = Some(daire(170.0, 120.0, 520.0, 520.0, &[[0.0, 1.0], [0.5, 0.4], [1.0, 0.0]]));
    kt.opaklik = sabit(0.02);
    kt.davranislar.push(Davranis::Alev { ozellik: Ozellik::Opaklik, genlik: 0.11, hiz: 0.7, i: 2.0 });
    (k, l.0)
}

fn kamara(a: &Value) -> (Kamera, Vec<Katman>) {
    let mut k = kamera(dizi(a, "nokta"), 80.0, 1.025);
    k.davranislar.push(dalga(Ozellik::Donme, 0.35, 0.52, 0.0));
    let mut l = Liste::default();
    let lo = &a["lombar"];
    l.ekle("lombardaki deniz", Icerik::Betik { ad: "lombar".into(), ayar: json!({"cx": say(lo, 0), "cy": say(lo, 1), "r": say(lo, 2)}) });
    l.ekle("kamara", resim(s(a, "on")));
    alevler(&mut l, a, s(a, "on"), 0.8, 1.0);
    (k, l.0)
}

fn karagoz(a: &Value, ayar: &Value) -> (Kamera, Vec<Katman>) {
    let k = kamera(dizi(a, "nokta"), 80.0, 1.0);
    let mut l = Liste::default();
    l.ekle("sahne", resim(s(a, "img")));
    let p = &a["perde"];
    let sonme = ayar.get("sonme").and_then(Value::as_f64);
    let mut ay = json!({"perde": [f(p, "x"), f(p, "y"), f(p, "w"), f(p, "h")], "k": a["kukla"]["k"], "h": a["kukla"]["h"]});
    if let Some(s) = sonme {
        ay["sonme"] = json!(s);
    }
    l.ekle("Karagöz ve Hacivat", Icerik::Betik { ad: "karagoz".into(), ayar: ay });
    if let Some(s) = sonme {
        let kt = l.ekle("mum söner", Icerik::Duz { renk: "#050302".into(), w: 0.0, h: 0.0 });
        kt.ekran = true;
        kt.opaklik = Anim::Anahtarlar(vec![anahtar(s, 0.0, Yumusatma::Yumusak), anahtar(s + 6.0, 0.55, Yumusatma::Dogrusal)]);
    }
    (k, l.0)
}

/// p = t / süre ile doğrusal değişen değer (geçiş boyunca da sürer).
fn p_ile(sure: f64, bas: f64, fark: f64) -> Anim {
    dogrusal(&[(0.0, bas), (sure + GECIS, bas + fark * (sure + GECIS) / sure)])
}

fn paris(sure: f64) -> (Kamera, Vec<Katman>) {
    let k = Kamera { odak: Some([1330.0, 520.0]), yakinlik: p_ile(sure, 1.015, 0.05), ..Kamera::default() };
    let mut l = Liste::default();
    l.ekle("Paris garı", resim("p_arka.jpg"));
    for i in 0..3 {
        let kt = l.ekle(&format!("fener {}", i + 1), resim(&format!("p_fener{i}.png")));
        kt.karisim = Karisim::Ekran;
        kt.opaklik = sabit(0.04);
        kt.davranislar.push(Davranis::Alev { ozellik: Ozellik::Opaklik, genlik: 0.22, hiz: 0.8, i: i as f64 });
    }
    let kt = l.ekle("lamba", resim("p_lamba.png"));
    kt.karisim = Karisim::Ekran;
    kt.opaklik = sabit(0.02);
    kt.davranislar.push(Davranis::Alev { ozellik: Ozellik::Opaklik, genlik: 0.13, hiz: 1.0, i: 7.0 });
    buhar(&mut l, "alt buhar", 9.0, "p-alt", "sicak", [1225.0, 820.0, -13.0, -48.0, 0.24, 0.7, 9.0, 7.0, 0.22], Karisim::Ekran, 1.0);
    buhar(&mut l, "baca dumanı", 5.0, "p-baca", "sicak", [1735.0, 90.0, -62.0, -17.0, 0.16, 0.7, 7.0, 7.0, 0.34], Karisim::Ekran, 1.0);
    let kt = l.ekle("öndekiler", resim("p_on.png"));
    kt.ekran = true;
    kt.merkez = [1330.0, 520.0];
    kt.olcek_x = p_ile(sure, 1.015, 0.092);
    kt.olcek_y = p_ile(sure, 1.015, 0.092);
    buhar(&mut l, "ön buhar", 3.0, "p-on", "sicak", [1180.0, 940.0, -52.0, -9.0, 0.6, 1.35, 13.0, 3.0, 0.06], Karisim::Ekran, 1.0);
    if let Some(kt) = l.0.last_mut() {
        kt.ekran = true;
    }
    (k, l.0)
}

fn karpat(sure: f64) -> (Kamera, Vec<Katman>) {
    let k = Kamera { odak: Some([880.0, 560.0]), yakinlik: p_ile(sure, 1.06, 0.06), x: p_ile(sure, 0.0, -16.0), ..Kamera::default() };
    let mut l = Liste::default();
    l.ekle("Karpatlar", resim("k_arka.jpg"));
    for faz in [0.0, 0.5] {
        let kt = l.ekle("akan su", resim("k_su.png"));
        kt.opaklik = sabit(0.85);
        kt.davranislar.push(Davranis::Akis { dx: 12.0, dy: 34.0, donem: 1.5, faz });
    }
    buhar(&mut l, "sis 1", 20.0, "k-sis1", "soguk", [1560.0, 470.0, -15.0, 0.0, 0.75, 1.15, 26.0, 4.0, 0.13], Karisim::Normal, 1.0);
    buhar(&mut l, "sis 2", 31.0, "k-sis2", "soguk", [1050.0, 330.0, 11.0, 1.0, 0.55, 0.9, 30.0, 3.0, 0.09], Karisim::Normal, 1.0);
    buhar(&mut l, "ay bulutu", 40.0, "k-ay", "soguk", [1600.0, 150.0, -7.0, 1.0, 0.3, 0.55, 34.0, 4.0, 0.2], Karisim::Normal, 0.5);
    l.ekle("tren yansıması", resim("k_yansi.png")).x = p_ile(sure, 0.0, 82.0);
    let tren = katman("tren_ic", "tren", resim("k_tren.png"));
    let mut baca = Liste::default();
    buhar(&mut baca, "tren dumanı", 4.0, "k-baca", "soguk", [975.0, 436.0, -26.0, -9.0, 0.05, 0.2, 5.0, 6.0, 0.24], Karisim::Normal, 1.0);
    let mut duman = baca.0.remove(0);
    duman.id = "duman".into();
    let kt = l.ekle("tren", Icerik::Grup { katmanlar: vec![tren, duman] });
    kt.x = p_ile(sure, 0.0, 82.0);
    kt.y = p_ile(sure, 0.0, -1.5);
    l.ekle("yağmur", Icerik::Yagmur { guc: 1.0 }).ekran = true;
    (k, l.0)
}

fn istanbul(sure: f64) -> (Kamera, Vec<Katman>) {
    let k = Kamera { odak: Some([960.0, 560.0]), yakinlik: sabit(1.055), x: p_ile(sure, 22.0, -44.0), ..Kamera::default() };
    let mut l = Liste::default();
    l.ekle("İstanbul ve su", Icerik::Su { kaynak: "i_arka.jpg".into(), x0: 0.0, x1: W as f32, y0: 582.0, y1: H as f32, genlik: 3.4, tam: true });
    buhar(&mut l, "sis 1", 30.0, "i-sis1", "sis", [560.0, 578.0, 13.0, 0.0, 1.0, 1.35, 30.0, 4.0, 0.34], Karisim::Normal, 0.3);
    buhar(&mut l, "sis 2", 22.0, "i-sis2", "sis", [1580.0, 584.0, -11.0, 0.0, 0.9, 1.2, 26.0, 4.0, 0.26], Karisim::Normal, 0.26);
    let kt = l.ekle("uzak kayık", resim("i_kayik2.png"));
    kt.x = p_ile(sure, 0.0, 26.0);
    kt.davranislar.push(dalga(Ozellik::Y, 0.9, 1.3, 2.0));
    let kt = l.ekle("yakın kayık", resim("i_kayik1.png"));
    kt.x = p_ile(sure, 0.0, -52.0);
    kt.davranislar.push(dalga(Ozellik::Y, 1.5, 1.1, 0.0));
    for (x, y, boy, hiz, faz) in [(1500.0, 170.0, 0.46, 42.0, 0.0), (1660.0, 300.0, 0.27, 27.0, 1.4), (1120.0, 270.0, 0.2, 17.0, 2.5)] {
        l.ekle("martı", Icerik::Kus { kaynak: "marti".into(), x, y, boy, hiz, faz, suzulur: true, tek_gecis: true }).opaklik = sabit(0.78);
    }
    (k, l.0)
}

/// `studyo`: Studyo klasörü. `hedef`: yazılacak proje klasörü.
pub fn aktar(studyo: &Path, hedef: &Path) -> Result<PathBuf> {
    let veri_yolu = studyo.join("motor25").join("veri.json");
    let veri: Value = serde_json::from_str(&std::fs::read_to_string(&veri_yolu).with_context(|| format!("okunamadı: {}", veri_yolu.display()))?)?;
    let sureler: Vec<f64> = dizi(&veri, "SURE_BOLUM").iter().filter_map(Value::as_f64).collect();
    let bosluk = f(&veri, "BOSLUK");
    let mut baslar = Vec::with_capacity(sureler.len());
    let mut toplam = 0.0;
    for (i, s) in sureler.iter().enumerate() {
        let bas = if i == 0 { 0.0 } else { baslar[i - 1] + sureler[i - 1] + bosluk };
        baslar.push(bas);
        toplam = bas + s;
    }

    struct Dilim {
        bolum: usize,
        bas: f64,
        ad: String,
        ses: String,
        ayar: Value,
    }
    let mut dilimler = Vec::new();
    for (b, bolum) in dizi(&veri, "CIZELGE").iter().enumerate() {
        for d in bolum.as_array().into_iter().flatten() {
            let al = |i: usize| d.get(i).and_then(Value::as_str).unwrap_or("").to_string();
            dilimler.push(Dilim { bolum: b, bas: baslar[b] + say(d, 0), ad: al(1), ses: al(2), ayar: d.get(3).cloned().unwrap_or(Value::Null) });
        }
    }

    let mut p = Proje::bos("Orient Express 1883", 1920, 1080, 30.0);
    p.kategori = "Uykunun Sesi".into();
    p.etiketler = vec!["uyku".into(), "uzun".into(), "yatay".into()];
    p.arka = "#030308".into();
    let goreli = goreli_yol(hedef, studyo);
    p.klasorler = ["public/uyku/s25", "public/uyku/ses", "public/uyku/ses/ortam"].iter().map(|a| format!("{goreli}/{a}")).collect();

    let mut kayma = 0.0;
    let mut sahne_baslari = Vec::new();
    for (i, d) in dilimler.iter().enumerate() {
        let son = dilimler.get(i + 1).map_or(toplam, |n| n.bas);
        let sure = son - d.bas;
        kayma = match i.checked_sub(1).map(|j| &dilimler[j]) {
            Some(o) if o.ad == d.ad => kayma + (d.bas - o.bas),
            _ => 0.0,
        };
        let a = &veri["SAHNELER"][&d.ad];
        let bitis = kayma + sure + GECIS;
        let (kam, katmanlar) = match s(a, "ozel") {
            "paris" => paris(sure),
            "karpat" => karpat(sure),
            "istanbul" => istanbul(sure),
            "kompartiman" => kompartiman(&d.ayar, kayma),
            "harita" => harita(&veri, &d.ayar, sure, bitis),
            "kamara" => kamara(a),
            "karagoz" => karagoz(a, &d.ayar),
            _ => genel(a, &d.ayar, sure, bitis),
        };
        let parlaklik = if s(a, "ozel") == "istanbul" { p_ile(sure, 0.82, 0.26) } else { sabit(1.0) };
        sahne_baslari.push(d.bas);
        p.sahneler.push(Sahne {
            id: format!("s{:02}", i + 1),
            ad: format!("{}. bölüm, {}", d.bolum + 1, d.ad),
            bas: d.bas,
            sure,
            gecis: if i == 0 { 0.0 } else { GECIS },
            kayma,
            kamera: Some(kam),
            parlaklik,
            katmanlar,
        });
    }

    // Ses: bölüm anlatımları ve aynı ortam süren komşu sahneler tek parça.
    let anlatim = SesIzi {
        ad: "anlatım".into(),
        seviye: 1.0,
        sessiz: false,
        klipler: sureler.iter().enumerate().map(|(i, &sure)| SesKlip { kaynak: format!("orient_bolum_{:02}.mp3", i + 1), bas: baslar[i], sure, ofset: 0.0, seviye: 1.0, giris: 0.0, cikis: 0.0, dongu: false }).collect(),
    };
    let mut bloklar: Vec<(f64, f64, &str)> = Vec::new();
    for (i, d) in dilimler.iter().enumerate() {
        let son = dilimler.get(i + 1).map_or(toplam, |n| n.bas);
        match bloklar.last_mut() {
            Some(b) if b.2 == d.ses => b.1 = son,
            _ => bloklar.push((d.bas, son, &d.ses)),
        }
    }
    let ortam = SesIzi {
        ad: "ortam".into(),
        seviye: 1.0,
        sessiz: false,
        klipler: bloklar.iter().map(|&(bas, son, ses)| SesKlip { kaynak: format!("{ses}.wav"), bas, sure: (son - bas + 3.0).min(toplam - bas), ofset: 0.0, seviye: 1.0, giris: 3.0, cikis: 3.0, dongu: true }).collect(),
    };
    p.ses = vec![anlatim, ortam];

    // Açılıştaki ve sondaki karartma, sona doğru hafif kısılma.
    let y = Yumusatma::Yumusak;
    let d = Yumusatma::Dogrusal;
    p.perde = Anim::Anahtarlar(vec![anahtar(0.0, 1.0, y), anahtar(4.0, 0.0, d), anahtar(toplam * 0.35, 0.0, y), anahtar(toplam * 0.9, 0.14, d), anahtar(toplam - 12.0, 0.14, y), anahtar(toplam - 0.5, 1.0, d)]);

    std::fs::create_dir_all(hedef)?;
    let yol = hedef.join(format!("Orient Express 1883{}", raven_model::UZANTI));
    p.yaz(&yol)?;
    Ok(yol)
}

/// `buradan` klasöründen `oraya` giden göreli yol (ayraç /).
fn goreli_yol(buradan: &Path, oraya: &Path) -> String {
    let a: Vec<_> = std::path::absolute(buradan).unwrap_or_default().components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    let b: Vec<_> = std::path::absolute(oraya).unwrap_or_default().components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    let ortak = a.iter().zip(&b).take_while(|(x, y)| x.eq_ignore_ascii_case(y)).count();
    if ortak == 0 {
        return b.join("/");
    }
    let mut v = vec!["..".to_string(); a.len() - ortak];
    v.extend_from_slice(&b[ortak..]);
    v.join("/")
}
