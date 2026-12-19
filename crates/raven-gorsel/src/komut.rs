//! `raven gorsel` komut satırı: sıkıştır, dönüştür, anahtarla, kes.

use crate::anahtarla;
use crate::donustur::{self, DonusturAyar};
use crate::kes::{self, KesAyar, KesilenFigur};
use crate::resim::{self, Bicim};
use crate::sikistir::{self, SikistirmaAyar};
use anyhow::{Context, Result, bail};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

pub const YARDIM: &str = "raven gorsel <islem> ...
  sikistir <dosya|klasör>... [--seviye 0..6] [--metadata-koru] [--cikti <klasör>] [--yerinde]
                                        PNG'leri oxipng ile kayıpsız sıkıştırır, önce/sonra ve kazanç yüzdeler
  donustur <dosya|klasör>... [--bicim png|jpg|webp] [--kalite 1..100] [--boyut N] [--yuzde N] [--cikti <klasör>]
                                        png/jpg/webp arası dönüştürür, Lanczos ile boyutlandırır
  anahtarla <dosya|klasör>... [--cikti <klasör>] [--onek <önek>] [--kirpma]
                                        magenta zemini saydam yapar, despill + adacık temizliği + sıkı kırpma
  kes <sayfa>... [--onek <önek>] [--sablon \"{onek}{no}\"] [--boy 900] [--bosluk N] [--cikti <klasör>] [--json]
                                        sayfadaki figürleri bağlı bileşenle bulup ayrı dosyalara keser, poz kartı denetler";

fn secenek(a: &mut Vec<String>, ad: &str) -> Option<String> {
    let i = a.iter().position(|x| x == ad)?;
    let v = a.get(i + 1).cloned();
    a.drain(i..(i + 2).min(a.len()));
    v
}

fn bayrak(a: &mut Vec<String>, ad: &str) -> bool {
    let n = a.len();
    a.retain(|x| x != ad);
    n != a.len()
}

/// `raven gorsel` alt komutları. `args` "gorsel"den sonraki argümanlardır.
pub fn komut(args: &[String]) -> Result<String> {
    let mut a: Vec<String> = args.to_vec();
    let Some(islem) = a.first().cloned() else {
        return Ok(format!("{YARDIM}\n"));
    };
    a.remove(0);
    match islem.as_str() {
        "sikistir" => sikistir(&mut a),
        "donustur" => donustur(&mut a),
        "anahtarla" => anahtarla(&mut a),
        "kes" => kes(&mut a),
        "yardim" | "--yardim" | "-h" | "help" => Ok(format!("{YARDIM}\n")),
        x => bail!("bilinmeyen görsel işlemi: {x}\n{YARDIM}"),
    }
}

fn dosya_adi(yol: &Path) -> String {
    yol.file_name().and_then(|s| s.to_str()).unwrap_or("resim").to_string()
}

fn kok(yol: &Path) -> String {
    yol.file_stem().and_then(|s| s.to_str()).unwrap_or("resim").to_string()
}

fn sikistir(a: &mut Vec<String>) -> Result<String> {
    let seviye = match secenek(a, "--seviye") {
        Some(s) => s.parse::<u8>().with_context(|| format!("seviye sayı değil: {s}"))?,
        None => 2,
    };
    if seviye > 6 {
        bail!("seviye 0..6 olmalı: {seviye}");
    }
    let metadata_koru = bayrak(a, "--metadata-koru");
    let yerinde = bayrak(a, "--yerinde");
    let cikti = secenek(a, "--cikti").map(PathBuf::from);
    if yerinde && cikti.is_some() {
        bail!("--yerinde ile --cikti birlikte verilmez");
    }
    let girdiler = a.clone();
    let tumu = resim::yollari_topla(&girdiler)?;
    let dosyalar: Vec<PathBuf> = tumu
        .into_iter()
        .filter(|p| p.extension().and_then(|s| s.to_str()).map(|s| s.eq_ignore_ascii_case("png")).unwrap_or(false))
        .collect();
    if dosyalar.is_empty() {
        bail!("sıkıştırılacak PNG dosyası yok");
    }
    let ayar = SikistirmaAyar { seviye, metadata_temizle: !metadata_koru };
    let hedef_yolu = |kaynak: &Path| -> PathBuf {
        if yerinde {
            kaynak.to_path_buf()
        } else if let Some(d) = &cikti {
            resim::cakismayan_yol(d.join(dosya_adi(kaynak)), kaynak)
        } else {
            kaynak.with_file_name(format!("{}_sikistir.png", kok(kaynak)))
        }
    };
    let sonuclar = sikistir::sikistir_toplu(&dosyalar, &hedef_yolu, &ayar);
    let mut s = String::new();
    let (mut basarili, mut hata, mut toplam_once, mut toplam_sonra) = (0usize, 0usize, 0u64, 0u64);
    for (kaynak, r) in dosyalar.iter().zip(sonuclar) {
        match r {
            Ok(x) => {
                basarili += 1;
                toplam_once += x.once;
                toplam_sonra += x.sonra;
                let _ = writeln!(
                    s,
                    "{}: {} -> {} bayt (%{:.1} kazanç) -> {}",
                    kaynak.display(),
                    x.once,
                    x.sonra,
                    x.kazanc,
                    x.cikti.display()
                );
            }
            Err(e) => {
                hata += 1;
                let _ = writeln!(s, "{}: hata: {e:#}", kaynak.display());
            }
        }
    }
    let kazanc = if toplam_once > 0 { (1.0 - toplam_sonra as f64 / toplam_once as f64) * 100.0 } else { 0.0 };
    let _ = writeln!(
        s,
        "{basarili} dosya sıkıştırıldı{}: {toplam_once} -> {toplam_sonra} bayt, %{kazanc:.1} kazanç (seviye {seviye})",
        if hata > 0 { format!(", {hata} hata") } else { String::new() }
    );
    Ok(s)
}

fn donustur(a: &mut Vec<String>) -> Result<String> {
    let bicim = match secenek(a, "--bicim") {
        Some(s) => s.parse::<Bicim>()?,
        None => Bicim::Webp,
    };
    let kalite = match secenek(a, "--kalite") {
        Some(s) => s.parse::<u8>().with_context(|| format!("kalite sayı değil: {s}"))?,
        None => 90,
    };
    if !(1..=100).contains(&kalite) {
        bail!("kalite 1..100 olmalı: {kalite}");
    }
    let boyut = match secenek(a, "--boyut") {
        Some(s) => Some(s.parse::<u32>().with_context(|| format!("boyut sayı değil: {s}"))?),
        None => None,
    };
    if boyut == Some(0) {
        bail!("boyut 0 olamaz");
    }
    let yuzde = match secenek(a, "--yuzde") {
        Some(s) => Some(s.parse::<f32>().with_context(|| format!("yüzde sayı değil: {s}"))?),
        None => None,
    };
    if yuzde.is_some_and(|y| !(y > 0.0)) {
        bail!("yüzde sıfırdan büyük olmalı");
    }
    let cikti = secenek(a, "--cikti").map(PathBuf::from);
    let girdiler = a.clone();
    let dosyalar = resim::yollari_topla(&girdiler)?;
    if dosyalar.is_empty() {
        bail!("dönüştürülecek resim yok");
    }
    let ayar = DonusturAyar { bicim, kalite, boyut, yuzde };
    let hedef_yolu = |kaynak: &Path| -> PathBuf {
        let ad = format!("{}.{}", kok(kaynak), bicim.uzanti());
        if let Some(d) = &cikti {
            resim::cakismayan_yol(d.join(ad), kaynak)
        } else {
            let yeni = format!("{}_donus.{}", kok(kaynak), bicim.uzanti());
            resim::cakismayan_yol(kaynak.with_file_name(yeni), kaynak)
        }
    };
    let sonuclar = donustur::donustur_toplu(&dosyalar, &hedef_yolu, &ayar);
    let mut s = String::new();
    let (mut basarili, mut hata) = (0usize, 0usize);
    for (kaynak, r) in dosyalar.iter().zip(sonuclar) {
        match r {
            Ok(x) => {
                basarili += 1;
                let _ = writeln!(
                    s,
                    "{}: {}x{} -> {}x{} {} ({} bayt) -> {}",
                    kaynak.display(),
                    x.once_boyut[0],
                    x.once_boyut[1],
                    x.sonra_boyut[0],
                    x.sonra_boyut[1],
                    x.bicim.ad(),
                    x.bayt,
                    x.cikti.display()
                );
            }
            Err(e) => {
                hata += 1;
                let _ = writeln!(s, "{}: hata: {e:#}", kaynak.display());
            }
        }
    }
    let _ = writeln!(
        s,
        "{basarili} resim {} biçimine dönüştürüldü{}",
        bicim.ad(),
        if hata > 0 { format!(", {hata} hata") } else { String::new() }
    );
    Ok(s)
}

fn anahtarla(a: &mut Vec<String>) -> Result<String> {
    let cikti = secenek(a, "--cikti").map(PathBuf::from);
    let onek = secenek(a, "--onek").unwrap_or_default();
    let kirpma = bayrak(a, "--kirpma");
    let girdiler = a.clone();
    let dosyalar = resim::yollari_topla(&girdiler)?;
    if dosyalar.is_empty() {
        bail!("anahtarlanacak resim yok");
    }
    let hedef_yolu = |kaynak: &Path| -> PathBuf {
        let ad = if cikti.is_some() {
            format!("{onek}{}.png", kok(kaynak))
        } else {
            format!("{onek}{}_anahtar.png", kok(kaynak))
        };
        if let Some(d) = &cikti {
            resim::cakismayan_yol(d.join(&ad), kaynak)
        } else {
            resim::cakismayan_yol(kaynak.with_file_name(&ad), kaynak)
        }
    };
    use rayon::prelude::*;
    let sonuclar: Vec<Result<anahtarla::AnahtarlananDosya>> = dosyalar
        .par_iter()
        .map(|kaynak| {
            let hedef = hedef_yolu(kaynak);
            anahtarla::dosya_anahtarla(kaynak, &hedef, !kirpma)
        })
        .collect();
    let mut s = String::new();
    let (mut basarili, mut hata, mut m_once, mut m_sonra) = (0usize, 0usize, 0u64, 0u64);
    for (kaynak, r) in dosyalar.iter().zip(sonuclar) {
        match r {
            Ok(x) => {
                basarili += 1;
                m_once += x.magenta_once;
                m_sonra += x.magenta_sonra;
                let _ = writeln!(
                    s,
                    "{}: {}x{} -> {}x{}, magenta {} -> {} -> {}",
                    kaynak.display(),
                    x.once_boyut[0],
                    x.once_boyut[1],
                    x.sonra_boyut[0],
                    x.sonra_boyut[1],
                    x.magenta_once,
                    x.magenta_sonra,
                    x.cikti.display()
                );
            }
            Err(e) => {
                hata += 1;
                let _ = writeln!(s, "{}: hata: {e:#}", kaynak.display());
            }
        }
    }
    let _ = writeln!(
        s,
        "{basarili} resim anahtarlandı: magenta {m_once} -> {m_sonra}{}",
        if hata > 0 { format!(", {hata} hata") } else { String::new() }
    );
    Ok(s)
}

fn kes(a: &mut Vec<String>) -> Result<String> {
    let onek = secenek(a, "--onek").unwrap_or_default();
    let sablon = secenek(a, "--sablon").unwrap_or_else(|| "{onek}{no}".to_string());
    let boy = match secenek(a, "--boy") {
        Some(s) => s.parse::<u32>().with_context(|| format!("boy sayı değil: {s}"))?,
        None => 900,
    };
    if boy == 0 {
        bail!("boy 0 olamaz");
    }
    let bosluk = match secenek(a, "--bosluk") {
        Some(s) => Some(s.parse::<u32>().with_context(|| format!("boşluk sayı değil: {s}"))?),
        None => None,
    };
    let json = bayrak(a, "--json");
    let cikti = secenek(a, "--cikti").map(PathBuf::from);
    let girdiler = a.clone();
    let sayfalar = resim::yollari_topla(&girdiler)?;
    if sayfalar.is_empty() {
        bail!("kesilecek sayfa yok");
    }
    let ayar = KesAyar { onek, sablon, boy, bosluk };
    let mut hepsi: Vec<KesilenFigur> = Vec::new();
    let mut hatalar: Vec<String> = Vec::new();
    for sayfa in &sayfalar {
        let hedef_klasor = cikti
            .clone()
            .unwrap_or_else(|| sayfa.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from(".")));
        let no = hepsi.len() as u32 + 1;
        match kes::sayfa_kes(sayfa, &hedef_klasor, &ayar, no) {
            Ok(figurlar) => hepsi.extend(figurlar),
            Err(e) => hatalar.push(format!("{}: hata: {e:#}", sayfa.display())),
        }
    }
    if hepsi.is_empty() && !hatalar.is_empty() {
        bail!("{}", hatalar.join("\n"));
    }
    if json {
        let cikti_json = serde_json::json!({
            "figurlar": hepsi,
            "ozet": {
                "sayfa": sayfalar.len(),
                "figur": hepsi.len(),
                "kesik_figur": hepsi.iter().filter(|f| f.kesik).count(),
                "kesik_uyari": hepsi.iter().map(|f| f.kesikler.len()).sum::<usize>(),
                "hata": hatalar,
            }
        });
        return Ok(format!("{}\n", serde_json::to_string(&cikti_json)?));
    }
    let mut s = String::new();
    for h in &hatalar {
        let _ = writeln!(s, "{h}");
    }
    for f in &hepsi {
        if f.kesik {
            let _ = writeln!(
                s,
                "{}: {}x{} KESİK ({} uyarı) - {}",
                f.dosya.display(),
                f.boyut[0],
                f.boyut[1],
                f.kesikler.len(),
                f.kesikler.iter().map(|k| format!("{} ({} px)", k.yer, k.uzunluk)).collect::<Vec<_>>().join("; ")
            );
        } else {
            let _ = writeln!(s, "{}: {}x{} sağlam", f.dosya.display(), f.boyut[0], f.boyut[1]);
        }
        for u in &f.uyarilar {
            let _ = writeln!(s, "  uyarı: {u}");
        }
    }
    let kesik = hepsi.iter().filter(|f| f.kesik).count();
    let uyari: usize = hepsi.iter().map(|f| f.kesikler.len()).sum();
    let _ = writeln!(
        s,
        "{} sayfa, {} figür kesildi, {} KESİK uyarısı ({} figürde){}",
        sayfalar.len(),
        hepsi.len(),
        uyari,
        kesik,
        if hatalar.is_empty() { String::new() } else { format!(", {} hata", hatalar.len()) }
    );
    Ok(s)
}
