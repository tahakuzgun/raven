//! Çalma motoru. Bir iş parçacığı karışımı üretip halka tampona koyar; cpal geri çağrısı yalnız kopyalar
//! (bloklamaz, bellek ayırmaz). Konum, hoparlöre giden son karenin proje saatidir.

use crate::HIZ;
use crate::Cozucu;
use crate::karistir::{Karisici, Onbellek};
use anyhow::{Context, Result, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, OutputCallbackInfo, SampleFormat, SizedSample, StreamConfig, SupportedStreamConfig};
use raven_model::SesIzi;
use rtrb::{Consumer, Producer, RingBuffer};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

/// Halka tampondaki bir blok: [`BLOK`] aygıt karesi (10 ms).
const BLOK: usize = 480;
/// Halka tampon kapasitesi (blok). 40 blok = 0,4 sn.
const HALKA: usize = 40;

/// Halka tamponun bir bloğu. `nesil` eski konumdan kalanları ayırır, `t0` bloğun ilk karesinin proje saati.
struct Blok {
    nesil: u32,
    t0: f64,
    veri: [f32; 2 * BLOK],
}

/// Ses iş parçacığına giden komutlar.
enum Komut {
    Yukle(Vec<SesIzi>, Cozucu),
    Oynat(f64),
    Durdur,
    Kapat,
}

/// Ana iş parçacığıyla ses iş parçacığının ortak durumu.
#[derive(Default)]
struct Paylasim {
    /// Konum değişince artar: geri çağrı eski bloklardan kalanları atar.
    nesil: AtomicU32,
    /// Son çalınan karenin proje saati (f64 bitleri).
    konum: AtomicU64,
    oynuyor: AtomicBool,
    /// Akış hata verdiyse (aygıt çıkarıldı vb.) true: motor yeniden kurulmalı.
    bozuk: AtomicBool,
    /// Son üretilen bloğun sol ve sağ tepe değeri (f32 bitleri).
    seviye: [AtomicU32; 2],
}

/// Çalma motoru.
pub struct SesMotoru {
    gonder: Sender<Komut>,
    paylasim: Arc<Paylasim>,
    is: Option<JoinHandle<()>>,
    /// Motorun açıldığı çıkış aygıtı.
    aygit: String,
}

impl SesMotoru {
    /// Varsayılan çıkış cihazını açar. Cihaz yoksa hata.
    pub fn yeni() -> Result<SesMotoru> {
        let paylasim = Arc::new(Paylasim::default());
        let aygit = varsayilan_aygit();
        let (gonder, al) = mpsc::channel();
        let (hazir_gonder, hazir_al) = mpsc::channel();
        let p = paylasim.clone();
        let is = std::thread::Builder::new()
            .name("raven-ses".into())
            .spawn(move || isci(al, p, hazir_gonder))
            .context("ses iş parçacığı açılamadı")?;
        hazir_al.recv().context("ses iş parçacığı başlamadı")??;
        Ok(SesMotoru { gonder, paylasim, is: Some(is), aygit })
    }

    /// Windows'un varsayılan çıkışı değiştiyse ya da akış bozulduysa true: motor yeniden kurulmalı.
    pub fn bayat(&self) -> bool {
        self.paylasim.bozuk.load(Ordering::Relaxed) || self.aygit != varsayilan_aygit()
    }

    /// Çizelgeyi verir. Çalarken de çağrılabilir (canlı düzenleme: kaldığı yerden yeni karışımla sürer).
    pub fn yukle(&mut self, izler: Vec<SesIzi>, coz: Cozucu) {
        let _ = self.gonder.send(Komut::Yukle(izler, coz));
    }

    /// `t` saniyesinden çalmaya başlar (çalıyorsa oraya atlar).
    pub fn oynat(&mut self, t: f64) {
        self.paylasim.oynuyor.store(true, Ordering::Relaxed);
        let _ = self.gonder.send(Komut::Oynat(t));
    }

    pub fn durdur(&mut self) {
        self.paylasim.oynuyor.store(false, Ordering::Relaxed);
        let _ = self.gonder.send(Komut::Durdur);
    }

    pub fn oynuyor(&self) -> bool {
        self.paylasim.oynuyor.load(Ordering::Relaxed)
    }

    /// Hoparlöre verilen son örneğe göre proje saati. Görüntü buna uyar.
    pub fn konum(&self) -> f64 {
        f64::from_bits(self.paylasim.konum.load(Ordering::Relaxed))
    }

    /// Son bloğun sol/sağ tepe değeri (gösterge için).
    pub fn seviye(&self) -> [f32; 2] {
        [0, 1].map(|k| f32::from_bits(self.paylasim.seviye[k].load(Ordering::Relaxed)))
    }
}

impl Drop for SesMotoru {
    fn drop(&mut self) {
        let _ = self.gonder.send(Komut::Kapat);
        if let Some(h) = self.is.take() {
            let _ = h.join();
        }
    }
}

fn varsayilan_aygit() -> String {
    cpal::default_host().default_output_device().and_then(|a| a.id().ok()).map(|k| format!("{k:?}")).unwrap_or_default()
}

/// Ses iş parçacığı: aygıtı açar, sonra komutları ve üretimi yönetir.
fn isci(al: Receiver<Komut>, p: Arc<Paylasim>, hazir: Sender<Result<()>>) {
    // Akış bu değişkende yaşar: düşünce ses durur.
    let (_akis, uretici, hiz) = match aygit_kur(p.clone()) {
        Ok(k) => k,
        Err(e) => {
            let _ = hazir.send(Err(e));
            return;
        }
    };
    let _ = hazir.send(Ok(()));
    let mut kar = Karistirici::yeni(p, uretici, hiz);
    kar.calistir(&al);
}

/// Çıkış aygıtını ve akışı kurar; akış çalmaya başlamış döner.
fn aygit_kur(p: Arc<Paylasim>) -> Result<(cpal::Stream, Producer<Blok>, u32)> {
    let aygit = cpal::default_host().default_output_device().context("ses çıkış cihazı yok")?;
    let ayar = ayar_sec(&aygit)?;
    let (uretici, tuketici) = RingBuffer::<Blok>::new(HALKA);
    let hiz = ayar.sample_rate();
    let kanal = ayar.channels().max(1) as usize;
    let durum = p.clone();
    let calar = Calar { tuketici, p, hiz, kanal, mevcut: None, pos: 0 };
    let akis = match ayar.sample_format() {
        SampleFormat::F32 => akis_kur::<f32>(&aygit, ayar.config(), calar, durum)?,
        SampleFormat::I16 => akis_kur::<i16>(&aygit, ayar.config(), calar, durum)?,
        f => bail!("ses aygıtı desteklenmeyen örnek biçimi istiyor: {f:?}"),
    };
    akis.play().context("ses akışı başlatılamadı")?;
    Ok((akis, uretici, hiz))
}

/// 48 kHz'i destekleyen biçimi seçer (f32 ve stereo tercih). Yoksa aygıtın varsayılanı; o da olmazsa hata.
fn ayar_sec(aygit: &cpal::Device) -> Result<SupportedStreamConfig> {
    let aralik = aygit
        .supported_output_configs()?
        .filter(|r| matches!(r.sample_format(), SampleFormat::F32 | SampleFormat::I16))
        .filter(|r| r.min_sample_rate() <= HIZ && r.max_sample_rate() >= HIZ)
        .min_by_key(|r| (r.sample_format() != SampleFormat::F32, r.channels() != 2));
    if let Some(s) = aralik.and_then(|r| r.try_with_sample_rate(HIZ)) {
        return Ok(s);
    }
    let varsayilan = aygit.default_output_config()?;
    if !matches!(varsayilan.sample_format(), SampleFormat::F32 | SampleFormat::I16) {
        bail!("ses aygıtı desteklenmeyen örnek biçimi kullanıyor");
    }
    Ok(varsayilan)
}

fn akis_kur<T: SizedSample + FromSample<f32>>(aygit: &cpal::Device, yapi: StreamConfig, mut calar: Calar, durum: Arc<Paylasim>) -> Result<cpal::Stream> {
    aygit
        .build_output_stream::<T, _, _>(
            yapi,
            move |veri: &mut [T], _: &OutputCallbackInfo| calar.doldur(veri),
            move |e: cpal::Error| {
                durum.bozuk.store(true, Ordering::Relaxed);
                eprintln!("ses hatası: {e}");
            },
            None,
        )
        .context("ses akışı kurulamadı")
}

/// Geri çağrının durumu. Yalnız halka tamponu okur ve aygıt biçimine kopyalar.
struct Calar {
    tuketici: Consumer<Blok>,
    p: Arc<Paylasim>,
    hiz: u32,
    kanal: usize,
    mevcut: Option<Blok>,
    pos: usize,
}

impl Calar {
    fn doldur<T: SizedSample + FromSample<f32>>(&mut self, veri: &mut [T]) {
        let nesil = self.p.nesil.load(Ordering::Acquire);
        let mut son = None;
        for kare in veri.chunks_exact_mut(self.kanal) {
            match self.sonraki(nesil) {
                Some((l, r, t)) => {
                    yaz(kare, l, r);
                    son = Some(t);
                }
                // Blok yok: sessizlik. Konum ilerlemez, böylece saat kaymaz.
                None => yaz(kare, 0.0, 0.0),
            }
        }
        if let Some(t) = son {
            self.p.konum.store(t.to_bits(), Ordering::Relaxed);
        }
    }

    /// Sıradaki stereo kare, o karenin proje saatiyle. Eski nesil bloklar atlanır.
    fn sonraki(&mut self, nesil: u32) -> Option<(f32, f32, f64)> {
        loop {
            if let Some(b) = &self.mevcut {
                if b.nesil == nesil && self.pos < BLOK {
                    let (l, r) = (b.veri[2 * self.pos], b.veri[2 * self.pos + 1]);
                    self.pos += 1;
                    return Some((l, r, b.t0 + self.pos as f64 / self.hiz as f64));
                }
            }
            match self.tuketici.pop() {
                Ok(b) if b.nesil == nesil => {
                    self.mevcut = Some(b);
                    self.pos = 0;
                }
                Ok(_) => {}
                Err(_) => {
                    self.mevcut = None;
                    return None;
                }
            }
        }
    }
}

/// Bir stereo kareyi aygıt kanallarına yazar: mono'da ortalama, ikiden fazla kanalda fazlası sessiz.
fn yaz<T: SizedSample + FromSample<f32>>(kare: &mut [T], l: f32, r: f32) {
    match kare {
        [tek] => *tek = T::from_sample((l + r) * 0.5),
        [sol, sag, geri @ ..] => {
            *sol = T::from_sample(l);
            *sag = T::from_sample(r);
            for x in geri {
                *x = T::from_sample(0.0f32);
            }
        }
        [] => {}
    }
}

/// Üretici taraf: karışımı 48 kHz üretir, aygıt hızına çevirir, blok blok halka tampona koyar.
struct Karistirici {
    p: Arc<Paylasim>,
    uretici: Producer<Blok>,
    hiz: u32,
    karisici: Karisici,
    onbellek: Onbellek,
    calis: bool,
    /// Konumlanma karesi (48 kHz) ve onun proje saati.
    taban: u64,
    t_taban: f64,
    /// Üretilmiş 48 kHz örnekler; `ara[0]` `ara_bas` karesi.
    ara: Vec<f32>,
    ara_bas: u64,
    /// Sıradaki aygıt karesi (taban'dan itibaren) ve `cikis[0]`'ın aygıt karesi.
    sonraki: u64,
    cikis: Vec<f32>,
    cikis_bas: u64,
}

impl Karistirici {
    fn yeni(p: Arc<Paylasim>, uretici: Producer<Blok>, hiz: u32) -> Karistirici {
        Karistirici {
            p,
            uretici,
            hiz,
            karisici: Karisici::bos(),
            onbellek: HashMap::new(),
            calis: false,
            taban: 0,
            t_taban: 0.0,
            ara: Vec::new(),
            ara_bas: 0,
            sonraki: 0,
            cikis: Vec::new(),
            cikis_bas: 0,
        }
    }

    fn calistir(&mut self, al: &Receiver<Komut>) {
        loop {
            if !self.calis {
                match al.recv() {
                    Ok(k) => {
                        if !self.komut(k) {
                            return;
                        }
                    }
                    Err(_) => return,
                }
                continue;
            }
            while let Ok(k) = al.try_recv() {
                if !self.komut(k) {
                    return;
                }
            }
            if !self.calis {
                continue;
            }
            if self.uretici.slots() > 0 {
                self.uret();
            } else {
                // Halka dolu: tüketiciyi bekle, bu arada komutlara bak.
                match al.recv_timeout(Duration::from_millis(4)) {
                    Ok(k) => {
                        if !self.komut(k) {
                            return;
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        }
    }

    /// Komutu uygular. False dönerse iş parçacığı bitmeli.
    fn komut(&mut self, k: Komut) -> bool {
        match k {
            Komut::Yukle(izler, coz) => {
                self.karisici = Karisici::kur(&izler, &*coz, &mut self.onbellek);
                if self.calis {
                    // Yeni karışım, dinlenen konumdan devam eder.
                    let t = f64::from_bits(self.p.konum.load(Ordering::Relaxed));
                    self.konuma_al(t);
                }
            }
            Komut::Oynat(t) => {
                self.konuma_al(t);
                self.calis = true;
            }
            Komut::Durdur => {
                self.calis = false;
                self.nesil_artir();
                self.ara.clear();
                self.cikis.clear();
                for a in &self.p.seviye {
                    a.store(0, Ordering::Relaxed);
                }
            }
            Komut::Kapat => return false,
        }
        true
    }

    /// Eski halka içeriğini geçersiz kılar: geri çağrı onları atar.
    fn nesil_artir(&self) {
        let n = self.p.nesil.load(Ordering::Relaxed).wrapping_add(1);
        self.p.nesil.store(n, Ordering::Release);
    }

    /// Üretimi `t` saniyesine taşır.
    fn konuma_al(&mut self, t: f64) {
        self.nesil_artir();
        self.taban = (t.max(0.0) * HIZ as f64).round() as u64;
        self.t_taban = self.taban as f64 / HIZ as f64;
        self.ara.clear();
        self.ara_bas = self.taban;
        self.sonraki = 0;
        self.cikis.clear();
        self.cikis_bas = 0;
        self.p.konum.store(t.to_bits(), Ordering::Relaxed);
    }

    /// 10 ms'lik 48 kHz karışım üretir, aygıt hızına çevirir ve tam blokları halkaya koyar.
    fn uret(&mut self) {
        let mut tmp = [0f32; 2 * BLOK];
        let baslangic = self.ara_bas + (self.ara.len() / 2) as u64;
        self.karisici.blok_uret(baslangic, &mut tmp);
        for (k, a) in self.p.seviye.iter().enumerate() {
            let tepe = tmp.iter().skip(k).step_by(2).fold(0f32, |m, x| m.max(x.abs()));
            a.store(tepe.to_bits(), Ordering::Relaxed);
        }
        self.ara.extend_from_slice(&tmp);
        self.yeniden_ornekle();
        self.blok_gonder();
    }

    /// Aygıt karelerini 48 kHz tamponundan doğrusal enterpolasyonla üretir.
    /// Aygıt karesi j, kaynakta `taban + j * 48000 / hiz` konumuna düşer (tamsayı aritmetiği, kayma yok).
    fn yeniden_ornekle(&mut self) {
        let hiz = self.hiz as u64;
        let bitis = self.ara_bas + (self.ara.len() / 2) as u64;
        loop {
            let pay = self.taban * hiz + self.sonraki * HIZ as u64;
            let i = pay / hiz;
            if i + 1 >= bitis {
                break;
            }
            let frac = (pay % hiz) as f32 / hiz as f32;
            let a = (i - self.ara_bas) as usize * 2;
            let (l0, r0, l1, r1) = (self.ara[a], self.ara[a + 1], self.ara[a + 2], self.ara[a + 3]);
            self.cikis.push(l0 + (l1 - l0) * frac);
            self.cikis.push(r0 + (r1 - r0) * frac);
            self.sonraki += 1;
        }
        // Bir sonraki aygıt karesinin kaynağından önceki örnekler artık gerekmez.
        let i = (self.taban * hiz + self.sonraki * HIZ as u64) / hiz;
        let at = (i.saturating_sub(self.ara_bas) as usize).min(self.ara.len() / 2);
        self.ara.drain(..at * 2);
        self.ara_bas += at as u64;
    }

    /// Aygıt hızındaki birikmiş örnekleri, halkada yer varken, tam bloklar hâlinde koyar.
    fn blok_gonder(&mut self) {
        let nesil = self.p.nesil.load(Ordering::Relaxed);
        while self.cikis.len() >= 2 * BLOK && self.uretici.slots() > 0 {
            let mut veri = [0f32; 2 * BLOK];
            veri.copy_from_slice(&self.cikis[..2 * BLOK]);
            let t0 = self.t_taban + self.cikis_bas as f64 / self.hiz as f64;
            if self.uretici.push(Blok { nesil, t0, veri }).is_err() {
                break;
            }
            self.cikis.drain(..2 * BLOK);
            self.cikis_bas += BLOK as u64;
        }
    }
}
