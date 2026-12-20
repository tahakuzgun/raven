//! Yapay zekâ oturumu: çalışma klasörü, bağlam, sağlayıcı alt süreci, canlı akış olayları,
//! iptal, devam ettirme ve `.raven/yz/*.json` geçmişi.

use raven_dil::t;
use crate::ayristir::AkisAyristirici;
use crate::baglam::{self, Baglam};
use crate::olay::{Bitis, Olay};
use crate::saglayici::{self, Saglayici};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(feature = "panel")]
pub type Uyandir = egui::Context;
#[cfg(not(feature = "panel"))]
pub type Uyandir = ();

fn uyandir(ctx: &Option<Uyandir>) {
    #[cfg(feature = "panel")]
    if let Some(c) = ctx {
        c.request_repaint();
    }
    #[cfg(not(feature = "panel"))]
    let _ = ctx;
}

static SAYAC: AtomicU64 = AtomicU64::new(0);

pub fn simdi_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn yeni_id(s: Saglayici) -> String {
    let n = SAYAC.fetch_add(1, Ordering::Relaxed);
    format!("{}-{}-{}", s.anahtar(), simdi_ms(), n)
}

fn mutlak(yol: &Path) -> PathBuf {
    std::path::absolute(yol).unwrap_or_else(|_| yol.to_path_buf())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Icerik {
    Kullanici(String),
    AjanMetin(String),
    Arac {
        kimlik: Option<String>,
        ad: String,
        ozet: String,
        sonuc: Option<String>,
        hata: bool,
        acik: bool,
    },
    Hata(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OturumKaydi {
    pub id: String,
    pub saglayici: Saglayici,
    pub model: String,
    pub klasor: PathBuf,
    #[serde(default)]
    pub baglam: Baglam,
    pub saglayici_oturumu: Option<String>,
    pub ogeler: Vec<Icerik>,
    pub maliyet: Option<f64>,
    pub giris_token: Option<u64>,
    pub cikis_token: Option<u64>,
    pub toplam_token: Option<u64>,
    pub son_bitis: Option<Bitis>,
    pub olusturma_ms: u64,
    pub guncelleme_ms: u64,
}

#[derive(Clone, Debug)]
pub struct Oturum {
    pub id: String,
    pub saglayici: Saglayici,
    pub model: String,
    pub klasor: PathBuf,
    pub baglam: Baglam,
    pub saglayici_oturumu: Option<String>,
    pub ogeler: Vec<Icerik>,
    pub maliyet: Option<f64>,
    pub giris_token: Option<u64>,
    pub cikis_token: Option<u64>,
    pub toplam_token: Option<u64>,
    pub son_bitis: Option<Bitis>,
    pub olusturma_ms: u64,
    pub guncelleme_ms: u64,
}

impl Oturum {
    pub fn yeni(saglayici: Saglayici, klasor: impl AsRef<Path>) -> Self {
        let simdi = simdi_ms();
        Oturum {
            id: yeni_id(saglayici),
            saglayici,
            model: saglayici.varsayilan_model().to_string(),
            klasor: mutlak(klasor.as_ref()),
            baglam: Baglam::default(),
            saglayici_oturumu: None,
            ogeler: Vec::new(),
            maliyet: None,
            giris_token: None,
            cikis_token: None,
            toplam_token: None,
            son_bitis: None,
            olusturma_ms: simdi,
            guncelleme_ms: simdi,
        }
    }

    pub fn klasor_ata(&mut self, klasor: impl AsRef<Path>) {
        self.klasor = mutlak(klasor.as_ref());
        self.guncelleme_ms = simdi_ms();
    }

    /// Geçmiş dosyaları (`.raven/yz/*.json`) en yeni önce.
    pub fn gecmis_listele(klasor: &Path) -> Vec<PathBuf> {
        let dizin = mutlak(klasor).join(".raven").join("yz");
        let Ok(okuma) = std::fs::read_dir(&dizin) else { return Vec::new() };
        let mut liste: Vec<(u128, PathBuf)> = okuma
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("json"))
            .map(|p| {
                let zaman = std::fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                (zaman, p)
            })
            .collect();
        liste.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        liste.into_iter().map(|(_, p)| p).collect()
    }

    /// Kayıt nesnesini diske yazar.
    pub fn kaydet(&self) -> Result<PathBuf> {
        let dizin = self.klasor.join(".raven").join("yz");
        std::fs::create_dir_all(&dizin).with_context(|| t!("could not open the history folder: {}", "geçmiş klasörü açılamadı: {}", dizin.display()))?;
        let yol = dizin.join(format!("{}.json", self.id));
        let kayit = OturumKaydi {
            id: self.id.clone(),
            saglayici: self.saglayici,
            model: self.model.clone(),
            klasor: self.klasor.clone(),
            baglam: self.baglam.clone(),
            saglayici_oturumu: self.saglayici_oturumu.clone(),
            ogeler: self.ogeler.clone(),
            maliyet: self.maliyet,
            giris_token: self.giris_token,
            cikis_token: self.cikis_token,
            toplam_token: self.toplam_token,
            son_bitis: self.son_bitis.clone(),
            olusturma_ms: self.olusturma_ms,
            guncelleme_ms: simdi_ms(),
        };
        std::fs::write(&yol, serde_json::to_string_pretty(&kayit)?).with_context(|| t!("could not write history: {}", "geçmiş yazılamadı: {}", yol.display()))?;
        Ok(yol)
    }

    /// Geçmişten yükler; devam ettirme sağlayıcı oturum kimliğiyle çalışır.
    pub fn yukle(yol: &Path) -> Result<Self> {
        let metin = std::fs::read_to_string(yol).with_context(|| t!("could not read history: {}", "geçmiş okunamadı: {}", yol.display()))?;
        let k: OturumKaydi = serde_json::from_str(metin.trim_start_matches('\u{feff}')).context(t!("session history is corrupt", "oturum geçmişi bozuk"))?;
        Ok(Oturum {
            id: k.id,
            saglayici: k.saglayici,
            model: k.model,
            klasor: k.klasor,
            baglam: k.baglam,
            saglayici_oturumu: k.saglayici_oturumu,
            ogeler: k.ogeler,
            maliyet: k.maliyet,
            giris_token: k.giris_token,
            cikis_token: k.cikis_token,
            toplam_token: k.toplam_token,
            son_bitis: k.son_bitis,
            olusturma_ms: k.olusturma_ms,
            guncelleme_ms: k.guncelleme_ms,
        })
    }

    /// Alt süreci başlatır; olaylar dönen `Akis`ten okunur. Panel `ctx` verirse her olayda pencere uyanır.
    pub fn baslat(&mut self, mesaj: &str, ctx: Option<Uyandir>) -> Result<Akis> {
        let mesaj = mesaj.trim();
        if mesaj.is_empty() {
            bail!(t!("message is empty", "mesaj boş"));
        }
        let klasor = mutlak(&self.klasor);
        std::fs::create_dir_all(&klasor).with_context(|| t!("could not open the working folder: {}", "çalışma klasörü açılamadı: {}", klasor.display()))?;
        let ilk = self.saglayici_oturumu.is_none();
        let bmetin = {
            let mut b = self.baglam.clone();
            if b.proje.is_none() {
                b.proje = Some(klasor.clone());
            }
            b.metin()
        };
        let raven = baglam::raven_ozeti();
        let (sistem, tam_mesaj) = match self.saglayici {
            Saglayici::Claude => {
                let tam = if ilk && !bmetin.is_empty() { format!("{bmetin}\n\n{mesaj}") } else { mesaj.to_string() };
                (raven.to_string(), tam)
            }
            Saglayici::Codex | Saglayici::DeepSeek => {
                let tam = if ilk {
                    let mut p = String::new();
                    p.push_str(raven);
                    if !bmetin.is_empty() {
                        p.push_str("\n\n");
                        p.push_str(&bmetin);
                    }
                    p.push_str("\n\n");
                    p.push_str(mesaj);
                    p
                } else {
                    mesaj.to_string()
                };
                (String::new(), tam)
            }
        };
        let args = saglayici::argumanlar(self.saglayici, &self.model, self.saglayici_oturumu.as_deref(), &klasor, &sistem, &tam_mesaj);
        let temel = saglayici::komut_temeli(self.saglayici)?;
        let mut c = Command::new(&temel.program);
        c.args(&temel.on)
            .args(&args)
            .current_dir(&klasor)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if self.saglayici == Saglayici::DeepSeek {
            let ortam = crate::ortam::opencode_ortami(&self.id)?;
            c.env("XDG_DATA_HOME", &ortam.veri_klasoru);
            c.env("OPENCODE_CONFIG", &ortam.ayar_dosyasi);
            c.env_remove("OPENCODE_PID");
        }
        saglayici::pencresiz(&mut c);
        let mut child = c.spawn().with_context(|| t!("{} could not be started", "{} başlatılamadı", self.saglayici.ad()))?;
        let pid = child.id();
        if saglayici::stdin_ile(self.saglayici) {
            if let Some(mut girdi) = child.stdin.take() {
                let metin: String = tam_mesaj;
                std::thread::spawn(move || {
                    let _ = girdi.write_all(metin.as_bytes());
                    let _ = girdi.flush();
                });
            }
        } else {
            drop(child.stdin.take());
        }
        let (Some(cikti), Some(mut hata)) = (child.stdout.take(), child.stderr.take()) else {
            let _ = child.kill();
            bail!(t!("could not open the child process pipes", "alt süreç boruları açılamadı"));
        };
        self.olusturma_ms = if self.olusturma_ms == 0 { simdi_ms() } else { self.olusturma_ms };
        self.guncelleme_ms = simdi_ms();
        self.ogeler.push(Icerik::Kullanici(mesaj.to_string()));
        let _ = self.kaydet();

        let (tx, rx) = channel::<Olay>();
        let bitti = Arc::new(AtomicBool::new(false));
        let iptal = Arc::new(AtomicBool::new(false));
        let bitti_t = bitti.clone();
        let iptal_t = iptal.clone();
        let ctx_t = ctx;
        let sag = self.saglayici;
        let ad = sag.ad().to_string();
        std::thread::spawn(move || {
            let mut ayristirici = AkisAyristirici::yeni(sag);
            let hata_okuyucu = std::thread::spawn(move || {
                let mut s = String::new();
                let _ = hata.read_to_string(&mut s);
                s
            });
            let gonder = |o: Olay| {
                if matches!(o, Olay::Bitis(_)) {
                    bitti_t.store(true, Ordering::SeqCst);
                }
                let _ = tx.send(o);
                uyandir(&ctx_t);
            };
            for satir in BufReader::new(cikti).lines().map_while(std::result::Result::ok) {
                for o in ayristirici.satir(&satir) {
                    gonder(o);
                }
            }
            let durum = child.wait();
            let stderr = hata_okuyucu.join().unwrap_or_default();
            let iptal_oldu = iptal_t.load(Ordering::SeqCst);
            let cikis_ok = durum.map(|d| d.success()).unwrap_or(false);
            if !iptal_oldu && !cikis_ok && !ayristirici.hata_var() && !ayristirici.bitti() {
                gonder(Olay::Hata(t!("{ad} closed with an error{}", "{ad} hata ile kapandı{}", son_satirlar(&stderr))));
            }
            for o in ayristirici.kapanis(cikis_ok && !iptal_oldu, iptal_oldu) {
                gonder(o);
            }
            bitti_t.store(true, Ordering::SeqCst);
            uyandir(&ctx_t);
        });
        Ok(Akis { rx, pid, bitti, iptal_edildi: iptal })
    }

    /// Bir akış olayını oturumun öğelerine ve toplamlarına işler.
    pub fn uygula(&mut self, olay: Olay) {
        let bitis_mi = matches!(olay, Olay::Bitis(_));
        match olay {
            Olay::Metin(t) => {
                if t.is_empty() {
                    return;
                }
                if let Some(Icerik::AjanMetin(m)) = self.ogeler.last_mut() {
                    m.push_str(&t);
                } else {
                    self.ogeler.push(Icerik::AjanMetin(t));
                }
            }
            Olay::Arac(a) => {
                self.ogeler.push(Icerik::Arac {
                    kimlik: a.kimlik,
                    ad: a.ad,
                    ozet: a.ozet,
                    sonuc: None,
                    hata: false,
                    acik: false,
                });
            }
            Olay::AracSonuc(s) => {
                let sira = self.ogeler.iter().rposition(|x| match x {
                    Icerik::Arac { kimlik, ad, sonuc, .. } if sonuc.is_none() => match (&s.kimlik, kimlik) {
                        (Some(a), Some(b)) => a == b,
                        _ => match &s.ad {
                            Some(a) => a == ad,
                            None => true,
                        },
                    },
                    _ => false,
                });
                if let Some(i) = sira {
                    if let Some(Icerik::Arac { sonuc, hata, ad, .. }) = self.ogeler.get_mut(i) {
                        *sonuc = Some(s.sonuc);
                        *hata = s.hata;
                        if ad.is_empty() {
                            *ad = s.ad.unwrap_or_else(|| t!("tool", "araç").into());
                        }
                    }
                } else {
                    self.ogeler.push(Icerik::Arac {
                        kimlik: s.kimlik,
                        ad: s.ad.unwrap_or_else(|| t!("tool", "araç").into()),
                        ozet: String::new(),
                        sonuc: Some(s.sonuc),
                        hata: s.hata,
                        acik: false,
                    });
                }
            }
            Olay::Oturum(id) => {
                self.saglayici_oturumu = Some(id);
            }
            Olay::Hata(m) => {
                self.ogeler.push(Icerik::Hata(m));
            }
            Olay::Bitis(b) => {
                if let Some(m) = b.maliyet {
                    self.maliyet = Some(self.maliyet.unwrap_or(0.0) + m);
                }
                if let Some(g) = b.giris_token {
                    self.giris_token = Some(self.giris_token.unwrap_or(0).saturating_add(g));
                }
                if let Some(c) = b.cikis_token {
                    self.cikis_token = Some(self.cikis_token.unwrap_or(0).saturating_add(c));
                }
                if let Some(t) = b.toplam_token {
                    self.toplam_token = Some(self.toplam_token.unwrap_or(0).saturating_add(t));
                }
                self.son_bitis = Some(b);
            }
        }
        self.guncelleme_ms = simdi_ms();
        if bitis_mi {
            let _ = self.kaydet();
        }
    }

    /// Token bilgisi: giriş, çıkış, toplam; yoksa `None`.
    pub fn token_ozeti(&self) -> (Option<u64>, Option<u64>, Option<u64>) {
        let toplam = self.toplam_token.or_else(|| match (self.giris_token, self.cikis_token) {
            (Some(g), Some(c)) => Some(g.saturating_add(c)),
            (Some(g), None) => Some(g),
            (None, Some(c)) => Some(c),
            _ => None,
        });
        (self.giris_token, self.cikis_token, toplam)
    }
}

/// Sürerken iptal edilebilen akış; bittiğinde kanal kapanır.
pub struct Akis {
    rx: Receiver<Olay>,
    pid: u32,
    bitti: Arc<AtomicBool>,
    iptal_edildi: Arc<AtomicBool>,
}

impl Akis {
    /// Biriken olayları hemen alır (UI her karede çağırır).
    pub fn denenen(&self) -> Vec<Olay> {
        let mut v = Vec::new();
        while let Ok(o) = self.rx.try_recv() {
            v.push(o);
        }
        v
    }

    /// Sıradaki olayı bekler; kanal kapandıysa `None`.
    pub fn bekle(&self) -> Option<Olay> {
        self.rx.recv().ok()
    }

    /// Alt süreç ağacını öldürür.
    pub fn iptal(&self) {
        self.iptal_edildi.store(true, Ordering::SeqCst);
        if !self.bitti.load(Ordering::SeqCst) {
            oldur(self.pid);
        }
    }

    pub fn calisiyor(&self) -> bool {
        !self.bitti.load(Ordering::SeqCst)
    }
}

impl Drop for Akis {
    fn drop(&mut self) {
        self.iptal();
    }
}

fn son_satirlar(s: &str) -> String {
    let satirlar: Vec<&str> = s.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if satirlar.is_empty() {
        return String::new();
    }
    let son = satirlar[satirlar.len().saturating_sub(3)..].join(" | ");
    let kirpilmis: String = son.chars().skip(son.chars().count().saturating_sub(300)).collect();
    format!(": {kirpilmis}")
}

#[cfg(windows)]
fn oldur(pid: u32) {
    let _ = saglayici::pencresiz(Command::new("taskkill").args(["/T", "/F", "/PID", &pid.to_string()]).stdout(Stdio::null()).stderr(Stdio::null())).status();
}

#[cfg(not(windows))]
fn oldur(pid: u32) {
    let _ = pid;
}
