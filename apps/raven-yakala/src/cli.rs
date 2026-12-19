//! Komut satırı. Çıktılar düz metin. Dosya üreten komutların son satırı dosya yoludur.

use anyhow::{Context, Result, anyhow, bail};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use raven_yakala::ayar::Ayar;
use raven_yakala::gecmis;
use raven_yakala::kayit::{self, Kaynak, KayitAyar};
use raven_yakala::{islem, kaydet, ocr, renk, yakalama};

use crate::otomatik;

const YARDIM: &str = "\
Raven Yakala komutları:
  raven-yakala                          Tepsi uygulaması (kısayolları dinler)
  raven-yakala ekran [--monitor N] [--tum] [--cikti yol] [--imlec | --imlec-yok]
  raven-yakala sec [--cikti yol]   (bölge seçme katmanı, End tuşuyla aynı)
  raven-yakala bolge x y w h [--cikti yol] [--imlec | --imlec-yok]
  raven-yakala pencere [--cikti yol] [--imlec | --imlec-yok]
  raven-yakala kayit-basla [--monitor N | --bolge x,y,w,h] [--fps N] [--gif]
                           [--imlec] [--mikrofon ad] [--sistem-sesi ad]
                           [--cikti yol] [--sure saniye]
  raven-yakala kayit-dur
  raven-yakala renk
  raven-yakala ocr <resim> [--dil tr|en]
  raven-yakala gecmis [--son N]
  raven-yakala monitorler
  raven-yakala ayar [--goster] [--otobaslat ac|kapat] [--bicim png|jpg|webp]
                    [--klasor yol] [--sablon metin] [--imlec ac|kapat] [--kopyala ac|kapat]";

/// Değer alan bayraklar. Bunların değeri konumsal argüman sayılmaz.
const DEGER_BAYRAKLARI: &[&str] = &[
    "--cikti", "--monitor", "--bolge", "--fps", "--mikrofon", "--sistem-sesi", "--sure", "--dil",
    "--son", "--otobaslat", "--bicim", "--klasor", "--sablon", "--imlec", "--kopyala",
];

/// Windows GUI alt sisteminde stdout yoktur. Komut satırından çağrıldıysa üst konsola bağlanır.
pub fn konsola_bagla() {
    use windows::Win32::Foundation::GENERIC_WRITE;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
        SetStdHandle,
    };
    use windows::core::w;
    // SAFETY: Standart tutamaçları okur, gerekirse konsola bağlanır. Hata olursa sessiz kalınır.
    unsafe {
        // Çıktı zaten yönlendirilmişse (boru, dosya) Windows onu miras bırakır. Ona dokunulmaz.
        if let Ok(h) = GetStdHandle(STD_OUTPUT_HANDLE) {
            if !h.0.is_null() && h.0 as isize != -1 {
                return;
            }
        }
        if AttachConsole(ATTACH_PARENT_PROCESS).is_err() {
            return;
        }
        if let Ok(h) = CreateFileW(
            w!("CONOUT$"),
            GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        ) {
            let _ = SetStdHandle(STD_OUTPUT_HANDLE, h);
            let _ = SetStdHandle(STD_ERROR_HANDLE, h);
        }
    }
}

pub fn calistir(args: &[String]) -> Result<()> {
    let komut = args[0].as_str();
    let r = &args[1..];
    match komut {
        "ekran" => ekran(r),
        "bolge" => bolge(r),
        "sec" => sec(r),
        "pencere" => pencere(r),
        "kayit-basla" => kayit_basla(r),
        "kayit-dur" => kayit_dur(),
        "renk" => renk_komutu(),
        "ocr" => ocr_komutu(r),
        "gecmis" => gecmis_komutu(r),
        "monitorler" => monitorler(),
        "ayar" => ayar_komutu(r),
        "-h" | "--yardim" | "yardim" => {
            println!("{YARDIM}");
            Ok(())
        }
        _ => bail!("bilinmeyen komut: {komut}\n\n{YARDIM}"),
    }
}

/// `--ad değer` biçimindeki bayrağın değeri.
fn deger(r: &[String], ad: &str) -> Result<Option<String>> {
    match r.iter().position(|s| s == ad) {
        None => Ok(None),
        Some(i) => match r.get(i + 1) {
            Some(v) if !v.starts_with("--") => Ok(Some(v.clone())),
            _ => bail!("{ad} bir değer ister"),
        },
    }
}

fn sayi<T: FromStr>(r: &[String], ad: &str) -> Result<Option<T>> {
    match deger(r, ad)? {
        None => Ok(None),
        Some(v) => v
            .parse::<T>()
            .map(Some)
            .map_err(|_| anyhow!("{ad} sayı olmalı, gelen: {v}")),
    }
}

fn var(r: &[String], ad: &str) -> bool {
    r.iter().any(|s| s == ad)
}

/// Bayrakların değerleri dışındaki konumsal argümanlar.
fn konumsal(r: &[String]) -> Vec<String> {
    let mut sonuc = Vec::new();
    let mut atla = false;
    for s in r {
        if atla {
            atla = false;
            continue;
        }
        if s.starts_with("--") {
            atla = DEGER_BAYRAKLARI.contains(&s.as_str());
            continue;
        }
        sonuc.push(s.clone());
    }
    sonuc
}

/// `--imlec` ve `--imlec-yok` bayrakları; yoksa ayardaki değer.
fn imlec_secimi(r: &[String], ayar: &Ayar) -> bool {
    if var(r, "--imlec") {
        true
    } else if var(r, "--imlec-yok") {
        false
    } else {
        ayar.imlec
    }
}

fn kaydet_ve_yaz(mut y: yakalama::Yakalama, tur: &str, r: &[String], ayar: &Ayar, etiket: &str) -> Result<()> {
    let cikti = deger(r, "--cikti")?.map(PathBuf::from);
    let (w, h) = y.rgba.dimensions();
    let imlec = imlec_secimi(r, ayar);
    let yol = islem::yakalamayi_kaydet(&mut y, tur, ayar, cikti.as_deref(), imlec)?;
    println!("{etiket}: {w}x{h}");
    println!("{}", yol.display());
    Ok(())
}

fn ekran(r: &[String]) -> Result<()> {
    let ayar = Ayar::yukle()?;
    let y = if var(r, "--tum") {
        yakalama::tum_ekran()?
    } else {
        yakalama::tam_ekran(sayi(r, "--monitor")?)?
    };
    kaydet_ve_yaz(y, "ekran", r, &ayar, "Ekran yakalandı")
}

/// Bölge seçme katmanını açar (End tuşunun yaptığı); iptal edilirse bir şey kaydetmez.
fn sec(r: &[String]) -> Result<()> {
    // `sec --deneme cikti.png fx,fy [x,y,w,h]`: pencere açmadan katmanın bir karesini çizer.
    if let Some(i) = r.iter().position(|a| a == "--deneme") {
        let cikti = r.get(i + 1).ok_or_else(|| anyhow!("--deneme <png> <fx,fy> [x,y,w,h]"))?;
        let sayilar = |m: &str| m.split(',').map(|p| p.trim().parse::<i32>()).collect::<std::result::Result<Vec<_>, _>>();
        let f = sayilar(r.get(i + 2).map(String::as_str).unwrap_or("400,300"))?;
        let s = r.get(i + 3).map(|m| sayilar(m)).transpose()?.filter(|v| v.len() == 4).map(|v| (v[0], v[1], v[2], v[3]));
        crate::katman::deneme_karesi(Path::new(cikti), (f[0], f[1]), s)?;
        println!("{cikti}");
        return Ok(());
    }
    let ayar = Ayar::yukle()?;
    match crate::katman::sec()? {
        Some(y) => kaydet_ve_yaz(y, "bolge", r, &ayar, "Bölge seçildi"),
        None => {
            println!("iptal edildi");
            Ok(())
        }
    }
}

fn bolge(r: &[String]) -> Result<()> {
    let ayar = Ayar::yukle()?;
    let k = konumsal(r);
    if k.len() < 4 {
        bail!("kullanım: raven-yakala bolge x y genişlik yükseklik");
    }
    let sayilar: Vec<i64> = k
        .iter()
        .take(4)
        .map(|s| s.parse::<i64>().map_err(|_| anyhow!("bölge değeri sayı olmalı: {s}")))
        .collect::<Result<_>>()?;
    let sinir = yakalama::Sinir {
        x: sayilar[0] as i32,
        y: sayilar[1] as i32,
        genislik: sayilar[2].max(0) as u32,
        yukseklik: sayilar[3].max(0) as u32,
    };
    kaydet_ve_yaz(yakalama::bolge(sinir)?, "bolge", r, &ayar, "Bölge yakalandı")
}

fn pencere(r: &[String]) -> Result<()> {
    let ayar = Ayar::yukle()?;
    kaydet_ve_yaz(yakalama::pencere()?, "pencere", r, &ayar, "Pencere yakalandı")
}

/// `x,y,genişlik,yükseklik` biçimindeki bölgeyi ayrıştırır.
fn bolge_metni(metin: &str) -> Result<Kaynak> {
    let p: Vec<i64> = metin
        .split(',')
        .map(|s| s.trim().parse::<i64>().map_err(|_| anyhow!("bölge x,y,w,h biçiminde olmalı: {metin}")))
        .collect::<Result<_>>()?;
    if p.len() != 4 {
        bail!("bölge x,y,w,h biçiminde olmalı: {metin}");
    }
    Ok(Kaynak::Bolge { x: p[0] as i32, y: p[1] as i32, genislik: p[2].max(1) as u32, yukseklik: p[3].max(1) as u32 })
}

fn kayit_basla(r: &[String]) -> Result<()> {
    let ayar = Ayar::yukle()?;
    let kaynak = match deger(r, "--bolge")? {
        Some(m) => bolge_metni(&m)?,
        None => Kaynak::Monitor(sayi(r, "--monitor")?),
    };
    let gif = var(r, "--gif") || ayar.kayit_gif;
    let cikti = match deger(r, "--cikti")? {
        Some(p) => PathBuf::from(p),
        None => islem::kayit_yolu(&ayar, gif)?,
    };
    let mut ka = KayitAyar::ayardan(&ayar, kaynak.clone(), cikti);
    ka.gif = gif;
    if let Some(f) = sayi::<u32>(r, "--fps")? {
        ka.fps = f.clamp(1, 120);
    }
    if var(r, "--imlec") {
        ka.imlec = true;
    }
    if let Some(m) = deger(r, "--mikrofon")? {
        ka.mikrofon = Some(m);
    }
    if let Some(s) = deger(r, "--sistem-sesi")? {
        ka.sistem_sesi = Some(s);
    }
    if let Some(sn) = sayi::<u64>(r, "--sure")? {
        ka.sure = Some(Duration::from_secs(sn));
    }
    kayit::ctrl_c_ile_durdur()?;
    let k = kayit::baslat(&ka)?;
    println!("Kayıt başladı: {}", k.cikti().display());
    println!("Durdurmak için: raven-yakala kayit-dur (ya da Ctrl+C)");
    let yol = k.bekle()?;
    let (w, h) = kayit::kaynak_boyutu(&kaynak);
    islem::kayiti_gecmise_ekle(&yol, w, h);
    println!("{}", yol.display());
    Ok(())
}

fn kayit_dur() -> Result<()> {
    if !kayit::durdur_sinyali_gonder()? {
        bail!("çalışan bir kayıt yok");
    }
    // Dosyanın kapanmasını bekle (en çok 30 saniye), sonra yolunu yaz.
    let bitis = std::time::Instant::now() + Duration::from_secs(30);
    while kayit::kayit_aktif_mi() && std::time::Instant::now() < bitis {
        std::thread::sleep(Duration::from_millis(200));
    }
    let son = gecmis::son_yola(&gecmis::varsayilan_yol(), 1)?;
    println!("Kayıt durduruldu.");
    if let Some(k) = son.first() {
        println!("{}", k.yol);
    }
    Ok(())
}

fn renk_komutu() -> Result<()> {
    let r = renk::imlecin_altindaki_renk()?;
    println!("{}  {}", r.hex(), r.rgb());
    if let Err(e) = kaydet::panoya_metin(&r.hex()) {
        eprintln!("uyarı: panoya kopyalanamadı: {e:#}");
    }
    Ok(())
}

fn ocr_komutu(r: &[String]) -> Result<()> {
    let k = konumsal(r);
    let yol = k.first().ok_or_else(|| anyhow!("kullanım: raven-yakala ocr <resim> [--dil tr|en]"))?;
    let dil = deger(r, "--dil")?.map(|d| match d.to_ascii_lowercase().as_str() {
        "tr" => ocr::TURKCE.to_string(),
        "en" => ocr::INGILIZCE.to_string(),
        _ => d,
    });
    let metin = ocr::dosyadan_oku(Path::new(yol), dil.as_deref())
        .with_context(|| format!("OCR başarısız: {yol}"))?;
    println!("{metin}");
    Ok(())
}

fn gecmis_komutu(r: &[String]) -> Result<()> {
    let n = sayi::<usize>(r, "--son")?.unwrap_or(20);
    for k in gecmis::son_yola(&gecmis::varsayilan_yol(), n)? {
        println!("{} | {} | {}x{} | {}", k.zaman, k.tur, k.genislik, k.yukseklik, k.yol);
    }
    Ok(())
}

fn monitorler() -> Result<()> {
    for b in yakalama::monitor_bilgileri()? {
        println!(
            "{}: {} {}x{} konum ({},{}) ölçek {:.2}{}",
            b.index,
            b.ad,
            b.sinir.genislik,
            b.sinir.yukseklik,
            b.sinir.x,
            b.sinir.y,
            b.olcek,
            if b.birincil { " (birincil)" } else { "" }
        );
    }
    Ok(())
}

fn ac_mi(v: &str) -> Result<bool> {
    match v.to_ascii_lowercase().as_str() {
        "ac" | "açık" | "on" | "evet" | "true" => Ok(true),
        "kapat" | "kapalı" | "off" | "hayır" | "false" => Ok(false),
        _ => bail!("ac veya kapat olmalı: {v}"),
    }
}

fn ayar_komutu(r: &[String]) -> Result<()> {
    let mut a = Ayar::yukle()?;
    let mut degisti = false;
    if let Some(v) = deger(r, "--otobaslat")? {
        a.otobaslat = ac_mi(&v)?;
        otomatik::ayarla(a.otobaslat)?;
        degisti = true;
    }
    if let Some(v) = deger(r, "--bicim")? {
        a.bicim = v;
        a.bicim_dogrula()?;
        degisti = true;
    }
    if let Some(v) = deger(r, "--klasor")? {
        a.klasor = Some(PathBuf::from(v));
        degisti = true;
    }
    if let Some(v) = deger(r, "--sablon")? {
        a.sablon = v;
        degisti = true;
    }
    if let Some(v) = deger(r, "--imlec")? {
        a.imlec = ac_mi(&v)?;
        degisti = true;
    }
    if let Some(v) = deger(r, "--kopyala")? {
        a.panoya_kopyala = ac_mi(&v)?;
        degisti = true;
    }
    if degisti {
        a.kaydet()?;
        println!("Ayar kaydedildi: {}", raven_yakala::ayar::ayar_yolu().display());
    }
    if var(r, "--goster") || !degisti {
        println!("{}", serde_json::to_string_pretty(&a)?);
    }
    Ok(())
}
