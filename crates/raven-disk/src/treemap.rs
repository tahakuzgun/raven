//! Kutu haritası (treemap) yerleşimi: squarified yöntemle dikdörtgenleri alana böler.
//! Panel yalnızca görünen düzeyin öğelerini buraya verir; ağacın tamamı çizilmez.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kutu {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// `degerler` sırayla alana yerleşir. Sıfır ya da negatif değerler sıfır boyutlu kutu alır.
/// Alan (x, y, genislik, yukseklik) olarak verilir.
pub fn duzenle(degerler: &[f64], alan: (f32, f32, f32, f32)) -> Vec<Kutu> {
    let (ax, ay, aw, ah) = alan;
    let mut sonuc = vec![Kutu { x: ax, y: ay, w: 0.0, h: 0.0 }; degerler.len()];
    let toplam: f64 = degerler.iter().filter(|v| v.is_finite() && **v > 0.0).sum();
    if toplam <= 0.0 || aw <= 0.0 || ah <= 0.0 {
        return sonuc;
    }
    let olcek = (aw as f64 * ah as f64) / toplam;
    let indeksler: Vec<usize> = degerler.iter().enumerate().filter(|(_, v)| v.is_finite() && **v > 0.0).map(|(i, _)| i).collect();
    let (mut x, mut y, mut w, mut h) = (ax, ay, aw, ah);
    let mut pos = 0usize;
    while pos < indeksler.len() {
        let kisa = w.min(h);
        if kisa <= 0.0 {
            break;
        }
        let mut satir = vec![indeksler[pos]];
        pos += 1;
        let mut en_iyi = en_kotu(&satir, degerler, olcek, kisa);
        while pos < indeksler.len() {
            let mut deneme = satir.clone();
            deneme.push(indeksler[pos]);
            let d = en_kotu(&deneme, degerler, olcek, kisa);
            if d <= en_iyi {
                satir.push(indeksler[pos]);
                pos += 1;
                en_iyi = d;
            } else {
                break;
            }
        }
        let satir_alan: f64 = satir.iter().map(|&i| degerler[i] * olcek).sum();
        let kalinlik = (satir_alan as f32 / kisa).min(if w >= h { w } else { h });
        if w >= h {
            let mut cy = y;
            for (k, &i) in satir.iter().enumerate() {
                let parca = if k + 1 == satir.len() {
                    (y + h - cy).max(0.0)
                } else {
                    (degerler[i] * olcek) as f32 / kalinlik
                };
                let hh = parca.min((y + h - cy).max(0.0));
                sonuc[i] = Kutu { x, y: cy, w: kalinlik, h: hh };
                cy += hh;
            }
            x += kalinlik;
            w = (w - kalinlik).max(0.0);
        } else {
            let mut cx = x;
            for (k, &i) in satir.iter().enumerate() {
                let parca = if k + 1 == satir.len() {
                    (x + w - cx).max(0.0)
                } else {
                    (degerler[i] * olcek) as f32 / kalinlik
                };
                let ww = parca.min((x + w - cx).max(0.0));
                sonuc[i] = Kutu { x: cx, y, w: ww, h: kalinlik };
                cx += ww;
            }
            y += kalinlik;
            h = (h - kalinlik).max(0.0);
        }
    }
    sonuc
}

fn en_kotu(satir: &[usize], degerler: &[f64], olcek: f64, kisa: f32) -> f64 {
    let alanlar: Vec<f64> = satir.iter().map(|&i| degerler[i] * olcek).collect();
    let toplam: f64 = alanlar.iter().sum();
    if toplam <= 0.0 {
        return f64::INFINITY;
    }
    let min = alanlar.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = alanlar.iter().cloned().fold(0.0, f64::max);
    let s = kisa as f64;
    let a = (s * s * max) / (toplam * toplam);
    let b = (toplam * toplam) / (s * s * min);
    a.max(b)
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn basit_treemap_alani_doldurur() {
        let r = duzenle(&[6.0, 4.0, 2.0], (10.0, 20.0, 100.0, 50.0));
        assert_eq!(r.len(), 3);
        let mut alan = 0.0;
        for k in &r {
            assert!(k.x >= 9.99 && k.y >= 19.99, "{k:?}");
            assert!(k.x + k.w <= 110.01 && k.y + k.h <= 70.01, "{k:?}");
            assert!(k.w >= 0.0 && k.h >= 0.0);
            alan += k.w * k.h;
        }
        assert!((alan - 5000.0).abs() < 2.0, "alan {alan}");
        let oran0 = (r[0].w * r[0].h) / (r[1].w * r[1].h);
        assert!((oran0 - 1.5).abs() < 0.05, "oran {oran0}");
    }

    #[test]
    fn bos_ve_sifir_degerler() {
        assert!(duzenle(&[], (0.0, 0.0, 10.0, 10.0)).is_empty());
        let r = duzenle(&[0.0, 5.0], (0.0, 0.0, 10.0, 10.0));
        assert_eq!(r[0].w, 0.0);
        assert!((r[1].w - 10.0).abs() < 0.01 && (r[1].h - 10.0).abs() < 0.01);
    }
}
