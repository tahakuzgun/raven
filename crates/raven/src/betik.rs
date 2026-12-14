//! Rust sahneleri. Gömülü olanlar programın içinde; proje klasöründeki `betik/<ad>.rs` dosyaları ise
//! kaydedildikçe arka planda derlenip canlı yüklenir (programı kapatmadan).

use anyhow::{Context, Result, bail};
use raven_model::BetikCalistir;
use raven_sahne::{Cizim, Girdi};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::SystemTime;

type CizFn = unsafe extern "C" fn(*const u8, usize, *mut usize) -> *mut u8;
type BirakFn = unsafe extern "C" fn(*mut u8, usize);

struct Yuklu {
    ciz: CizFn,
    birak: BirakFn,
    // İşlevler kütüphane açık kaldıkça geçerli.
    _lib: libloading::Library,
}

fn yukle(dll: &Path) -> Result<Yuklu> {
    // SAFETY: dosyayı az önce kendimiz derledik; imzalar `raven_sahne::sahne!` makrosunun ürettikleri.
    unsafe {
        let lib = libloading::Library::new(dll)?;
        let abi: libloading::Symbol<extern "C" fn() -> u32> = lib.get(b"raven_abi\0").context("dosyanın sonunda raven_sahne::sahne!(ciz); yok")?;
        if abi() != raven_sahne::ABI {
            bail!("sahne eski sürümle derlenmiş");
        }
        let ciz = *lib.get::<CizFn>(b"raven_ciz\0")?;
        let birak = *lib.get::<BirakFn>(b"raven_birak\0")?;
        Ok(Yuklu { ciz, birak, _lib: lib })
    }
}

impl Yuklu {
    fn calistir(&self, g: &Girdi) -> Vec<Cizim> {
        let Ok(girdi) = serde_json::to_vec(g) else { return vec![] };
        let mut n = 0usize;
        // SAFETY: girdi dilimi geçerli; dönen tampon `birak` ile geri verilir.
        unsafe {
            let p = (self.ciz)(girdi.as_ptr(), girdi.len(), &mut n);
            if p.is_null() {
                return vec![];
            }
            let v = serde_json::from_slice(std::slice::from_raw_parts(p, n)).unwrap_or_default();
            (self.birak)(p, n);
            v
        }
    }
}

fn kisa_ad(yol: &Path) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in yol.to_string_lossy().to_lowercase().bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    format!("betik_{h:016x}")
}

/// Build directory for user-authored scene scripts.
fn derleme_koku() -> PathBuf {
    std::env::var_os("RAVEN_BUILD_DIR").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("raven-build").join("scripts"))
}

/// `kaynak` dosyasını kütüphaneye derler. Ok: (dll yolu, derleyici çıktısı). Err: derleyici hatası.
pub fn derle(kaynak: &Path) -> Result<(PathBuf, String)> {
    let ad = kisa_ad(kaynak);
    let k = derleme_koku().join(&ad);
    std::fs::create_dir_all(&k)?;
    let sahne = Path::new(env!("CARGO_MANIFEST_DIR")).parent().context("kaynak klasörü")?.join("sahne");
    let duz = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let toml = format!(
        "[package]\nname = \"{ad}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lib]\ncrate-type = [\"cdylib\"]\npath = '{}'\n\n[dependencies]\nraven-sahne = {{ path = '{}' }}\n\n[workspace]\n",
        duz(kaynak),
        duz(&sahne)
    );
    let toml_yolu = k.join("Cargo.toml");
    if std::fs::read_to_string(&toml_yolu).ok().as_deref() != Some(&toml) {
        std::fs::write(&toml_yolu, toml)?;
    }
    let hedef = derleme_koku().join("hedef");
    let c = raven_gpu::pencresiz(&mut std::process::Command::new("cargo"))
        .args(["build", "--release", "--message-format", "short", "--manifest-path"])
        .arg(&toml_yolu)
        .env("CARGO_TARGET_DIR", &hedef)
        .current_dir(&k)
        .output()
        .context("cargo çalıştırılamadı")?;
    let cikti = String::from_utf8_lossy(&c.stderr).into_owned();
    if !c.status.success() {
        bail!("{cikti}");
    }
    // Yüklü kütüphane kilitli kalır: her derlemenin kopyası yeni adla.
    let damga = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    for eski in std::fs::read_dir(&k)?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|u| u == "dll")) {
        let _ = std::fs::remove_file(eski);
    }
    let dll = k.join(format!("{damga}.dll"));
    std::fs::copy(hedef.join("release").join(format!("{ad}.dll")), &dll)?;
    Ok((dll, cikti))
}

struct Kayit {
    degisme: Option<SystemTime>,
    yuklu: Option<Yuklu>,
}

pub struct Betikler {
    proje: PathBuf,
    kayitlar: HashMap<String, Kayit>,
    /// true: derleme bitene kadar beklenir (komut satırı, render). false: arka planda (pencere).
    bekle: bool,
    gonder: Sender<(String, PathBuf, Result<(PathBuf, String)>)>,
    al: Receiver<(String, PathBuf, Result<(PathBuf, String)>)>,
    derlenen: usize,
    /// Son derleme hataları (ad -> çıktı).
    pub hatalar: HashMap<String, String>,
}

impl Betikler {
    pub fn yeni(bekle: bool) -> Betikler {
        let (gonder, al) = channel();
        Betikler { proje: PathBuf::new(), kayitlar: HashMap::new(), bekle, gonder, al, derlenen: 0, hatalar: HashMap::new() }
    }

    pub fn proje_ayarla(&mut self, dizin: &Path) {
        self.proje = dizin.to_path_buf();
        self.kayitlar.clear();
        self.hatalar.clear();
    }

    pub fn derleniyor(&self) -> bool {
        self.derlenen > 0
    }

    fn dosya(&self, ad: &str) -> PathBuf {
        self.proje.join("betik").join(format!("{ad}.rs"))
    }

    fn sonuc_isle(&mut self, ad: String, proje: PathBuf, sonuc: Result<(PathBuf, String)>) {
        if proje != self.proje {
            return;
        }
        let Some(k) = self.kayitlar.get_mut(&ad) else { return };
        match sonuc.and_then(|(dll, _)| yukle(&dll)) {
            Ok(y) => {
                k.yuklu = Some(y);
                self.hatalar.remove(&ad);
            }
            Err(e) => {
                // Eski sürüm ekranda kalır, hata ayrıca gösterilir.
                self.hatalar.insert(ad, format!("{e:#}"));
            }
        }
    }

    /// Değişen dosyaları derler, biten derlemeleri yükler. Bir şey değiştiyse true.
    pub fn yokla(&mut self) -> bool {
        let mut degisti = false;
        while let Ok((ad, proje, s)) = self.al.try_recv() {
            self.derlenen = self.derlenen.saturating_sub(1);
            self.sonuc_isle(ad, proje, s);
            degisti = true;
        }
        let adlar: Vec<String> = self.kayitlar.keys().cloned().collect();
        for ad in adlar {
            if crate::calisma::degisme_zamani(&self.dosya(&ad)) != self.kayitlar[&ad].degisme {
                self.baslat(&ad);
            }
        }
        degisti
    }

    fn baslat(&mut self, ad: &str) {
        let dosya = self.dosya(ad);
        let degisme = crate::calisma::degisme_zamani(&dosya);
        let k = self.kayitlar.entry(ad.to_string()).or_insert(Kayit { degisme: None, yuklu: None });
        k.degisme = degisme;
        if degisme.is_none() {
            self.hatalar.insert(ad.to_string(), format!("sahne yok: {}", dosya.display()));
            return;
        }
        if self.bekle {
            let s = derle(&dosya);
            let proje = self.proje.clone();
            self.sonuc_isle(ad.to_string(), proje, s);
        } else {
            self.derlenen += 1;
            let (tx, ad, proje) = (self.gonder.clone(), ad.to_string(), self.proje.clone());
            std::thread::spawn(move || {
                let s = derle(&dosya);
                let _ = tx.send((ad, proje, s));
            });
        }
    }
}

impl BetikCalistir for Betikler {
    fn calistir(&mut self, ad: &str, g: &Girdi) -> Vec<Cizim> {
        // Resolve scene-script assets relative to the project folder.
        let maclik;
        let g = if ad.starts_with("mac_") {
            let mut k = g.clone();
            if let Some(a) = k.ayar.as_object_mut() {
                a.insert("_proje".into(), self.proje.to_string_lossy().into_owned().into());
            }
            maclik = k;
            &maclik
        } else {
            g
        };
        if let Some(v) = crate::sahneler::gomulu(ad, g) {
            return v;
        }
        if !self.kayitlar.contains_key(ad) {
            self.baslat(ad);
        }
        self.kayitlar.get(ad).and_then(|k| k.yuklu.as_ref()).map(|y| y.calistir(g)).unwrap_or_default()
    }
}

/// Yeni sahne dosyasının başlangıç metni.
pub const ORNEK_SAHNE: &str = r##"// Rust ile 2D sahne. Kaydettiğinde Raven birkaç saniyede yeniler.
// g.t: sahne saati (sn), g.genislik / g.yukseklik: sahne boyutu, g.ayar: katmandaki ayar (JSON).
use raven_sahne::*;

fn ciz(g: &Girdi) -> Vec<Cizim> {
    let (w, h) = (g.genislik, g.yukseklik);
    let t = g.t as f32;
    let mut v = Vec::new();
    for i in 0..24 {
        let u = i as f32 / 24.0;
        let x = w * (0.1 + 0.8 * u);
        let y = h * 0.5 + (t * 2.0 + u * 6.28).sin() * h * 0.18;
        v.push(Cizim::Noktalar { mat: Mat::BIRIM, noktalar: vec![[x, y, 14.0 + 10.0 * u, 0.25, 0.82, 0.72, 1.0]], karisim: Karisim::Normal });
    }
    v
}

raven_sahne::sahne!(ciz);
"##;

