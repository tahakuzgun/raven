//! Symphonia ile süreçsiz çözme. ffmpeg'in her açılışı makinede ~0,8 sn sürdüğü için varsayılan yol budur.
//! Çıktı her zaman stereo ve istenen hızdadır. Mono kaynak iki kanala 0.7071 kazançla yayılır (ffmpeg
//! `-ac 2` ile aynı seviye). MP4'te ses izi seçilir. Dosya açılamazsa None döner: çağıran ffmpeg'e düşer.

use std::fs::File;
use std::path::Path;
use symphonia::core::codecs::audio::{AudioCodecParameters, AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase};

/// Mono -> stereo kazancı: ffmpeg'in yükseltmesiyle aynı (-3 dB).
const MONO_KAZANC: f32 = std::f32::consts::FRAC_1_SQRT_2;
/// Tampondan bu kadar kare birikince baştan atılır (her karede kaydırma yapmamak için).
const KIRPMA: usize = 16_384;

/// Bir dosyanın ses izi hakkında bilgi.
struct Iz {
    id: u32,
    tb: Option<TimeBase>,
    kare: Option<u64>,
    params: AudioCodecParameters,
}

/// Dosyayı açar, ses izini seçer. Biçim tanınmazsa ya da ses izi yoksa None.
fn ac_okuyucu(yol: &Path) -> Option<(Box<dyn FormatReader>, Iz)> {
    let dosya = File::open(yol).ok()?;
    let mss = MediaSourceStream::new(Box::new(dosya), Default::default());
    let mut ipucu = Hint::new();
    if let Some(uzanti) = yol.extension().and_then(|u| u.to_str()) {
        ipucu.with_extension(uzanti);
    }
    let okuyucu = symphonia::default::get_probe()
        .probe(&ipucu, mss, FormatOptions::default(), MetadataOptions::default())
        .ok()?;
    let iz = {
        let t = okuyucu.default_track(TrackType::Audio)?;
        Iz { id: t.id, tb: t.time_base, kare: t.num_frames, params: t.codec_params.as_ref()?.audio()?.clone() }
    };
    Some((okuyucu, iz))
}

/// Symphonia ile açık bir ses akışı. `oku` ffmpeg akışıyla aynı sözleşmeyi verir.
pub struct SymAkis {
    okuyucu: Box<dyn FormatReader>,
    kod: Box<dyn AudioDecoder>,
    iz: u32,
    kaynak_hz: u32,
    hiz: u32,
    /// Çözülmüş stereo kaynak kareleri; `tampon[0..2]` kaynak karesi `bas`.
    tampon: Vec<f32>,
    bas: u64,
    ham: Vec<f32>,
    /// Çıkış karesi k, kaynakta `x0 + k * kaynak_hz / hiz` konumuna düşer (tamsayı aritmetiği).
    x0: u64,
    k: u64,
    bitti: bool,
}

impl SymAkis {
    /// `yol` dosyasını `saniye` anından, stereo `hiz` hızında açar. Kesin atlama: dosya başına en yakın
    /// paket okunur, fazlası atılır. Açılamazsa None.
    pub fn ac(yol: &Path, saniye: f64, hiz: u32) -> Option<SymAkis> {
        let (mut okuyucu, iz) = ac_okuyucu(yol)?;
        let kaynak_hz = iz.params.sample_rate?;
        let mut kod = symphonia::default::get_codecs().make_audio_decoder(&iz.params, &AudioDecoderOptions::default()).ok()?;
        let mut bas = 0u64;
        if saniye > 0.0 {
            let tb = iz.tb?;
            let t = Time::try_from_secs_f64(saniye)?;
            let sonuc = okuyucu.seek(SeekMode::Accurate, SeekTo::Time { time: t, track_id: Some(iz.id) }).ok()?;
            bas = (tb.calc_time(sonuc.actual_ts)?.as_secs_f64() * kaynak_hz as f64).round() as u64;
            kod.reset();
        }
        Some(SymAkis {
            okuyucu,
            kod,
            iz: iz.id,
            kaynak_hz,
            hiz,
            tampon: Vec::new(),
            bas,
            ham: Vec::new(),
            x0: (saniye.max(0.0) * kaynak_hz as f64).round() as u64,
            k: 0,
            bitti: false,
        })
    }

    /// `hedef`i stereo örneklerle doldurur. Dönen: yazılan örnek sayısı. 0 ise akış bitti.
    pub fn oku(&mut self, hedef: &mut [f32]) -> usize {
        let (hiz, kaynak_hz) = (self.hiz as u64, self.kaynak_hz as u64);
        let mut n = 0;
        while n + 1 < hedef.len() {
            let pay = self.x0 * hiz + self.k * kaynak_hz;
            let i = pay / hiz;
            let frac = (pay % hiz) as f32 / hiz as f32;
            self.kapsa(i + 1);
            let son = self.bas + (self.tampon.len() / 2) as u64;
            if i >= son {
                break;
            }
            let a = self.kare(i);
            let b = self.kare((i + 1).min(son - 1));
            hedef[n] = a[0] + (b[0] - a[0]) * frac;
            hedef[n + 1] = a[1] + (b[1] - a[1]) * frac;
            n += 2;
            self.k += 1;
            self.buda(i);
        }
        n
    }

    /// `f` kaynak karesi tampondaysa değeri; değilse sessizlik.
    fn kare(&self, f: u64) -> [f32; 2] {
        if f < self.bas || f >= self.bas + (self.tampon.len() / 2) as u64 {
            return [0.0, 0.0];
        }
        let o = (f - self.bas) as usize * 2;
        [self.tampon[o], self.tampon[o + 1]]
    }

    /// `f` karesi çözülene kadar paket okur. Dosya biterse durur.
    fn kapsa(&mut self, f: u64) {
        while !self.bitti && self.bas + (self.tampon.len() / 2) as u64 <= f {
            self.paket();
        }
    }

    /// Ses izinin bir sonraki paketini çözüp tampona ekler.
    fn paket(&mut self) {
        loop {
            let p = match self.okuyucu.next_packet() {
                Ok(Some(p)) => p,
                _ => {
                    self.bitti = true;
                    return;
                }
            };
            if p.track_id != self.iz {
                continue;
            }
            match self.kod.decode(&p) {
                Ok(buf) => {
                    let ch = buf.spec().channels().count().max(1);
                    buf.copy_to_vec_interleaved(&mut self.ham);
                    for kare in self.ham.chunks_exact(ch) {
                        if ch == 1 {
                            let s = kare[0] * MONO_KAZANC;
                            self.tampon.push(s);
                            self.tampon.push(s);
                        } else {
                            self.tampon.push(kare[0]);
                            self.tampon.push(kare[1]);
                        }
                    }
                    return;
                }
                Err(Error::DecodeError(_)) => continue,
                Err(_) => {
                    self.bitti = true;
                    return;
                }
            }
        }
    }

    /// `i` karesinden önceki kareleri tampondan atar (toplu, her karede değil).
    fn buda(&mut self, i: u64) {
        let at = (i.saturating_sub(self.bas) as usize).min(self.tampon.len() / 2);
        if at >= KIRPMA {
            self.tampon.drain(..at * 2);
            self.bas += at as u64;
        }
    }
}

/// Dosyanın süresi (saniye), kare sayısından. Süre bilinmiyorsa None.
pub fn sure(yol: &Path) -> Option<f64> {
    let (_, iz) = ac_okuyucu(yol)?;
    Some(iz.kare? as f64 / iz.params.sample_rate? as f64)
}
