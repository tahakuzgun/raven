//! Kütüphane dizini: `<kök>/Raven Projeler/kutuphane.json`. Kategori yolu "Kanal/Alt/Alt" biçimindedir.
//! Pencere de komut satırı da (yapay zekâ) bu dosya üzerinden kategori açar, taşır, gizler.
//!
//! PUBLIC İMZALAR SÖZLEŞMEDİR: pencere ve komut satırı bunları çağırıyor.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

const KLASOR: &str = "Raven Projeler";
const DOSYA: &str = "kutuphane.json";
const BOZUK_DOSYA: &str = "kutuphane.bozuk.json";
/// Kökte doğrudan duran dosyaların kategorisi.
const KOK_KATEGORI: &str = "Diğer";
/// Bu adlı klasörlerdeki dosyalar kaynak ya da yedek kopya sayılır: kütüphanede gizlenir.
const GIZLI_KLASORLER: [&str; 9] = ["ref", "kaynak", "kanca_klipleri", "deneme", "test", "eski", "parca", "parça", "parcalar"];
/// Kategori ayraçlı bir yol parçasının en çok karakter sayısı.
const PARCA_SINIR: usize = 60;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Oge {
    /// Kullanıcının ya da yapay zekânın verdiği kategori; boşsa otomatik kategori geçerli.
    #[serde(default)]
    pub kategori: String,
    /// Kütüphanede gösterilmez (dosya silinmez).
    #[serde(default)]
    pub gizli: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Dizin {
    /// Elle açılmış kategoriler (boş olsalar da listede dururlar).
    #[serde(default)]
    pub kategoriler: BTreeSet<String>,
    /// Anahtar: köke göre dosya yolu, '/' ayraçlı.
    #[serde(default)]
    pub ogeler: BTreeMap<String, Oge>,
    /// Elle verilen sıra: listede olanlar bu sırayla önde, olmayanlar ardından abc sırasıyla.
    #[serde(default)]
    pub sira: Vec<String>,
    /// Projenin en son aldığı MP4 (proje anahtarı -> video anahtarı).
    #[serde(default)]
    pub ciktilar: BTreeMap<String, String>,
}

impl Dizin {
    /// Dosya yoksa ya da bozuksa boş dizin (bozuk dosya `kutuphane.bozuk.json` olarak saklanır).
    pub fn oku(kok: &Path) -> Dizin {
        let yol = dosya_yolu(kok);
        let metin = match std::fs::read_to_string(&yol) {
            Ok(m) => m,
            Err(_) => return Dizin::default(),
        };
        match serde_json::from_str::<Dizin>(metin.trim_start_matches('\u{feff}')) {
            Ok(d) => d,
            Err(_) => {
                // Bozuk dosya silinmez: yanına taşınır, kullanıcı elle kurtarabilir.
                let _ = std::fs::rename(&yol, yol.with_file_name(BOZUK_DOSYA));
                Dizin::default()
            }
        }
    }

    /// Yarım dosya bırakmadan yazar: önce geçici dosyaya, sonra adını değiştirerek.
    pub fn yaz(&self, kok: &Path) -> Result<()> {
        let yol = dosya_yolu(kok);
        if let Some(klasor) = yol.parent() {
            std::fs::create_dir_all(klasor)?;
        }
        let gecici = yol.with_extension("json.tmp");
        std::fs::write(&gecici, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&gecici, &yol)?;
        Ok(())
    }

    /// "  Kanal // Alt / " -> "Kanal/Alt". Boş ya da geçersizse hata.
    pub fn duzgun(kategori: &str) -> Result<String> {
        let mut parcalar = Vec::new();
        for ham in kategori.split(['/', '\\']) {
            let p = ham.trim();
            if p.is_empty() || p == "." {
                continue;
            }
            if p == ".." {
                bail!("kategori adında '..' olamaz");
            }
            if p.chars().count() > PARCA_SINIR {
                bail!("kategori adı çok uzun (en çok {PARCA_SINIR} karakter): {p}");
            }
            parcalar.push(p);
        }
        if parcalar.is_empty() {
            bail!("kategori boş");
        }
        Ok(parcalar.join("/"))
    }

    /// Kategoriyi (üstleriyle birlikte) açar.
    pub fn kategori_ekle(&mut self, kategori: &str) -> Result<()> {
        let k = Self::duzgun(kategori)?;
        self.ust_kategorileri_ekle(&k);
        Ok(())
    }

    /// Kategoriyi ve altlarını siler; içindeki öğelerin elle verilmiş kategorisi üst kategoriye (yoksa otomatiğe) döner.
    pub fn kategori_sil(&mut self, kategori: &str) -> Result<()> {
        let k = Self::duzgun(kategori)?;
        // Öğeler en yakın üst kategoriye geçer; üst kategori da yoksa otomatiğe döner.
        let ust = k.rsplit_once('/').map(|(u, _)| u.to_string()).unwrap_or_default();
        let ust = if !ust.is_empty() && self.kategoriler.contains(&ust) { ust } else { String::new() };
        self.kategoriler.retain(|c| !altinda(c, &k));
        self.sira.retain(|c| !altinda(c, &k));
        for oge in self.ogeler.values_mut() {
            if altinda(&oge.kategori, &k) {
                oge.kategori = ust.clone();
            }
        }
        let anahtarlar: Vec<String> = self.ogeler.keys().cloned().collect();
        for a in anahtarlar {
            self.temizle(&a);
        }
        Ok(())
    }

    /// Verilen kategorileri bu sırayla dizer (aynı üstün altındaki kardeşler).
    pub fn sirala(&mut self, kardesler: &[String]) {
        self.sira.retain(|c| !kardesler.contains(c));
        self.sira.extend(kardesler.iter().cloned());
    }

    /// Sıralama anahtarı: elle verilen yer, yoksa sona.
    pub fn sira_no(&self, kategori: &str) -> usize {
        self.sira.iter().position(|c| c == kategori).unwrap_or(usize::MAX)
    }

    /// Kategoriyi altları ve öğeleriyle birlikte yeniden adlandırır / taşır.
    /// Yalnız elle açılmış kategoriler ve elle verilmiş öğe kategorileri değişir (otomatik kategoriler adlandırılamaz).
    pub fn kategori_adlandir(&mut self, eski: &str, yeni: &str) -> Result<()> {
        let eski = Self::duzgun(eski)?;
        let yeni = Self::duzgun(yeni)?;
        if eski == yeni {
            return Ok(());
        }
        for c in &mut self.sira {
            if altinda(c, &eski) {
                *c = format!("{yeni}{}", &c[eski.len()..]);
            }
        }
        if yeni.starts_with(&format!("{eski}/")) {
            bail!("kategori kendi altına taşınamaz");
        }
        let var = self.kategoriler.iter().any(|c| altinda(c, &eski))
            || self.ogeler.values().any(|o| altinda(&o.kategori, &eski));
        if !var {
            bail!("kategori bulunamadı: {eski}");
        }
        let cevir = |k: &str| -> Option<String> {
            if k == eski {
                Some(yeni.clone())
            } else {
                k.strip_prefix(&eski).and_then(|r| r.strip_prefix('/')).map(|r| format!("{yeni}/{r}"))
            }
        };
        self.kategoriler = self.kategoriler.iter().map(|c| cevir(c).unwrap_or_else(|| c.clone())).collect();
        for oge in self.ogeler.values_mut() {
            if let Some(y) = cevir(&oge.kategori) {
                oge.kategori = y;
            }
        }
        self.ust_kategorileri_ekle(&yeni);
        Ok(())
    }

    /// Boş kategori verilirse otomatik kategoriye döner.
    pub fn tasi(&mut self, anahtar: &str, kategori: &str) -> Result<()> {
        let k = if kategori.trim().is_empty() { String::new() } else { Self::duzgun(kategori)? };
        self.ust_kategorileri_ekle(&k);
        self.ogeler.entry(anahtar.to_string()).or_default().kategori = k;
        self.temizle(anahtar);
        Ok(())
    }

    /// Öğeyi kütüphanede gizler ya da gösterir. Dosyaya dokunmaz.
    pub fn gizle(&mut self, anahtar: &str, gizli: bool) {
        self.ogeler.entry(anahtar.to_string()).or_default().gizli = Some(gizli);
    }

    /// Bilgi taşımayan öğeyi (kategori yok, gizlilik otomatik) kaldırır.
    fn temizle(&mut self, anahtar: &str) {
        if self.ogeler.get(anahtar).is_some_and(|o| o.kategori.is_empty() && o.gizli.is_none()) {
            self.ogeler.remove(anahtar);
        }
    }

    /// `kategori` ve üstlerini kategori kümesine ekler (boşsa hiçbir şey).
    fn ust_kategorileri_ekle(&mut self, kategori: &str) {
        let mut yol = String::new();
        for p in kategori.split('/').filter(|p| !p.is_empty()) {
            if !yol.is_empty() {
                yol.push('/');
            }
            yol.push_str(p);
            self.kategoriler.insert(yol.clone());
        }
    }
}

/// `k` kategorisi `ust`'un kendisi ya da altındaki bir kategori mi.
fn altinda(k: &str, ust: &str) -> bool {
    k == ust || k.strip_prefix(ust).is_some_and(|r| r.starts_with('/'))
}

fn dosya_yolu(kok: &Path) -> PathBuf {
    kok.join(KLASOR).join(DOSYA)
}

/// Köke göre '/' ayraçlı anahtar (kökün dışındaysa tam yol).
pub fn anahtar(kok: &Path, yol: &Path) -> String {
    match yol.strip_prefix(kok) {
        Ok(bagil) => bagil
            .components()
            .filter_map(|c| match c {
                Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => yol.to_string_lossy().replace('\\', "/"),
    }
}

/// Türkçe'ye duyarlı küçük harf: I, İ, ı hepsi "i" sayılır (ad eşleştirmesi için).
fn katla(s: &str) -> String {
    s.chars()
        .flat_map(|c| match c {
            'I' | 'İ' | 'ı' => vec!['i'],
            _ => c.to_lowercase().collect(),
        })
        .collect()
}

/// Dosya yolundan tahmin: (kategori, kütüphanede gizlensin mi).
pub fn otomatik(anahtar: &str) -> (String, bool) {
    let parcalar: Vec<&str> = anahtar.split(['/', '\\']).map(str::trim).filter(|p| !p.is_empty()).collect();
    let Some((dosya, klasorler)) = parcalar.split_last() else {
        return (KOK_KATEGORI.to_string(), false);
    };
    let kategori = match klasorler.first() {
        None => KOK_KATEGORI.to_string(),
        Some(kanal) => kategori_adi(kanal, klasorler.get(1).copied()),
    };
    (kategori, gizli_mi(dosya, klasorler))
}

/// Kanal ve ikinci klasörden kategori adı.
fn kategori_adi(kanal: &str, alt: Option<&str>) -> String {
    let Some(alt) = alt else { return kanal.to_string() };
    if katla(kanal) == katla("Kırmızı Kartoon") {
        let a = katla(alt);
        if a.contains("maç 60") || a.contains("mac 60") {
            return "Kırmızı Kartoon/Maç videoları".into();
        }
        if a == "klip" || a == "klipler" {
            return "Kırmızı Kartoon/Klipler".into();
        }
        if a.starts_with("hikâye") || a.starts_with("hikaye") {
            return "Kırmızı Kartoon/Hikâyeler".into();
        }
        if a.starts_with("düet") || a.starts_with("duet") {
            return "Kırmızı Kartoon/Düetler".into();
        }
    }
    format!("{kanal}/{alt}")
}

/// Kaynak/yedek klasörü, "(deneme)" klasörü ya da kopya ad kalıbı varsa gizlenir.
fn gizli_mi(dosya: &str, klasorler: &[&str]) -> bool {
    let kaynak_klasor = klasorler.iter().map(|k| katla(k)).any(|k| {
        GIZLI_KLASORLER.iter().any(|g| katla(g) == k) || k.contains("(deneme)")
    });
    if kaynak_klasor {
        return true;
    }
    let ad = match dosya.rfind('.') {
        Some(i) if i > 0 => &dosya[..i],
        _ => dosya,
    };
    let a = katla(ad);
    a.ends_with(" telefon")
        || a.ends_with("_telefon")
        || a == "telefon"
        || a.ends_with(" - instagram")
        || ["eski", "deneme", "taslak", "yarim", "önizleme", "onizleme", "whatsapp", "kopyasi", "kopyası"].iter().any(|k| a.contains(k))
}

/// WebM kutu yapısı farklı olduğundan boyut ffprobe ile okunur.
fn webm_boyutu(yol: &Path) -> Option<(u32, u32)> {
    let mut k = std::process::Command::new("ffprobe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        k.creation_flags(0x0800_0000);
    }
    let c = k.args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0:s=x"]).arg(yol).output().ok()?;
    let s = String::from_utf8_lossy(&c.stdout);
    let (w, h) = s.trim().split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// MP4/MOV görüntü boyutu; ffmpeg çalıştırmadan, dosyanın başlık kutularından okunur.
/// Bozuk ya da tanınmayan dosyada None; hiçbir zaman panik etmez.
pub fn video_boyutu(yol: &Path) -> Option<(u32, u32)> {
    if yol.extension().and_then(|u| u.to_str()).is_some_and(|u| u.eq_ignore_ascii_case("webm")) {
        return webm_boyutu(yol);
    }
    let mut f = File::open(yol).ok()?;
    let uzunluk = f.metadata().ok()?.len();
    let moov = kutular(&mut f, 0, uzunluk).into_iter().find(|k| &k.tur == b"moov")?;
    for trak in kutular(&mut f, moov.bas, moov.son).into_iter().filter(|k| &k.tur == b"trak") {
        let Some(tkhd) = kutular(&mut f, trak.bas, trak.son).into_iter().find(|k| &k.tur == b"tkhd") else {
            continue;
        };
        let uzun = tkhd.son.saturating_sub(tkhd.bas);
        if !(44..=1024).contains(&uzun) {
            continue;
        }
        let mut veri = vec![0u8; uzun as usize];
        if f.seek(SeekFrom::Start(tkhd.bas)).is_err() || f.read_exact(&mut veri).is_err() {
            continue;
        }
        if let Some((w, h)) = tkhd_boyut(&veri) {
            if w > 0 && h > 0 {
                return Some((w, h));
            }
        }
    }
    None
}

/// MP4'ün süresi (sn), `moov/mvhd` kutusundan.
pub fn video_suresi(yol: &Path) -> Option<f64> {
    let mut f = File::open(yol).ok()?;
    let uzunluk = f.metadata().ok()?.len();
    let moov = kutular(&mut f, 0, uzunluk).into_iter().find(|k| &k.tur == b"moov")?;
    let mvhd = kutular(&mut f, moov.bas, moov.son).into_iter().find(|k| &k.tur == b"mvhd")?;
    let mut veri = [0u8; 32];
    let uzun = (mvhd.son.saturating_sub(mvhd.bas) as usize).min(32);
    f.seek(SeekFrom::Start(mvhd.bas)).ok()?;
    f.read_exact(&mut veri[..uzun]).ok()?;
    let u32_ = |i: usize| u32::from_be_bytes([veri[i], veri[i + 1], veri[i + 2], veri[i + 3]]);
    let (olcek, sure) = if veri[0] == 1 { (u32_(20), (u64::from(u32_(24)) << 32) | u64::from(u32_(28))) } else { (u32_(12), u64::from(u32_(16))) };
    (olcek > 0).then(|| sure as f64 / f64::from(olcek))
}

/// Bir kutunun türü ve veri aralığı (dosyada mutlak konum).
struct Kutu {
    tur: [u8; 4],
    bas: u64,
    son: u64,
}

/// `bas..son` aralığındaki çocuk kutuları. Bozuk boyutta ya da okuma hatasında o noktada durur.
fn kutular(f: &mut File, bas: u64, son: u64) -> Vec<Kutu> {
    let mut v = Vec::new();
    let mut at = bas;
    while at.saturating_add(8) <= son && v.len() < 4096 {
        let mut h = [0u8; 8];
        if f.seek(SeekFrom::Start(at)).is_err() || f.read_exact(&mut h).is_err() {
            break;
        }
        let boy32 = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        let tur = [h[4], h[5], h[6], h[7]];
        let (toplam, baslik) = match boy32 {
            0 => (son - at, 8),
            1 => {
                let mut b = [0u8; 8];
                if f.read_exact(&mut b).is_err() {
                    break;
                }
                (u64::from_be_bytes(b), 16)
            }
            n => (n, 8),
        };
        if toplam < baslik || toplam > son - at {
            break;
        }
        v.push(Kutu { tur, bas: at + baslik, son: at + toplam });
        at += toplam;
    }
    v
}

/// `tkhd` veri alanından (w, h). Ölçüler veri sonundaki son 8 bayttır (16.16 sabit nokta).
/// Matris a=0 ve d=0 ise 90/270 derece döndürme vardır: genişlik ve yükseklik yer değiştirir.
fn tkhd_boyut(veri: &[u8]) -> Option<(u32, u32)> {
    let n = veri.len();
    if n < 44 {
        return None;
    }
    let w = u32::from_be_bytes([veri[n - 8], veri[n - 7], veri[n - 6], veri[n - 5]]) >> 16;
    let h = u32::from_be_bytes([veri[n - 4], veri[n - 3], veri[n - 2], veri[n - 1]]) >> 16;
    let matris = &veri[n - 44..n - 8];
    let a = i32::from_be_bytes([matris[0], matris[1], matris[2], matris[3]]);
    let d = i32::from_be_bytes([matris[16], matris[17], matris[18], matris[19]]);
    Some(if a == 0 && d == 0 { (h, w) } else { (w, h) })
}

#[cfg(test)]
mod test {
    use super::*;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static SAYAC: AtomicUsize = AtomicUsize::new(0);

    /// Test sonunda silinen geçici klasör.
    struct Gecici(PathBuf);

    impl Gecici {
        fn yeni() -> Gecici {
            let n = SAYAC.fetch_add(1, Ordering::Relaxed);
            let p = std::env::temp_dir().join(format!("raven_dizin_test_{}_{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).expect("geçici klasör");
            Gecici(p)
        }
    }

    impl Drop for Gecici {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn duzgun_kurallari() {
        assert_eq!(Dizin::duzgun("  Kanal // Alt / ").unwrap(), "Kanal/Alt");
        assert_eq!(Dizin::duzgun("A\\B/C").unwrap(), "A/B/C");
        assert!(Dizin::duzgun("").is_err());
        assert!(Dizin::duzgun(" / \\ ").is_err());
        assert!(Dizin::duzgun("A/../B").is_err());
        assert!(Dizin::duzgun(&"x".repeat(61)).is_err());
        assert!(Dizin::duzgun(&"x".repeat(60)).is_ok());
    }

    #[test]
    fn kategori_ekle_sil_adlandir_tasi() {
        let mut d = Dizin::default();
        d.kategori_ekle("Kanal/Alt/Son").unwrap();
        assert!(d.kategoriler.contains("Kanal") && d.kategoriler.contains("Kanal/Alt/Son"));

        // Öğe elle taşınır, ardından kategori yeniden adlandırılınca öğe de gider.
        d.tasi("a/b.mp4", "Kanal/Alt").unwrap();
        d.kategori_adlandir("Kanal/Alt", "Kanal/Yeni").unwrap();
        assert!(d.kategoriler.contains("Kanal/Yeni/Son"));
        assert!(!d.kategoriler.contains("Kanal/Alt"));
        assert_eq!(d.ogeler["a/b.mp4"].kategori, "Kanal/Yeni");

        // Kendi altına taşıma reddedilir.
        assert!(d.kategori_adlandir("Kanal", "Kanal/Yeni/x").is_err());

        // Silinen kategorinin öğesi üst kategoriye döner; üst yoksa otomatiğe (kayıt temizlenir).
        d.kategori_sil("Kanal/Yeni").unwrap();
        assert_eq!(d.ogeler["a/b.mp4"].kategori, "Kanal", "öğe üst kategoriye dönmeli");
        d.tasi("c/d.mp4", "Kanal/Yeni/Son").unwrap();
        d.kategori_sil("Kanal/Yeni/Son").unwrap();
        assert_eq!(d.ogeler["c/d.mp4"].kategori, "Kanal/Yeni");
        d.kategori_sil("Kanal").unwrap();
        assert!(d.kategoriler.is_empty());
        assert!(d.ogeler.get("c/d.mp4").is_none());
    }

    #[test]
    fn tasi_ve_gizle_kayit_temizligi() {
        let mut d = Dizin::default();
        d.gizle("x.mp4", true);
        assert_eq!(d.ogeler["x.mp4"].gizli, Some(true));
        d.gizle("x.mp4", false);
        assert_eq!(d.ogeler["x.mp4"].gizli, Some(false), "Some(false) otomatiği ezer, silinmemeli");
        d.tasi("y.mp4", "K/A").unwrap();
        d.tasi("y.mp4", "").unwrap();
        assert!(d.ogeler.get("y.mp4").is_none());
        assert!(d.tasi("z.mp4", "..").is_err());
    }

    #[test]
    fn oku_yaz_bom_ve_bozuk_dosya() {
        let g = Gecici::yeni();
        let mut d = Dizin::default();
        d.kategori_ekle("A/B").unwrap();
        d.gizle("q.mp4", true);
        d.yaz(&g.0).unwrap();
        assert!(!g.0.join(KLASOR).join("kutuphane.json.tmp").exists());
        let geri = Dizin::oku(&g.0);
        assert!(geri.kategoriler.contains("A/B") && geri.ogeler["q.mp4"].gizli == Some(true));

        // BOM'lu dosya okunur.
        let yol = g.0.join(KLASOR).join(DOSYA);
        let mut bom = b"\xEF\xBB\xBF".to_vec();
        bom.extend(std::fs::read(&yol).unwrap());
        std::fs::write(&yol, bom).unwrap();
        assert!(Dizin::oku(&g.0).kategoriler.contains("A/B"));

        // Bozuk dosya boş dizin döndürür ve yana taşınır.
        std::fs::write(&yol, b"{ bozuk").unwrap();
        assert!(Dizin::oku(&g.0).kategoriler.is_empty());
        assert!(g.0.join(KLASOR).join(BOZUK_DOSYA).exists());
    }

    #[test]
    fn otomatik_ornekleri() {
        assert_eq!(
            otomatik("Kırmızı Kartoon/Maç 60 Saniyede/15 Galatasaray 4-3 Amedspor/Yüzünü Kapat.mp4").0,
            "Kırmızı Kartoon/Maç videoları"
        );
        assert_eq!(otomatik("Kırmızı Kartoon/Klip/a/b.mp4").0, "Kırmızı Kartoon/Klipler");
        assert_eq!(otomatik("Kırmızı Kartoon/Hikâyeler/x.mp4").0, "Kırmızı Kartoon/Hikâyeler");
        assert_eq!(otomatik("Kırmızı Kartoon/Düetler/x.mp4").0, "Kırmızı Kartoon/Düetler");
        assert_eq!(otomatik("Uykunun Sesi/Videolar/01 Orient Express 1883/yayin/x.mp4").0, "Uykunun Sesi/Videolar");
        assert_eq!(otomatik("Başka/x.mp4").0, "Başka");
        assert_eq!(otomatik("Başka/Alt/x/y.mp4").0, "Başka/Alt");
        assert_eq!(otomatik("kok.mp4").0, "Diğer");
    }

    #[test]
    fn otomatik_gizleme() {
        assert!(otomatik("K/ref/x.mp4").1);
        assert!(otomatik("K/Kaynak/x.mp4").1);
        assert!(otomatik("K/a (deneme)/x.mp4").1);
        assert!(otomatik("K/a/x telefon.mp4").1);
        assert!(otomatik("K/a/x_telefon.mp4").1);
        assert!(otomatik("K/a/telefon.mp4").1);
        assert!(otomatik("K/a/x - Instagram.mp4").1);
        assert!(otomatik("K/a/eski kopya.mp4").1);
        assert!(otomatik("K/a/son taslak.mp4").1);
        assert!(otomatik("K/a/yarım iş.mp4").1);
        assert!(otomatik("K/a/WhatsApp Video.mp4").1);
        assert!(!otomatik("K/a/Yüzünü Kapat.mp4").1);
        assert!(!otomatik("K/a/TSK-KOD-7 Kanca.mp4").1, "kod adı tek başına gizlemez");
        assert!(!otomatik("K/a/telefonda.mp4").1);
    }

    /// ffmpeg çalıştırır (test verisi için). Başarısızsa panik.
    fn ffmpeg(args: &[&str]) {
        let mut c = Command::new("ffmpeg");
        c.args(["-v", "error", "-y", "-nostdin"]).args(args).stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        assert!(c.status().expect("ffmpeg çalıştırılamadı").success(), "test videosu üretilemedi");
    }

    /// 320x568 test videosu üretir.
    fn video_uret(yol: &Path) {
        ffmpeg(&["-f", "lavfi", "-i", "color=c=red:s=320x568:d=1", "-c:v", "mpeg4", yol.to_str().unwrap()]);
    }

    #[test]
    fn video_boyutu_mp4() {
        let g = Gecici::yeni();
        let yol = g.0.join("dikey.mp4");
        video_uret(&yol);
        assert_eq!(video_boyutu(&yol), Some((320, 568)));
    }

    #[test]
    fn video_boyutu_dondurulmus() {
        let g = Gecici::yeni();
        let taban = g.0.join("taban.mp4");
        video_uret(&taban);
        // Döndürme bilgisi girdi seçeneğiyle verilir, kopyalama ile dosyaya yazılır.
        let yol = g.0.join("dondurulmus.mp4");
        ffmpeg(&["-display_rotation", "90", "-i", taban.to_str().unwrap(), "-c", "copy", yol.to_str().unwrap()]);
        assert_eq!(video_boyutu(&yol), Some((568, 320)));
    }

    #[test]
    fn video_boyutu_bozuk_veri() {
        let g = Gecici::yeni();
        let yol = g.0.join("cop.mp4");
        assert_eq!(video_boyutu(&yol), None, "yok dosya");
        let mut veri = Vec::new();
        let mut s: u32 = 12345;
        for _ in 0..5000 {
            s = s.wrapping_mul(1_103_515_245).wrapping_add(12345);
            veri.push((s >> 16) as u8);
        }
        std::fs::write(&yol, &veri).unwrap();
        assert_eq!(video_boyutu(&yol), None);
        // Sahte kutu boyutları: sonsuz döngü ya da panik olmamalı.
        std::fs::write(&yol, [0, 0, 0, 1, b'm', b'o', b'o', b'v', 0, 0, 0, 0, 0, 0, 0, 0]).unwrap();
        assert_eq!(video_boyutu(&yol), None);
        std::fs::write(&yol, [0xFF; 40]).unwrap();
        assert_eq!(video_boyutu(&yol), None);
        assert_eq!(video_boyutu(&g.0), None, "klasör");
    }
}
