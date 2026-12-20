//! Çizim sayfası kesme: bağlı bileşen analiziyle figürleri bulur (ızgara varsaymaz),
//! her birini ayrı dosyaya yazar, aynı sayfadakileri aynı ölçekte tutar ve
//! `raven_yardimci::poz::oku` ile kesik kenar denetimini yapar.

use raven_dil::{t, tf};
use crate::anahtarla::{self, Duzlem, Parcalar};
use crate::resim;
use anyhow::{Context, Result, bail};
use image::RgbaImage;
use raven_yardimci::poz::{self, Kesik};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct KesAyar {
    /// Dosya adı öneki (`s_lukaku_` gibi).
    pub onek: String,
    /// Ad şablonu: `{onek}`, `{no}`, `{sayfa}` yer tutucuları.
    pub sablon: String,
    /// En büyük figürün çıktı yüksekliği (piksel); tüm figürler aynı oranla ölçeklenir.
    pub boy: u32,
    /// Bileşenleri birleştirme boşluğu; `None` ise sayfa kısa kenarının %1'i.
    pub bosluk: Option<u32>,
}

impl Default for KesAyar {
    fn default() -> Self {
        Self { onek: String::new(), sablon: "{onek}{no}".into(), boy: 900, bosluk: None }
    }
}

impl KesAyar {
    pub fn bosluk(&self, w: u32, h: u32) -> u32 {
        self.bosluk.unwrap_or_else(|| (w.min(h) / 100).max(4))
    }
}

#[derive(Clone, Debug)]
pub struct Figur {
    pub uyeler: Vec<u32>,
    /// Sayfa pikseli [x0, y0, x1, y1] (hariç).
    pub kutu: [u32; 4],
    pub cx: f32,
    pub cy: f32,
    pub alan: u32,
}

#[derive(Clone, Debug)]
pub struct KesilenResim {
    pub resim: RgbaImage,
    /// Sayfadaki sıkı kutu [x0, y0, x1, y1] (hariç).
    pub kaynak_kutu: [u32; 4],
}

#[derive(Clone, Debug, Serialize)]
pub struct KesilenFigur {
    pub dosya: PathBuf,
    pub kaynak: PathBuf,
    pub kutu: [u32; 4],
    pub boyut: [u32; 2],
    pub kesik: bool,
    pub kesikler: Vec<Kesik>,
    pub uyarilar: Vec<String>,
    pub oran: Option<f32>,
}

fn kutu_yakin(a: &Figur, b: &Figur, bosluk: u32) -> bool {
    let bx = (a.kutu[0] as i64 - b.kutu[2] as i64).max(b.kutu[0] as i64 - a.kutu[2] as i64);
    let by = (a.kutu[1] as i64 - b.kutu[3] as i64).max(b.kutu[1] as i64 - a.kutu[3] as i64);
    bx <= bosluk as i64 && by <= bosluk as i64
}

fn birlestir(a: &mut Figur, b: Figur) {
    a.uyeler.extend(b.uyeler);
    a.alan += b.alan;
    for i in 0..4 {
        if i < 2 {
            a.kutu[i] = a.kutu[i].min(b.kutu[i]);
        } else {
            a.kutu[i] = a.kutu[i].max(b.kutu[i]);
        }
    }
    a.cx = (a.kutu[0] as f32 + a.kutu[2] as f32) / 2.0;
    a.cy = (a.kutu[1] as f32 + a.kutu[3] as f32) / 2.0;
}

/// Bileşenleri yakın kutu boşluğuna göre figürlere birleştirir; okuma sırasına (satır, sonra
/// soldan sağa) dizer.
pub fn figurleri_bul(_d: &Duzlem, pj: &Parcalar, bosluk: u32) -> Vec<Figur> {
    let mut gruplar: Vec<Figur> = pj
        .parcalar
        .iter()
        .map(|p| Figur {
            uyeler: vec![p.etiket],
            kutu: p.kutu,
            cx: (p.kutu[0] as f32 + p.kutu[2] as f32) / 2.0,
            cy: (p.kutu[1] as f32 + p.kutu[3] as f32) / 2.0,
            alan: p.alan,
        })
        .collect();
    loop {
        let mut degisti = false;
        'dis: for i in 0..gruplar.len() {
            for j in (i + 1)..gruplar.len() {
                if kutu_yakin(&gruplar[i], &gruplar[j], bosluk) {
                    let b = gruplar.remove(j);
                    birlestir(&mut gruplar[i], b);
                    degisti = true;
                    break 'dis;
                }
            }
        }
        if !degisti {
            break;
        }
    }
    // Satırlara ayır: dikey merkezleri boy ortancasının yarısından yakın olanlar aynı satır.
    let mut yukseklikler: Vec<u32> = gruplar.iter().map(|g| g.kutu[3] - g.kutu[1]).collect();
    yukseklikler.sort_unstable();
    let ortanca = yukseklikler.get(yukseklikler.len() / 2).copied().unwrap_or(1).max(1);
    let tol = ortanca as f32 * 0.5;
    gruplar.sort_by(|a, b| a.cy.total_cmp(&b.cy).then(a.cx.total_cmp(&b.cx)));
    let mut satirlar: Vec<(f32, Vec<Figur>)> = Vec::new();
    for g in gruplar {
        if let Some((merkez, satir)) = satirlar.last_mut() {
            if (g.cy - *merkez).abs() <= tol {
                let n = satir.len() as f32;
                *merkez = (*merkez * n + g.cy) / (n + 1.0);
                satir.push(g);
                continue;
            }
        }
        satirlar.push((g.cy, vec![g]));
    }
    let mut sonuc = Vec::new();
    for (_, mut satir) in satirlar {
        satir.sort_by(|a, b| a.cx.total_cmp(&b.cx));
        sonuc.extend(satir);
    }
    sonuc
}

/// Sayfadaki figürleri bulur, anahtarlar, sıkı kırpar ve hepsini aynı ölçekle boyutlandırır.
/// `boy`: en büyük figürün yüksekliği.
pub fn resim_kes(img: &RgbaImage, ayar: &KesAyar) -> Result<Vec<KesilenResim>> {
    if img.width() == 0 || img.height() == 0 {
        bail!(t!("empty page", "boş sayfa"));
    }
    let d = Duzlem::yeni(img);
    let pj = anahtarla::parcalari_bul(&d);
    let gruplar = figurleri_bul(&d, &pj, ayar.bosluk(img.width(), img.height()));
    if gruplar.is_empty() {
        bail!(t!("no figure found on the page (no magenta background or foreground)", "sayfada figür bulunamadı (magenta zemin ve ön plan yok)"));
    }
    let mut ham: Vec<([u32; 4], RgbaImage)> = Vec::new();
    for g in &gruplar {
        let maske = anahtarla::maske_yap(&d, &pj, &g.uyeler);
        let tam = anahtarla::anahtarla_d(&d, &maske);
        let Some(kutu) = resim::kutu_alpha(&tam, 30) else { continue };
        let kirpik = resim::kirp(&tam, kutu);
        ham.push((kutu, kirpik));
    }
    if ham.is_empty() {
        bail!(t!("no visible pixels left in the figures", "figürlerin görünür pikseli kalmadı"));
    }
    let en_buyuk_boy = ham.iter().map(|(_, r)| r.height()).max().unwrap_or(1).max(1);
    let olcek = ayar.boy.max(1) as f64 / en_buyuk_boy as f64;
    Ok(ham
        .into_iter()
        .map(|(kutu, r)| {
            let nw = ((r.width() as f64 * olcek).round() as u32).max(1);
            let nh = ((r.height() as f64 * olcek).round() as u32).max(1);
            let mut yeni = resim::boyutlandir(&r, nw, nh);
            anahtarla::magenta_sizdir(&mut yeni);
            KesilenResim { resim: yeni, kaynak_kutu: kutu }
        })
        .collect())
}

/// Dosya adını şablondan üretir; uzantı yoksa ekler.
pub fn ad_uret(sablon: &str, onek: &str, no: u32, sayfa: &str, uzanti: &str) -> String {
    let s = if sablon.trim().is_empty() { "{onek}{no}" } else { sablon };
    let mut ad = s.replace("{onek}", onek).replace("{no}", &no.to_string()).replace("{sayfa}", sayfa);
    let son = format!(".{uzanti}");
    if !ad.to_ascii_lowercase().ends_with(&son) {
        ad.push_str(&son);
    }
    ad
}

/// Bir sayfayı kesip `cikti_klasoru`ne yazar; her figüre poz kartı denetimi uygular.
/// `basla_no`: ilk figürün numarası (birden çok sayfada sıra devam etsin diye).
pub fn sayfa_kes(kaynak: &Path, cikti_klasoru: &Path, ayar: &KesAyar, basla_no: u32) -> Result<Vec<KesilenFigur>> {
    let img = resim::oku_rgba(kaynak)?;
    let kesilenler = resim_kes(&img, ayar)?;
    std::fs::create_dir_all(cikti_klasoru)
        .with_context(|| t!("{} folder could not be opened", "{} klasörü açılamadı", cikti_klasoru.display()))?;
    let sayfa = kaynak.file_stem().and_then(|s| s.to_str()).unwrap_or("sayfa");
    let mut sonuc = Vec::new();
    for (i, k) in kesilenler.into_iter().enumerate() {
        let no = basla_no + i as u32;
        let ad = ad_uret(&ayar.sablon, &ayar.onek, no, sayfa, "png");
        let dosya = cikti_klasoru.join(ad);
        resim::png_yaz(&dosya, &k.resim)?;
        let (kesik, kesikler, uyarilar, oran) = match poz::oku(&dosya) {
            Ok(kart) => (!kart.kesikler.is_empty(), kart.kesikler, kart.uyarilar, kart.oran),
            Err(e) => (false, Vec::new(), vec![tf!("could not read pose card: {e:#}", "poz kartı okunamadı: {e:#}")], None),
        };
        sonuc.push(KesilenFigur {
            dosya,
            kaynak: kaynak.to_path_buf(),
            kutu: k.kaynak_kutu,
            boyut: [k.resim.width(), k.resim.height()],
            kesik,
            kesikler,
            uyarilar,
            oran,
        });
    }
    if sonuc.is_empty() {
        bail!(t!("{}: no figure came out", "{}: figür çıkmadı", kaynak.display()));
    }
    Ok(sonuc)
}

#[cfg(test)]
mod testler {
    use super::*;
    use image::Rgba;

    /// Magenta zemin üzerine iki ayrı koyu konturlu kare çizer.
    fn iki_figurlu_sayfa() -> RgbaImage {
        let mut img = RgbaImage::new(200, 100);
        for y in 0..100 {
            for x in 0..200 {
                img.put_pixel(x, y, Rgba([255, 0, 255, 255]));
            }
        }
        for &(x0, y0, x1, y1) in &[(10u32, 10u32, 50u32, 80u32), (120, 20, 180, 70)] {
            for y in y0..y1 {
                for x in x0..x1 {
                    let kenar = x == x0 || y == y0 || x + 1 == x1 || y + 1 == y1;
                    let renk = if kenar { [15, 15, 15, 255] } else { [200, 80, 60, 255] };
                    img.put_pixel(x, y, Rgba(renk));
                }
            }
        }
        img
    }

    #[test]
    fn iki_figur_bulunur_ayni_olcekte() {
        let img = iki_figurlu_sayfa();
        let ayar = KesAyar { boy: 140, ..Default::default() };
        let k = resim_kes(&img, &ayar).unwrap();
        assert_eq!(k.len(), 2);
        // Soldaki 40x70, sağdaki 60x50; en büyük yükseklik 70 -> ölçek 2.
        assert_eq!(k[0].kaynak_kutu, [10, 10, 50, 80]);
        assert_eq!([k[0].resim.width(), k[0].resim.height()], [80, 140]);
        assert_eq!(k[1].kaynak_kutu, [120, 20, 180, 70]);
        assert_eq!([k[1].resim.width(), k[1].resim.height()], [120, 100]);
        assert_eq!(anahtarla::magenta_say_ham(&k[0].resim), 0);
        assert_eq!(anahtarla::magenta_say_ham(&k[1].resim), 0);
        assert_eq!(anahtarla::magenta_say(&k[0].resim), 0);
        assert_eq!(anahtarla::magenta_say(&k[1].resim), 0);
    }

    #[test]
    fn ad_sablonu() {
        assert_eq!(ad_uret("{onek}{no}", "s_lukaku_", 3, "sayfa", "png"), "s_lukaku_3.png");
        assert_eq!(ad_uret("", "", 1, "sayfa", "png"), "1.png");
        assert_eq!(ad_uret("{sayfa}_{onek}{no}.webp", "a_", 2, "baz", "webp"), "baz_a_2.webp");
    }
}
