//! `zemin` ve `koy` kısa komutları (TASARIM-SAHNE.md bölüm 2-3).
//! Zemin haritası arka plan katmanının dönüşümüyle sahne pikseline çevrilir; `koy` karakteri
//! ayak noktasından hizalar, gölgeyi ayrı katman olarak ekler ve kurmadan önce denetler.

use crate::harita::{self, Donusum, Harita};
use crate::kisa::{Dis, Secenekler, Sonuc, bos_katman, cizim_bul, gecis_coz, ice_al, sahne_no, sade};
use crate::poz::{PozKarti, PozYan};
use anyhow::{Context, Result, bail};
use raven_model::{Anim, Anahtar, Davranis, Icerik, Katman, KoyBilgi, Maske, Proje, Yumusatma};
use raven_sahne::Mat;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const GUVENLI_KENAR: f64 = 24.0;
const ALTYAZI_Y: f64 = 1530.0;

pub(crate) fn zemin(p: &mut Proje, dis: &Dis, v: &[String], s: &mut Sonuc) -> Result<()> {
    let sid = v.first().context("sahne ver: zemin <sahne> <resim> [yakin=0..1]")?;
    let resim = v.get(1).context("resim ver: zemin <sahne> <resim> [yakin=0..1]")?;
    let mut o = Secenekler::yeni(v.get(2..).unwrap_or(&[]));
    let yakin = o.sayi("yakin")?.unwrap_or(0.0);
    if !(0.0..=1.0).contains(&yakin) {
        bail!("yakin 0..1 arası olmalı (şu an {yakin}); ör. yakin=0.5");
    }
    o.bitti()?;
    let si = sahne_no(p, sid)?;
    let (gw, gh) = (p.genislik as f32, p.yukseklik as f32);

    let kaynak_yol = if Path::new(resim).is_absolute() {
        PathBuf::from(resim)
    } else {
        p.bul(dis.dizin, resim).unwrap_or_else(|| dis.dizin.join(resim))
    };
    let kaynak_harita = harita::oku(&kaynak_yol).ok().flatten();
    let ad = ice_al(p, dis.dizin, resim)?;
    let yol = p.bul(dis.dizin, &ad).with_context(|| format!("resim bulunamadı: {ad}"))?;

    // Harita dosyası resmin yanında durur; resim depoya kopyalandıysa haritayı da yanına koy.
    // Kaynak harita değişmişse depodaki eski kopyayı yenile.
    let hedef_yan = harita::yan_yol(&yol);
    let kaynak_yan = harita::yan_yol(&kaynak_yol);
    if kaynak_yol != yol && kaynak_yan.exists() {
        let guncelle = match (std::fs::read(&kaynak_yan), std::fs::read(&hedef_yan)) {
            (Ok(a), Ok(b)) => a != b,
            _ => true,
        };
        if guncelle {
            std::fs::copy(&kaynak_yan, &hedef_yan).with_context(|| format!("harita kopyalanamadı: {}", kaynak_yan.display()))?;
        }
    }
    let harita_verisi = harita::oku(&yol)?.or(kaynak_harita);

    let (dw, dh) = image::image_dimensions(&yol).map(|(a, b)| (a as f32, b as f32)).with_context(|| format!("resim boyutu okunamadı: {}", yol.display()))?;
    let (dw, dh) = (dw.max(1.0), dh.max(1.0));
    let k = (gw / dw).max(gh / dh);
    let (w, h) = (dw * k, dh * k);
    let kayma = p.sahneler[si].kayma;
    let sure = p.sahneler[si].sure;
    let cerceve = harita_verisi.as_ref().and_then(|hm| hm.cerceve.clone()).filter(|c| c.olcek0 > 0.0 && c.olcek1 > 0.0);
    let (x, y, olcek0, olcek1, merkez) = match cerceve {
        Some(c) if yakin <= 0.0 => {
            let m = [f64::from(w) / 2.0, f64::from(h) / 2.0];
            (c.x - m[0], c.y - m[1], c.olcek0, c.olcek1, m)
        }
        _ => {
            let (cx, cy) = (f64::from(w / 2.0), f64::from(h / 2.0));
            let hedef = match &harita_verisi {
                Some(hm) => {
                    let gx = (hm.ayak.x[0] + hm.ayak.x[1]) * 0.5;
                    let gy = (hm.ayak.y_arka + hm.ayak.y_on) * 0.5;
                    [gx * f64::from(w) / f64::from(dw), gy * f64::from(h) / f64::from(dh)]
                }
                None => [cx, f64::from(h) * 0.72],
            };
            let merkez = [cx + (hedef[0] - cx) * yakin, cy + (hedef[1] - cy) * yakin];
            (f64::from((gw - w) / 2.0), f64::from((gh - h) / 2.0), 1.0, 1.025, merkez)
        }
    };

    let mut kat = bos_katman("arka", Icerik::Resim { kaynak: ad.clone(), w, h });
    kat.x = Anim::Sabit(x);
    kat.y = Anim::Sabit(y);
    let olcek = Anim::Anahtarlar(vec![
        Anahtar { t: kayma, d: olcek0, e: Yumusatma::Dogrusal },
        Anahtar { t: kayma + sure, d: olcek1, e: Yumusatma::Dogrusal },
    ]);
    kat.olcek_x = olcek.clone();
    kat.olcek_y = olcek;
    kat.merkez = [merkez[0] as f32, merkez[1] as f32];
    let l = &mut p.sahneler[si].katmanlar;
    l.retain(|x| x.id != "arka");
    l.insert(0, kat);
    if harita_verisi.is_none() {
        s.notlar.push(format!("{sid}: '{ad}' için harita yok ({}). Karakter yerleştirmek için harita dosyasını ekle.", hedef_yan.display()));
    }
    s.dokun(sid);
    Ok(())
}

pub(crate) fn koy(p: &mut Proje, dis: &Dis, v: &[String], s: &mut Sonuc) -> Result<()> {
    let hedef = v.first().context("hedef ver: koy <sahne>/<kimlik> <poz>[,<poz>...]")?;
    let (sid, kid) = hedef.split_once('/').filter(|(_, b)| !b.is_empty()).context("hedef <sahne>/<kimlik> olmalı")?;
    let poz_ham = v.get(1).context("poz adı ver: koy <sahne>/<kimlik> <poz>[,<poz>...]")?;
    let poz_adlari: Vec<&str> = poz_ham.split(',').map(str::trim).filter(|x| !x.is_empty()).collect();
    if poz_adlari.is_empty() {
        bail!("poz adı ver: koy <sahne>/<kimlik> <poz>[,<poz>...]");
    }
    let mut o = Secenekler::yeni(v.get(2..).unwrap_or(&[]));
    let yer = match o.al("yer") {
        Some(x) => yer_coz(&x)?,
        None => 0.5,
    };
    let derin = o.sayi("derin")?.unwrap_or(0.6);
    if !(0.0..=1.0).contains(&derin) {
        bail!("{sid}/{kid}: derin 0..1 arası olmalı (şu an {derin}); ör. derin=0.6");
    }
    let boy = o.sayi("boy")?.unwrap_or(1.0);
    if !boy.is_finite() || boy <= 0.0 {
        bail!("{sid}/{kid}: boy 0'dan büyük bir çarpan olmalı (şu an {boy}); ör. boy=0.8");
    }
    let ayna = o.bayrak("ayna");
    let golge_yok = match o.al("golge") {
        Some(g) => match sade(&g).as_str() {
            "yok" | "hayir" => true,
            "var" | "evet" | "acik" => false,
            _ => bail!("{sid}/{kid}: golge yok ya da var olmalı (golge=yok)"),
        },
        None => false,
    };
    let gir = match o.al("gir") {
        Some(g) if sade(&g) != "yok" => Some(gecis_coz(&g, &["belir", "yuksel", "in", "soldan", "sagdan", "patla", "buyu"])?),
        _ => None,
    };
    let t_ham = o.al("t");
    o.bitti()?;

    let si = sahne_no(p, sid)?;
    let (gw, gh) = (p.genislik as f64, p.yukseklik as f64);
    let sure = p.sahneler[si].sure;
    let kayma = p.sahneler[si].kayma;
    let (ta, tb) = match t_ham {
        Some(x) => {
            let (a, b) = x.split_once(':').with_context(|| format!("t=a:b biçiminde olmalı (şu an {x}); ör. t=0:2"))?;
            let a: f64 = a.parse().context("t aralığının başı sayı olmalı")?;
            let b: f64 = b.parse().context("t aralığının sonu sayı olmalı")?;
            if a < 0.0 || b <= a || b > sure + 1e-6 {
                bail!("{sid}/{kid}: t aralığı 0..{sure:.1} içinde ve a<b olmalı (şu an {a}:{b}); ör. t=0:{:.1}", sure.min(1.0));
            }
            (a, b.min(sure))
        }
        None => (0.0, sure),
    };
    let n = poz_adlari.len();
    let dilim = (tb - ta) / n as f64;

    // Arka plan ve harita.
    let arka = p.sahneler[si]
        .katmanlar
        .iter()
        .find(|k| k.id == "arka")
        .with_context(|| format!("{sid}: sahnede 'arka' yok. Önce zemin {sid} <resim> ile arka plan ekle"))?
        .clone();
    let bg_kaynak = match &arka.icerik {
        Icerik::Resim { kaynak, .. } => kaynak.clone(),
        _ => bail!("{sid}: 'arka' resim değil. zemin {sid} <resim> ile resimli arka plan ekle"),
    };
    let bg_yol = p.bul(dis.dizin, &bg_kaynak).with_context(|| format!("{sid}: arka plan dosyası yok: {bg_kaynak}. zemin {sid} <resim> ile yeniden kur"))?;
    let harita: Harita = harita::oku(&bg_yol)?.with_context(|| format!("{sid}: '{bg_kaynak}' haritası yok ({}). Haritayı ekle ya da zemin ile haritalı arka plan kullan.", harita::yan_yol(&bg_yol).display()))?;
    let bg_boyut = image::image_dimensions(&bg_yol).map(|(a, b)| [a as f64, b as f64]).with_context(|| format!("arka plan boyutu okunamadı: {}", bg_yol.display()))?;
    let t_orta = sure / 2.0 + kayma;
    let donusum = Donusum::yeni(&arka, t_orta, bg_boyut, [p.genislik as f32, p.yukseklik as f32]);
    let bant_x = (harita.ayak.x[0] + harita.ayak.x[1]) * 0.5;
    let y_arka_s = donusum.nokta(bant_x, harita.ayak.y_arka)[1];
    let y_on_s = donusum.nokta(bant_x, harita.ayak.y_on)[1];
    let dy_derin = y_on_s - y_arka_s;

    let (y_img, boy_img) = harita.derinlikte(derin);
    let foot_y = donusum.nokta(bant_x, y_img)[1];
    let foot_x = GUVENLI_KENAR + yer * (gw - 2.0 * GUVENLI_KENAR);
    let ayak = [foot_x, foot_y];
    let bg_boy_olcek = donusum.boy_olcegi();

    // Poz kartları (oku çalışmazsa koy içindeki yedek yol).
    struct PozVeri {
        kaynak_yol: PathBuf,
        ad_proje: String,
        w: f64,
        h: f64,
        foot_local: [f64; 2],
        rel_box: [f64; 4],
        ayakta: bool,
        duragan: bool,
    }
    let mut pozlar: Vec<PozVeri> = Vec::new();
    for ad in &poz_adlari {
        let yol = cizim_bul(p, dis, ad).with_context(|| format!("{sid}/{kid}: çizim yok: {ad} (proje klasörlerindeki .webp/.png adını ver)"))?;
        let kart = poz_al(&yol).with_context(|| format!("{sid}/{kid}: '{ad}' poz kartı okunamadı"))?;
        let dosya_adi = yol.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|| ad.to_string());
        let Some(oran) = kart.oran else {
            bail!("{sid}/{kid}: '{ad}' pozunun oranı bilinmiyor: {dosya_adi}.poz.json içine oran yaz (ör. {{\"oran\": 0.34}}).");
        };
        if !(oran > 0.0 && oran.is_finite()) {
            bail!("{sid}/{kid}: '{dosya_adi}' pozunun oranı 0'dan büyük olmalı (şu an {oran}).");
        }
        let nw = f64::from(kart.boyut[0]).max(1.0);
        let nh = f64::from(kart.boyut[1]).max(1.0);
        let kx0 = f64::from(kart.kutu[0]);
        let ky0 = f64::from(kart.kutu[1]);
        let kx1 = f64::from(kart.kutu[2]);
        let ky1 = f64::from(kart.kutu[3]);
        let kh = (ky1 - ky0).abs().max(1.0);
        let stand_h = boy_img * f64::from(oran) * boy * bg_boy_olcek;
        let sc = stand_h / kh;
        let (w, h) = (nw * sc, nh * sc);
        let ax = f64::from(kart.ayak[0]);
        let ay_ = f64::from(kart.ayak[1]);
        let foot_local = [ax * sc, ay_ * sc];
        let sol = (ax - kx0) * sc;
        let sag = (kx1 - ax) * sc;
        let (sol, sag) = if ayna { (sag, sol) } else { (sol, sag) };
        let ust = (ay_ - ky0) * sc;
        let alt = (ky1 - ay_) * sc;
        let rel_box = [-sol, -ust, sag, alt];
        let ayakta = ayakta_mi(&dosya_adi, oran);
        let duragan = duragan_mi(&dosya_adi, oran);
        pozlar.push(PozVeri { kaynak_yol: yol, ad_proje: String::new(), w, h, foot_local, rel_box, ayakta, duragan });
    }
    let hepsi_duragan = pozlar.iter().all(|p| p.duragan);
    if hepsi_duragan {
        if dilim > 2.5 + 1e-6 {
            bail!("{sid}/{kid}: poz 2,5 sn'yi geçiyor, ikinci poz ekle ya da t'yi kısalt ({dilim:.2} sn)");
        }
    } else if dilim > 1.0 + 1e-6 {
        bail!("{sid}/{kid}: poz 1 sn'yi geçiyor, ikinci poz ekle ya da t'yi kısalt ({dilim:.2} sn)");
    }
    let rel_kutular: Vec<[f64; 4]> = pozlar.iter().map(|x| x.rel_box).collect();
    let baglam = Baglam {
        sid,
        kid,
        gw,
        gh,
        harita: &harita,
        donusum: &donusum,
        bant_x,
        dy_derin,
        boy,
        rel_kutular,
    };

    if let Err(e) = baglam.kontrol_geometri(yer, derin) {
        bail!("{e}");
    }
    for uyari in baglam.cizgi_uyarilari(ayak) {
        s.notlar.push(uyari);
    }

    // Zaman çakışmalarını örnekle.
    let ornek_adim = ((tb - ta) / 20.0).clamp(0.02, 0.1);
    let mut ornekler = Vec::new();
    let mut tt = ta;
    while tt < tb - 1e-6 {
        ornekler.push(tt);
        tt += ornek_adim;
    }
    if ornekler.is_empty() {
        ornekler.push(ta);
    }
    let mut eski_kutular: Vec<Vec<(String, [f64; 4])>> = vec![Vec::new(); ornekler.len()];
    let mut onbellek: HashMap<String, Option<PozKarti>> = HashMap::new();
    let mevcut_katmanlar = p.sahneler[si].katmanlar.clone();
    for (ti, &yerel) in ornekler.iter().enumerate() {
        let t_suren = yerel + kayma;
        for k in &mevcut_katmanlar {
            if k.id == kid || k.koy.is_none() {
                continue;
            }
            for b in koy_katman_kutulari(p, dis, k, t_suren, gw as f32, gh as f32, &mut onbellek) {
                eski_kutular[ti].push((k.id.clone(), b));
            }
        }
    }
    let uygun = |y: f64, d: f64| -> bool { uygun_mu(&baglam, &eski_kutular, &ornekler, ta, dilim, n, y, d) };
    let mut cakisma: Option<(String, f64)> = None;
    let aday_kutular = baglam.kutular(ayak);
    for (ti, &yerel) in ornekler.iter().enumerate() {
        let idx = if n == 1 { 0 } else { (((yerel - ta) / dilim).floor() as usize).min(n - 1) };
        let cb = aday_kutular[idx];
        for (id, eb) in &eski_kutular[ti] {
            let o = kesisim_orani(cb, *eb);
            if o > 0.15 && cakisma.as_ref().is_none_or(|(_, e)| o > *e) {
                cakisma = Some((id.clone(), o));
            }
        }
    }
    if let Some((diger, en)) = cakisma {
        let mut oneri = bos_yer_bul(yer, derin, &uygun).map(|(y, d)| (y, d, boy));
        if oneri.is_none() {
            for adim in 1..=8 {
                let k = (1.0 - 0.1 * adim as f64).max(0.05);
                let b2 = Baglam {
                    sid,
                    kid,
                    gw,
                    gh,
                    harita: &harita,
                    donusum: &donusum,
                    bant_x,
                    dy_derin,
                    boy: boy * k,
                    rel_kutular: baglam.rel_kutular.iter().map(|r| [r[0] * k, r[1] * k, r[2] * k, r[3] * k]).collect(),
                };
                let kapat = |y: f64, d: f64| uygun_mu(&b2, &eski_kutular, &ornekler, ta, dilim, n, y, d);
                if let Some((y, d)) = bos_yer_bul(yer, derin, &kapat) {
                    oneri = Some((y, d, boy * k));
                    break;
                }
            }
        }
        let ek = match oneri {
            Some((y, d, b)) if (d - derin).abs() < 1e-6 && (b - boy).abs() < 1e-6 => format!("Boş yer dene: yer={y:.2}."),
            Some((y, d, b)) if (d - derin).abs() < 1e-6 => format!("Boş yer dene: boy={b:.2}, yer={y:.2}."),
            Some((y, d, b)) => format!("Boş yer dene: boy={b:.2}, yer={y:.2}, derin={d:.2}."),
            None => "Boş yer yok; boy'u küçült ya da t aralığını değiştir.".to_string(),
        };
        bail!("{sid}/{kid}: '{diger}' karakteriyle kutuları %{:.0} örtüşüyor. {ek}", en * 100.0);
    }

    // Denetimden geçti: dosyaları proje içine al.
    for pz in &mut pozlar {
        let giris = match pz.kaynak_yol.strip_prefix(dis.dizin) {
            Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
            Err(_) => pz.kaynak_yol.to_string_lossy().to_string(),
        };
        let ad = ice_al(p, dis.dizin, &giris)?;
        let hedef_yol = p.bul(dis.dizin, &ad).with_context(|| format!("poz dosyası bulunamadı: {ad}"))?;
        let src_yan = yan_yol_poz(&pz.kaynak_yol);
        let dst_yan = yan_yol_poz(&hedef_yol);
        if pz.kaynak_yol != hedef_yol && src_yan.exists() && !dst_yan.exists() {
            let _ = std::fs::copy(&src_yan, &dst_yan);
        }
        pz.ad_proje = ad;
    }

    // Katmanları kur.
    let golge_id = if golge_yok { None } else { Some(bos_golge_id(&p.sahneler[si].katmanlar, kid)) };
    let kayit = KoyBilgi {
        zemin: bg_kaynak,
        pozlar: pozlar.iter().map(|p| p.ad_proje.clone()).collect(),
        yer,
        derin,
        ayak,
        golge: golge_id.clone(),
        ayna,
    };

    let karakter = if n == 1 {
        let pz = &pozlar[0];
        let mut k = bos_katman(kid, Icerik::Resim { kaynak: pz.ad_proje.clone(), w: pz.w as f32, h: pz.h as f32 });
        k.x = Anim::Sabit(ayak[0] - pz.foot_local[0]);
        k.y = Anim::Sabit(ayak[1] - pz.foot_local[1]);
        k.olcek_x = Anim::Sabit(if ayna { -1.0 } else { 1.0 });
        k.olcek_y = Anim::Sabit(1.0);
        k.merkez = [pz.foot_local[0] as f32, pz.foot_local[1] as f32];
        k.opaklik = aralik_opaklik(ta, tb, sure, kayma);
        if pz.ayakta || pz.duragan {
            k.davranislar.push(Davranis::Hareket { ad: "nefes".into(), guc: 1.0 });
        }
        k
    } else {
        let mut altlar = Vec::new();
        for (i, pz) in pozlar.iter().enumerate() {
            let bas = ta + dilim * i as f64;
            let bit = bas + dilim;
            let mut ch = bos_katman(&format!("{kid}_p{}", i + 1), Icerik::Resim { kaynak: pz.ad_proje.clone(), w: pz.w as f32, h: pz.h as f32 });
            ch.x = Anim::Sabit(-pz.foot_local[0]);
            ch.y = Anim::Sabit(-pz.foot_local[1]);
            ch.merkez = [pz.foot_local[0] as f32, pz.foot_local[1] as f32];
            ch.opaklik = aralik_opaklik(bas, bit, sure, kayma);
            if pz.ayakta || pz.duragan {
                ch.davranislar.push(Davranis::Hareket { ad: "nefes".into(), guc: 1.0 });
            }
            altlar.push(ch);
        }
        let mut k = bos_katman(kid, Icerik::Grup { katmanlar: altlar });
        k.x = Anim::Sabit(ayak[0]);
        k.y = Anim::Sabit(ayak[1]);
        k.olcek_x = Anim::Sabit(if ayna { -1.0 } else { 1.0 });
        k.olcek_y = Anim::Sabit(1.0);
        k.merkez = [0.0, 0.0];
        k.opaklik = aralik_opaklik(ta, tb, sure, kayma);
        k
    };
    let mut karakter = karakter;
    if let Some((ad, t, su)) = &gir {
        karakter.davranislar.push(Davranis::Gir { ad: ad.clone(), t: *t, sure: *su });
    }
    karakter.koy = Some(kayit);

    let golge_katmani = golge_id.as_ref().map(|gid| {
        let pz = &pozlar[0];
        let kutu_gen = (pz.rel_box[2] - pz.rel_box[0]).abs().max(1.0);
        let sw = (kutu_gen * 0.70).max(4.0);
        let sh = (sw * 0.16).max(6.0);
        let merkez_y = ayak[1] - sh * 0.05;
        let mut g = bos_katman(gid, Icerik::Duz { renk: "#000000".into(), w: sw as f32, h: sh as f32 });
        g.maske = Some(Maske::Daire {
            merkez: [(sw / 2.0) as f32, (sh / 2.0) as f32],
            yaricap: [(sw / 2.0) as f32, (sh / 2.0) as f32],
            duraklar: vec![[0.0, 0.55], [0.55, 0.35], [1.0, 0.0]],
        });
        g.x = Anim::Sabit(ayak[0] - sw / 2.0);
        g.y = Anim::Sabit(merkez_y - sh / 2.0);
        g.merkez = [(sw / 2.0) as f32, (sh / 2.0) as f32];
        g.opaklik = aralik_opaklik(ta, tb, sure, kayma);
        if let Some((ad, t, su)) = &gir {
            g.davranislar.push(Davranis::Gir { ad: ad.clone(), t: *t, sure: *su });
        }
        g
    });

    let l = &mut p.sahneler[si].katmanlar;
    let eski_golge = l.iter().find(|k| k.id == kid).and_then(|k| k.koy.as_ref().and_then(|b| b.golge.clone()));
    if let Some(g) = eski_golge
        && g != kid
    {
        l.retain(|k| k.id != g);
    }
    let eski_yer = l.iter().position(|k| k.id == kid);
    if let Some(i) = eski_yer {
        l.remove(i);
    }
    let pos = eski_yer.unwrap_or(l.len()).min(l.len());
    let mut ek = 0;
    if let Some(g) = golge_katmani {
        l.insert(pos, g);
        ek = 1;
    }
    l.insert(pos + ek, karakter);
    if ayna {
        s.notlar.push(format!("{sid}/{kid}: {}", crate::denetim::AYNA_UYARI));
    }
    s.dokun(sid);
    Ok(())
}

struct Baglam<'a> {
    sid: &'a str,
    kid: &'a str,
    gw: f64,
    gh: f64,
    harita: &'a Harita,
    donusum: &'a Donusum,
    bant_x: f64,
    dy_derin: f64,
    boy: f64,
    rel_kutular: Vec<[f64; 4]>,
}

impl Baglam<'_> {
    fn kimlik(&self) -> String {
        format!("{}/{}", self.sid, self.kid)
    }

    fn ayak_konum(&self, yer: f64, derin: f64) -> [f64; 2] {
        let fx = GUVENLI_KENAR + yer * (self.gw - 2.0 * GUVENLI_KENAR);
        let (y_img, _) = self.harita.derinlikte(derin);
        let fy = self.donusum.nokta(self.bant_x, y_img)[1];
        [fx, fy]
    }

    fn kutular(&self, foot: [f64; 2]) -> Vec<[f64; 4]> {
        self.rel_kutular
            .iter()
            .map(|r| [foot[0] + r[0], foot[1] + r[1], foot[0] + r[2], foot[1] + r[3]])
            .collect()
    }

    fn kontrol_geometri(&self, yer: f64, derin: f64) -> std::result::Result<(), String> {
        let foot = self.ayak_konum(yer, derin);
        let kutular = self.kutular(foot);
        let kimlik = self.kimlik();

        // Çerçeve.
        for b in &kutular {
            let en = (b[2] - b[0]).max(1.0);
            if b[0] < GUVENLI_KENAR - 1e-6 {
                let tas = GUVENLI_KENAR - b[0];
                let pct = tas / en * 100.0;
                let sol_ek = foot[0] - b[0];
                let izinli = GUVENLI_KENAR + sol_ek;
                let oran = (izinli - GUVENLI_KENAR) / (self.gw - 2.0 * GUVENLI_KENAR);
                let yuvarlak = ((oran * 100.0).ceil() / 100.0).clamp(0.0, 1.0);
                let oneri = if (0.0..=1.0).contains(&oran) {
                    format!("yer={yuvarlak:.2}")
                } else {
                    format!("boy={:.2}", (self.boy * (self.gw - 2.0 * GUVENLI_KENAR) / en * 0.95).max(0.05))
                };
                return Err(format!("{kimlik}: sol kenardan {tas:.0} px (sprite eninin %{pct:.0}'i) taşıyor. {oneri} dene."));
            }
            if b[2] > self.gw - GUVENLI_KENAR + 1e-6 {
                let tas = b[2] - (self.gw - GUVENLI_KENAR);
                let pct = tas / en * 100.0;
                let sag_ek = b[2] - foot[0];
                let izinli = (self.gw - GUVENLI_KENAR) - sag_ek;
                let oran = (izinli - GUVENLI_KENAR) / (self.gw - 2.0 * GUVENLI_KENAR);
                let yuvarlak = ((oran * 100.0).floor() / 100.0).clamp(0.0, 1.0);
                let oneri = if (0.0..=1.0).contains(&oran) {
                    format!("yer={yuvarlak:.2}")
                } else {
                    format!("boy={:.2}", (self.boy * (self.gw - 2.0 * GUVENLI_KENAR) / en * 0.95).max(0.05))
                };
                return Err(format!("{kimlik}: sağ kenardan {tas:.0} px (sprite eninin %{pct:.0}'i) taşıyor. {oneri} dene."));
            }
            if b[1] < -1e-6 {
                let tas = -b[1];
                let mut oneriler = Vec::new();
                if self.dy_derin.abs() > 1e-9 {
                    let d = derin + tas / self.dy_derin;
                    if (0.0..=1.0).contains(&d) {
                        oneriler.push(format!("derin={d:.2}"));
                    }
                }
                let ust_ek = foot[1] - b[1];
                if ust_ek > 1e-9 {
                    let b2 = self.boy * foot[1] / ust_ek * 0.95;
                    if b2 > 0.0 && b2 < self.boy {
                        oneriler.push(format!("boy={b2:.2}"));
                    }
                }
                if oneriler.is_empty() {
                    oneriler.push("boy'u küçült".into());
                }
                return Err(format!("{kimlik}: sahnenin üstünden {tas:.0} px taşıyor. {} dene.", oneriler.join(" ya da ")));
            }
            if b[3] > self.gh + 1e-6 {
                let tas = b[3] - self.gh;
                let mut oneriler = Vec::new();
                if self.dy_derin.abs() > 1e-9 {
                    let d = derin - tas / self.dy_derin;
                    if (0.0..=1.0).contains(&d) {
                        oneriler.push(format!("derin={d:.2}"));
                    }
                }
                let b2 = self.boy * 0.9;
                oneriler.push(format!("boy={b2:.2}"));
                return Err(format!("{kimlik}: sahnenin altından {tas:.0} px taşıyor. {} dene.", oneriler.join(" ya da ")));
            }
            let ust75 = b[1] + 0.75 * (b[3] - b[1]);
            if ust75 > ALTYAZI_Y + 1e-6 {
                let tas = ust75 - ALTYAZI_Y;
                let mut oneriler = Vec::new();
                if self.dy_derin.abs() > 1e-9 {
                    let d = derin - tas / self.dy_derin;
                    if (0.0..=1.0).contains(&d) {
                        oneriler.push(format!("derin={d:.2}"));
                    }
                }
                if foot[1] > ALTYAZI_Y {
                    let gerekli_h = 4.0 * (foot[1] - ALTYAZI_Y) + 1.0;
                    let mevcut_h = (b[3] - b[1]).max(1.0);
                    let b2 = self.boy * gerekli_h / mevcut_h;
                    if b2 > self.boy {
                        oneriler.push(format!("boy={b2:.2}"));
                    }
                }
                if oneriler.is_empty() {
                    oneriler.push("derin düşür".into());
                }
                return Err(format!("{kimlik}: altyazı bölgesine giriyor (y={ALTYAZI_Y:.0} altı). {} dene.", oneriler.join(" ya da ")));
            }
        }

        // Ayak bandı ve yasak bölgeler (resim pikseli).
        let g = self.donusum.gorsel_konum(foot[0], foot[1]);
        let (bx0, bx1) = (self.harita.ayak.x[0].min(self.harita.ayak.x[1]), self.harita.ayak.x[0].max(self.harita.ayak.x[1]));
        let (by0, by1) = (self.harita.ayak.y_arka.min(self.harita.ayak.y_on), self.harita.ayak.y_arka.max(self.harita.ayak.y_on));
        if g[1] < by0 - 1e-6 || g[1] > by1 + 1e-6 {
            let d = if g[1] < by0 { 0.0 } else { 1.0 };
            return Err(format!("{kimlik}: ayak bandın dışında (y={:.0}); derin={d:.2} dene.", foot[1]));
        }
        if g[0] < bx0 - 1e-6 || g[0] > bx1 + 1e-6 {
            let pa = self.donusum.nokta(bx0, g[1]);
            let pb = self.donusum.nokta(bx1, g[1]);
            let (sx0, sx1) = (pa[0].min(pb[0]), pa[0].max(pb[0]));
            let hedef = foot[0].clamp(sx0, sx1);
            let yer2 = ((hedef - GUVENLI_KENAR) / (self.gw - 2.0 * GUVENLI_KENAR)).clamp(0.0, 1.0);
            return Err(format!("{kimlik}: ayak bandın dışında (x={:.0}, bant {:.0}-{:.0}). yer={yer2:.2} dene.", foot[0], sx0, sx1));
        }
        for r in &self.harita.yasak {
            let sr = harita::dortgen_sahnede(self.donusum, *r);
            if harita::nokta_iceride(&sr, foot) {
                let mut oneri = None;
                let mut en_iyi = f64::MAX;
                for adim in 0..=50 {
                    let d = adim as f64 / 50.0;
                    if (d - derin).abs() >= en_iyi {
                        continue;
                    }
                    let f = self.ayak_konum(yer, d);
                    let gg = self.donusum.gorsel_konum(f[0], f[1]);
                    if gg[0] < bx0 - 1e-6 || gg[0] > bx1 + 1e-6 || gg[1] < by0 - 1e-6 || gg[1] > by1 + 1e-6 {
                        continue;
                    }
                    if self.harita.yasak.iter().any(|rr| harita::nokta_iceride(&harita::dortgen_sahnede(self.donusum, *rr), f)) {
                        continue;
                    }
                    en_iyi = (d - derin).abs();
                    oneri = Some(d);
                }
                let ek = match oneri {
                    Some(d) => format!("derin={d:.2} dene."),
                    None => "derin'i değiştir ya da boş bir yer dene.".to_string(),
                };
                return Err(format!("{kimlik}: ayak yasak bölgeye düştü (x={:.0}, y={:.0}). {ek}", foot[0], foot[1]));
            }
        }
        Ok(())
    }

    /// Karakterin baş bölgesinden (kutunun üst %22'si) geçen arka plan yatay çizgileri için uyarılar.
    fn cizgi_uyarilari(&self, foot: [f64; 2]) -> Vec<String> {
        if self.harita.cizgiler.is_empty() {
            return Vec::new();
        }
        let mut v: Vec<String> = Vec::new();
        for b in self.kutular(foot) {
            let ust = b[1];
            let alt = ust + 0.22 * (b[3] - b[1]);
            for &cy in &self.harita.cizgiler {
                let sy = self.donusum.nokta(self.bant_x, cy)[1];
                if sy >= ust - 0.5 && sy <= alt + 0.5 {
                    let mesaj = format!("{}: arka plan çizgisi başın içinden geçiyor, derin= ya da boy= değiştir (çizgi y={sy:.0}).", self.kimlik());
                    if !v.contains(&mesaj) {
                        v.push(mesaj);
                    }
                }
            }
        }
        v
    }
}

fn yer_coz(v: &str) -> Result<f64> {
    let s = sade(v);
    let r = match s.as_str() {
        "sol" => 0.27,
        "orta" => 0.5,
        "sag" => 0.73,
        _ => v.parse::<f64>().with_context(|| format!("yer sol, orta, sag ya da 0..1 arası sayı olmalı (şu an {v}); ör. yer=orta"))?,
    };
    if !(0.0..=1.0).contains(&r) {
        bail!("yer 0..1 arası olmalı (şu an {r}); ör. yer=0.5");
    }
    Ok(r)
}

fn kesisim_orani(a: [f64; 4], b: [f64; 4]) -> f64 {
    let x0 = a[0].max(b[0]);
    let y0 = a[1].max(b[1]);
    let x1 = a[2].min(b[2]);
    let y1 = a[3].min(b[3]);
    if x1 <= x0 || y1 <= y0 {
        return 0.0;
    }
    let alan = (x1 - x0) * (y1 - y0);
    let aa = ((a[2] - a[0]).max(0.0)) * ((a[3] - a[1]).max(0.0));
    let bb = ((b[2] - b[0]).max(0.0)) * ((b[3] - b[1]).max(0.0));
    let kucuk = aa.min(bb).max(1e-9);
    alan / kucuk
}

fn uygun_mu(b: &Baglam, eski_kutular: &[Vec<(String, [f64; 4])>], ornekler: &[f64], ta: f64, dilim: f64, n: usize, y: f64, d: f64) -> bool {
    if b.kontrol_geometri(y, d).is_err() {
        return false;
    }
    let foot = b.ayak_konum(y, d);
    let kutular = b.kutular(foot);
    for (ti, &yerel) in ornekler.iter().enumerate() {
        let idx = if n == 1 { 0 } else { (((yerel - ta) / dilim).floor() as usize).min(n - 1) };
        let cb = kutular[idx];
        for (_, eb) in &eski_kutular[ti] {
            if kesisim_orani(cb, *eb) > 0.15 {
                return false;
            }
        }
    }
    true
}

fn bos_yer_bul<F: Fn(f64, f64) -> bool>(yer: f64, derin: f64, uygun: &F) -> Option<(f64, f64)> {
    let mut en_iyi: Option<(f64, f64, f64)> = None;
    for d_adim in 0..=10 {
        let d = if d_adim == 0 { derin } else { d_adim as f64 / 10.0 };
        for y_adim in 0..=50 {
            let y = y_adim as f64 / 50.0;
            if !uygun(y, d) {
                continue;
            }
            let uzak = ((y - yer) * 3.0).powi(2) + (d - derin).powi(2);
            if en_iyi.is_none_or(|(_, _, e)| uzak < e) {
                en_iyi = Some((y, d, uzak));
            }
        }
        if d_adim == 0 && en_iyi.is_some() {
            break;
        }
    }
    en_iyi.map(|(y, d, _)| (y, d))
}

fn aralik_opaklik(bas: f64, bit: f64, sure: f64, kayma: f64) -> Anim {
    if bas <= 1e-6 && bit >= sure - 1e-6 {
        return Anim::Sabit(1.0);
    }
    let mut k = Vec::new();
    if bas <= 1e-6 {
        k.push(Anahtar { t: kayma, d: 1.0, e: Yumusatma::Basamak });
    } else {
        k.push(Anahtar { t: kayma, d: 0.0, e: Yumusatma::Basamak });
        k.push(Anahtar { t: bas + kayma, d: 1.0, e: Yumusatma::Basamak });
    }
    if bit < sure - 1e-6 {
        k.push(Anahtar { t: bit + kayma, d: 0.0, e: Yumusatma::Basamak });
    }
    Anim::Anahtarlar(k)
}

fn duragan_mi(dosya: &str, oran: f32) -> bool {
    let ad = dosya.to_lowercase();
    oran < 1.0 || ["diz", "yatis", "yerde", "otur"].iter().any(|k| ad.contains(k))
}

fn ayakta_mi(dosya: &str, oran: f32) -> bool {
    let ad = dosya.to_lowercase();
    let yatay = ["yat", "yerde", "kay", "dalis", "uzan", "diz", "cok", "otur", "atla"];
    !yatay.iter().any(|k| ad.contains(k)) && oran >= 0.8
}

fn bos_golge_id(l: &[Katman], kid: &str) -> String {
    let kok = format!("{kid}_g");
    if !l.iter().any(|k| k.id == kok && k.id != kid) {
        return kok;
    }
    for n in 2..1000 {
        let ad = format!("{kok}{n}");
        if !l.iter().any(|k| k.id == ad) {
            return ad;
        }
    }
    kok
}

fn yan_yol_poz(yol: &Path) -> PathBuf {
    let mut s = yol.as_os_str().to_owned();
    s.push(".poz.json");
    PathBuf::from(s)
}

/// Poz kartı: önce `poz::oku`, hata verirse resmi `image` ile açan yedek yol.
fn poz_al(yol: &Path) -> Result<PozKarti> {
    match crate::poz::oku(yol) {
        Ok(k) => Ok(k),
        Err(_) => yedek_poz(yol),
    }
}

fn yedek_poz(yol: &Path) -> Result<PozKarti> {
    let img = image::open(yol).with_context(|| format!("çizim açılamadı: {}", yol.display()))?.to_rgba8();
    let (w, h) = img.dimensions();
    let ham = img.as_raw();
    let alfa = |x: u32, y: u32| -> u8 { ham[((y * w + x) * 4 + 3) as usize] };
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    let mut bulundu = false;
    for y in 0..h {
        for x in 0..w {
            if alfa(x, y) >= 128 {
                bulundu = true;
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    if !bulundu {
        bail!("çizim boş (saydam olmayan piksel yok): {}", yol.display());
    }
    let kutu_h = y1.saturating_sub(y0) + 1;
    let bant = (f64::from(kutu_h) * 0.04).ceil().max(1.0) as u32;
    let alt_bas = y1.saturating_sub(bant - 1).max(y0);
    let mut min_x = u32::MAX;
    let mut max_x = 0u32;
    for y in alt_bas..=y1 {
        for x in 0..w {
            if alfa(x, y) >= 128 {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
            }
        }
    }
    if min_x == u32::MAX {
        for x in 0..w {
            if alfa(x, y1) >= 128 {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
            }
        }
    }
    if min_x == u32::MAX {
        min_x = x0;
        max_x = x1;
    }
    let ayak_x = (min_x + max_x) as f32 / 2.0;
    let ayak_y = y1 as f32;

    let yan: Option<PozYan> = {
        let yp = yan_yol_poz(yol);
        if yp.exists() {
            let m = std::fs::read_to_string(&yp).with_context(|| format!("{} okunamadı", yp.display()))?;
            Some(serde_json::from_str(m.trim_start_matches('\u{feff}')).with_context(|| format!("{} geçersiz", yp.display()))?)
        } else {
            None
        }
    };
    let ad = yol.file_name().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
    let yatay = ["yatis", "yerde", "kay", "dalis", "atla", "yatay", "uzan", "diz", "cok", "otur"];
    let oran = match yan.as_ref().and_then(|y| y.oran) {
        Some(o) => Some(o),
        None => {
            if yatay.iter().any(|k| ad.contains(k)) {
                None
            } else {
                Some(1.0)
            }
        }
    };
    let top = yan.as_ref().and_then(|y| y.top).unwrap_or_else(|| ad.contains("_tut") || ad.contains("yakala") || ad.contains("top"));
    let mut uyarilar = Vec::new();
    if oran.is_none() {
        uyarilar.push("oran bilinmiyor; yan dosyaya oran yaz".to_string());
    }
    Ok(PozKarti { boyut: [w, h], kutu: [x0, y0, x1, y1], ayak: [ayak_x, ayak_y], oran, top, kesikler: vec![], uyarilar })
}

fn katman_mat(k: &Katman, t: f64, _gw: f32, _gh: f32) -> Mat {
    let ic = Mat::dondur(k.donme.deger(t) as f32).carp(Mat::olcekle(k.olcek_x.deger(t) as f32, k.olcek_y.deger(t) as f32));
    Mat::otele(k.x.deger(t) as f32, k.y.deger(t) as f32).carp(Mat::merkezli(k.merkez[0], k.merkez[1], ic))
}

fn resim_kutusu(p: &Proje, dis: &Dis, kaynak: &str, w: f32, h: f32, gw: f32, gh: f32, mat: Mat, onbellek: &mut HashMap<String, Option<PozKarti>>) -> Option<[f64; 4]> {
    let kart = onbellek
        .entry(kaynak.to_string())
        .or_insert_with(|| {
            let yol = p.bul(dis.dizin, kaynak)?;
            poz_al(&yol).ok()
        })
        .as_ref()?;
    let nw = f64::from(kart.boyut[0]).max(1.0);
    let nh = f64::from(kart.boyut[1]).max(1.0);
    let disp_w = if w > 0.0 { f64::from(w) } else { f64::from(gw) };
    let disp_h = if h > 0.0 { f64::from(h) } else { f64::from(gh) };
    let sx = disp_w / nw;
    let sy = disp_h / nh;
    let b = [f64::from(kart.kutu[0]) * sx, f64::from(kart.kutu[1]) * sy, f64::from(kart.kutu[2]) * sx, f64::from(kart.kutu[3]) * sy];
    let kose = [mat.nokta(b[0] as f32, b[1] as f32), mat.nokta(b[2] as f32, b[1] as f32), mat.nokta(b[2] as f32, b[3] as f32), mat.nokta(b[0] as f32, b[3] as f32)];
    let x0 = kose.iter().map(|x| f64::from(x.0)).fold(f64::INFINITY, f64::min);
    let x1 = kose.iter().map(|x| f64::from(x.0)).fold(f64::NEG_INFINITY, f64::max);
    let y0 = kose.iter().map(|x| f64::from(x.1)).fold(f64::INFINITY, f64::min);
    let y1 = kose.iter().map(|x| f64::from(x.1)).fold(f64::NEG_INFINITY, f64::max);
    Some([x0, y0, x1, y1])
}

fn koy_katman_kutulari(
    p: &Proje,
    dis: &Dis,
    k: &Katman,
    t: f64,
    gw: f32,
    gh: f32,
    onbellek: &mut HashMap<String, Option<PozKarti>>,
) -> Vec<[f64; 4]> {
    if k.opaklik.deger(t) <= 0.001 {
        return Vec::new();
    }
    let m = katman_mat(k, t, gw, gh);
    match &k.icerik {
        Icerik::Resim { kaynak, w, h } => resim_kutusu(p, dis, kaynak, *w, *h, gw, gh, m, onbellek).into_iter().collect(),
        Icerik::Grup { katmanlar } => {
            let mut v = Vec::new();
            for alt in katmanlar {
                if alt.opaklik.deger(t) <= 0.001 {
                    continue;
                }
                let mc = katman_mat(alt, t, gw, gh);
                let mm = m.carp(mc);
                if let Icerik::Resim { kaynak, w, h } = &alt.icerik
                    && let Some(b) = resim_kutusu(p, dis, kaynak, *w, *h, gw, gh, mm, onbellek)
                {
                    v.push(b);
                }
            }
            v
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use raven_model::Proje;
    use std::sync::atomic::{AtomicU32, Ordering};

    static SAYAC: AtomicU32 = AtomicU32::new(1);

    struct Deneme {
        kok: PathBuf,
    }

    impl Deneme {
        fn yeni() -> Deneme {
            let n = SAYAC.fetch_add(1, Ordering::SeqCst);
            let kok = std::env::temp_dir().join(format!("raven_koy_test_{}_{}", std::process::id(), n));
            let _ = std::fs::remove_dir_all(&kok);
            std::fs::create_dir_all(kok.join("varliklar")).unwrap();
            Deneme { kok }
        }
        fn dis(&self) -> Dis<'_> {
            Dis { dizin: &self.kok, proje_bul: &|_| None }
        }
    }

    impl Drop for Deneme {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.kok);
        }
    }

    /// Saydam olmayan dikdörtgeni boyar (kutu [x0,y0,x1,y1] dahil).
    fn sekil_yaz(yol: &Path, w: u32, h: u32, kutu: [u32; 4]) {
        let mut im = image::RgbaImage::new(w, h);
        for y in kutu[1]..=kutu[3] {
            for x in kutu[0]..=kutu[2] {
                im.put_pixel(x, y, image::Rgba([200, 100, 50, 255]));
            }
        }
        im.save(yol).unwrap();
    }

    fn arka_hazirla(d: &Deneme, w: u32, h: u32, harita_yaz: bool) {
        let bg = d.kok.join("varliklar").join("bg.png");
        let mut im = image::RgbImage::new(w, h);
        for p in im.pixels_mut() {
            *p = image::Rgb([40, 120, 50]);
        }
        im.save(&bg).unwrap();
        if harita_yaz {
            let hm = serde_json::json!({
                "tur": "deneme",
                "ayak": {"y_arka": (h * 5 / 12), "y_on": (h * 5 / 6), "x": [w / 10, w - w / 10]},
                "boy": {"arka": 100, "on": 200},
                "yasak": [[0, 0, w / 4, h * 5 / 12]],
                "not": "deneme"
            });
            std::fs::write(harita::yan_yol(&bg), serde_json::to_string(&hm).unwrap()).unwrap();
        }
    }

    fn proje_kur(d: &Deneme, bg_hazir: bool) -> Proje {
        let mut p = Proje::bos("deneme", 1080, 1920, 30.0);
        kisa_satir(&mut p, d, "sahne c6 4").unwrap();
        if bg_hazir {
            kisa_satir(&mut p, d, "zemin c6 varliklar/bg.png").unwrap();
        }
        p
    }

    fn kisa_satir(p: &mut Proje, d: &Deneme, metin: &str) -> Result<String> {
        let dis = d.dis();
        let sonuc = crate::kisa::calistir(p, &dis, metin)?;
        Ok(sonuc.metin(p))
    }

    fn poz_ekle(d: &Deneme, ad: &str, w: u32, h: u32, kutu: [u32; 4], oran: Option<f32>) {
        let yol = d.kok.join("varliklar").join(ad);
        sekil_yaz(&yol, w, h, kutu);
        if let Some(o) = oran {
            let yan = serde_json::json!({"oran": o, "top": false, "not": "test"});
            std::fs::write(yan_yol_poz(&yol), serde_json::to_string(&yan).unwrap()).unwrap();
        }
    }

    #[test]
    fn zemin_tam_kaplar_ve_yakinlasir() {
        let d = Deneme::yeni();
        arka_hazirla(&d, 540, 960, true);
        // 2:1 küçük arka plan 1080x1920'yi kaplamalı.
        let mut p = Proje::bos("d", 1080, 1920, 30.0);
        kisa_satir(&mut p, &d, "sahne a 4\nzemin a varliklar/bg.png yakin=0.5").unwrap();
        let k = &p.sahneler[0].katmanlar[0];
        assert_eq!(k.id, "arka");
        let Icerik::Resim { w, h, .. } = &k.icerik else { panic!("resim değil") };
        assert!((*w - 1080.0).abs() < 1e-3 && (*h - 1920.0).abs() < 1e-3, "{w}x{h}");
        assert!((k.olcek_x.deger(0.0) - 1.0).abs() < 1e-9);
        assert!((k.olcek_x.deger(4.0) - 1.025).abs() < 1e-9);
        assert!((k.olcek_x.deger(2.0) - 1.0125).abs() < 1e-6);
        // yakin=0.5: merkez yukarıdan aşağı çekilmiş.
        assert!(k.merkez[1] > 960.0, "merkez {}", k.merkez[1]);
    }

    #[test]
    fn zemin_haritasiz_uyarir_yine_kurar() {
        let d = Deneme::yeni();
        arka_hazirla(&d, 540, 960, false);
        let mut p = Proje::bos("d", 1080, 1920, 30.0);
        kisa_satir(&mut p, &d, "sahne a 4").unwrap();
        let dis = d.dis();
        let mut s = Sonuc::default();
        zemin(&mut p, &dis, &["a".into(), "varliklar/bg.png".into()], &mut s).unwrap();
        assert_eq!(p.sahneler[0].katmanlar[0].id, "arka");
        assert!(s.notlar.iter().any(|n| n.contains("harita yok")), "{:?}", s.notlar);
    }

    #[test]
    fn koy_ayak_hizalar_golge_ekler() {
        let d = Deneme::yeni();
        arka_hazirla(&d, 540, 960, true);
        // 100x200 resim, kutu x30..70 y40..190; ayak = y 190, x 50.
        poz_ekle(&d, "dur.png", 100, 200, [30, 40, 70, 190], Some(1.0));
        let mut p = proje_kur(&d, true);
        // Arka plan 2x büyütüldü (540x960 -> 1080x1920), harita da 2x.
        // derin=0.5 -> y_img = (240+720)/2=480 -> sahne 960. boy=150 -> scene 300.
        kisa_satir(&mut p, &d, "koy c6/gy dur yer=0.5 derin=0.5 t=0:1").unwrap();
        let l = &p.sahneler[0].katmanlar;
        let gy = l.iter().find(|k| k.id == "gy").expect("gy yok");
        let bilgi = gy.koy.as_ref().expect("koy bilgisi yok");
        // Sahne ortası ölçeği 1.0125: y_img = (400+800)/2 = 600 -> yerel 1200 -> sahne 960 + 1.0125*(1200-960) = 1203.
        let beklenen_y = 960.0 + 1.0125 * (1200.0 - 960.0);
        assert!((bilgi.ayak[0] - 540.0).abs() < 1e-3, "{:?}", bilgi.ayak);
        assert!((bilgi.ayak[1] - beklenen_y).abs() < 1e-3, "{:?} beklenen {beklenen_y}", bilgi.ayak);
        assert_eq!(bilgi.zemin, "varliklar/bg.png");
        assert_eq!(bilgi.pozlar, vec!["varliklar/dur.png".to_string()]);
        let golge = l.iter().find(|k| k.id == bilgi.golge.clone().unwrap()).expect("gölge katmanı yok");
        assert!(matches!(golge.icerik, Icerik::Duz { .. }));
        // Kutu yüksekliği 150 resim px; boy 150 * 2.025 = 303.75 -> ölçek 2.025; resim 202.5 x 405.
        let Icerik::Resim { w, h, .. } = &gy.icerik else { panic!() };
        // Kutu sınırı poz::oku'ya göre uç pikselleri sayabilir (150 ya da 151 satır): ölçeği resimden al.
        let o = *w as f64 / 100.0;
        assert!((*h as f64 - 200.0 * o).abs() < 1e-3 && (o - 2.025).abs() < 0.03, "{w}x{h}");
        // Ayak noktası resmin ayağına oturur: x,y = ayak - yerel ayak (ayak y'si poz kartından, 189..190).
        assert!((gy.x.deger(0.0) - (540.0 - 50.0 * o)).abs() < 1.5 * o, "x {}", gy.x.deger(0.0));
        assert!((gy.y.deger(0.0) - (beklenen_y - 190.0 * o)).abs() < 1.5 * o, "y {}", gy.y.deger(0.0));
        // Ayakta poz: nefes davranışı var.
        assert!(gy.davranislar.iter().any(|d| matches!(d, Davranis::Hareket { ad, .. } if ad == "nefes")));
    }

    #[test]
    fn koy_ayna_ve_coklu_poz() {
        let d = Deneme::yeni();
        arka_hazirla(&d, 540, 960, true);
        poz_ekle(&d, "a.png", 100, 200, [20, 50, 80, 190], Some(1.0));
        poz_ekle(&d, "b.png", 100, 200, [30, 60, 70, 190], Some(0.5));
        let mut p = proje_kur(&d, true);
        let metin = kisa_satir(&mut p, &d, "koy c6/x a,b yer=orta derin=0.5 t=0:1.6 ayna").unwrap();
        assert!(metin.contains(crate::denetim::AYNA_UYARI), "{metin}");
        let l = &p.sahneler[0].katmanlar;
        let k = l.iter().find(|k| k.id == "x").unwrap();
        let bilgi = k.koy.as_ref().unwrap();
        assert_eq!(bilgi.pozlar.len(), 2);
        assert!(bilgi.ayna, "koy bilgisinde ayna yok");
        assert!((k.olcek_x.deger(0.0) + 1.0).abs() < 1e-9, "ayna yok");
        let Icerik::Grup { katmanlar } = &k.icerik else { panic!("grup bekleniyordu") };
        assert_eq!(katmanlar.len(), 2);
        assert!((katmanlar[0].opaklik.deger(0.4) - 1.0).abs() < 1e-9);
        assert!((katmanlar[0].opaklik.deger(1.2) - 0.0).abs() < 1e-9);
        assert!((katmanlar[1].opaklik.deger(0.4) - 0.0).abs() < 1e-9);
        assert!((katmanlar[1].opaklik.deger(1.2) - 1.0).abs() < 1e-9);
        // t dışında karakter görünmez.
        assert!((k.opaklik.deger(2.0) - 0.0).abs() < 1e-9);
    }

    #[test]
    fn koy_duragan_poz_2_5_sn_kalabilir_ve_nefes_alir() {
        let d = Deneme::yeni();
        arka_hazirla(&d, 540, 960, true);
        poz_ekle(&d, "diz.png", 100, 200, [30, 40, 70, 190], Some(0.9));
        poz_ekle(&d, "otur.png", 100, 200, [30, 40, 70, 190], Some(1.0));
        let mut p = proje_kur(&d, true);
        kisa_satir(&mut p, &d, "koy c6/x diz t=0:2.4").unwrap();
        let k = p.sahneler[0].katmanlar.iter().find(|k| k.id == "x").unwrap();
        assert!(k.davranislar.iter().any(|d| matches!(d, Davranis::Hareket { ad, .. } if ad == "nefes")), "durağan pozda nefes yok");
        // Adı durağan sayılan poz oran 1 olsa da 2,5 sn kalabilir.
        kisa_satir(&mut p, &d, "koy c6/y otur t=0:2.4 yer=0.3").unwrap();
        let k = p.sahneler[0].katmanlar.iter().find(|k| k.id == "y").unwrap();
        assert!(k.davranislar.iter().any(|d| matches!(d, Davranis::Hareket { ad, .. } if ad == "nefes")), "otur pozunda nefes yok");
        let e = kisa_satir(&mut p, &d, "koy c6/z diz t=0:2.6 yer=0.7").unwrap_err().to_string();
        assert!(e.contains("poz 2,5 sn'yi geçiyor, ikinci poz ekle ya da t'yi kısalt"), "{e}");
    }

    #[test]
    fn koy_hatalari_oneri_verir() {
        let d = Deneme::yeni();
        arka_hazirla(&d, 540, 960, true);
        poz_ekle(&d, "dur.png", 100, 200, [30, 40, 70, 190], Some(1.0));
        poz_ekle(&d, "yatis.png", 200, 200, [10, 140, 190, 190], None);
        let mut p = proje_kur(&d, true);

        // oran bilinmiyor.
        let e = kisa_satir(&mut p, &d, "koy c6/y yatis").unwrap_err().to_string();
        assert!(e.contains("yatis.png.poz.json içine oran yaz"), "{e}");
        // tek poz 1 sn'yi geçiyor.
        let e = kisa_satir(&mut p, &d, "koy c6/y dur t=0:1.5").unwrap_err().to_string();
        assert!(e.contains("poz 1 sn'yi geçiyor, ikinci poz ekle ya da t'yi kısalt"), "{e}");
        // sağ kenardan taşma önerisi.
        let e = kisa_satir(&mut p, &d, "koy c6/y dur t=0:1 yer=1.0 derin=0.5 boy=2.0").unwrap_err().to_string();
        assert!(e.contains("sağ kenardan") && e.contains("yer=") && e.contains("taşıyor"), "{e}");
        // yasak bölge (üst sol; x 0..135, y 0..400 resim pikseli -> derin 0 civarı) ve öneri.
        let e = kisa_satir(&mut p, &d, "koy c6/y dur t=0:1 yer=0.15 derin=0.0").unwrap_err().to_string();
        assert!(e.contains("yasak") && e.contains("derin="), "{e}");
        // altyazı bölgesi.
        poz_ekle(&d, "uzun.png", 100, 400, [30, 20, 70, 390], Some(1.0));
        let e = kisa_satir(&mut p, &d, "koy c6/y uzun t=0:1 derin=1.0 boy=0.5").unwrap_err().to_string();
        assert!(e.contains("altyazı bölgesine giriyor") && e.contains("dene"), "{e}");
    }

    #[test]
    fn koy_ortusme_bos_yer_onerir() {
        let d = Deneme::yeni();
        arka_hazirla(&d, 540, 960, true);
        poz_ekle(&d, "dur.png", 100, 200, [20, 40, 80, 190], Some(1.0));
        let mut p = proje_kur(&d, true);
        kisa_satir(&mut p, &d, "koy c6/a dur yer=0.5 derin=0.5 t=0:1").unwrap();
        let e = kisa_satir(&mut p, &d, "koy c6/b dur yer=0.5 derin=0.5 t=0:1").unwrap_err().to_string();
        assert!(e.contains("'a' karakteriyle") && e.contains("örtüşüyor") && e.contains("yer="), "{e}");
        // Önerilen yer gerçekten kurulabilir olmalı.
        let oneri = e
            .split("Boş yer dene: yer=")
            .nth(1)
            .and_then(|s| s.split(|c: char| !c.is_ascii_digit() && c != '.').next())
            .unwrap_or("0.4")
            .trim_end_matches('.');
        let satir = format!("koy c6/b dur t=0:1 yer={oneri} derin=0.5");
        kisa_satir(&mut p, &d, &satir).unwrap_or_else(|h| panic!("öneri çalışmadı ({satir}): {h}"));
    }

    #[test]
    fn koy_zaman_disi_ortusmez() {
        let d = Deneme::yeni();
        arka_hazirla(&d, 540, 960, true);
        poz_ekle(&d, "dur.png", 100, 200, [20, 40, 80, 190], Some(1.0));
        let mut p = proje_kur(&d, true);
        kisa_satir(&mut p, &d, "koy c6/a dur yer=0.5 derin=0.5 t=0:1").unwrap();
        kisa_satir(&mut p, &d, "koy c6/b dur yer=0.5 derin=0.5 t=2:3").unwrap();
    }

    #[test]
    fn koy_guncelleme_golgeyi_yeniler() {
        let d = Deneme::yeni();
        arka_hazirla(&d, 540, 960, true);
        poz_ekle(&d, "dur.png", 100, 200, [30, 40, 70, 190], Some(1.0));
        let mut p = proje_kur(&d, true);
        kisa_satir(&mut p, &d, "koy c6/gy dur t=0:1").unwrap();
        kisa_satir(&mut p, &d, "koy c6/gy dur t=0:1 yer=0.4 golge=yok").unwrap();
        let l = &p.sahneler[0].katmanlar;
        assert!(l.iter().all(|k| k.id != "gy_g"), "eski gölge kaldı");
        let gy = l.iter().find(|k| k.id == "gy").unwrap();
        assert!(gy.koy.as_ref().unwrap().golge.is_none());
    }

    #[test]
    fn zemin_cerceve_varsayilan_olarak_uygulanir() {
        let d = Deneme::yeni();
        arka_hazirla(&d, 540, 960, false);
        let hm = serde_json::json!({
            "tur": "kenar",
            "ayak": {"y_arka": 100, "y_on": 180, "x": [0, 108]},
            "boy": {"arka": 60, "on": 100},
            "yasak": [],
            "cerceve": {"x": 540, "y": 640, "olcek0": 1.6, "olcek1": 1.64}
        });
        std::fs::write(harita::yan_yol(&d.kok.join("varliklar").join("bg.png")), serde_json::to_string(&hm).unwrap()).unwrap();
        let mut p = Proje::bos("d", 1080, 1920, 30.0);
        kisa_satir(&mut p, &d, "sahne a 2\nzemin a varliklar/bg.png").unwrap();
        let k = &p.sahneler[0].katmanlar[0];
        assert_eq!(k.id, "arka");
        assert!((k.x.deger(0.0) - 0.0).abs() < 1e-6, "x {}", k.x.deger(0.0));
        assert!((k.y.deger(0.0) + 320.0).abs() < 1e-6, "y {}", k.y.deger(0.0));
        assert!((k.olcek_x.deger(0.0) - 1.6).abs() < 1e-9);
        assert!((k.olcek_x.deger(2.0) - 1.64).abs() < 1e-9);
        assert!((k.merkez[0] - 540.0).abs() < 1e-6 && (k.merkez[1] - 960.0).abs() < 1e-6);
    }

    #[test]
    fn koy_cizgi_bas_uyarisi_verir() {
        let d = Deneme::yeni();
        arka_hazirla(&d, 540, 960, false);
        let hm = serde_json::json!({
            "tur": "deneme",
            "ayak": {"y_arka": 200, "y_on": 360, "x": [20, 520]},
            "boy": {"arka": 100, "on": 200},
            "yasak": [],
            "cizgiler": [145.0]
        });
        let bg = d.kok.join("varliklar").join("bg.png");
        std::fs::write(harita::yan_yol(&bg), serde_json::to_string(&hm).unwrap()).unwrap();
        poz_ekle(&d, "dur.png", 100, 200, [30, 40, 70, 190], Some(1.0));
        let mut p = Proje::bos("d", 1080, 1920, 30.0);
        kisa_satir(&mut p, &d, "sahne c6 1\nzemin c6 varliklar/bg.png").unwrap();
        let metin = kisa_satir(&mut p, &d, "koy c6/gy dur yer=0.5 derin=0.5").unwrap();
        assert!(metin.contains("arka plan çizgisi başın içinden geçiyor"), "{metin}");
        assert!(p.sahneler[0].katmanlar.iter().any(|k| k.id == "gy"), "karakter kurulmalıydı");
    }
}
