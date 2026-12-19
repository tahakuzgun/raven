//! A Raven project (`*.raven.json`) as a FilmCraft [`MediaSource`].
//!
//! Frames come from `raven_model::degerlendir` and the `raven_gpu` renderer (through
//! `raven-calisma`, which also runs embedded Rust scenes and the match scene scripts). The
//! project file is read again whenever its mtime changes. On wasm32 the source compiles without
//! the GPU crate and returns black frames.

use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Mutex, PoisonError};

use filmcraft_color::ColorInfo;
use filmcraft_frame::{AudioBuffer, VideoFrame};
#[cfg(not(target_arch = "wasm32"))]
use filmcraft_media::MediaError;
use filmcraft_media::{AudioStreamInfo, FrameRequest, MediaInfo, MediaKind, MediaSource, Result, VideoStreamInfo};
use filmcraft_time::{FrameRate, Tick};

/// Low memory budget for a clip's renderer (128–256 MiB): scenes are drawn one at a time.
pub const BUTCE: usize = 192 << 20;

/// What `file.newRavenScene` needs from a project file.
#[derive(Clone, Debug)]
pub struct RavenSceneInfo {
    pub ad: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub seconds: f64,
}

/// Read the project summary (name, size, frame rate, duration) from a `.raven.json` file.
#[cfg(not(target_arch = "wasm32"))]
pub fn oku_bilgi(path: &Path) -> std::result::Result<RavenSceneInfo, String> {
    let proje = raven_model::Proje::oku(path).map_err(|e| format!("{e:#}"))?;
    if proje.genislik == 0 || proje.yukseklik == 0 {
        return Err(format!("{}: width and height must be positive", path.display()));
    }
    if !(proje.fps.is_finite() && proje.fps > 0.0) {
        return Err(format!("{}: fps must be positive", path.display()));
    }
    Ok(RavenSceneInfo { ad: proje.ad.clone(), width: proje.genislik, height: proje.yukseklik, fps: proje.fps, seconds: proje.sure() })
}

#[cfg(target_arch = "wasm32")]
pub fn oku_bilgi(path: &Path) -> std::result::Result<RavenSceneInfo, String> {
    Err(format!("{}: Raven scenes need the desktop renderer", path.display()))
}

pub struct RavenSceneSource {
    path: PathBuf,
    info: MediaInfo,
    #[cfg(not(target_arch = "wasm32"))]
    durum: Mutex<Durum>,
}

#[cfg(not(target_arch = "wasm32"))]
struct Durum {
    kareci: Option<raven_calisma::calisma::Kareci>,
    karisim: Option<raven_ses::Karisim>,
    degisme: Option<std::time::SystemTime>,
}

impl RavenSceneSource {
    pub fn new(path: impl Into<PathBuf>, width: u32, height: u32, rate: FrameRate, duration: Tick) -> Self {
        let path = path.into();
        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Raven Scene").to_string();
        let video = Some(VideoStreamInfo {
            width: width.max(1),
            height: height.max(1),
            frame_rate: rate,
            par: (1, 1),
            codec: "Raven Scene".into(),
            pixel_format: "RGBA 8-bit".into(),
            color: ColorInfo::SRGB_FULL,
            has_alpha: false,
            bitrate: None,
            hdr: None,
            color_assumed: None,
            dolby_vision: None,
            dolby_vision_switches: false,
        });
        let audio_streams = vec![AudioStreamInfo { sample_rate: 48_000, channels: 2, codec: "PCM (Raven Scene)".into(), bits_per_sample: Some(32) }];
        let info = MediaInfo {
            name,
            kind: MediaKind::Synthetic,
            duration,
            video,
            audio_streams,
            container: "Raven Scene".into(),
            start_timecode: None,
            drop_frame_timecode: false,
            file_size: None,
        };
        Self {
            path,
            info,
            #[cfg(not(target_arch = "wasm32"))]
            durum: Mutex::new(Durum { kareci: None, karisim: None, degisme: None }),
        }
    }

    pub fn with_name(mut self, name: &str) -> Self {
        self.info.name = name.to_string();
        self
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    #[cfg(target_arch = "wasm32")]
    fn frame_size(&self, scale: f32) -> (u32, u32) {
        let (fw, fh) = self.info.video.as_ref().map(|v| (v.width, v.height)).unwrap_or((1920, 1080));
        let s = scale.clamp(1.0 / 64.0, 1.0);
        (((fw as f32 * s).round() as u32).max(2), ((fh as f32 * s).round() as u32).max(2))
    }
}

#[cfg(target_arch = "wasm32")]
impl MediaSource for RavenSceneSource {
    fn info(&self) -> &MediaInfo {
        &self.info
    }

    fn video_frame(&self, req: FrameRequest) -> Result<Arc<VideoFrame>> {
        let rate = self.info.frame_rate();
        let time = req.time.max(Tick::ZERO);
        let (w, h) = self.frame_size(req.scale);
        let uzunluk = (w as usize).saturating_mul(h as usize).saturating_mul(4);
        let mut px = vec![0u8; uzunluk];
        for p in px.chunks_exact_mut(4) {
            p[3] = 255;
        }
        Ok(Arc::new(VideoFrame::rgba8(w, h, px).with_pts(rate.tick_of(rate.frame_at(time)))))
    }

    fn audio(&self, start: i64, frames: usize, sample_rate: u32) -> Result<AudioBuffer> {
        let _ = start;
        filmcraft_media::validate_audio_buffer_shape(2, frames)?;
        Ok(AudioBuffer::silence(sample_rate, 2, frames))
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl MediaSource for RavenSceneSource {
    fn info(&self) -> &MediaInfo {
        &self.info
    }

    fn video_frame(&self, req: FrameRequest) -> Result<Arc<VideoFrame>> {
        let v = self.info.video.as_ref().ok_or(MediaError::NoStream("video"))?;
        let rate = v.frame_rate;
        let time = req.time.max(Tick::ZERO);
        let width = ((f64::from(v.width) * f64::from(req.scale.clamp(1.0 / 64.0, 1.0))).round() as u32).max(1);
        let mut durum = self.durum.lock().unwrap_or_else(PoisonError::into_inner);
        let Durum { kareci, karisim, degisme } = &mut *durum;
        if kareci.is_none() {
            let mut k = raven_calisma::calisma::Kareci::yeni().map_err(|e| MediaError::Decode(format!("Raven renderer: {e:#}")))?;
            k.cizici.butce = BUTCE;
            *kareci = Some(k);
        }
        let k = kareci.as_mut().ok_or_else(|| MediaError::Decode("Raven renderer is missing".into()))?;
        let simdi = k.ac(&self.path).map_err(|e| MediaError::Decode(format!("{}: {e:#}", self.path.display())))?.degisme;
        if *degisme != simdi {
            *degisme = simdi;
            *karisim = None;
        }
        let (w, h, px) = k.rgba(&self.path, time.seconds(), width).map_err(|e| MediaError::Decode(format!("{}: {e:#}", self.path.display())))?;
        Ok(Arc::new(VideoFrame::rgba8(w, h, px).with_pts(rate.tick_of(rate.frame_at(time)))))
    }

    fn audio(&self, start: i64, frames: usize, sample_rate: u32) -> Result<AudioBuffer> {
        filmcraft_media::validate_audio_buffer_shape(2, frames)?;
        let mut out = AudioBuffer::silence(sample_rate, 2, frames);
        if frames == 0 || sample_rate == 0 {
            return Ok(out);
        }
        let mut durum = self.durum.lock().unwrap_or_else(PoisonError::into_inner);
        let Durum { kareci, karisim, degisme } = &mut *durum;
        if kareci.is_none() {
            let mut k = raven_calisma::calisma::Kareci::yeni().map_err(|e| MediaError::Decode(format!("Raven renderer: {e:#}")))?;
            k.cizici.butce = BUTCE;
            *kareci = Some(k);
        }
        let k = kareci.as_mut().ok_or_else(|| MediaError::Decode("Raven renderer is missing".into()))?;
        let simdi = k.ac(&self.path).map_err(|e| MediaError::Decode(format!("{}: {e:#}", self.path.display())))?.degisme;
        if *degisme != simdi {
            *degisme = simdi;
            *karisim = None;
        }
        if karisim.is_none() {
            let c = k.ac(&self.path).map_err(|e| MediaError::Decode(format!("{}: {e:#}", self.path.display())))?;
            let coz = c.cozucu();
            let yeni = raven_ses::Karisim::kur(&c.proje.ses, &*coz);
            *karisim = Some(yeni);
        }
        let k = karisim.as_mut().ok_or_else(|| MediaError::Decode("Raven audio mixer is missing".into()))?;
        doldur(k, &mut out, start, sample_rate)?;
        Ok(out)
    }
}

/// Fill a stereo planar buffer at `sample_rate` from the 48 kHz interleaved mixer in chunks.
#[cfg(not(target_arch = "wasm32"))]
fn doldur(karisim: &mut raven_ses::Karisim, out: &mut AudioBuffer, start: i64, sample_rate: u32) -> Result<()> {
    const KAYNAK: u32 = 48_000;
    let frames = out.frames();
    let mut i = 0usize;
    if sample_rate == KAYNAK {
        let mut buf: Vec<f32> = Vec::new();
        while i < frames {
            let n = (frames - i).min(8192);
            buf.clear();
            buf.resize(n * 2, 0.0);
            karisim.blok_uret(start.saturating_add(i as i64), &mut buf);
            for k in 0..n {
                out.channels[0][i + k] = buf[2 * k];
                out.channels[1][i + k] = buf[2 * k + 1];
            }
            i += n;
        }
        return Ok(());
    }
    let sr = f64::from(sample_rate);
    let parca = ((65_536.0 * sr / f64::from(KAYNAK)).ceil() as usize).clamp(1, 8192);
    let mut ham: Vec<f32> = Vec::new();
    let mut pencere: [Vec<f32>; 2] = [Vec::new(), Vec::new()];
    while i < frames {
        let n = (frames - i).min(parca);
        let s0 = start.saturating_add(i as i64);
        let first = (s0 as f64 * f64::from(KAYNAK) / sr).floor();
        let son = ((s0 as f64 + n as f64) * f64::from(KAYNAK) / sr).ceil() + 1.0;
        let uzunluk = (son - first).ceil().clamp(1.0, 1_000_000.0) as usize;
        let src0 = if first.is_finite() { first as i64 } else { 0 };
        ham.clear();
        ham.resize(uzunluk * 2, 0.0);
        karisim.blok_uret(src0, &mut ham);
        for c in 0..2 {
            pencere[c].clear();
            pencere[c].resize(uzunluk, 0.0);
        }
        for k in 0..uzunluk {
            pencere[0][k] = ham[2 * k];
            pencere[1][k] = ham[2 * k + 1];
        }
        let mut cikti = [vec![0.0f32; n], vec![0.0f32; n]];
        filmcraft_media::resample_window_into(&pencere, src0, KAYNAK, s0, sample_rate, &mut cikti);
        for k in 0..n {
            out.channels[0][i + k] = cikti[0][k];
            out.channels[1][i + k] = cikti[1][k];
        }
        i += n;
    }
    Ok(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn gecici(ad: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("raven_scene_test_{}_{ad}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn proje_yaz(yol: &Path, renk: &str, w: u32, h: u32, fps: f64) {
        let json = format!(
            r##"{{"ad":"Deneme","genislik":{w},"yukseklik":{h},"fps":{fps},"arka":"#000000","klasorler":[],
            "sahneler":[{{"id":"s1","ad":"sahne","bas":0.0,"sure":3.0,"katmanlar":[{{"id":"k1","ad":"kutu","icerik":{{"tur":"duz","renk":"{renk}"}}}}]}}]}}"##
        );
        std::fs::write(yol, json).unwrap();
    }

    #[test]
    fn kare_raven_kare_ciktisiyla_ayni() {
        let d = gecici("ayni");
        let yol = d.join("p.raven.json");
        proje_yaz(&yol, "#ff8000", 320, 180, 25.0);
        let rate = FrameRate::FPS_25;
        let src = RavenSceneSource::new(&yol, 320, 180, rate, Tick::from_seconds_f64(3.0));
        let t = Tick::from_seconds_f64(1.0);
        let kare = src.video_frame(FrameRequest { time: t, scale: 0.5 }).unwrap();
        let mut kareci = raven_calisma::calisma::Kareci::yeni().unwrap();
        let (w, h, raven) = kareci.rgba(&yol, 1.0, 160).unwrap();
        assert_eq!((kare.width, kare.height), (w, h));
        let rgba = kare.to_rgba8();
        assert_eq!(rgba.len(), raven.len());
        let fark = rgba.iter().zip(&raven).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap_or(0);
        assert!(fark <= 2, "en büyük piksel farkı {fark}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn proje_degisince_yeni_kare() {
        let d = gecici("degisim");
        let yol = d.join("p.raven.json");
        proje_yaz(&yol, "#ff0000", 64, 36, 25.0);
        let src = RavenSceneSource::new(&yol, 64, 36, FrameRate::FPS_25, Tick::from_seconds_f64(3.0));
        let a = src.video_frame(FrameRequest::full(Tick::ZERO)).unwrap().to_rgba8();
        assert_eq!(&a[..4], &[255, 0, 0, 255]);
        proje_yaz(&yol, "#0000ff", 64, 36, 25.0);
        let dosya = std::fs::OpenOptions::new().write(true).open(&yol).unwrap();
        dosya.set_modified(SystemTime::now() + Duration::from_secs(2)).unwrap();
        let b = src.video_frame(FrameRequest::full(Tick::ZERO)).unwrap().to_rgba8();
        assert_eq!(&b[..4], &[0, 0, 255, 255]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn olcek_istenen_boyutu_verir() {
        let d = gecici("olcek");
        let yol = d.join("p.raven.json");
        proje_yaz(&yol, "#00ff00", 320, 180, 25.0);
        let src = RavenSceneSource::new(&yol, 320, 180, FrameRate::FPS_25, Tick::from_seconds_f64(3.0));
        let kare = src.video_frame(FrameRequest { time: Tick::ZERO, scale: 0.25 }).unwrap();
        assert_eq!((kare.width, kare.height), (80, 44));
        let _ = std::fs::remove_dir_all(&d);
    }

    fn wav_yaz(yol: &Path, ornek: usize) {
        let mut b = Vec::with_capacity(44 + ornek * 4);
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&((36 + ornek * 4) as u32).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&48_000u32.to_le_bytes());
        b.extend_from_slice(&(48_000 * 4u32).to_le_bytes());
        b.extend_from_slice(&4u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&((ornek * 4) as u32).to_le_bytes());
        for i in 0..ornek {
            let s = ((i as f32 / 48_000.0 * std::f32::consts::TAU * 440.0).sin() * 8000.0) as i16;
            for _ in 0..2 {
                b.extend_from_slice(&s.to_le_bytes());
            }
        }
        std::fs::write(yol, b).unwrap();
    }

    #[test]
    fn ses_spektrumu_ve_ornek_hizi() {
        let d = gecici("ses");
        let yol = d.join("p.raven.json");
        proje_yaz(&yol, "#00ff00", 64, 36, 25.0);
        wav_yaz(&d.join("t.wav"), 24_000);
        let metin = std::fs::read_to_string(&yol).unwrap();
        let metin =
            metin.replacen("\"klasorler\":[]", "\"klasorler\":[],\"ses\":[{\"ad\":\"m\",\"klipler\":[{\"kaynak\":\"t.wav\",\"bas\":0.0,\"sure\":0.5}]}]", 1);
        std::fs::write(&yol, metin).unwrap();
        let src = RavenSceneSource::new(&yol, 64, 36, FrameRate::FPS_25, Tick::from_seconds_f64(3.0));
        let a = src.audio(0, 4800, 48_000).unwrap();
        assert_eq!(a.channel_count(), 2);
        assert_eq!(a.frames(), 4800);
        assert!(a.channels[0].iter().any(|s| s.abs() > 0.05), "karışım sesi duyulmalı");
        let b = src.audio(-10, 10, 48_000).unwrap();
        assert!(b.channels.iter().flatten().all(|s| *s == 0.0));
        let c = src.audio(0, 4410, 44_100).unwrap();
        assert_eq!(c.frames(), 4410);
        assert!(c.channels[0].iter().any(|s| s.abs() > 0.05), "yeniden örnekleme sesi korumalı");
        let _ = std::fs::remove_dir_all(&d);
    }
}
