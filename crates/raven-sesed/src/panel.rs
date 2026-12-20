//! Ses editörü paneli: `panel(ui, durum)` Raven'ın sekmesine ya da örnek programa takılır.
//! Panel görünmezken hiçbir şey çizmez, işlemci harcamaz; çalarken kendini uyandırır.
//! Yükleme, normalleştirme, sınırlama, hız, dışa aktarma, spiker kesiti ve konuşma taraması
//! arka plan iş parçacığında döner. Çalma `raven_ses::SesMotoru` ile yapılır.

use raven_dil::{t, tf};
use crate::dalga::TepeOnbellek;
use crate::donustur::{Bicim, Kanal};
use crate::duzen::{Belge, Egri};
use crate::ffmpeg;
use crate::isler::{self, IsCikti, IsGirdi, IsKolu};
use crate::spiker::Aralik;
use raven_model::{SesIzi, SesKlip};
use raven_ses::SesMotoru;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub struct SesDurumu {
    pub yol_metni: String,
    pub belge: Option<Belge>,
    pub dalga: Option<TepeOnbellek>,
    pub gorunum_bas: f64,
    pub gorunum_sn: f64,
    pub imlec: f64,
    pub oynuyor: bool,
    pub dongu: bool,
    pub ses: Option<SesMotoru>,
    pub calma_wav: Option<PathBuf>,
    pub calma_nesil: u64,
    pub ses_hatasi: Option<String>,
    pub(crate) surukle_bas: Option<f64>,
    pub(crate) pencere: Option<crate::editor::Pencere>,
    pub(crate) disa_secim: bool,
    pub(crate) olcer_tepe: [f32; 2],
    pub(crate) olcer_zaman: [f64; 2],
    pub(crate) efekt: crate::editor::EfektAyar,
    deneme_secimi: Option<(f64, f64)>,
    // düzenleme ayarları
    pub sessizlik_sn: f64,
    pub fade_egri: Egri,
    pub kazanc_db: f64,
    pub lufs_hedef: f64,
    pub tepe_esik_db: f64,
    pub hiz_oran: f64,
    // spiker kesiti
    pub kes_bas: f64,
    pub kes_son: f64,
    pub kes_fade: f64,
    pub kes_sessizlik: bool,
    pub kes_esik_db: f64,
    pub kes_cikti: String,
    // konuşma bölgeleri
    pub konusma_esik_db: f32,
    pub konusma_min_sessiz: f64,
    pub konusma_bolgeleri: Vec<Aralik>,
    pub konusma_sure: f64,
    // dışa aktarma
    pub bicim: Bicim,
    pub kalite: u32,
    pub ornek_hz_metin: String,
    pub kanal: Option<Kanal>,
    pub disa_yol: String,
    // durum
    pub is: Option<IsKolu>,
    pub is_etiket: Option<String>,
    pub mesaj: Option<String>,
    pub hata: Option<String>,
}

impl SesDurumu {
    /// Sekmeden çıkınca durum silinebilir mi: açık ses dosyası ve süren iş yoksa (düzenleme kaybolmasın).
    pub fn bosaltilabilir(&self) -> bool {
        self.belge.is_none() && !self.mesgul()
    }

    pub fn yeni() -> Self {
        SesDurumu {
            yol_metni: String::new(),
            belge: None,
            dalga: None,
            gorunum_bas: 0.0,
            gorunum_sn: 0.0,
            imlec: 0.0,
            oynuyor: false,
            dongu: false,
            ses: None,
            calma_wav: None,
            calma_nesil: 0,
            ses_hatasi: None,
            surukle_bas: None,
            pencere: None,
            disa_secim: false,
            olcer_tepe: [0.0; 2],
            olcer_zaman: [0.0; 2],
            efekt: crate::editor::EfektAyar::default(),
            deneme_secimi: None,
            sessizlik_sn: 0.5,
            fade_egri: Egri::Lineer,
            kazanc_db: 0.0,
            lufs_hedef: -14.0,
            tepe_esik_db: -1.0,
            hiz_oran: 1.0,
            kes_bas: 0.0,
            kes_son: 0.0,
            kes_fade: 0.02,
            kes_sessizlik: true,
            kes_esik_db: -40.0,
            kes_cikti: String::new(),
            konusma_esik_db: -40.0,
            konusma_min_sessiz: 0.3,
            konusma_bolgeleri: Vec::new(),
            konusma_sure: 0.0,
            bicim: Bicim::Mp3,
            kalite: 192,
            ornek_hz_metin: String::new(),
            kanal: None,
            disa_yol: String::new(),
            is: None,
            is_etiket: None,
            mesaj: None,
            hata: None,
        }
    }

    /// Dosyayı açar (Raven penceresi ve denemeler için).
    pub fn dosya_ac(&mut self, yol: PathBuf, ctx: &egui::Context) {
        self.ac(yol, ctx);
    }

    /// Deneme için: bir efekt penceresini açar ("kazanc", "disa", "fade").
    pub fn deneme_pencere(&mut self, ad: &str) {
        use crate::editor::Pencere;
        self.pencere = match ad {
            "kazanc" => Some(Pencere::Kazanc),
            "disa" => {
                self.disa_secim = true;
                Some(Pencere::DisaAktar)
            }
            "fade" => Some(Pencere::Fade(crate::duzen::FadeTuru::Giris)),
            _ => None,
        };
    }

    /// Deneme için: yüklenince bu aralık seçilir.
    pub fn deneme_secim(&mut self, a: f64, b: f64) {
        self.deneme_secimi = Some((a, b));
    }

    pub fn mesgul(&self) -> bool {
        self.is.is_some()
    }

    pub(crate) fn ac(&mut self, yol: PathBuf, ctx: &egui::Context) {
        if self.is.is_some() {
            self.hata = Some(t!("a job is running, wait for it to finish", "bir iş sürüyor, bitmesini bekle").into());
            return;
        }
        if !yol.is_file() {
            self.hata = Some(format!("dosya yok: {}", yol.display()));
            return;
        }
        self.yol_metni = yol.display().to_string();
        self.is_baslat(IsGirdi::Yukle(yol), t!("loading file (decoding + waveform)", "dosya yükleniyor (çözülüyor + dalga)"), ctx);
    }

    pub(crate) fn is_baslat(&mut self, girdi: IsGirdi, etiket: &str, ctx: &egui::Context) {
        if self.is.is_some() {
            return;
        }
        self.calma_durdur();
        self.hata = None;
        self.mesaj = None;
        let kol = isler::basla(girdi);
        kol.ctx_koy(ctx.clone());
        self.is = Some(kol);
        self.is_etiket = Some(etiket.to_string());
    }

    /// Arka plan işi bitince sonucu duruma uygular.
    fn ise_uygula(&mut self, sonuc: IsCikti) {
        match sonuc {
            IsCikti::Yuklendi { belge, dalga } => {
                let sure = belge.sure();
                let kaynak = belge.kaynak.clone().unwrap_or_default();
                let stem = kaynak.file_stem().and_then(|s| s.to_str()).unwrap_or("ses").to_string();
                let klasor = kaynak.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
                self.kes_cikti = klasor.join(format!("{stem}_spiker.wav")).display().to_string();
                self.disa_yol = klasor.join(format!("{stem}_cikti.{}", self.bicim.uzanti())).display().to_string();
                self.kes_bas = 0.0;
                self.kes_son = sure;
                self.gorunum_bas = 0.0;
                self.gorunum_sn = sure.max(0.001);
                self.imlec = 0.0;
                self.konusma_bolgeleri.clear();
                self.konusma_sure = 0.0;
                self.belge = Some(belge);
                self.dalga = Some(dalga);
                self.hata = None;
                self.mesaj = Some(tf!("loaded: {stem} ({sure:.2} s)", "yüklendi: {stem} ({sure:.2} sn)"));
                if let (Some((x, y)), Some(b)) = (self.deneme_secimi.take(), self.belge.as_mut()) {
                    b.secim_kur_sn(x, y);
                    self.imlec = x;
                }
            }
            IsCikti::BelgeGuncel { belge, dalga, mesaj } => {
                self.belge = Some(belge);
                self.dalga = Some(dalga);
                self.imlec = self.imlec.clamp(0.0, self.sure());
                self.sure_gorunum_sinirla();
                self.calma_wav = None;
                self.calma_nesil += 1;
                self.hata = None;
                self.mesaj = Some(mesaj);
            }
            IsCikti::DisaAktarildi { mesaj, .. } => {
                self.hata = None;
                self.mesaj = Some(mesaj);
            }
            IsCikti::Kesildi { mesaj, .. } => {
                self.hata = None;
                self.mesaj = Some(mesaj);
            }
            IsCikti::Konusma { sure, bolgeler } => {
                let toplam: f64 = bolgeler.iter().map(|b| b.sure()).sum();
                self.konusma_sure = sure;
                self.mesaj = Some(t!("{} speech regions, {:.2} s total (file {:.2} s)", "{} konuşma bölgesi, toplam {:.2} sn (dosya {:.2} sn)", bolgeler.len(), toplam, sure));
                self.konusma_bolgeleri = bolgeler;
                self.hata = None;
            }
        }
    }

    pub(crate) fn sure(&self) -> f64 {
        self.belge.as_ref().map(|b| b.sure()).unwrap_or(0.0)
    }

    fn sure_gorunum_sinirla(&mut self) {
        let sure = self.sure().max(0.001);
        self.gorunum_sn = self.gorunum_sn.clamp(0.005, sure.max(0.005));
        self.gorunum_bas = self.gorunum_bas.clamp(0.0, (sure - self.gorunum_sn).max(0.0));
    }

    pub(crate) fn belge_degisti(&mut self) {
        if let Some(b) = &self.belge {
            self.dalga = Some(b.dalga());
        }
        self.calma_wav = None;
        self.calma_nesil += 1;
        let sure = self.sure();
        self.imlec = self.imlec.clamp(0.0, sure);
        self.kes_son = self.kes_son.clamp(0.0, sure.max(0.0));
        self.kes_bas = self.kes_bas.clamp(0.0, sure.max(0.0));
        self.sure_gorunum_sinirla();
    }

    pub fn calma_durdur(&mut self) {
        if self.oynuyor {
            let sure = self.sure();
            let konum = self.ses.as_ref().map(|m| m.konum()).filter(|k| k.is_finite());
            if let Some(k) = konum {
                self.imlec = k.clamp(0.0, sure);
            }
            if let Some(m) = &mut self.ses {
                m.durdur();
            }
            self.oynuyor = false;
        }
    }

    /// Boşluk / oynat düğmesi: çalıyorsa durdurur, değilse güncel düzenlemeyi çalma WAV'ına yazıp başlatır.
    pub fn calma_degistir(&mut self) {
        if self.oynuyor {
            self.calma_durdur();
            return;
        }
        let Some(belge) = &self.belge else {
            self.hata = Some(t!("open a file first", "önce bir dosya aç").into());
            return;
        };
        if belge.kare_sayisi() == 0 {
            return;
        }
        if self.ses.as_ref().is_some_and(|m| m.bayat()) {
            self.ses = None;
        }
        if self.ses.is_none() {
            match SesMotoru::yeni() {
                Ok(m) => self.ses = Some(m),
                Err(e) => {
                    let m = tf!("could not open the playback engine: {e:#}", "çalma motoru açılamadı: {e:#}");
                    self.ses_hatasi = Some(m.clone());
                    self.hata = Some(m);
                    return;
                }
            }
        }
        let wav = ffmpeg::gecici_yol(&format!("calma_{}.wav", self.calma_nesil));
        if let Err(e) = ffmpeg::wav_yaz(&wav, &belge.ornekler, crate::HIZ) {
            self.hata = Some(tf!("could not prepare playback audio: {e:#}", "çalma sesi hazırlanamadı: {e:#}"));
            return;
        }
        let sure = belge.sure();
        let secim = belge.secim_sn();
        let wav_str = wav.to_string_lossy().into_owned();
        let wav_kopya = wav.clone();
        let coz: raven_ses::Cozucu = Arc::new(move |ad: &str| if ad == wav_str { Some(wav_kopya.clone()) } else { None });
        let iz = SesIzi {
            ad: t!("editor", "editör").into(),
            seviye: 1.0,
            sessiz: false,
            klipler: vec![SesKlip {
                kaynak: wav.to_string_lossy().into_owned(),
                bas: 0.0,
                sure,
                ofset: 0.0,
                seviye: 1.0,
                giris: 0.0,
                cikis: 0.0,
                dongu: false,
            }],
        };
        if let Some(eski) = self.calma_wav.replace(wav) {
            if eski != self.calma_wav.clone().unwrap_or_default() {
                let _ = std::fs::remove_file(&eski);
            }
        }
        if let Some(m) = &mut self.ses {
            m.yukle(vec![iz], coz);
        }
        let bas = match secim {
            Some((a, b)) if self.imlec < a || self.imlec >= b => a,
            Some(_) => self.imlec,
            None if self.imlec >= sure - 0.02 => 0.0,
            None => self.imlec,
        };
        if let Some(m) = &mut self.ses {
            m.oynat(bas);
        }
        self.imlec = bas;
        self.oynuyor = true;
        self.ses_hatasi = None;
        self.hata = None;
    }

    pub(crate) fn geri_ileri(&mut self, ileri: bool) {
        let etiket = match &mut self.belge {
            Some(b) => {
                if ileri {
                    b.yinele()
                } else {
                    b.geri_al()
                }
            }
            None => None,
        };
        match etiket {
            Some(e) => {
                self.belge_degisti();
                self.hata = None;
                self.mesaj = Some(format!("{}: {e}", if ileri { t!("redone", "yinelendi") } else { t!("undone", "geri alındı") }));
            }
            None => {
                self.hata = Some(if ileri { t!("nothing to redo", "yinelenecek bir şey yok").into() } else { t!("nothing to undo", "geri alınacak bir şey yok").into() });
            }
        }
    }
}

impl Drop for SesDurumu {
    fn drop(&mut self) {
        if let Some(w) = &self.calma_wav {
            let _ = std::fs::remove_file(w);
        }
    }
}

pub(crate) fn sonuc_yaz(durum: &mut SesDurumu, sonuc: anyhow::Result<()>, basari: &str) {
    match sonuc {
        Ok(()) => {
            durum.belge_degisti();
            durum.hata = None;
            durum.mesaj = Some(basari.to_string());
        }
        Err(e) => durum.hata = Some(format!("{e:#}")),
    }
}

/// Dosya yöneticisinde klasör açar.
pub fn klasor_ac(yol: &Path) {
    if std::fs::create_dir_all(yol).is_err() {
        return;
    }
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(yol).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(yol).spawn();
    }
}

pub fn zaman_yazi(sn: f64, ince: bool) -> String {
    let sn = sn.max(0.0);
    let dk = (sn / 60.0).floor() as u64;
    let kalan = sn - dk as f64 * 60.0;
    if dk > 0 {
        format!("{dk}:{kalan:05.2}")
    } else if ince {
        format!("{kalan:.3} sn")
    } else {
        format!("{kalan:.2} sn")
    }
}

/// Ses editörü paneli. Panel görünmezse hemen döner; çizim yapmaz, çalmayı da durdurur.
pub fn panel(ui: &mut egui::Ui, durum: &mut SesDurumu) {
    if !ui.is_visible() {
        durum.calma_durdur();
        return;
    }
    let ctx = ui.ctx().clone();

    // Sürükle-bırak dosya.
    let birakilan: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
    if !birakilan.is_empty() {
        ctx.input_mut(|i| i.raw.dropped_files.clear());
        if let Some(p) = birakilan.into_iter().next() {
            if p.is_file() {
                durum.ac(p, &ctx);
            }
        }
    }

    // Arka plan işini yokla.
    let biten = if let Some(kol) = durum.is.as_ref() {
        kol.ctx_koy(ctx.clone());
        if !kol.calisiyor() { Some((kol.hata_al(), kol.sonuc_al())) } else { None }
    } else {
        None
    };
    if let Some((hata, sonuc)) = biten {
        durum.is = None;
        durum.is_etiket = None;
        if let Some(h) = hata {
            durum.mesaj = None;
            durum.hata = Some(h);
        } else if let Some(s) = sonuc {
            durum.ise_uygula(s);
        }
    }

    // Boşluk: oynat/durdur (yazı alanı odaklıyken değil).
    let bosluk = ctx.input(|i| i.key_pressed(egui::Key::Space));
    if bosluk && !ctx.egui_wants_keyboard_input() && !durum.mesgul() {
        durum.calma_degistir();
    }

    // Çalma konumu ve döngü.
    if durum.oynuyor {
        let durum_ses = durum.ses.as_ref().map(|m| (m.konum(), m.bayat()));
        let belge_bilgi = durum.belge.as_ref().map(|b| (b.sure(), b.secim_sn()));
        match (durum_ses, belge_bilgi) {
            (Some((_, true)), _) => {
                durum.calma_durdur();
                durum.ses_hatasi = Some(t!("audio device changed; it reopens when you play", "ses aygıtı değişti; oynatınca yeniden açılır").into());
            }
            (Some((konum, false)), Some((sure, secim))) => {
                let k = konum.clamp(0.0, sure);
                let mut tekrar: Option<f64> = None;
                if durum.dongu {
                    if let Some((a, b)) = secim {
                        if k >= b - 0.01 || k < a - 0.05 {
                            tekrar = Some(a);
                            durum.imlec = a;
                        } else {
                            durum.imlec = k;
                        }
                    } else if k >= sure - 0.01 {
                        tekrar = Some(0.0);
                        durum.imlec = 0.0;
                    } else {
                        durum.imlec = k;
                    }
                } else if k >= sure - 0.02 {
                    durum.oynuyor = false;
                    if let Some(m) = &mut durum.ses {
                        m.durdur();
                    }
                    durum.imlec = sure;
                } else {
                    durum.imlec = k;
                }
                if let (Some(t), true) = (tekrar, durum.oynuyor) {
                    if let Some(m) = &mut durum.ses {
                        m.oynat(t);
                    }
                }
            }
            _ => durum.oynuyor = false,
        }
        if durum.oynuyor {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    crate::editor::ciz(ui, durum, &ctx);
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn varsayilanlar_ve_zaman_yazisi() {
        let d = SesDurumu::yeni();
        assert_eq!(d.bicim, Bicim::Mp3);
        assert_eq!(d.lufs_hedef, -14.0);
        assert_eq!(d.kalite, 192);
        assert!(!d.mesgul());
        assert_eq!(zaman_yazi(3.5, false), "3.50 sn");
        assert_eq!(zaman_yazi(65.25, false), "1:05.25");
        assert_eq!(zaman_yazi(0.25, true), "0.250 sn");
    }

    #[test]
    fn yukleme_sonucu_gorunum_ve_yollari_kurar() {
        let mut d = SesDurumu::yeni();
        let kaynak = PathBuf::from("C:/x/parca.mp3");
        let belge = Belge::yeni(Some(kaynak), vec![0f32; 48_000 * 2]);
        let dalga = belge.dalga();
        d.ise_uygula(IsCikti::Yuklendi { belge, dalga });
        assert!((d.gorunum_sn - 1.0).abs() < 1e-6);
        assert_eq!(d.gorunum_bas, 0.0);
        assert!((d.kes_son - 1.0).abs() < 1e-6);
        assert!(d.kes_cikti.ends_with("parca_spiker.wav"), "{}", d.kes_cikti);
        assert!(d.disa_yol.ends_with("parca_cikti.mp3"), "{}", d.disa_yol);
    }
}
