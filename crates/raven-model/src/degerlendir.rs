//! Projenin bir anını çizim listesine çevirir. Ekran, kare alma, denetim ve render aynı yoldan geçer:
//! ekranda ne görünüyorsa MP4'te o çıkar.

use crate::*;
use raven_sahne::{Boya, Cizim, Girdi, Mat, YolKomut, rastgele, renk, ss, titre};
use std::f64::consts::PI;

/// Rust sahnelerini çalıştıran taraf (gömülü sahneler ve derlenen betikler).
pub trait BetikCalistir {
    fn calistir(&mut self, ad: &str, g: &Girdi) -> Vec<Cizim>;
}

pub struct BetikYok;
impl BetikCalistir for BetikYok {
    fn calistir(&mut self, _: &str, _: &Girdi) -> Vec<Cizim> {
        vec![]
    }
}

/// Ekranda tıklayıp tutmak için katmanın kapladığı yer.
#[derive(Clone, Debug)]
pub struct Kutu {
    pub sahne: usize,
    pub katman: String,
    pub mat: Mat,
    pub boyut: [f32; 2],
}

#[derive(Default)]
pub struct Kare {
    pub cizimler: Vec<Cizim>,
    pub kutular: Vec<Kutu>,
}

/// `t` anında görünen sahneler: (sıra, sahnenin kendi saati, ağırlık).
pub fn etkin_sahneler(p: &Proje, t: f64) -> Vec<(usize, f64, f64)> {
    let mut v = Vec::new();
    for (i, s) in p.sahneler.iter().enumerate() {
        // Sonraki sahne yumuşak geçişle giriyorsa bu sahne geçiş boyunca altta kalır.
        let kuyruk = p.sahneler.get(i + 1).filter(|n| (n.bas - (s.bas + s.sure)).abs() < 0.05).map(|n| n.gecis).unwrap_or(0.0);
        if t >= s.bas - 1e-6 && t < s.bas + s.sure + kuyruk - 1e-6 {
            let yerel = t - s.bas;
            let agirlik = if i > 0 && s.gecis > 0.0 { ss(0.0, s.gecis, yerel) } else { 1.0 };
            v.push((i, yerel, agirlik));
        }
    }
    v
}

pub fn degerlendir(p: &Proje, t: f64, betik: &mut dyn BetikCalistir) -> Kare {
    let mut kare = Kare::default();
    let (w, h) = (p.genislik as f32, p.yukseklik as f32);
    let arka = renk(if p.arka.is_empty() { "#000000" } else { &p.arka });
    let etkin = etkin_sahneler(p, t);
    let tek = etkin.len() == 1;
    for (i, yerel, agirlik) in etkin {
        if agirlik <= 0.001 {
            continue;
        }
        let s = &p.sahneler[i];
        let suren = yerel + s.kayma;
        let parlaklik = s.parlaklik.deger(suren) as f32;
        let mut icerik = Vec::new();
        let kamera = kamera_mat(p, s, suren);
        let mut h_ = Hal { p, s, sahne_no: i, yerel, suren, kamera, betik: &mut *betik, kutular: &mut kare.kutular };
        for k in &s.katmanlar {
            let taban = if k.ekran { Mat::BIRIM } else { h_.kamera };
            h_.katman(k, taban, &mut icerik);
        }
        if tek && agirlik >= 0.999 && (parlaklik - 1.0).abs() < 1e-4 {
            kare.cizimler.append(&mut icerik);
        } else {
            kare.cizimler.push(Cizim::Grup { icerik, opaklik: agirlik as f32, karisim: Karisim::Normal, parlaklik, bulanik: 0.0, taban: Some(arka), kirp: None });
        }
    }
    let perde = p.perde.deger(t).clamp(0.0, 1.0) as f32;
    if perde > 0.001 {
        kare.cizimler.push(Cizim::Dortgen { mat: Mat::BIRIM, boyut: [w, h], boya: Boya::Renk(arka), opaklik: perde, karisim: Karisim::Normal, maske: None });
    }
    kare
}

fn kadraj(t: f64, yol: &[[f64; 3]], adim: f64) -> [f64; 3] {
    let n = yol.len();
    let k = t / adim.max(0.001);
    let i = (k.floor() as i64).rem_euclid(n as i64) as usize;
    let u = ss(0.0, 1.0, k - k.floor());
    let (a, b) = (yol[i], yol[(i + 1) % n]);
    [0, 1, 2].map(|j| a[j] + (b[j] - a[j]) * u)
}

#[derive(Clone, Copy)]
struct Degerler {
    x: f64,
    y: f64,
    sx: f64,
    sy: f64,
    donme: f64,
    opaklik: f64,
}

fn uygula(v: &mut Degerler, d: &Davranis, t: f64, genislik: f64) {
    let ekle = |v: &mut Degerler, o: Ozellik, m: f64| match o {
        Ozellik::X => v.x += m,
        Ozellik::Y => v.y += m,
        Ozellik::Olcek => {
            v.sx += m;
            v.sy += m;
        }
        Ozellik::OlcekX => v.sx += m,
        Ozellik::OlcekY => v.sy += m,
        Ozellik::Donme => v.donme += m,
        Ozellik::Opaklik => v.opaklik += m,
    };
    match *d {
        Davranis::Dalga { ozellik, genlik, hiz, faz, pencere } => {
            let zarf = pencere.map_or(1.0, |p| ss(p[0], p[1], t) * (1.0 - ss(p[2], p[3], t)));
            ekle(v, ozellik, zarf * genlik * (hiz * t + faz).sin());
        }
        Davranis::Surukle { ozellik, hiz, en_cok } => ekle(v, ozellik, hiz * if en_cok > 0.0 { t.min(en_cok) } else { t }),
        Davranis::Alev { ozellik, genlik, hiz, i } => ekle(v, ozellik, genlik * titre(t * hiz, i)),
        Davranis::Akis { dx, dy, donem, faz } => {
            let a = (t / donem.max(0.001) + faz).rem_euclid(1.0);
            v.x += (a - 0.5) * dx;
            v.y += (a - 0.5) * dy;
            v.opaklik *= 1.0 - (2.0 * a - 1.0).abs();
        }
        Davranis::Tren { sol, sag, hiz, bekle, yon } => {
            let a = if yon > 0.0 { sag } else { genislik - sol };
            let boyu = genislik - sol + sag + bekle * hiz;
            v.x += yon * ((t * hiz + a).rem_euclid(boyu.max(1.0)) - a);
        }
        // Hazır geçişler sahne saatiyle ayrıca hesaplanır.
        Davranis::Gir { .. } | Davranis::Cik { .. } | Davranis::Hareket { .. } => {}
    }
}

/// Hazır giriş, çıkış ve hareket. `t`: sahne başından saniye, `sure`: sahne süresi, `o`: 1080p'ye göre ölçek.
fn hazir(v: &mut Degerler, d: &Davranis, t: f64, sure: f64, o: f64) {
    let buyut = |v: &mut Degerler, k: f64| {
        v.sx *= k;
        v.sy *= k;
    };
    match d {
        Davranis::Gir { ad, t: bas, sure: s } => {
            let s = if *s > 0.0 { *s } else { 0.45 };
            let u = ((t - bas) / s).clamp(0.0, 1.0);
            // Hızlı başlayıp yumuşak duran eğri.
            let e = 1.0 - (1.0 - u).powi(3);
            match ad.as_str() {
                "yuksel" => v.y += (1.0 - e) * 70.0 * o,
                "in" => v.y -= (1.0 - e) * 70.0 * o,
                "soldan" => v.x -= (1.0 - e) * 160.0 * o,
                "sagdan" => v.x += (1.0 - e) * 160.0 * o,
                "buyu" => buyut(v, 0.85 + 0.15 * e),
                "patla" => buyut(v, if u < 0.7 { 0.55 + 0.55 * (u / 0.7) } else { 1.1 - 0.1 * ((u - 0.7) / 0.3) }),
                _ => {}
            }
            v.opaklik *= (u * if ad == "patla" { 3.0 } else { 1.4 }).min(1.0);
        }
        Davranis::Cik { ad, t: bas, sure: s } => {
            let s = if *s > 0.0 { *s } else { 0.35 };
            let bas = if *bas > 0.0 { *bas } else { sure - s };
            let u = ((t - bas) / s).clamp(0.0, 1.0);
            let e = u * u;
            match ad.as_str() {
                "asagi" => v.y += e * 70.0 * o,
                "yukari" => v.y -= e * 70.0 * o,
                "sola" => v.x -= e * 160.0 * o,
                "saga" => v.x += e * 160.0 * o,
                "kucul" => buyut(v, 1.0 - 0.3 * e),
                _ => {}
            }
            v.opaklik *= 1.0 - u;
        }
        Davranis::Hareket { ad, guc } => {
            let u = (t / sure.max(0.001)).clamp(0.0, 1.0);
            let g = *guc;
            match ad.as_str() {
                "yaklas" => buyut(v, 1.0 + 0.10 * g * u),
                "uzaklas" => buyut(v, 1.0 + 0.10 * g * (1.0 - u)),
                "sola" => v.x += (0.5 - u) * 90.0 * g * o,
                "saga" => v.x += (u - 0.5) * 90.0 * g * o,
                "yukari" => v.y += (0.5 - u) * 90.0 * g * o,
                "asagi" => v.y += (u - 0.5) * 90.0 * g * o,
                "nefes" => buyut(v, 1.0 + 0.016 * g * (t * 2.0).sin()),
                "suzul" => v.y += 11.0 * g * o * (t * 1.4).sin(),
                "salla" => v.donme += 2.2 * g * (t * 2.2).sin(),
                "titre" => v.x += 4.0 * g * o * (t * 31.0).sin(),
                _ => {}
            }
        }
        _ => {}
    }
}

/// Katmanın o andaki değerleri (konum, ölçek, dönme, opaklık). Bağlıysa x,y hedefin o anki konumuna
/// dx,dy eklenerek bulunur; hedefin kendi hareketi de hesaba girer. Zincirde en çok 8 adım izlenir (döngüye karşı).
fn anlik(s: &Sahne, k: &Katman, yerel: f64, gw: f32, gh: f32, derin: u8) -> Degerler {
    let t = yerel + s.kayma;
    let mut v = Degerler { x: k.x.deger(t), y: k.y.deger(t), sx: k.olcek_x.deger(t), sy: k.olcek_y.deger(t), donme: k.donme.deger(t), opaklik: k.opaklik.deger(t) };
    if let Some(b) = &k.bagli
        && derin < 8
        && let Some(h) = s.katmanlar.iter().find(|h| h.id == b.hedef)
    {
        let hv = anlik(s, h, yerel, gw, gh, derin + 1);
        v.x = hv.x + b.dx;
        v.y = hv.y + b.dy;
    }
    for d in &k.davranislar {
        uygula(&mut v, d, t, gw as f64);
        hazir(&mut v, d, yerel, s.sure, gw.min(gh) as f64 / 1080.0);
    }
    v
}

fn kamera_mat(p: &Proje, s: &Sahne, t: f64) -> Mat {
    let Some(k) = &s.kamera else { return Mat::BIRIM };
    let (w, h) = (p.genislik as f64, p.yukseklik as f64);
    let [z, ox, oy] = if k.yol.is_empty() {
        let o = k.odak.unwrap_or([w / 2.0, h / 2.0]);
        [1.0, o[0], o[1]]
    } else {
        kadraj(t, &k.yol, k.adim)
    };
    let z = z * k.yakinlik.deger(t) * k.carpan;
    let mut v = Degerler { x: k.x.deger(t), y: k.y.deger(t), sx: z, sy: z, donme: 0.0, opaklik: 1.0 };
    for d in &k.davranislar {
        uygula(&mut v, d, t, w);
        hazir(&mut v, d, t - s.kayma, s.sure, w.min(h) / 1080.0);
    }
    Mat::merkezli(ox as f32, oy as f32, Mat::otele(v.x as f32, v.y as f32).carp(Mat::dondur(v.donme as f32)).carp(Mat::olcekle(v.sx as f32, v.sy as f32)))
}

struct Hal<'a> {
    p: &'a Proje,
    s: &'a Sahne,
    sahne_no: usize,
    yerel: f64,
    suren: f64,
    kamera: Mat,
    betik: &'a mut dyn BetikCalistir,
    kutular: &'a mut Vec<Kutu>,
}

impl Hal<'_> {
    fn katman(&mut self, k: &Katman, taban: Mat, cikti: &mut Vec<Cizim>) {
        if !k.gorunur {
            return;
        }
        let t = self.suren;
        let (gw, gh) = (self.p.genislik as f32, self.p.yukseklik as f32);
        let mut v = anlik(self.s, k, self.yerel, gw, gh, 0);
        let op = v.opaklik.clamp(0.0, 1.0) as f32;
        if op <= 0.001 {
            return;
        }
        let ic = Mat::dondur(v.donme as f32).carp(Mat::olcekle(v.sx as f32, v.sy as f32));
        let m = taban.carp(Mat::otele(v.x as f32, v.y as f32)).carp(Mat::merkezli(k.merkez[0], k.merkez[1], ic));
        let karisim = k.karisim;
        let maske = k.maske.clone();
        let boy = |w: f32, h: f32| [if w > 0.0 { w } else { gw }, if h > 0.0 { h } else { gh }];
        let mut kutu = |boyut: [f32; 2]| {
            if !k.kilitli {
                self.kutular.push(Kutu { sahne: self.sahne_no, katman: k.id.clone(), mat: m, boyut });
            }
        };
        match &k.icerik {
            Icerik::Resim { kaynak, w, h } => {
                kutu(boy(*w, *h));
                cikti.push(Cizim::Resim { kaynak: kaynak.clone(), mat: m, boyut: boy(*w, *h), opaklik: op, karisim, maske, ikinci: None });
            }
            Icerik::IkiPoz { a, b } => {
                kutu([gw, gh]);
                let w = ss(0.36, 0.64, 0.5 + 0.5 * (t * 1.9 + 0.5 * (t * 0.37).sin()).sin()) as f32;
                cikti.push(Cizim::Resim { kaynak: a.clone(), mat: m, boyut: [gw, gh], opaklik: op, karisim, maske, ikinci: Some((b.clone(), w)) });
            }
            Icerik::Dizi { kareler, fps, kip, w, h } => {
                kutu(boy(*w, *h));
                if !kareler.is_empty() {
                    let n = kareler.len();
                    let sira = (self.yerel.max(0.0) * f64::from(*fps)).floor() as usize;
                    let i = match kip.as_str() {
                        "bir" => sira.min(n - 1),
                        "gitgel" if n > 1 => {
                            let donem = 2 * (n - 1);
                            let r = sira % donem;
                            if r >= n { donem - r } else { r }
                        }
                        _ => sira % n,
                    };
                    cikti.push(Cizim::Resim { kaynak: kareler[i].clone(), mat: m, boyut: boy(*w, *h), opaklik: op, karisim, maske, ikinci: None });
                }
            }
            Icerik::Agiz { kapali, acik, zamanlar, fps, w, h } => {
                kutu(boy(*w, *h));
                // Kelime aralığında ağız fps hızında açılıp kapanır (açıkla başlar); aralık dışında kapalı.
                let ici = zamanlar.iter().find(|z| self.yerel >= z[0] && self.yerel < z[1]);
                let acik_mi = ici.is_some_and(|z| ((self.yerel - z[0]) * f64::from(*fps)).floor() as i64 % 2 == 0);
                let kaynak = if acik_mi { acik } else { kapali };
                cikti.push(Cizim::Resim { kaynak: kaynak.clone(), mat: m, boyut: boy(*w, *h), opaklik: op, karisim, maske, ikinci: None });
            }
            Icerik::Video { kaynak, ofset, w, h } => {
                kutu(boy(*w, *h));
                cikti.push(Cizim::Video { kaynak: kaynak.clone(), t: ofset + self.yerel, mat: m, boyut: boy(*w, *h), opaklik: op, karisim, maske });
            }
            Icerik::Duz { renk: r, w, h } => {
                kutu(boy(*w, *h));
                cikti.push(Cizim::Dortgen { mat: m, boyut: boy(*w, *h), boya: Boya::Renk(renk(r)), opaklik: op, karisim, maske });
            }
            Icerik::Sekil { yol, dolgu, cizgi, kalinlik, kirp, kesik } => {
                let komutlar = yol_coz(yol);
                let (alt, ust) = sinirlar(&komutlar);
                if !k.kilitli && ust[0] > alt[0] {
                    self.kutular.push(Kutu { sahne: self.sahne_no, katman: k.id.clone(), mat: m.carp(Mat::otele(alt[0], alt[1])), boyut: [ust[0] - alt[0], ust[1] - alt[1]] });
                }
                let kirp = kirp.deger(t).clamp(0.0, 1.0) as f32;
                if (kirp < 0.9999 || kesik.is_some()) && !cizgi.is_empty() {
                    // Baştan çizilen ya da kesikli çizgi: parçalara bölünür.
                    let mut parcalar = Vec::new();
                    for hat in duzlestir(&komutlar) {
                        let hat = kirp_hat(&hat, kirp);
                        let bolumler = match kesik {
                            Some([dolu, bos]) => kesikle(&hat, *dolu, *bos),
                            None => hat.windows(2).map(|w| [w[0][0], w[0][1], w[1][0], w[1][1]]).collect(),
                        };
                        parcalar.extend(bolumler.into_iter().map(|s| [s[0], s[1], s[2], s[3], *kalinlik, 1.0]));
                    }
                    if !parcalar.is_empty() {
                        cikti.push(Cizim::Cizgiler { mat: m, parcalar, renk: renk(cizgi), opaklik: op, karisim, tek_ortu: true });
                    }
                } else if kirp > 0.0 {
                    cikti.push(Cizim::Yol {
                        mat: m,
                        komutlar,
                        dolgu: (!dolgu.is_empty()).then(|| Boya::Renk(renk(dolgu))),
                        cizgi: (!cizgi.is_empty() && *kalinlik > 0.0).then(|| (Boya::Renk(renk(cizgi)), *kalinlik, true)),
                        opaklik: op,
                        karisim,
                    });
                }
            }
            Icerik::Yazi { metin, font, boyut, renk: r, hiza, golge, ek } => {
                // `*kelime*` yalnız vurgu rengi verilmişse işaret sayılır.
                let isaretli = ek.as_deref().is_some_and(|e| !e.vurgu.is_empty()) && metin.contains('*');
                let duz = if isaretli { metin.replace('*', "") } else { metin.clone() };
                // Yaklaşık kutu: harf başına boyutun 0.55'i.
                let satir = duz.lines().map(|s| s.chars().count()).max().unwrap_or(0) as f32;
                let (en, yuk) = (satir * boyut * 0.55, duz.lines().count() as f32 * boyut * 1.2);
                let sol = match hiza {
                    Hiza::Sol => 0.0,
                    Hiza::Orta => -en / 2.0,
                    Hiza::Sag => -en,
                };
                if !k.kilitli {
                    self.kutular.push(Kutu { sahne: self.sahne_no, katman: k.id.clone(), mat: m.carp(Mat::otele(sol, 0.0)), boyut: [en, yuk] });
                }
                if *golge {
                    let k = boyut * 0.05;
                    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (-0.7, -0.7), (0.7, -0.7), (-0.7, 0.7), (0.7, 1.6)] {
                        cikti.push(Cizim::Yazi { mat: m.carp(Mat::otele(dx * k, dy * k)), metin: metin.clone(), font: font.clone(), boyut: *boyut, boya: Boya::Renk([0.0, 0.0, 0.0, 1.0]), hiza: *hiza, opaklik: op * 0.85, karisim });
                    }
                }
                if let Some(e) = ek.as_deref().filter(|e| !e.cizgi.is_empty() && e.kalinlik > 0.0) {
                    let boya = renk(&e.cizgi);
                    let kaymalar: &[f32] = if e.dusus > 0.0 { &[1.0, 0.0] } else { &[0.0] };
                    for &g in kaymalar {
                        for i in 0..16 {
                            let a = i as f32 / 16.0 * std::f32::consts::TAU;
                            let d = Mat::otele(a.cos() * e.kalinlik, a.sin() * e.kalinlik + g * e.dusus);
                            cikti.push(Cizim::Yazi { mat: m.carp(d), metin: duz.clone(), font: font.clone(), boyut: *boyut, boya: Boya::Renk(boya), hiza: *hiza, opaklik: op, karisim });
                        }
                    }
                }
                cikti.push(Cizim::Yazi { mat: m, metin: duz.clone(), font: font.clone(), boyut: *boyut, boya: Boya::Renk(renk(r)), hiza: *hiza, opaklik: op, karisim });
                if let Some(e) = ek.as_deref().filter(|_| isaretli) {
                    // Aynı dizgi, işaret dışı harfler görünmez (\u{1} açıp kapatır): vurgulu kelime tam yerine biner.
                    let gizli: Vec<String> = metin.split('\n').map(|s| format!("\u{1}{}", s.replace('*', "\u{1}"))).collect();
                    cikti.push(Cizim::Yazi { mat: m, metin: gizli.join("\n"), font: font.clone(), boyut: *boyut, boya: Boya::Renk(renk(&e.vurgu)), hiza: *hiza, opaklik: op, karisim });
                }
            }
            Icerik::Panorama { kaynak, w, h, ufuk_ic, ufuk, olcek, hiz, x0, faz } => {
                let en = (w * olcek).max(1.0);
                let kay = ((t as f32 * hiz) + faz).rem_euclid(en);
                let fazla = if kaynak.ends_with(".jpg") { 2.0 } else { 0.0 };
                let mut sol = x0 - kay;
                while sol + en > -200.0 && sol > -200.0 {
                    sol -= en;
                }
                while sol < gw + 200.0 {
                    if sol + en > -200.0 {
                        let mm = m.carp(Mat::otele(sol, ufuk - ufuk_ic * olcek));
                        cikti.push(Cizim::Resim { kaynak: kaynak.clone(), mat: mm, boyut: [en + fazla, h * olcek], opaklik: op, karisim, maske: maske.clone(), ikinci: None });
                    }
                    sol += en;
                }
            }
            Icerik::Su { kaynak, x0, x1, y0, y1, genlik, tam } => {
                cikti.push(Cizim::Su { kaynak: kaynak.clone(), mat: m, alan: [*x0, *x1, *y0, *y1], genlik: *genlik, t: t as f32, tam: *tam });
            }
            Icerik::Yagmur { guc } => cikti.push(Cizim::Cizgiler { mat: m, parcalar: yagmur(t, *guc * op, gw, gh), renk: [186.0 / 255.0, 202.0 / 255.0, 224.0 / 255.0, 1.0], opaklik: 1.0, karisim, tek_ortu: false }),
            Icerik::Toz { x, y, w, h } => cikti.push(Cizim::Noktalar { mat: m, noktalar: toz(t, *x as f64, *y as f64, *w as f64, *h as f64, op), karisim }),
            Icerik::Buhar { kaynak, x, y, hx, hy, o0, o1, omur, n, guc, yassi, tohum, kayma } => {
                let tk = t + *kayma as f64;
                for i in 0..*n {
                    let ham = tk / *omur as f64 + i as f64 / *n as f64;
                    let tur = ham.floor();
                    let u = ham - tur;
                    let r = |a: &str| rastgele(&format!("{tohum}-{i}-{}-{a}", tur as i64));
                    let olcek = *o0 as f64 + (*o1 - *o0) as f64 * u.sqrt() * (0.8 + 0.4 * r("o"));
                    let px = *x as f64 + *hx as f64 * u * *omur as f64 + (r("x") - 0.5) * 60.0 * (0.3 + u);
                    let py = *y as f64 + *hy as f64 * u * *omur as f64 + (r("y") - 0.5) * 40.0 * (0.3 + u);
                    let don = (r("d") - 0.5) * 50.0 + (r("v") - 0.5) * 30.0 * u;
                    let yon = if r("f") > 0.5 { -olcek } else { olcek };
                    let ic = Mat::dondur((don as f32) * yassi * yassi).carp(Mat::olcekle(yon as f32, olcek as f32 * yassi));
                    let mm = m.carp(Mat::otele(px as f32 - 450.0, py as f32 - 260.0)).carp(Mat::merkezli(450.0, 308.5, ic));
                    let al = *guc as f64 * (PI * u).sin().max(0.0).powf(1.2);
                    if al > 0.001 {
                        cikti.push(Cizim::Resim { kaynak: kaynak.clone(), mat: mm, boyut: [900.0, 617.0], opaklik: al as f32 * op, karisim, maske: None, ikinci: None });
                    }
                }
            }
            Icerik::Kus { kaynak, x, y, boy, hiz, faz, suzulur, tek_gecis } => {
                let tf = t + *faz as f64;
                let kare = if *suzulur {
                    let u = tf.rem_euclid(3.6);
                    if u < 1.7 { (u * 7.0).floor() as i64 % 4 } else { 1 }
                } else {
                    (tf * 5.5).floor() as i64 % 4
                };
                let ham = *x as f64 - *hiz as f64 * t;
                let px = if *tek_gecis { ham } else { ham.rem_euclid(gw as f64 + 500.0) - 200.0 };
                let py = *y as f64 + 7.0 * (tf * 0.9).sin();
                cikti.push(Cizim::Resim { kaynak: format!("{kaynak}{}.png", kare.rem_euclid(4)), mat: m.carp(Mat::otele(px as f32, py as f32)), boyut: [130.0 * boy, 120.0 * boy], opaklik: op, karisim, maske: None, ikinci: None });
            }
            Icerik::Grup { katmanlar } => {
                let mut ic_liste = Vec::new();
                for alt in katmanlar {
                    let taban = if alt.ekran { Mat::BIRIM } else { m };
                    self.katman(alt, taban, &mut ic_liste);
                }
                if op >= 0.999 && karisim == Karisim::Normal {
                    cikti.append(&mut ic_liste);
                } else {
                    cikti.push(Cizim::Grup { icerik: ic_liste, opaklik: op, karisim, parlaklik: 1.0, bulanik: 0.0, taban: None, kirp: None });
                }
            }
            Icerik::Efekt { ad, deger, resim, w, h } => {
                kutu(boy(*w, *h));
                cikti.push(Cizim::Golge { ad: ad.clone(), mat: m, boyut: boy(*w, *h), deger: deger.clone(), t: t as f32, resim: (!resim.is_empty()).then(|| resim.clone()), opaklik: op, karisim });
            }
            Icerik::Betik { ad, ayar } => {
                let girdi = Girdi { t: self.yerel, suren: self.suren, sure: self.s.sure, genislik: gw, yukseklik: gh, ayar: ayar.clone() };
                let mut sonuc = self.betik.calistir(ad, &girdi);
                for c in &mut sonuc {
                    c.donustur(m);
                }
                if op >= 0.999 && karisim == Karisim::Normal {
                    cikti.append(&mut sonuc);
                } else {
                    cikti.push(Cizim::Grup { icerik: sonuc, opaklik: op, karisim, parlaklik: 1.0, bulanik: 0.0, taban: None, kirp: None });
                }
            }
        }
    }
}

fn yagmur(t: f64, guc: f32, gw: f32, gh: f32) -> Vec<[f32; 6]> {
    let mut v = Vec::with_capacity(805);
    for (n, boy, hiz, kalin, a) in [(520, 17, 620.0, 0.8f32, 0.1f32), (230, 34, 1050.0, 1.1, 0.13), (55, 80, 1750.0, 1.9, 0.12)] {
        for i in 0..n {
            let x = rastgele(&format!("y-{boy}-x{i}")) * (gw as f64 + 200.0) - 100.0;
            let y0 = rastgele(&format!("y-{boy}-y{i}")) * (gh as f64 + 200.0);
            let h = hiz * (0.85 + 0.3 * rastgele(&format!("y-{boy}-h{i}")));
            let y = (y0 + t * h) % (gh as f64 + 200.0) - 100.0;
            let (x, y) = (x as f32, y as f32);
            let b = boy as f32;
            v.push([x + y * 0.055, y, x + (y + b) * 0.055, y + b, kalin, (a * guc).min(1.0)]);
        }
    }
    v
}

fn toz(t: f64, ax: f64, ay: f64, aw: f64, ah: f64, guc: f32) -> Vec<[f32; 7]> {
    (0..90)
        .map(|i| {
            let r = |a: &str| rastgele(&format!("tz-{a}{i}"));
            let x = ax + r("x") * aw + 24.0 * (t * (0.09 + 0.1 * r("h")) + i as f64).sin();
            let y = ay + (r("y") * ah + t * (2.0 + 5.0 * r("d"))) % ah.max(1.0);
            let kenar = (PI * (y - ay) / ah).sin() * (PI * ((x - ax) / aw).clamp(0.0, 1.0)).sin();
            let al = kenar.max(0.0) * (0.14 + 0.2 * r("a")) * (0.6 + 0.4 * (t * 0.7 + i as f64 * 1.7).sin());
            [x as f32, y as f32, (0.8 + 1.3 * r("r")) as f32, 232.0 / 255.0, 214.0 / 255.0, 180.0 / 255.0, al.max(0.0) as f32 * guc]
        })
        .collect()
}

/// SVG yol verisinin küçük alt kümesi: M L H V Q C Z (büyük harf mutlak, küçük harf göreli).
pub fn yol_coz(s: &str) -> Vec<YolKomut> {
    let mut parcalar: Vec<(char, Vec<f32>)> = Vec::new();
    let mut sayi = String::new();
    let bosalt = |sayi: &mut String, parcalar: &mut Vec<(char, Vec<f32>)>| {
        if let (Ok(v), Some(son)) = (sayi.parse::<f32>(), parcalar.last_mut()) {
            son.1.push(v);
        }
        sayi.clear();
    };
    for c in s.chars() {
        if c.is_ascii_digit() || c == '.' && !sayi.contains('.') || (c == 'e' || c == 'E') && !sayi.is_empty() || (c == '-' || c == '+') && (sayi.is_empty() || sayi.ends_with(['e', 'E'])) {
            sayi.push(c);
            continue;
        }
        bosalt(&mut sayi, &mut parcalar);
        if c == '-' || c == '.' {
            sayi.push(c);
        } else if c.is_ascii_alphabetic() {
            parcalar.push((c, Vec::new()));
        }
    }
    bosalt(&mut sayi, &mut parcalar);

    let mut v = Vec::new();
    let (mut x, mut y, mut bx, mut by) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for (harf, a) in parcalar {
        let goreli = harf.is_ascii_lowercase();
        let (mut kx, mut ky) = if goreli { (x, y) } else { (0.0, 0.0) };
        match harf.to_ascii_uppercase() {
            'M' | 'L' => {
                for (j, p) in a.chunks_exact(2).enumerate() {
                    if goreli {
                        (kx, ky) = (x, y);
                    }
                    (x, y) = (kx + p[0], ky + p[1]);
                    if harf.eq_ignore_ascii_case(&'M') && j == 0 {
                        (bx, by) = (x, y);
                        v.push(YolKomut::M(x, y));
                    } else {
                        v.push(YolKomut::L(x, y));
                    }
                }
            }
            'H' => {
                for p in a {
                    x = if goreli { x + p } else { p };
                    v.push(YolKomut::L(x, y));
                }
            }
            'V' => {
                for p in a {
                    y = if goreli { y + p } else { p };
                    v.push(YolKomut::L(x, y));
                }
            }
            'Q' => {
                for p in a.chunks_exact(4) {
                    if goreli {
                        (kx, ky) = (x, y);
                    }
                    v.push(YolKomut::Q(kx + p[0], ky + p[1], kx + p[2], ky + p[3]));
                    (x, y) = (kx + p[2], ky + p[3]);
                }
            }
            'C' => {
                for p in a.chunks_exact(6) {
                    if goreli {
                        (kx, ky) = (x, y);
                    }
                    v.push(YolKomut::C(kx + p[0], ky + p[1], kx + p[2], ky + p[3], kx + p[4], ky + p[5]));
                    (x, y) = (kx + p[4], ky + p[5]);
                }
            }
            'Z' => {
                v.push(YolKomut::Z);
                (x, y) = (bx, by);
            }
            _ => {}
        }
    }
    v
}

fn sinirlar(k: &[YolKomut]) -> ([f32; 2], [f32; 2]) {
    let (mut alt, mut ust) = ([f32::MAX; 2], [f32::MIN; 2]);
    for hat in duzlestir(k) {
        for p in hat {
            alt = [alt[0].min(p[0]), alt[1].min(p[1])];
            ust = [ust[0].max(p[0]), ust[1].max(p[1])];
        }
    }
    if alt[0] > ust[0] { ([0.0; 2], [0.0; 2]) } else { (alt, ust) }
}

/// Eğrileri çoklu çizgiye çevirir (her alt yol ayrı liste).
pub fn duzlestir(k: &[YolKomut]) -> Vec<Vec<[f32; 2]>> {
    let mut hatlar: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut hat: Vec<[f32; 2]> = Vec::new();
    for c in k {
        let son = hat.last().copied().unwrap_or([0.0, 0.0]);
        match *c {
            YolKomut::M(x, y) => {
                if hat.len() > 1 {
                    hatlar.push(std::mem::take(&mut hat));
                }
                hat = vec![[x, y]];
            }
            YolKomut::L(x, y) => hat.push([x, y]),
            YolKomut::Q(cx, cy, x, y) => {
                for j in 1..=24 {
                    let s = j as f32 / 24.0;
                    let u = 1.0 - s;
                    hat.push([u * u * son[0] + 2.0 * u * s * cx + s * s * x, u * u * son[1] + 2.0 * u * s * cy + s * s * y]);
                }
            }
            YolKomut::C(ax, ay, bx, by, x, y) => {
                for j in 1..=32 {
                    let s = j as f32 / 32.0;
                    let u = 1.0 - s;
                    let f = |p0: f32, p1: f32, p2: f32, p3: f32| u * u * u * p0 + 3.0 * u * u * s * p1 + 3.0 * u * s * s * p2 + s * s * s * p3;
                    hat.push([f(son[0], ax, bx, x), f(son[1], ay, by, y)]);
                }
            }
            YolKomut::Z => {
                if let Some(&ilk) = hat.first() {
                    hat.push(ilk);
                }
            }
        }
    }
    if hat.len() > 1 {
        hatlar.push(hat);
    }
    hatlar
}

/// Çoklu çizginin baştan `oran` kadarı.
fn kirp_hat(h: &[[f32; 2]], oran: f32) -> Vec<[f32; 2]> {
    if oran >= 0.9999 {
        return h.to_vec();
    }
    let boy = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
    let mut kalan = h.windows(2).map(|w| boy(w[0], w[1])).sum::<f32>() * oran;
    let mut v = Vec::new();
    for w in h.windows(2) {
        if kalan <= 0.0 {
            break;
        }
        if v.is_empty() {
            v.push(w[0]);
        }
        let d = boy(w[0], w[1]);
        let u = if d > 0.0 { (kalan / d).min(1.0) } else { 1.0 };
        v.push([w[0][0] + (w[1][0] - w[0][0]) * u, w[0][1] + (w[1][1] - w[0][1]) * u]);
        kalan -= d;
    }
    v
}

fn kesikle(h: &[[f32; 2]], dolu: f32, bos: f32) -> Vec<[f32; 4]> {
    let mut v = Vec::new();
    let mut konum = 0.0f32;
    let donem = (dolu + bos).max(0.5);
    for w in h.windows(2) {
        let (x0, y0, x1, y1) = (w[0][0], w[0][1], w[1][0], w[1][1]);
        let d = (x1 - x0).hypot(y1 - y0);
        if d <= 0.0 {
            continue;
        }
        let mut s = 0.0f32;
        while s < d {
            let yer = (konum + s) % donem;
            let adim = (d - s).min(if yer < dolu { dolu - yer } else { donem - yer }).max(0.01);
            if yer < dolu {
                let (a, b) = (s / d, ((s + adim) / d).min(1.0));
                v.push([x0 + (x1 - x0) * a, y0 + (y1 - y0) * a, x0 + (x1 - x0) * b, y0 + (y1 - y0) * b]);
            }
            s += adim;
        }
        konum += d;
    }
    v
}

#[cfg(test)]
mod test {
    use super::*;

    use serde_json::json;

    fn ornek() -> Proje {
        let mut p = Proje::bos("deneme", 1920, 1080, 30.0);
        let sahne = |id: &str, bas: f64, gecis: f64| Sahne { id: id.into(), ad: id.into(), bas, sure: 10.0, gecis, kayma: 0.0, kamera: None, parlaklik: Anim::Sabit(1.0), katmanlar: vec![] };
        p.sahneler = vec![sahne("a", 0.0, 0.0), sahne("b", 10.0, 2.0)];
        p
    }

    #[test]
    fn geciste_iki_sahne() {
        let p = ornek();
        assert_eq!(etkin_sahneler(&p, 5.0).len(), 1);
        let g = etkin_sahneler(&p, 11.0);
        assert_eq!(g.len(), 2);
        assert!((g[1].2 - 0.5).abs() < 1e-6);
        assert_eq!(etkin_sahneler(&p, 12.5).len(), 1);
    }

    #[test]
    fn bagli_katman_hedefin_hareketini_izler() {
        let mut p = ornek();
        let s = &mut p.sahneler[0];
        s.katmanlar = vec![
            serde_json::from_value(json!({"id": "govde", "ad": "govde", "x": 100, "y": 200, "davranislar": [{"tur": "hareket", "ad": "sola", "guc": 1.0}], "icerik": {"tur": "duz", "renk": "#ffffff"}})).unwrap(),
            serde_json::from_value(json!({"id": "el", "ad": "el", "x": 0, "y": 0, "bagli": {"hedef": "govde", "dx": 10, "dy": -5}, "icerik": {"tur": "duz", "renk": "#ff0000"}})).unwrap(),
        ];
        // Govde 1 sn'de sola hareketle 36 px kaymış olur (u = 0.1): el de aynı yere +10, -5 ile gelir.
        let v = anlik(&p.sahneler[0], &p.sahneler[0].katmanlar[1], 1.0, 1920.0, 1080.0, 0);
        assert!((v.x - 146.0).abs() < 1e-9, "x {}", v.x);
        assert!((v.y - 195.0).abs() < 1e-9, "y {}", v.y);
    }

    #[test]
    fn agiz_kelime_aralığında_acilir() {
        let mut p = ornek();
        p.sahneler[0].katmanlar = vec![serde_json::from_value(json!({"id": "agiz", "ad": "agiz", "icerik": {"tur": "agiz", "kapali": "k.png", "acik": "a.png", "zamanlar": [[1.0, 1.5]], "fps": 10}})).unwrap()];
        let kaynak_at = |t: f64| {
            let k = degerlendir(&p, t, &mut BetikYok);
            k.cizimler
                .iter()
                .find_map(|c| match c {
                    Cizim::Resim { kaynak, .. } => Some(kaynak.clone()),
                    _ => None,
                })
                .unwrap()
        };
        assert_eq!(kaynak_at(0.5), "k.png");
        assert_eq!(kaynak_at(1.05), "a.png");
        assert_eq!(kaynak_at(1.15), "k.png");
        assert_eq!(kaynak_at(1.25), "a.png");
        assert_eq!(kaynak_at(1.6), "k.png");
    }

    #[test]
    fn yol_okunur() {
        let k = yol_coz("M10 20l30,0 Q 5-5 1.5.5 Z");
        assert_eq!(k[0], YolKomut::M(10.0, 20.0));
        assert_eq!(k[1], YolKomut::L(40.0, 20.0));
        assert_eq!(k[2], YolKomut::Q(5.0, -5.0, 1.5, 0.5));
        assert_eq!(k[3], YolKomut::Z);
    }
}
