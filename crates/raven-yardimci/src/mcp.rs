//! stdio üzerinden MCP sunucusu (JSON-RPC 2.0, satır başına bir mesaj). Claude Code ve Codex bunu
//! `raven.exe mcp` diye başlatır.

use crate::denetim::{Kucuk, Onem, Sorun, hizli, kareli};
use crate::komut::{Komut, ozet, uygula};
use anyhow::{Result, anyhow, bail};
use base64::Engine;
use raven_model::Proje;
use raven_model::oturum::{self, Git};
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

/// Sunucunun programdan istediği işler (`raven` uygular: kare çizme, derleme, render orada).
pub trait Ortam {
    /// (proje adı, kategori, dosya yolu)
    fn projeler(&mut self) -> Result<Vec<(String, String, PathBuf)>>;
    /// O anın PNG'si. genislik: 160..1920.
    fn kare_png(&mut self, proje: &Path, t: f64, genislik: u32) -> Result<Vec<u8>>;
    /// Denetim için küçük kare.
    fn kare_kucuk(&mut self, proje: &Path, t: f64) -> Result<Kucuk>;
    /// `<proje klasörü>/betik/<ad>.rs` dosyasını yazar ve derler; derleyici çıktısını döndürür.
    fn betik_yaz(&mut self, proje: &Path, ad: &str, kaynak: &str) -> Result<String>;
    /// `bas`-`son` arasından `adet` karenin tek resimlik şeridi (PNG).
    fn serit_png(&mut self, _proje: &Path, _bas: f64, _son: f64, _adet: usize, _genislik: u32) -> Result<Vec<u8>> {
        bail!("şerit desteklenmiyor")
    }
    /// Boş proje açar, dosya yolunu döndürür.
    fn yeni_proje(&mut self, _ad: &str, _dikey: bool, _kategori: &str) -> Result<PathBuf> {
        bail!("yeni proje açılamıyor")
    }
    /// MP4 render. Sonuç yolu ve süre bilgisini döndürür.
    fn aktar(&mut self, proje: &Path, bas: f64, son: Option<f64>, cikti: Option<PathBuf>) -> Result<String>;
}

/// stdin kapanana kadar çalışır. stdout'a yalnız protokol yazılır (günlük stderr'e).
pub fn sun(ortam: &mut dyn Ortam) -> Result<()> {
    calistir(ortam, std::io::stdin().lock(), std::io::stdout().lock())
}

fn calistir(ortam: &mut dyn Ortam, girdi: impl BufRead, mut cikti: impl Write) -> Result<()> {
    for satir in girdi.lines() {
        let satir = satir?;
        if satir.trim().is_empty() {
            continue;
        }
        if let Some(yanit) = yanitla(ortam, &satir) {
            writeln!(cikti, "{yanit}")?;
            cikti.flush()?;
        }
    }
    Ok(())
}

/// (JSON-RPC hata kodu, mesaj)
type Rpc = (i64, String);

/// Bir satırı yanıtlar. Bildirimler (id yok) için None döner.
fn yanitla(ortam: &mut dyn Ortam, satir: &str) -> Option<Value> {
    let Ok(m) = serde_json::from_str::<Value>(satir) else {
        return Some(hata_yaniti(Value::Null, -32700, "JSON çözülemedi".into()));
    };
    let yontem = m.get("method")?.as_str()?;
    let id = m.get("id")?.clone();
    let sonuc = match yontem {
        "initialize" => Ok(ilk_yanit(m.get("params"))),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": araclar()})),
        "tools/call" => arac_cagrisi(ortam, m.get("params").unwrap_or(&Value::Null)),
        _ => Err((-32601, format!("Bilinmeyen yöntem: {yontem}"))),
    };
    Some(match sonuc {
        Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
        Err((kod, mesaj)) => hata_yaniti(id, kod, mesaj),
    })
}

fn hata_yaniti(id: Value, kod: i64, mesaj: String) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": kod, "message": mesaj}})
}

fn ilk_yanit(params: Option<&Value>) -> Value {
    // Sürümü istemci ne söylediyse o: sunucu yalnız araç sunar, sürüm farkı önemsiz.
    let surum = params.and_then(|p| p.get("protocolVersion")).and_then(Value::as_str).unwrap_or("2024-11-05");
    json!({"protocolVersion": surum, "capabilities": {"tools": {}}, "serverInfo": {"name": "raven", "version": env!("CARGO_PKG_VERSION")}})
}

fn arac_cagrisi(ortam: &mut dyn Ortam, params: &Value) -> Result<Value, Rpc> {
    let ad = params.get("name").and_then(Value::as_str).ok_or((-32602, "Araç adı eksik".to_string()))?;
    if !araclar().as_array().is_some_and(|l| l.iter().any(|a| a["name"] == ad)) {
        return Err((-32602, format!("Bilinmeyen araç: {ad}")));
    }
    let a = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    Ok(match calis(ortam, ad, &a) {
        Ok(icerik) => json!({"content": icerik, "isError": false}),
        // Araç hatası protokol hatası değildir: isError ile model hatayı görüp düzeltebilir.
        Err(e) => json!({"content": [metin(format!("{e:#}"))], "isError": true}),
    })
}

fn metin(s: String) -> Value {
    json!({"type": "text", "text": s})
}

fn tek(s: String) -> Vec<Value> {
    vec![metin(s)]
}

fn calis(ortam: &mut dyn Ortam, ad: &str, a: &Value) -> Result<Vec<Value>> {
    Ok(match ad {
        "raven_durum" => tek(durum()),
        "raven_projeler" => tek(projeler(ortam)?),
        "raven_ozet" => {
            let p = Proje::oku(&proje_yolu(a)?)?;
            tek(ozet(&p, a.get("t").and_then(Value::as_f64)))
        }
        "raven_sahne" => tek(sahne(&proje_yolu(a)?, metin_al(a, "sahne")?)?),
        "raven_kare" => kare(ortam, &proje_yolu(a)?, a)?,
        "raven_denetle" => {
            let derin = a.get("derin").and_then(Value::as_bool).unwrap_or(false);
            tek(denetle(ortam, &proje_yolu(a)?, derin)?)
        }
        "raven_yap" => yap(ortam, a)?,
        "raven_duzenle" => tek(duzenle(&proje_yolu(a)?, a)?),
        "raven_geri_al" => tek(geri_al(&proje_yolu(a)?)?),
        "raven_git" => tek(git(&proje_yolu(a)?, a)?),
        "raven_notlar" => tek(notlar(&proje_yolu(a)?)),
        "raven_not_coz" => tek(not_coz(&proje_yolu(a)?, a)?),
        "raven_betik_yaz" => tek(betik_yaz(ortam, &proje_yolu(a)?, a)?),
        "raven_aktar" => tek(aktar(ortam, &proje_yolu(a)?, a)?),
        "raven_indir" | "raven_gorsel" | "raven_disk" | "raven_ses" | "raven_yakala" => tek(arac_komutu(ad, a)?),
        _ => bail!("Bilinmeyen araç: {ad}"),
    })
}

/// `proje` alanı verilmemişse programın o an açtığı proje.
/// Sekme araçları (indirici, görsel, disk, ses): Raven'ın kendi komut satırını alt süreç olarak çalıştırır.
fn arac_komutu(ad: &str, a: &Value) -> Result<String> {
    let komut = match ad {
        "raven_indir" => "indir",
        "raven_gorsel" => "gorsel",
        "raven_disk" => "disk",
        "raven_yakala" => "",
        _ => "ses",
    };
    let args: Vec<String> = a
        .get("argumanlar")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("argumanlar listesi eksik"))?
        .iter()
        .map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))
        .collect();
    let exe = std::env::current_exe()?;
    // Yakalama ayrı küçük programda (raven-yakala.exe, raven.exe ile aynı klasörde).
    let mut k = if komut.is_empty() {
        let yakala = exe.parent().map(|d| d.join("raven-yakala.exe")).filter(|p| p.is_file()).ok_or_else(|| anyhow::anyhow!("raven-yakala.exe bulunamadı"))?;
        std::process::Command::new(yakala)
    } else {
        let mut k = std::process::Command::new(exe);
        k.arg(komut);
        k
    };
    k.args(&args).stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        k.creation_flags(0x0800_0000);
    }
    let o = k.output()?;
    let mut s = String::from_utf8_lossy(&o.stdout).into_owned();
    let hata = String::from_utf8_lossy(&o.stderr);
    if !hata.trim().is_empty() {
        s.push_str(&format!("\n{}", hata.trim()));
    }
    // İlerleme satırları ve terminal kaçışları uzun olur: temizle, sonu kısalt.
    let s: String = s.replace("\x1b[2K", "").replace('\r', "\n");
    let satirlar: Vec<&str> = s.lines().filter(|l| !l.trim().is_empty()).collect();
    let son = if satirlar.len() > 120 { satirlar[satirlar.len() - 120..].join("\n") } else { satirlar.join("\n") };
    if !o.status.success() {
        anyhow::bail!("raven {komut} başarısız:\n{son}");
    }
    Ok(if son.is_empty() { "tamam".into() } else { son })
}

fn proje_yolu(a: &Value) -> Result<PathBuf> {
    if let Some(s) = a.get("proje").and_then(Value::as_str) {
        return Ok(PathBuf::from(s));
    }
    oturum::durum_oku().proje.ok_or_else(|| anyhow!("Açık proje yok. 'proje' alanında proje yolunu ver (raven_projeler ile listelenir)."))
}

fn metin_al<'a>(a: &'a Value, ad: &str) -> Result<&'a str> {
    a.get(ad).and_then(Value::as_str).ok_or_else(|| anyhow!("'{ad}' alanı gerekli (metin)"))
}

fn sayi_al(a: &Value, ad: &str) -> Result<f64> {
    a.get(ad).and_then(Value::as_f64).ok_or_else(|| anyhow!("'{ad}' alanı gerekli (sayı)"))
}

fn durum() -> String {
    let d = oturum::durum_oku();
    let proje = d.proje.as_deref();
    let acik_not = proje.map(|p| oturum::notlar_oku(p).iter().filter(|n| !n.cozuldu).count()).unwrap_or(0);
    let aralik = d.aralik.map(|[a, b]| format!("{a:.2}-{b:.2} sn")).unwrap_or_else(|| "yok".into());
    let ad = proje.map(|p| p.display().to_string()).unwrap_or_else(|| "açık proje yok".into());
    let bos = |s: &str| if s.is_empty() { "-".to_string() } else { s.to_string() };
    format!(
        "Proje: {ad}\nZaman: {:.2} sn ({})\nSahne: {}\nKatman: {}\nSeçili aralık: {aralik}\nAçık not: {acik_not}",
        d.t,
        if d.oynuyor { "oynuyor" } else { "durdu" },
        bos(&d.sahne),
        bos(&d.katman)
    )
}

fn projeler(ortam: &mut dyn Ortam) -> Result<String> {
    let v = ortam.projeler()?;
    if v.is_empty() {
        return Ok("Proje yok.".into());
    }
    Ok(v.iter().map(|(ad, kategori, yol)| format!("{ad} | {kategori} | {}", yol.display())).collect::<Vec<_>>().join("\n"))
}

fn sahne(yol: &Path, id: &str) -> Result<String> {
    let p = Proje::oku(yol)?;
    let s = p.sahneler.iter().find(|s| s.id == id).ok_or_else(|| anyhow!("'{id}' sahnesi yok. Sahneler: {}", crate::komut::kimlikler(p.sahneler.iter().map(|s| s.id.clone()))))?;
    Ok(serde_json::to_string_pretty(s)?)
}

fn resim(png: &[u8]) -> Value {
    json!({"type": "image", "data": base64::engine::general_purpose::STANDARD.encode(png), "mimeType": "image/png"})
}

fn mantik(a: &Value, ad: &str, varsayilan: bool) -> bool {
    a.get(ad).and_then(Value::as_bool).unwrap_or(varsayilan)
}

/// Kısa komutları uygular; değişen yerin sorunlarını ve küçük bir kare şeridini aynı yanıtta döndürür.
pub fn yap_calistir(ortam: &mut dyn Ortam, proje: Option<PathBuf>, komutlar: &str, bak: bool, goster: bool) -> Result<(String, Option<Vec<u8>>)> {
    // İlk satır `yeni "Ad" [dikey] [kategori=..]` ise önce proje açılır.
    let mut govde = komutlar.trim_start().to_string();
    let mut acilan = None;
    if govde.starts_with("yeni ") {
        let (ilk, kalan) = govde.split_once('\n').unwrap_or((govde.as_str(), ""));
        let v = crate::kisa::parcala(ilk)?;
        let ad = v.get(1).ok_or_else(|| anyhow!("yeni \"Proje adı\" [dikey] [kategori=\"Kanal/Alt\"] biçiminde yaz"))?;
        let dikey = v.iter().skip(2).any(|x| x == "dikey");
        let kategori = v.iter().skip(2).find_map(|x| x.strip_prefix("kategori=")).unwrap_or("");
        acilan = Some(ortam.yeni_proje(ad, dikey, kategori)?);
        govde = kalan.to_string();
    }
    let yol = match acilan.clone().or(proje) {
        Some(y) => y,
        None => proje_yolu(&json!({}))?,
    };
    let mut p = Proje::oku(&yol)?;
    let dizin = yol.parent().unwrap_or(Path::new(".")).to_path_buf();
    let mut metin = acilan.as_ref().map(|y| format!("Proje açıldı: {}\n", y.display())).unwrap_or_default();
    if govde.trim().is_empty() {
        return Ok((metin, None));
    }
    let projeler = ortam.projeler().unwrap_or_default();
    let bul = |ad: &str| projeler.iter().find(|(a, _, _)| a == ad).map(|(_, _, y)| y.clone());
    let sonuc = match crate::kisa::calistir(&mut p, &crate::kisa::Dis { dizin: &dizin, proje_bul: &bul }, &govde) {
        Ok(x) => x,
        Err(e) => {
            // Az önce açılan boş proje yarım kalmasın.
            if acilan.is_some() {
                let _ = std::fs::remove_dir_all(&dizin);
            }
            return Err(e);
        }
    };
    if sonuc.okuma < sonuc.islem {
        oturum::yedekle(&yol)?;
        p.yaz(&yol)?;
    }
    metin += &sonuc.metin(&p);
    let aralik = sonuc.aralik(&p);
    // Yalnız değişen sahnelerin hata ve uyarıları.
    let sorunlar: Vec<Sorun> = hizli(&p, &dizin)
        .into_iter()
        .filter(|x| x.onem != Onem::Bilgi && x.sahne.as_ref().is_some_and(|s| sonuc.dokunulan.contains(s)))
        .collect();
    for x in sorunlar.iter().take(6) {
        metin += &format!("Sorun {:.1} sn {}: {}\n", x.t, x.katman.as_deref().unwrap_or(""), x.mesaj);
    }
    let mut serit = None;
    if let Some((a, b)) = aralik {
        let b = (b - 0.05).max(a);
        if bak {
            let adet = ((b - a) / 1.2).ceil().clamp(3.0, if p.yukseklik > p.genislik { 6.0 } else { 4.0 }) as usize;
            // İlk kare giriş animasyonu bitmeden boş çıkmasın.
            match ortam.serit_png(&yol, (a + 0.6).min(b), b, adet, 960) {
                Ok(png) => serit = Some(png),
                Err(e) => metin += &format!("Kare çizilemedi: {e:#}\n"),
            }
        }
        if goster {
            oturum::git_iste(&Git { proje: yol.clone(), t: a, mesaj: String::new(), aralik: Some([a, b]), oynat: true })?;
            metin += "Pencere bu bölümü oynatıyor.\n";
        }
    }
    Ok((metin, serit))
}

fn yap(ortam: &mut dyn Ortam, a: &Value) -> Result<Vec<Value>> {
    let proje = a.get("proje").and_then(Value::as_str).map(PathBuf::from);
    let (m, serit) = yap_calistir(ortam, proje, metin_al(a, "komutlar")?, mantik(a, "bak", true), mantik(a, "goster", false))?;
    let mut v = tek(m);
    if let Some(png) = serit {
        v.push(resim(&png));
    }
    Ok(v)
}

fn kare(ortam: &mut dyn Ortam, yol: &Path, a: &Value) -> Result<Vec<Value>> {
    let t = sayi_al(a, "t")?.max(0.0);
    if let Some(son) = a.get("son").and_then(Value::as_f64) {
        let adet = a.get("adet").and_then(Value::as_u64).unwrap_or(8).clamp(2, 24) as usize;
        let png = ortam.serit_png(yol, t, son.max(t), adet, a.get("genislik").and_then(Value::as_u64).unwrap_or(1200).clamp(320, 1920) as u32)?;
        return Ok(vec![resim(&png), metin(format!("{t:.1}-{son:.1} sn, {adet} kare"))]);
    }
    let genislik = a.get("genislik").and_then(Value::as_u64).unwrap_or(960).clamp(160, 1920) as u32;
    let png = ortam.kare_png(yol, t, genislik)?;
    Ok(vec![
        json!({"type": "image", "data": base64::engine::general_purpose::STANDARD.encode(&png), "mimeType": "image/png"}),
        metin(format!("t={t:.2} sn, {genislik} px genişlik")),
    ])
}

fn denetle(ortam: &mut dyn Ortam, yol: &Path, derin: bool) -> Result<String> {
    let p = Proje::oku(yol)?;
    let dizin = yol.parent().unwrap_or(Path::new("."));
    let mut v = hizli(&p, dizin);
    if derin {
        v.extend(kareli(&p, &mut |t| ortam.kare_kucuk(yol, t), &mut |_| true));
    }
    Ok(sorun_metni(v))
}

fn sorun_metni(mut v: Vec<Sorun>) -> String {
    if v.is_empty() {
        return "Sorun bulunmadı.".into();
    }
    v.sort_by(|a, b| a.onem.cmp(&b.onem).then(a.t.total_cmp(&b.t)));
    let say = |o: Onem| v.iter().filter(|s| s.onem == o).count();
    let mut s = format!("{} sorun ({} hata, {} uyarı, {} bilgi)\n", v.len(), say(Onem::Hata), say(Onem::Uyari), say(Onem::Bilgi));
    for x in v.iter().take(80) {
        let onem = match x.onem {
            Onem::Hata => "Hata",
            Onem::Uyari => "Uyarı",
            Onem::Bilgi => "Bilgi",
        };
        let yer = x.sahne.as_deref().map(|s| format!(" (sahne {s})")).unwrap_or_default();
        s += &format!("[{onem}] {:.2} sn {}{yer}: {}\n", x.t, x.tur, x.mesaj);
    }
    if v.len() > 80 {
        s += &format!("... ve {} sorun daha\n", v.len() - 80);
    }
    s
}

fn duzenle(yol: &Path, a: &Value) -> Result<String> {
    let komutlar: Vec<Komut> = serde_json::from_value(a.get("komutlar").cloned().unwrap_or(Value::Null)).map_err(|e| anyhow!("komutlar listesi çözülemedi: {e}"))?;
    if komutlar.is_empty() {
        bail!("En az bir komut gerekli.");
    }
    oturum::yedekle(yol)?;
    let mut p = Proje::oku(yol)?;
    let mut satirlar = Vec::new();
    for (i, k) in komutlar.iter().enumerate() {
        let mesaj = uygula(&mut p, k).map_err(|e| anyhow!("{}. komut uygulanamadı, hiçbir değişiklik kaydedilmedi: {e:#}", i + 1))?;
        satirlar.push(format!("{}. {mesaj}", i + 1));
    }
    p.yaz(yol)?;
    satirlar.push(format!("Kaydedildi ({} komut).", komutlar.len()));
    Ok(satirlar.join("\n"))
}

fn geri_al(yol: &Path) -> Result<String> {
    Ok(match oturum::geri_al(yol)? {
        Some(_) => format!("Son değişiklik geri alındı. Geri alınabilecek {} adım kaldı.", oturum::yedekler(yol).len()),
        None => "Geri alınacak yedek yok.".into(),
    })
}

fn git(yol: &Path, a: &Value) -> Result<String> {
    let t = sayi_al(a, "t")?;
    let mesaj = a.get("mesaj").and_then(Value::as_str).unwrap_or("").to_string();
    let ek = if mesaj.is_empty() { String::new() } else { format!(": {mesaj}") };
    oturum::git_iste(&Git { proje: yol.to_path_buf(), t, mesaj: mesaj.clone(), aralik: None, oynat: false })?;
    Ok(format!("Ekran {t:.2} sn'ye götürülüyor{ek}."))
}

fn notlar(yol: &Path) -> String {
    let n = oturum::notlar_oku(yol);
    let acik: Vec<String> = n
        .iter()
        .filter(|k| !k.cozuldu)
        .map(|k| {
            let konum = if k.x >= 0.0 { format!(" ({:.0},{:.0})", k.x, k.y) } else { String::new() };
            format!("#{} | {:.2} sn{konum} | {}", k.id, k.t, k.metin)
        })
        .collect();
    if acik.is_empty() {
        format!("Açık not yok (çözülmüş: {}).", n.len())
    } else {
        acik.join("\n")
    }
}

fn not_coz(yol: &Path, a: &Value) -> Result<String> {
    let id = a.get("id").and_then(Value::as_u64).ok_or_else(|| anyhow!("'id' alanı gerekli (sayı)"))? as u32;
    let cevap = metin_al(a, "cevap")?;
    let mut n = oturum::notlar_oku(yol);
    let k = n.iter_mut().find(|k| k.id == id).ok_or_else(|| anyhow!("#{id} numaralı not yok"))?;
    k.cozuldu = true;
    k.cevap = cevap.to_string();
    oturum::notlar_yaz(yol, &n)?;
    Ok(format!("#{id} çözüldü olarak işaretlendi."))
}

fn betik_yaz(ortam: &mut dyn Ortam, yol: &Path, a: &Value) -> Result<String> {
    let ad = metin_al(a, "ad")?;
    if ad.is_empty() || !ad.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        bail!("'ad' yalnız harf, rakam ve _ içermeli (örn. Muhafiz1).");
    }
    let cikti = ortam.betik_yaz(yol, ad, metin_al(a, "kaynak")?)?;
    Ok(format!("betik/{ad}.rs yazıldı ve derlendi.\n{cikti}").trim_end().to_string())
}

fn aktar(ortam: &mut dyn Ortam, yol: &Path, a: &Value) -> Result<String> {
    let bas = a.get("bas").and_then(Value::as_f64).unwrap_or(0.0);
    let son = a.get("son").and_then(Value::as_f64);
    let cikti = a.get("cikti").and_then(Value::as_str).map(PathBuf::from);
    ortam.aktar(yol, bas, son, cikti)
}

fn arac(ad: &str, aciklama: &str, mut ozellik: Value, zorunlu: Value, proje: bool) -> Value {
    if proje {
        ozellik["proje"] = json!({"type": "string", "description": "Proje dosyasının tam yolu (*.raven.json). Boş bırakılırsa Taha'nın o an açık projesi kullanılır."});
    }
    let mut sema = json!({"type": "object", "properties": ozellik});
    if zorunlu.as_array().is_some_and(|l| !l.is_empty()) {
        sema["required"] = zorunlu;
    }
    json!({"name": ad, "description": aciklama, "inputSchema": sema})
}

fn sekme_araci(ad: &str, aciklama: &str) -> Value {
    arac(
        ad,
        aciklama,
        json!({"argumanlar": {"type": "array", "items": {"type": "string"}, "description": "Komutun argümanları, sırayla (ör. [\"donustur\", \"C:/a.png\", \"--bicim\", \"webp\"])."}}),
        json!(["argumanlar"]),
        false,
    )
}

fn araclar() -> Value {
    let mut v = araclar_video();
    if let Some(l) = v.as_array_mut() {
        l.push(sekme_araci(
            "raven_indir",
            "İndirici sekmesi: YouTube, Instagram, TikTok, X ve yüzlerce siteden video ya da ses indirir (yt-dlp). Argümanlar: <url> [--mp4|--mp3|--m4a|--wav] [--cozunurluk 720|1080|en] [--kalite 128|192|320] [--klasor <yol>] [--aralik 1:00-2:30] (yalnız o bölüm) [--cerez firefox|chrome|edge] (giriş isteyen site) [--liste] [--altyazi] [--resim] [--bilgi] (indirmeden başlık, süre, biçimler). 403 hatası alırsan yt-dlp eskidir; argumanlar [\"--guncelle\"] ile güncelle.",
        ));
        l.push(sekme_araci(
            "raven_gorsel",
            "Görsel sekmesi. İşlemler: sikistir <dosya|klasör>... [--seviye 0..6] [--cikti klasör] (PNG kayıpsız) | donustur <dosya|klasör>... [--bicim png|jpg|webp] [--kalite 1..100] [--boyut N] [--yuzde N] [--cikti klasör] | anahtarla <dosya|klasör>... [--cikti klasör] [--onek ö] [--kirpma] (magenta zemini saydam yapar) | kes <sayfa>... [--onek ö] [--boy 900] [--cikti klasör] [--json] (çizim sayfasından figürleri ayırır, kenara değeni KESİK diye bildirir).",
        ));
        l.push(sekme_araci(
            "raven_disk",
            "Disk sekmesi. tara <klasör> [--ilk 50] (en büyük klasör ve dosyalar) | onbellek [klasör] (bilinen önbellekler; klasör verilmezse sistem geneli) [--uygula] | kopya <klasör> (içeriği aynı dosyalar) [--uygula]. --uygula olmadan hiçbir şey silinmez; --uygula Geri Dönüşüm Kutusu'na taşır ve ancak kullanıcı açıkça isterse kullanılmalı.",
        ));
        l.push(sekme_araci(
            "raven_yakala",
            "Ekran yakalama (ShareX benzeri). ekran [--monitor N] [--cikti yol.png] | bolge x y w h [--cikti yol] | pencere (etkin pencere) | renk (imleç altındaki renk) | ocr <resim> [--dil tr-TR] (resimdeki yazı) | kayit-basla [--monitor N | --bolge x,y,w,h] [--fps 30] [--gif] [--mikrofon] [--sure sn] | kayit-dur | gecmis [--son N] | monitorler. Son satır dosya yolu. Kullanıcının ekranını yakalar: yalnız kullanıcı istediğinde kullan.",
        ));
        l.push(sekme_araci(
            "raven_ses",
            "Ses sekmesi. bilgi <dosya> [--lufs] | kes <dosya> <a> <b> [--cikti x.wav] [--fade 0.05] [--sessizlik-kirp] | normallestir <dosya> --lufs -14 [--cikti x] | donustur <dosya|klasör>... --bicim wav|mp3|m4a|ogg|flac [--kalite 192] [--kanal mono|stereo] [--cikti klasör] | konusma <dosya> [--esik -40] [--json] (konuşma bölgeleri) | dalga <dosya> [--cikti dalga.png] (dalga resmi).",
        ));
    }
    v
}

fn araclar_video() -> Value {
    json!([
        arac(
            "raven_yap",
            &format!("ASIL DÜZENLEME ARACI. Video kurarken ve değiştirirken bunu kullan: betik yazma, proje JSON'unu elle yazma. Bir sahneyi TEK çağrıda bütün olarak yaz, dönen kare şeridine bak, sonra düzeltmeleri TEK TEK yap (katman satırı ya da maç verisinde veri satırı); düzeltme için sahneyi baştan yazma. Eski videodan ornek ile örnek al, kopyalama. Yanıt yalnız değişen sahneleri, sorunlarını ve şeridi döndürür. Yanlış olursa raven_geri_al. Yeni video: ilk satır yeni \"Ad\" [dikey] [kategori=\"Kanal/Alt\"].\n\n{}", crate::kisa::YARDIM),
            json!({
                "komutlar": {"type": "string", "description": "Satır satır kısa komutlar."},
                "bak": {"type": "boolean", "default": true, "description": "Değişen yerin kare şeridini döndür."},
                "goster": {"type": "boolean", "default": false, "description": "Taha'nın penceresinde o bölümü oynat."}
            }),
            json!(["komutlar"]),
            true
        ),
        arac(
            "raven_durum",
            "Taha'nın programda şu an ne gördüğünü verir: açık proje, zaman, sahne, katman, seçili aralık, açık not sayısı. 'Burada', 'şu an', 'ekranda' denince ya da işe başlarken önce bunu kullan.",
            json!({}),
            json!([]),
            false
        ),
        arac(
            "raven_projeler",
            "Raven'da bilinen projeleri listeler (ad, kategori, dosya yolu). Hangi projeyle çalışılacağı belli değilse kullan.",
            json!({}),
            json!([]),
            false
        ),
        arac(
            "raven_ozet",
            "Projenin kısa özetini verir: süre, boyut, fps, ses izleri, sahne listesi. 't' verilirse o andaki aktif sahnelerin katmanlarını da (kimlik, tür, kaynak, x, y, ölçek, saydamlık) listeler. Düzenlemeden önce ve proje hakkında soru gelince ilk bunu kullan. Tam JSON'dan ucuzdur.",
            json!({"t": {"type": "number", "description": "Bakılacak an (sn). Verilirse aktif sahnelerin katmanları da döner."}}),
            json!([]),
            true
        ),
        arac(
            "raven_sahne",
            "Tek bir sahnenin tam JSON'unu verir (katmanlar, anahtar kareler, kamera dahil). Bir sahneyi ayrıntılı incelemek ya da düzenlemeden önce kullan.",
            json!({"sahne": {"type": "string", "description": "Sahne kimliği (id)."}}),
            json!(["sahne"]),
            true
        ),
        arac(
            "raven_kare",
            "Verilen andaki kareyi PNG resim olarak verir. 'son' verilirse t-son arasından 'adet' kare tek şeritte döner (hareketi görmek için ucuz yol). Bir sahne doğru mu, yazı okunuyor mu, renk tutuyor mu diye görmek için kullan. Her kare pahalıdır: yalnız gerektiğinde, birkaç kare ile sınırlı.",
            json!({
                "t": {"type": "number", "description": "Kare zamanı (proje saati, sn)."},
                "son": {"type": "number", "description": "Verilirse şerit: t'den buraya."},
                "adet": {"type": "integer", "minimum": 2, "maximum": 24, "description": "Şeritteki kare sayısı."},
                "genislik": {"type": "integer", "minimum": 160, "maximum": 1920, "default": 960, "description": "Görüntü genişliği (px)."}
            }),
            json!(["t"]),
            true
        ),
        arac(
            "raven_denetle",
            "Projede sorun arar. Hızlı tarama: eksik dosyalar, sahneler arası boşluk ve çakışma, boş sahneler, görünmez katmanlar, güvenli alan dışına taşan yazılar, ses boşluğu ve kısa ses dosyaları. 'derin' true ise kareleri de tarar: siyah ekran, magenta leke, 1 sn'den uzun donuk görüntü (dakikalar sürebilir). Düzenlemeden sonra ve 'sorun var mı' denince kullan.",
            json!({"derin": {"type": "boolean", "default": false, "description": "true ise kare taraması da yapılır (yavaş)."}}),
            json!([]),
            true
        ),
        arac(
            "raven_duzenle",
            DUZENLE_ACIKLAMA,
            json!({"komutlar": {
                "type": "array",
                "minItems": 1,
                "description": "Sırayla uygulanacak komutlar. Her biri 'komut' alanıyla türünü belirtir; ayrıntı açıklamada.",
                "items": {
                    "type": "object",
                    "properties": {
                        "komut": {"type": "string", "enum": ["katman_degistir", "katman_ekle", "katman_sil", "katman_sirala", "anahtar_koy", "sahne_ekle", "sahne_degistir", "sahne_sil", "sahne_kopyala", "ses_klip_ekle", "ses_klip_degistir", "ses_klip_sil", "proje_degistir"]},
                        "sahne": {"description": "Sahne kimliği (metin). sahne_ekle'de tam sahne nesnesi."},
                        "katman": {"description": "Katman kimliği (metin). katman_ekle'de tam katman nesnesi."},
                        "alan": {"type": "string", "description": "Değiştirilecek alan adı."},
                        "deger": {"description": "Yeni değer: sayı, metin, liste ya da nesne."},
                        "t": {"type": "number", "description": "Sahne saati (sn), anahtar_koy için."},
                        "yumusak": {"type": "boolean", "description": "anahtar_koy: yumuşak geçiş."},
                        "sira": {"type": "integer", "minimum": 0, "description": "Sıra (0 en alt / ilk)."},
                        "iz": {"type": "string", "description": "Ses izinin adı."},
                        "klip": {"type": "object", "description": "Ses klibi nesnesi (kaynak, bas, sure, ...)."},
                        "yeni_id": {"type": "string", "description": "sahne_kopyala için yeni sahne kimliği."},
                        "bas": {"type": "number", "description": "Başlangıç (sn)."}
                    },
                    "required": ["komut"]
                }
            }}),
            json!(["komutlar"]),
            true
        ),
        arac(
            "raven_geri_al",
            "Projede son yapılan düzenlemeyi geri alır (son yedeğe döner). Taha 'geri al', 'olmadı' dediğinde ya da yanlış bir düzenlemeden sonra kullan.",
            json!({}),
            json!([]),
            true
        ),
        arac(
            "raven_git",
            "Taha'nın ekranını verilen ana götürür: program o anı açar. Bir sorunu, bir yeri ya da bir değişikliği Taha'ya göstermek istediğinde kullan. Projeyi değiştirmez.",
            json!({
                "t": {"type": "number", "description": "Gidilecek an (sn)."},
                "mesaj": {"type": "string", "description": "Ekranda gösterilecek kısa not."}
            }),
            json!(["t"]),
            true
        ),
        arac(
            "raven_notlar",
            "Taha'nın projeye bıraktığı açık notları listeler (zaman, konum, metin). 'Notları bak' denince ya da bir düzeltmeden önce kullan.",
            json!({}),
            json!([]),
            true
        ),
        arac(
            "raven_not_coz",
            "Bir notu çözüldü olarak işaretler ve yapılanı yazar. Notu düzelttikten sonra kullan.",
            json!({
                "id": {"type": "integer", "description": "Notun numarası (raven_notlar'dan)."},
                "cevap": {"type": "string", "description": "Ne yapıldığı, kısa Türkçe."}
            }),
            json!(["id", "cevap"]),
            true
        ),
        arac(
            "raven_betik_yaz",
            BETIK_ACIKLAMA,
            json!({
                "ad": {"type": "string", "description": "Dosya adı: yalnız harf, rakam ve _ (örn. Muhafiz1)."},
                "kaynak": {"type": "string", "description": "Rust kaynak kodu (ayrıntı açıklamada)."}
            }),
            json!(["ad", "kaynak"]),
            true
        ),
        arac(
            "raven_aktar",
            "Projeyi MP4 olarak render eder. SADECE Taha açıkça MP4 istediğinde kullan. Düzenleme bitince, 'bitti' denince ya da kendiliğinden çağırma.",
            json!({
                "bas": {"type": "number", "description": "Başlangıç (sn). Boşsa 0."},
                "son": {"type": "number", "description": "Bitiş (sn). Boşsa proje sonu."},
                "cikti": {"type": "string", "description": "Çıkış dosyası yolu. Boşsa varsayılan."}
            }),
            json!([]),
            true
        ),
    ])
}

const DUZENLE_ACIKLAMA: &str = "Projeyi komutlarla değiştirir: katman, sahne, anahtar kare, ses, proje ayarı. Projeyi elle yazma, her değişiklik bu komutlarla yapılır. Komutlar sırayla uygulanır. Biri hata verirse hiçbir değişiklik kaydedilmez ve hata hangi komutta olduğunu söyler. Başarıda her komutun Türkçe açıklaması döner. Önce raven_ozet ya da raven_sahne ile kimlikleri doğrula. Yanlış olursa raven_geri_al.\n\n\
Her komut bir JSON nesnesidir, 'komut' alanı türünü belirler:\n\n\
1. katman_degistir: katmanın bir alanını değiştirir. Örnek: {\"komut\":\"katman_degistir\",\"sahne\":\"giris\",\"katman\":\"logo\",\"alan\":\"x\",\"deger\":120}\n\
- x, y, olcek (iki ölçeği birden), olcek_x, olcek_y, donme (derece), opaklik: sayı ya da anahtar kare listesi. Liste örneği: \"deger\":[{\"t\":0,\"d\":0},{\"t\":2,\"d\":100,\"e\":\"yumusak\"}]. t sahnenin süren saati (kayma dahil), d değer, e bu andan sonraki geçiş (dogrusal, yumusak, basamak).\n\
- gorunur, kilitli, ekran (true/false), ad (metin), karisim (normal, ekran, carp, ekle), merkez [x,y], maske, davranislar (dizi).\n\
- İçerik alanları (içerik türüne göre): kaynak, metin, renk, boyut, font, hiza (sol, orta, sag). Örnek: {\"komut\":\"katman_degistir\",\"sahne\":\"giris\",\"katman\":\"baslik\",\"alan\":\"metin\",\"deger\":\"Yeni başlık\"}\n\
- icerik: içeriğin tamamını değiştirir. Örnek: \"deger\":{\"tur\":\"yazi\",\"metin\":\"Merhaba\",\"boyut\":64,\"renk\":\"#ffffff\",\"font\":\"\",\"hiza\":\"orta\"}\n\n\
2. katman_ekle: sahneye katman ekler. sira isteğe bağlı (0 en alt). Katman nesnesi: id (zorunlu, sahnede benzersiz), ad, icerik (zorunlu), x, y, olcek_x, olcek_y, donme, opaklik (sayı ya da liste), merkez, karisim, ekran, davranislar. Örnek: {\"komut\":\"katman_ekle\",\"sahne\":\"giris\",\"sira\":3,\"katman\":{\"id\":\"logo\",\"ad\":\"Logo\",\"x\":960,\"y\":540,\"icerik\":{\"tur\":\"resim\",\"kaynak\":\"logo.png\",\"w\":300,\"h\":300}}}\n\n\
3. katman_sil: {\"komut\":\"katman_sil\",\"sahne\":\"giris\",\"katman\":\"logo\"}\n\n\
4. katman_sirala: katmanı listede başka sıraya taşır (0 en alt, ilk çizilir). Örnek: {\"komut\":\"katman_sirala\",\"sahne\":\"giris\",\"katman\":\"logo\",\"sira\":5}\n\n\
5. anahtar_koy: tek bir anahtar kare koyar (1/60 sn içinde varsa onu değiştirir). t sahne başından saniye; kaymayı sistem ekler. alan: x, y, olcek, olcek_x, olcek_y, donme, opaklik. yumusak true ise bu andan sonrası yumuşak geçer. Örnek: {\"komut\":\"anahtar_koy\",\"sahne\":\"giris\",\"katman\":\"logo\",\"alan\":\"opaklik\",\"t\":1.5,\"deger\":1,\"yumusak\":true}\n\n\
6. sahne_ekle: yeni sahne (id benzersiz). Alanlar: id, ad, bas, sure (zorunlu); gecis (sn), kayma, kamera, parlaklik, katmanlar. Örnek: {\"komut\":\"sahne_ekle\",\"sahne\":{\"id\":\"bolum2\",\"ad\":\"Bölüm 2\",\"bas\":12,\"sure\":8,\"katmanlar\":[]}}\n\n\
7. sahne_degistir: alan: ad, bas, sure, gecis, kayma, kamera, parlaklik. Örnek: {\"komut\":\"sahne_degistir\",\"sahne\":\"giris\",\"alan\":\"sure\",\"deger\":10}\n\n\
8. sahne_sil: {\"komut\":\"sahne_sil\",\"sahne\":\"giris\"}\n\n\
9. sahne_kopyala: sahneyi derin kopyalar, yeni kimlik ve başlangıç verir. Örnek: {\"komut\":\"sahne_kopyala\",\"sahne\":\"giris\",\"yeni_id\":\"giris2\",\"bas\":20}\n\n\
10. ses_klip_ekle: iz (ses izinin adı) içine klip ekler. Klip alanları: kaynak, bas, sure (zorunlu); ofset, seviye (0..1, varsayılan 1), giris, cikis (sn), dongu. Örnek: {\"komut\":\"ses_klip_ekle\",\"iz\":\"Muzik\",\"klip\":{\"kaynak\":\"muzik.mp3\",\"bas\":0,\"sure\":30,\"seviye\":0.8,\"giris\":1,\"cikis\":2}}\n\n\
11. ses_klip_degistir: sira, izdeki klibin sırası (0'dan). alan: kaynak, bas, sure, ofset, seviye, giris, cikis, dongu. Örnek: {\"komut\":\"ses_klip_degistir\",\"iz\":\"Muzik\",\"sira\":0,\"alan\":\"sure\",\"deger\":20}\n\n\
12. ses_klip_sil: {\"komut\":\"ses_klip_sil\",\"iz\":\"Muzik\",\"sira\":0}\n\n\
13. proje_degistir: alan: ad, kategori, etiketler, genislik, yukseklik, fps, arka (#rrggbb), perde (sayı ya da liste, 0..1 karartma), klasorler. Örnek: {\"komut\":\"proje_degistir\",\"alan\":\"fps\",\"deger\":60}\n\n\
İçerik türleri (icerik.tur): resim (kaynak, w, h), ikipoz (a, b), duz (renk, w, h), video (kaynak, ofset), sekil (yol, dolgu, cizgi, kalinlik), yazi (metin, font, boyut, renk, hiza), panorama, su, yagmur (guc), toz (x, y, w, h), buhar, kus, grup (katmanlar), betik (ad, ayar). Renkler #rrggbb.";

const BETIK_ACIKLAMA: &str = "Rust ile 2D sahne yazar ve derler. Dosya proje klasöründe betik/<ad>.rs olarak yazılır. Dosyanın içeriği şöyle olmalı:\n\
use raven_sahne::*;\n\
fn ciz(g: &Girdi) -> Vec<Cizim> { vec![ /* Cizim değerleri */ ] }\n\
raven_sahne::sahne!(ciz);\n\n\
Girdi alanları: t (sahnenin kendi saati, sn), suren (kamera ve hareket saati), sure (sahne süresi), genislik, yukseklik (px), ayar (katmanın ayar alanından gelen JSON).\n\
Cizim türleri: Resim{kaynak, mat, boyut, opaklik, karisim, maske, ikinci}; Dortgen{mat, boyut, boya, opaklik, karisim, maske}; Yol{mat, komutlar, dolgu, cizgi, opaklik, karisim}; Yazi{mat, metin, font, boyut, boya, hiza, opaklik, karisim}; Su{kaynak, mat, alan, genlik, t, tam}; Video{kaynak, t, mat, boyut, opaklik, karisim, maske}; Cizgiler{mat, parcalar, renk, opaklik, karisim, tek_ortu}; Noktalar{mat, noktalar, karisim}; Grup{icerik, opaklik, karisim, parlaklik, bulanik, taban, kirp}.\n\
Boya: Renk(renk(\"#rrggbb\")), Gecis{p0, p1, duraklar}, DaireGecis{merkez, yaricap, duraklar}.\n\
Yardımcılar: renk(\"#rrggbb\"), Mat::BIRIM, Mat::otele(x, y), Mat::olcekle(x, y), Mat::dondur(derece), Mat::merkezli(ox, oy, m), m1.carp(m2), ss(a, b, x), rastgele(tohum).\n\
Derleme hatası olursa hata döner: derleyici mesajına göre düzeltip yeniden yaz. Projeye katman olarak eklemek için raven_duzenle ile katman_ekle kullan: \"katman\":{\"id\":\"x\",\"ad\":\"X\",\"icerik\":{\"tur\":\"betik\",\"ad\":\"<ad>\"}}. Düz katmanlar için Rust gerekmez.";

#[cfg(test)]
mod test {
    use super::*;
    use serde_json::json;
    use std::io::Cursor;

    /// Diske yazmadan kare ve betik isteklerini kaydeden sahte ortam.
    #[derive(Default)]
    struct Sahte {
        kareler: Vec<(f64, u32)>,
    }

    impl Ortam for Sahte {
        fn projeler(&mut self) -> Result<Vec<(String, String, PathBuf)>> {
            Ok(vec![("Deneme".into(), "Test".into(), PathBuf::from("C:/yok/Deneme.raven.json"))])
        }
        fn kare_png(&mut self, _proje: &Path, t: f64, genislik: u32) -> Result<Vec<u8>> {
            self.kareler.push((t, genislik));
            Ok(vec![0x89, b'P', b'N', b'G'])
        }
        fn kare_kucuk(&mut self, _proje: &Path, _t: f64) -> Result<Kucuk> {
            Ok(Kucuk { w: 2, h: 2, rgba: [0u8, 0, 0, 255].repeat(4) })
        }
        fn betik_yaz(&mut self, _proje: &Path, _ad: &str, _kaynak: &str) -> Result<String> {
            Ok(String::new())
        }
        fn aktar(&mut self, _proje: &Path, _bas: f64, _son: Option<f64>, _cikti: Option<PathBuf>) -> Result<String> {
            bail!("render bu testte yok")
        }
    }

    /// Eksik bir resim içeren geçici proje (denetim sonucu için).
    fn gecici(ad: &str) -> PathBuf {
        let mut p = Proje::bos("Test", 320, 180, 30.0);
        p.sahneler = vec![serde_json::from_value(json!({"id": "a", "ad": "a", "bas": 0.0, "sure": 4.0, "katmanlar": [{"id": "r", "ad": "r", "icerik": {"tur": "resim", "kaynak": "yok.png"}}]})).unwrap()];
        let yol = std::env::temp_dir().join(format!("raven_mcp_{ad}_{}.raven.json", std::process::id()));
        p.yaz(&yol).unwrap();
        yol
    }

    /// Satırları çalıştırır, yanıtları JSON olarak döndürür.
    fn konus(ortam: &mut Sahte, istekler: &[Value]) -> Vec<Value> {
        let mut girdi = String::new();
        for i in istekler {
            girdi += &format!("{i}\n");
        }
        let mut cikti = Vec::new();
        calistir(ortam, Cursor::new(girdi), &mut cikti).unwrap();
        String::from_utf8(cikti).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn arac(id: u64, ad: &str, args: Value) -> Value {
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": ad, "arguments": args}})
    }

    fn metin_of(yanit: &Value) -> String {
        yanit["result"]["content"][0]["text"].as_str().unwrap_or_default().to_string()
    }

    #[test]
    fn protokol_yanitlari() {
        let mut s = Sahte::default();
        let yanitlar = konus(
            &mut s,
            &[
                json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}}}),
                json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
                json!({"jsonrpc": "2.0", "id": 2, "method": "ping"}),
                json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"}),
                json!({"jsonrpc": "2.0", "id": 4, "method": "yok/yontem"}),
                arac(5, "raven_projeler", json!({})),
                arac(6, "bilinmez", json!({})),
            ],
        );
        // Bildirim yanıt almaz: 7 istek, 6 yanıt.
        assert_eq!(yanitlar.len(), 6);
        assert_eq!(yanitlar[0]["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(yanitlar[0]["result"]["serverInfo"]["name"], "raven");
        assert_eq!(yanitlar[0]["result"]["capabilities"], json!({"tools": {}}));
        assert_eq!(yanitlar[1]["result"], json!({}));
        let adlar: Vec<&str> = yanitlar[2]["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(adlar.len(), 14);
        assert!(adlar.contains(&"raven_duzenle") && adlar.contains(&"raven_aktar"));
        assert_eq!(yanitlar[3]["error"]["code"], -32601);
        assert!(metin_of(&yanitlar[4]).contains("Deneme"));
        assert_eq!(yanitlar[4]["result"]["isError"], false);
        assert_eq!(yanitlar[5]["error"]["code"], -32602);
    }

    #[test]
    fn bozuk_json_ve_bildirim() {
        let mut s = Sahte::default();
        let mut cikti = Vec::new();
        calistir(&mut s, Cursor::new("{bozuk\n{\"jsonrpc\":\"2.0\",\"method\":\"notifications/cancelled\"}\n"), &mut cikti).unwrap();
        let satirlar: Vec<Value> = String::from_utf8(cikti).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(satirlar.len(), 1);
        assert_eq!(satirlar[0]["error"]["code"], -32700);
    }

    #[test]
    fn kare_boyut_sinirlanir_ve_png_gider() {
        let mut s = Sahte::default();
        let yanitlar = konus(&mut s, &[arac(1, "raven_kare", json!({"proje": "C:/yok/a.raven.json", "t": 2.5, "genislik": 5000}))]);
        assert_eq!(s.kareler, vec![(2.5, 1920)]);
        let resim = &yanitlar[0]["result"]["content"][0];
        assert_eq!(resim["type"], "image");
        assert_eq!(resim["mimeType"], "image/png");
        assert_eq!(resim["data"], "iVBORw==");
        assert!(yanitlar[0]["result"]["content"][1]["text"].as_str().unwrap().contains("1920 px"));
    }

    #[test]
    fn arac_hatasi_is_error_olur() {
        let mut s = Sahte::default();
        let yol = gecici("hata");
        let yanitlar = konus(
            &mut s,
            &[
                arac(1, "raven_sahne", json!({"proje": yol, "sahne": "yok"})),
                arac(2, "raven_duzenle", json!({"proje": yol})),
                arac(3, "raven_kare", json!({"proje": yol})),
                arac(4, "raven_not_coz", json!({"proje": yol, "id": 9, "cevap": "x"})),
            ],
        );
        for y in &yanitlar {
            assert_eq!(y["result"]["isError"], true, "{y}");
        }
        assert!(metin_of(&yanitlar[0]).contains("'yok' sahnesi yok"));
        assert!(metin_of(&yanitlar[1]).contains("komutlar"));
        let _ = std::fs::remove_file(yol);
    }

    #[test]
    fn ozet_ve_denetim_geçici_projede() {
        let mut s = Sahte::default();
        let yol = gecici("denetim");
        let yanitlar = konus(
            &mut s,
            &[
                arac(1, "raven_ozet", json!({"proje": yol, "t": 1.0})),
                arac(2, "raven_denetle", json!({"proje": yol})),
                arac(3, "raven_denetle", json!({"proje": yol, "derin": true})),
            ],
        );
        assert!(metin_of(&yanitlar[0]).contains("Proje \"Test\""));
        assert!(metin_of(&yanitlar[0]).contains("Aktif sahne \"a\""));
        assert!(metin_of(&yanitlar[1]).contains("eksik-dosya"));
        // Proje 4 sn: siyah denetimi 3 sn sonrası için, bu yüzden siyah çıkmaz. Donuk çıkabilir.
        assert!(metin_of(&yanitlar[2]).contains("eksik-dosya"));
        assert!(!metin_of(&yanitlar[2]).contains("siyah"));
        let _ = std::fs::remove_file(yol);
    }

    #[test]
    fn betik_adi_dogrulanir() {
        let mut s = Sahte::default();
        let yanitlar = konus(&mut s, &[arac(1, "raven_betik_yaz", json!({"proje": "C:/yok/a.raven.json", "ad": "../kotu", "kaynak": ""}))]);
        assert_eq!(yanitlar[0]["result"]["isError"], true);
        assert!(metin_of(&yanitlar[0]).contains("yalnız harf"));
    }
}
