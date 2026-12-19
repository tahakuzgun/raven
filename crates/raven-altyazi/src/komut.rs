//! `raven altyazi <dosya> [--model small] [--dil tr] [--ipucu "..."] [--srt] [--vtt] [--json] [--cikti klasor]`

use crate::bicim;
use crate::bolme;
use crate::model::{Ayar, MODELLER};
use crate::stt;
use anyhow::{Context, Result, bail};
use std::io::Write as _;
use std::path::{Path, PathBuf};

pub const YARDIM: &str = "raven altyazi <dosya> [--model small] [--dil tr] [--ipucu \"Lukaku, Gianniotis\"] [--srt] [--vtt] [--json] [--cikti klasör]
  Video ya da ses dosyasından kelime zamanlı yazı çıkarır (faster-whisper, CPU, int8).
  --model tiny|base|small|medium   model (varsayılan small)
  --dil tr                         dil (varsayılan tr; auto: otomatik algıla)
  --ipucu \"...\"                    oyuncu adları gibi ipucu kelimeler (initial_prompt)
  --srt / --vtt / --json           istenen çıktılar (hiçbiri verilmezse SRT)
  --cikti <klasör>                 çıktı klasörü (varsayılan: dosyanın yanı)
  Çıktı adları: <ad>.srt, <ad>.vtt, <ad>.json
  JSON Raven karaoke biçimidir: {\"kelimeler\":[{\"w\",\"bas\",\"bitis\",\"satir_sonu\"}]}
  Hata olmadan çalışması için: pip install faster-whisper";

#[derive(Clone, Debug, PartialEq)]
pub struct KomutAyar {
    pub dosya: PathBuf,
    pub model: String,
    pub dil: String,
    pub ipucu: String,
    pub srt: bool,
    pub vtt: bool,
    pub json: bool,
    pub cikti: Option<PathBuf>,
}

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

/// Argümanları ayrıştırır; dosya yolu ve seçenekleri döndürür.
pub fn ayristir(args: &[String]) -> Result<KomutAyar> {
    let mut a: Vec<String> = args.to_vec();
    let mut srt = bayrak(&mut a, "--srt");
    let vtt = bayrak(&mut a, "--vtt");
    let json = bayrak(&mut a, "--json");
    let model = secenek(&mut a, "--model").unwrap_or_else(|| crate::model::VARSAYILAN_MODEL.to_string());
    let dil = secenek(&mut a, "--dil").unwrap_or_else(|| crate::model::VARSAYILAN_DIL.to_string());
    let ipucu = secenek(&mut a, "--ipucu").unwrap_or_default();
    let cikti = secenek(&mut a, "--cikti").map(PathBuf::from);
    if let Some(x) = a.iter().find(|x| x.starts_with('-')) {
        bail!("bilinmeyen seçenek: {x}\n{YARDIM}");
    }
    let dosya = a.first().cloned().context("dosya ver: raven altyazi <dosya> [--model small] [--dil tr] [--ipucu \"...\"] [--srt] [--vtt] [--json] [--cikti klasör]")?;
    if a.len() > 1 {
        bail!("fazla argüman: {}", a[1..].join(" "));
    }
    if !MODELLER.contains(&model.as_str()) {
        bail!("bilinmeyen model: {model}. Seçenekler: {}", MODELLER.join(", "));
    }
    if !srt && !vtt && !json {
        srt = true;
    }
    Ok(KomutAyar { dosya: PathBuf::from(dosya), model, dil, ipucu, srt, vtt, json, cikti })
}

/// `raven altyazi` komutu. `args` "altyazi"dan sonraki argümanlardır.
pub fn komut(args: &[String]) -> Result<String> {
    match args.first().map(String::as_str) {
        None => return Ok(format!("{YARDIM}\n")),
        Some("yardim" | "--yardim" | "-h" | "help") => return Ok(format!("{YARDIM}\n")),
        _ => {}
    }
    let ayar = ayristir(args)?;
    let dosya = ayar.dosya.clone();
    if !dosya.is_file() {
        bail!("dosya yok: {}", dosya.display());
    }
    let mut son_yuzde = -1i64;
    let cagri = Ayar { model: ayar.model.clone(), dil: ayar.dil.clone(), ipucu: ayar.ipucu.clone() };
    let sonuc = stt::calistir(&dosya, &cagri, |y| {
        let p = y.floor() as i64;
        if p != son_yuzde {
            son_yuzde = p;
            eprint!("\rilorleme: %{p:3}");
            let _ = std::io::stderr().flush();
        }
    })?;
    if son_yuzde >= 0 {
        eprintln!();
    }

    let satirlar = bolme::satirlar_uret(&sonuc.kelimeler);
    let klasor = ayar.cikti.clone().unwrap_or_else(|| {
        dosya
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    });
    std::fs::create_dir_all(&klasor).with_context(|| format!("çıktı klasörü açılamadı: {}", klasor.display()))?;
    let stem = dosya.file_stem().and_then(|s| s.to_str()).unwrap_or("altyazi");
    let sure = if sonuc.sure > 0.0 { sonuc.sure } else { satirlar.last().map_or(0.0, |s| s.son) };
    let mut yazi = format!(
        "{}: {:.2} sn, {} satır, model {}, dil {}\n",
        dosya.display(),
        sure,
        satirlar.len(),
        sonuc.model,
        sonuc.dil.as_deref().unwrap_or("?")
    );
    if satirlar.is_empty() {
        yazi.push_str("uyarı: hiç kelime bulunamadı; çıktı dosyaları boş\n");
    }
    let hedefler: Vec<(&str, String)> = [
        (ayar.srt.then_some(("srt", bicim::srt_yaz(&satirlar)))),
        (ayar.vtt.then_some(("vtt", bicim::vtt_yaz(&satirlar)))),
        (ayar.json.then_some(("json", bicim::json_yaz(&satirlar, sure, sonuc.dil.as_deref(), &sonuc.model)))),
    ]
    .into_iter()
    .flatten()
    .collect();
    for (uzanti, icerik) in hedefler {
        let hedef = klasor.join(format!("{stem}.{uzanti}"));
        if hedef == dosya {
            bail!("çıktı kaynağın üstüne yazılamaz: {}", hedef.display());
        }
        std::fs::write(&hedef, icerik.as_bytes()).with_context(|| format!("yazılamadı: {}", hedef.display()))?;
        yazi.push_str(&format!("  -> {} ({}, {} bayt)\n", hedef.display(), uzanti.to_uppercase(), icerik.len()));
    }
    Ok(yazi)
}

#[cfg(test)]
mod test {
    use super::*;

    fn arg(ler: &[&str]) -> Vec<String> {
        ler.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn varsayilan_ayar_srt_ve_tr_small() {
        let a = ayristir(&arg(&["klip.mp4"])).unwrap();
        assert_eq!(a.dosya, PathBuf::from("klip.mp4"));
        assert_eq!(a.model, "small");
        assert_eq!(a.dil, "tr");
        assert!(a.srt);
        assert!(!a.vtt && !a.json);
        assert!(a.ipucu.is_empty());
    }

    #[test]
    fn secenekler_ve_bayraklar_okunur() {
        let a = ayristir(&arg(&["klip.mp4", "--model", "base", "--dil", "en", "--ipucu", "Lukaku, Gianniotis", "--vtt", "--json", "--cikti", "cikti_klasoru"])).unwrap();
        assert_eq!(a.model, "base");
        assert_eq!(a.dil, "en");
        assert_eq!(a.ipucu, "Lukaku, Gianniotis");
        assert!(!a.srt && a.vtt && a.json);
        assert_eq!(a.cikti, Some(PathBuf::from("cikti_klasoru")));
    }

    #[test]
    fn bilinmeyen_model_reddedilir() {
        let e = ayristir(&arg(&["klip.mp4", "--model", "dev"])).unwrap_err();
        assert!(format!("{e}").contains("bilinmeyen model"));
    }

    #[test]
    fn bilinmeyen_secenek_reddedilir() {
        let e = ayristir(&arg(&["klip.mp4", "--hizli"])).unwrap_err();
        assert!(format!("{e}").contains("bilinmeyen seçenek"));
    }

    #[test]
    fn dosya_yoksa_ayristir_hata_verir() {
        assert!(ayristir(&arg(&["--srt"])).is_err());
    }

    #[test]
    fn yardim_istendiginde_yardim_doner() {
        let y = komut(&arg(&["--yardim"])).unwrap();
        assert!(y.contains("raven altyazi"));
    }
}
