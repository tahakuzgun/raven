//! Ortak varlık deposu: `Raven Projeler/_depo`. Aynı dosya bütün projelerde tek kez durur (içerik parmak iziyle),
//! saydamlıklı `.mov` kliplerin yerine çok daha küçük saydam WebM konur. Projeler depoyu `klasorler` listesindeki
//! `../_depo` ile görür, dosya adları projede aynen kalır (yalnız parmak izi eki alır).

use anyhow::{Context, Result, bail};
use raven_model::Proje;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const DEPO_KLASORU: &str = "../_depo";

/// İçerik parmak izi (FNV-1a 64 + uzunluk). Aynı içerik aynı değeri verir.
pub fn parmak_izi(yol: &Path) -> Result<String> {
    let mut f = std::fs::File::open(yol).with_context(|| format!("dosya açılamadı: {}", yol.display()))?;
    let mut h: u64 = 0xcbf29ce484222325;
    let mut n: u64 = 0;
    let mut tampon = vec![0u8; 1 << 20];
    loop {
        let k = f.read(&mut tampon)?;
        if k == 0 {
            break;
        }
        for b in &tampon[..k] {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x100000001b3);
        }
        n += k as u64;
    }
    Ok(format!("{h:016x}{n:x}").chars().take(12).collect())
}

#[cfg(windows)]
fn dusuk_oncelik(k: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    k.creation_flags(0x0800_0000 | 0x0000_0040) // pencere yok + boşta öncelik
}
#[cfg(not(windows))]
fn dusuk_oncelik(k: &mut Command) -> &mut Command {
    k
}

/// Videonun piksel biçimi (örn. "rgba", "yuva420p", "yuv420p"); okunamazsa None.
fn piksel_bicimi(yol: &Path) -> Option<String> {
    let c = dusuk_oncelik(&mut Command::new("ffprobe"))
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=pix_fmt", "-of", "csv=p=0"])
        .arg(yol)
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&c.stdout).trim().to_string();
    (!s.is_empty()).then_some(s)
}

fn saydam_mi(pix: &str) -> bool {
    ["rgba", "bgra", "argb", "abgr", "yuva", "gbrap", "ya8", "pal8"].iter().any(|a| pix.contains(a))
}

/// Depoya girerken dosya WebM'e çevrilir mi: saydamlı `.mov`/`.avi`/`.mkv`.
fn cevrilecek_mi(yol: &Path) -> bool {
    let u = yol.extension().and_then(|a| a.to_str()).unwrap_or("").to_lowercase();
    matches!(u.as_str(), "mov" | "avi" | "mkv") && piksel_bicimi(yol).is_some_and(|p| saydam_mi(&p))
}

/// Saydam videoyu VP9 alfalı WebM'e çevirir (2 iş parçacığı, boşta öncelik).
fn webm_yap(kaynak: &Path, hedef: &Path) -> Result<()> {
    let gecici = hedef.with_extension("yazilyor.webm");
    let d = dusuk_oncelik(&mut Command::new("ffmpeg"))
        .args(["-y", "-v", "error", "-nostdin", "-threads", "2", "-i"])
        .arg(kaynak)
        .args(["-an", "-c:v", "libvpx-vp9", "-pix_fmt", "yuva420p", "-crf", "30", "-b:v", "0", "-row-mt", "1", "-auto-alt-ref", "0"])
        .arg(&gecici)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()?;
    if !d.status.success() {
        let _ = std::fs::remove_file(&gecici);
        bail!("WebM çevirme başarısız ({}): {}", kaynak.display(), String::from_utf8_lossy(&d.stderr).trim());
    }
    std::fs::rename(&gecici, hedef)?;
    Ok(())
}

/// Depo klasörü: proje klasörünün yanındaki `_depo`.
pub fn depo_dizini(proje_dizini: &Path) -> PathBuf {
    proje_dizini.parent().unwrap_or(proje_dizini).join("_depo")
}

/// Dosyayı depoya koyar (varsa yeniden koymaz) ve projede geçecek adı döndürür. Sonuç: (ad, kazanç bayt).
pub fn depoya_al(proje_dizini: &Path, kaynak: &Path) -> Result<(String, i64)> {
    let depo = depo_dizini(proje_dizini);
    std::fs::create_dir_all(&depo)?;
    let govde = kaynak.file_stem().and_then(|a| a.to_str()).unwrap_or("dosya");
    let uzanti = kaynak.extension().and_then(|a| a.to_str()).unwrap_or("").to_lowercase();
    let iz = parmak_izi(kaynak)?;
    let boyut = std::fs::metadata(kaynak)?.len() as i64;
    let webm = cevrilecek_mi(kaynak);
    let son_uzanti = if webm { "webm".to_string() } else { uzanti };
    let ad = if son_uzanti.is_empty() { format!("{govde}_{iz}") } else { format!("{govde}_{iz}.{son_uzanti}") };
    let hedef = depo.join(&ad);
    if hedef.exists() {
        return Ok((ad, boyut)); // aynı içerik zaten depoda
    }
    if webm {
        webm_yap(kaynak, &hedef)?;
    } else {
        let gecici = hedef.with_extension("yazilyor");
        std::fs::copy(kaynak, &gecici)?;
        std::fs::rename(&gecici, &hedef)?;
    }
    let yeni = std::fs::metadata(&hedef)?.len() as i64;
    Ok((ad, boyut - yeni))
}

/// Projenin `klasorler` listesine depoyu ekler.
pub fn depoyu_bagla(p: &mut Proje) {
    if !p.klasorler.iter().any(|k| k == DEPO_KLASORU) {
        p.klasorler.push(DEPO_KLASORU.into());
    }
}

fn dosyalar(kok: &Path, cikti: &mut Vec<PathBuf>) {
    let Ok(oku) = std::fs::read_dir(kok) else { return };
    for e in oku.flatten() {
        let y = e.path();
        if y.is_dir() {
            dosyalar(&y, cikti);
        } else {
            cikti.push(y);
        }
    }
}

fn degistir(v: &mut serde_json::Value, esle: &HashMap<String, String>) -> usize {
    match v {
        serde_json::Value::String(s) => {
            let temiz = s.replace('\\', "/");
            let anahtar = temiz.strip_prefix("varliklar/").unwrap_or(&temiz).to_string();
            if let Some(yeni) = esle.get(&anahtar) {
                *s = yeni.clone();
                return 1;
            }
            0
        }
        serde_json::Value::Array(a) => a.iter_mut().map(|x| degistir(x, esle)).sum(),
        serde_json::Value::Object(o) => o.values_mut().map(|x| degistir(x, esle)).sum(),
        _ => 0,
    }
}

/// Var olan projenin `varliklar` klasörünü depoya taşır. `uygula` yanlışsa yalnız ne olacağını yazar.
/// Eski dosya yalnız proje dosyasında değişmiş ve başka hiçbir yerde (betik, veri json'u) anılmıyorsa silinir.
pub fn proje_depola(proje_dosyasi: &Path, uygula: bool) -> Result<String> {
    let dizin = proje_dosyasi.parent().context("proje klasörü yok")?;
    let mut proje = Proje::oku(proje_dosyasi)?;
    let var = dizin.join("varliklar");
    let mut liste = vec![];
    dosyalar(&var, &mut liste);
    let mut ozet = String::new();
    let mut esle: HashMap<String, String> = HashMap::new();
    let mut kazanc: i64 = 0;
    let mut eski_toplam: i64 = 0;
    for f in &liste {
        let goreli = f.strip_prefix(&var)?.to_string_lossy().replace('\\', "/");
        let boyut = std::fs::metadata(f)?.len() as i64;
        eski_toplam += boyut;
        if !uygula {
            let n = cevrilecek_mi(f);
            let iz = parmak_izi(f)?;
            let depoda = depo_dizini(dizin).join(format!("{}_{iz}.{}", f.file_stem().and_then(|a| a.to_str()).unwrap_or(""), if n { "webm".into() } else { f.extension().and_then(|a| a.to_str()).unwrap_or("").to_lowercase() }));
            if depoda.exists() {
                kazanc += boyut;
            } else if n {
                ozet += &format!("çevrilecek (saydam klip): {goreli} ({:.1} MB)\n", boyut as f64 / 1e6);
            }
            continue;
        }
        let (ad, k) = depoya_al(dizin, f)?;
        kazanc += k;
        esle.insert(goreli, ad);
    }
    if !uygula {
        return Ok(format!("{ozet}{} dosya, {:.0} MB. Depoda zaten bulunanlar yüzünden en az {:.0} MB azalır; saydam klipler çevrilince çok daha fazla. Uygulamak için --uygula\n", liste.len(), eski_toplam as f64 / 1e6, kazanc as f64 / 1e6));
    }

    // Projeyi yeniden yaz (yedek alarak).
    let yedek = proje_dosyasi.with_extension("json.yedek");
    if !yedek.exists() {
        std::fs::copy(proje_dosyasi, &yedek)?;
    }
    let mut deger = serde_json::to_value(&proje)?;
    let sayi = degistir(&mut deger, &esle);
    let mut yeni: Proje = serde_json::from_value(deger)?;
    depoyu_bagla(&mut yeni);
    yeni.yaz(proje_dosyasi)?;

    // Diğer metin dosyalarında anılan eski adlar korunur.
    let mut baska = String::new();
    let mut tum = vec![];
    dosyalar(dizin, &mut tum);
    for y in tum {
        if y.starts_with(&var) || y == *proje_dosyasi || y.ends_with("raven.json.yedek") {
            continue;
        }
        let u = y.extension().and_then(|a| a.to_str()).unwrap_or("").to_lowercase();
        if matches!(u.as_str(), "json" | "rs" | "wgsl" | "txt" | "md") {
            if let Ok(m) = std::fs::read_to_string(&y) {
                baska.push_str(&m.replace('\\', "/"));
            }
        }
    }
    let (mut silindi, mut kaldi, mut bosalan) = (0usize, 0usize, 0i64);
    for f in &liste {
        let goreli = f.strip_prefix(&var)?.to_string_lossy().replace('\\', "/");
        let (ad, _) = (esle.get(&goreli).cloned().unwrap_or_default(), 0);
        if ad.is_empty() || !depo_dizini(dizin).join(&ad).exists() {
            kaldi += 1;
            continue;
        }
        if baska.contains(&goreli) {
            kaldi += 1;
            continue;
        }
        bosalan += std::fs::metadata(f)?.len() as i64;
        std::fs::remove_file(f)?;
        silindi += 1;
    }
    Ok(format!("{sayi} anma güncellendi, {silindi} eski dosya silindi ({:.0} MB), {kaldi} dosya kaldı (başka yerde anılıyor ya da kopyalanamadı). Yedek: {}\n", bosalan as f64 / 1e6, yedek.display()))
}
