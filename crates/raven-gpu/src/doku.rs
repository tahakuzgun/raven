//! Resim, yazı ve video dokuları. Hiçbiri pencereyi bekletmez: resimler işçi iş parçacıklarında çözülüp
//! ekran kartına orada yüklenir, videolar kendi iş parçacığında okunur. Diske hiçbir şey yazılmaz.

use anyhow::{Context, Result, bail};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

pub type Cozucu = Arc<dyn Fn(&str) -> Option<PathBuf> + Send + Sync>;
/// Bir yükleme bitince çağrılır (pencere yeniden çizsin).
pub type Uyandir = Arc<Mutex<Option<Box<dyn Fn() + Send>>>>;

pub fn yeni_no() -> u64 {
    static SAYAC: AtomicU64 = AtomicU64::new(1);
    SAYAC.fetch_add(1, Ordering::Relaxed)
}

fn uyandir(u: &Uyandir) {
    if let Ok(k) = u.lock()
        && let Some(f) = k.as_ref()
    {
        f();
    }
}

/// Çözülmüş resim: ön çarpımlı RGBA ve küçültülmüş kopyaları.
struct Cozulmus {
    w: u32,
    h: u32,
    duzeyler: Vec<Vec<u8>>,
}

fn resim_coz(yol: &Path) -> Result<Cozulmus> {
    let mut im = image::ImageReader::open(yol)?.with_guessed_format()?.decode().with_context(|| format!("resim çözülemedi: {}", yol.display()))?;
    const EN_BUYUK: u32 = 4096;
    if im.width() > EN_BUYUK || im.height() > EN_BUYUK {
        im = im.resize(EN_BUYUK, EN_BUYUK, image::imageops::FilterType::Triangle);
    }
    let mut p = im.into_rgba8();
    let (w, h) = p.dimensions();
    for x in p.chunks_exact_mut(4) {
        let a = x[3] as u16;
        if a != 255 {
            for c in &mut x[..3] {
                *c = ((*c as u16 * a + 127) / 255) as u8;
            }
        }
    }
    let mut duzeyler = vec![p.into_raw()];
    let (mut dw, mut dh) = (w, h);
    while dw > 1 || dh > 1 {
        let (nw, nh) = ((dw / 2).max(1), (dh / 2).max(1));
        let once = &duzeyler[duzeyler.len() - 1];
        let mut yeni = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            let (y0, y1) = ((y * 2).min(dh - 1), (y * 2 + 1).min(dh - 1));
            for x in 0..nw {
                let (x0, x1) = ((x * 2).min(dw - 1), (x * 2 + 1).min(dw - 1));
                let i = |x: u32, y: u32| ((y * dw + x) * 4) as usize;
                let (a, b, c, d) = (i(x0, y0), i(x1, y0), i(x0, y1), i(x1, y1));
                let o = ((y * nw + x) * 4) as usize;
                for k in 0..4 {
                    yeni[o + k] = ((once[a + k] as u16 + once[b + k] as u16 + once[c + k] as u16 + once[d + k] as u16 + 2) / 4) as u8;
                }
            }
        }
        duzeyler.push(yeni);
        (dw, dh) = (nw, nh);
    }
    Ok(Cozulmus { w, h, duzeyler })
}

pub struct Doku {
    pub no: u64,
    pub view: wgpu::TextureView,
    pub tex: wgpu::Texture,
    pub w: u32,
    pub h: u32,
    pub bayt: usize,
    pub son: u64,
}

pub fn doku_yap(device: &wgpu::Device, queue: &wgpu::Queue, w: u32, h: u32, duzeyler: &[&[u8]]) -> Doku {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: duzeyler.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let mut bayt = 0;
    for (i, veri) in duzeyler.iter().enumerate() {
        let (dw, dh) = ((w >> i).max(1), (h >> i).max(1));
        yukle(queue, &tex, i as u32, dw, dh, veri);
        bayt += veri.len();
    }
    let view = tex.create_view(&Default::default());
    Doku { no: yeni_no(), view, tex, w, h, bayt, son: 0 }
}

fn yukle(queue: &wgpu::Queue, tex: &wgpu::Texture, duzey: u32, w: u32, h: u32, veri: &[u8]) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: tex, mip_level: duzey, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        veri,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
}

// ───── resim işçileri ─────

type Is = (String, u64, PathBuf);

/// Bekleyen resim işleri. Ekranda şu an gereken öne alınır; geçilen anların işleri atılır.
pub struct Isciler {
    kuyruk: Arc<(Mutex<VecDeque<Is>>, Condvar)>,
    sonuc: Receiver<(String, u64, Option<Doku>)>,
    pub yolda: HashSet<String>,
    nesil: u64,
}

impl Isciler {
    pub fn yeni(device: &wgpu::Device, queue: &wgpu::Queue, uyan: &Uyandir, n: usize) -> Isciler {
        let kuyruk: Arc<(Mutex<VecDeque<Is>>, Condvar)> = Arc::default();
        let (tx, sonuc) = channel();
        for _ in 0..n {
            let (k, tx, device, queue, uyan) = (kuyruk.clone(), tx.clone(), device.clone(), queue.clone(), uyan.clone());
            std::thread::spawn(move || {
                loop {
                    let is = {
                        let Ok(mut l) = k.0.lock() else { return };
                        loop {
                            if let Some(is) = l.pop_front() {
                                break is;
                            }
                            // Çizici kapandıysa (kuyruğu yalnız işçiler tutuyorsa) çık.
                            let Ok(g) = k.1.wait_timeout(l, std::time::Duration::from_secs(2)) else { return };
                            l = g.0;
                            if l.is_empty() && Arc::strong_count(&k) <= n {
                                return;
                            }
                        }
                    };
                    let (ad, nesil, yol) = is;
                    let c = std::panic::catch_unwind(|| resim_coz(&yol)).ok().and_then(Result::ok);
                    let d = c.map(|c| {
                        let duzeyler: Vec<&[u8]> = c.duzeyler.iter().map(Vec::as_slice).collect();
                        doku_yap(&device, &queue, c.w, c.h, &duzeyler)
                    });
                    if tx.send((ad, nesil, d)).is_err() {
                        return;
                    }
                    uyandir(&uyan);
                }
            });
        }
        Isciler { kuyruk, sonuc, yolda: HashSet::new(), nesil: 0 }
    }

    pub fn iste(&mut self, ad: &str, yol: PathBuf, oncelikli: bool) {
        let Ok(mut l) = self.kuyruk.0.lock() else { return };
        if self.yolda.insert(ad.to_string()) {
            let is = (ad.to_string(), self.nesil, yol);
            if oncelikli { l.push_front(is) } else { l.push_back(is) }
            self.kuyruk.1.notify_one();
        } else if oncelikli
            && let Some(i) = l.iter().position(|x| x.0 == ad)
            && let Some(is) = l.remove(i)
        {
            l.push_front(is);
        }
    }

    /// Henüz başlanmamış işleri atar (başka bir ana atlandı).
    pub fn bekleyenleri_at(&mut self, tut: &HashSet<&str>) {
        let Ok(mut l) = self.kuyruk.0.lock() else { return };
        l.retain(|x| {
            let kal = tut.contains(x.0.as_str());
            if !kal {
                self.yolda.remove(&x.0);
            }
            kal
        });
    }

    pub fn hazir(&mut self) -> Vec<(String, Option<Doku>)> {
        let mut v = Vec::new();
        while let Ok((ad, n, d)) = self.sonuc.try_recv() {
            if n == self.nesil {
                self.yolda.remove(&ad);
                v.push((ad, d));
            }
        }
        v
    }

    pub fn bekle(&mut self) -> Option<(String, Option<Doku>)> {
        loop {
            let (ad, n, d) = self.sonuc.recv().ok()?;
            if n == self.nesil {
                self.yolda.remove(&ad);
                return Some((ad, d));
            }
        }
    }

    pub fn sifirla(&mut self) {
        self.nesil += 1;
        self.yolda.clear();
        if let Ok(mut l) = self.kuyruk.0.lock() {
            l.clear();
        }
    }
}

// ───── yazı ─────

pub struct Fontlar {
    yuklu: HashMap<String, Option<fontdue::Font>>,
}

fn font_dosyasi(ad: &str) -> Option<&'static str> {
    Some(match ad {
        "" | "segoe" => "segoeui.ttf",
        "kalin" | "segoe-kalin" => "segoeuib.ttf",
        "ince" | "segoe-ince" => "segoeuil.ttf",
        "georgia" => "georgia.ttf",
        "georgia-egik" => "georgiai.ttf",
        "impact" => "impact.ttf",
        "arial" => "arial.ttf",
        "consolas" => "consola.ttf",
        "bahnschrift" => "bahnschrift.ttf",
        "cizgi" | "comic" => "comicbd.ttf",
        _ => return None,
    })
}

/// Yazı bloğunun bitmap'i: `ust` büyük harfin üstünün bitmap içindeki satırı, `sol` hizalama noktası.
pub struct YaziResmi {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    pub ust: f32,
    pub sol: f32,
}

impl Fontlar {
    pub fn yeni() -> Fontlar {
        Fontlar { yuklu: HashMap::new() }
    }

    fn al(&mut self, ad: &str, coz: &Cozucu) -> Option<&fontdue::Font> {
        if !self.yuklu.contains_key(ad) {
            let yol = font_dosyasi(ad).map(|d| PathBuf::from("C:/Windows/Fonts").join(d)).or_else(|| coz(ad));
            let f = yol.and_then(|y| std::fs::read(y).ok()).and_then(|b| fontdue::Font::from_bytes(b, fontdue::FontSettings::default()).ok());
            self.yuklu.insert(ad.to_string(), f);
        }
        if self.yuklu[ad].is_none() && !ad.is_empty() {
            return self.al("", coz);
        }
        self.yuklu[ad].as_ref()
    }

    /// `hiza`: 0 sol, 0.5 orta, 1 sağ.
    pub fn ciz(&mut self, metin: &str, ad: &str, px: f32, hiza: f32, coz: &Cozucu) -> Option<YaziResmi> {
        let f = self.al(ad, coz)?;
        let satir = f.horizontal_line_metrics(px)?;
        let aralik = (px * 1.2).max(satir.new_line_size);
        let olc = |s: &str| {
            let mut x = 0.0f32;
            let mut once = None;
            for c in s.chars().filter(|&c| c != '\u{1}') {
                if let Some(o) = once {
                    x += f.horizontal_kern(o, c, px).unwrap_or(0.0);
                }
                x += f.metrics(c, px).advance_width;
                once = Some(c);
            }
            x
        };
        let satirlar: Vec<&str> = metin.split('\n').collect();
        let genislikler: Vec<f32> = satirlar.iter().map(|s| olc(s)).collect();
        let en = genislikler.iter().fold(0.0f32, |a, &b| a.max(b));
        let pay = (px * 0.35).ceil();
        let w = (en + pay * 2.0).ceil().min(8192.0) as u32;
        let h = (satir.ascent - satir.descent + aralik * (satirlar.len() - 1) as f32 + pay * 2.0).ceil().min(4096.0) as u32;
        let mut alfa = vec![0u8; (w * h) as usize];
        for (i, s) in satirlar.iter().enumerate() {
            let taban = pay + satir.ascent + aralik * i as f32;
            let mut x = pay + (en - genislikler[i]) * hiza;
            let mut once = None;
            // \u{1}: görünmez bölümü açıp kapatır (harf yer kaplar ama çizilmez).
            let mut gizli = false;
            for c in s.chars() {
                if c == '\u{1}' {
                    gizli = !gizli;
                    continue;
                }
                if let Some(o) = once {
                    x += f.horizontal_kern(o, c, px).unwrap_or(0.0);
                }
                once = Some(c);
                if gizli {
                    x += f.metrics(c, px).advance_width;
                    continue;
                }
                let (m, b) = f.rasterize(c, px);
                let gx = (x + m.xmin as f32).round() as i64;
                let gy = (taban - m.height as f32 - m.ymin as f32).round() as i64;
                for yy in 0..m.height {
                    for xx in 0..m.width {
                        let (tx, ty) = (gx + xx as i64, gy + yy as i64);
                        if tx >= 0 && ty >= 0 && (tx as u32) < w && (ty as u32) < h {
                            let o = (ty as u32 * w + tx as u32) as usize;
                            alfa[o] = alfa[o].max(b[yy * m.width + xx]);
                        }
                    }
                }
                x += m.advance_width;
            }
        }
        let buyuk = f.metrics('H', px);
        let ust = pay + satir.ascent - buyuk.height as f32;
        let mut rgba = Vec::with_capacity(alfa.len() * 4);
        for a in alfa {
            rgba.extend_from_slice(&[a, a, a, a]);
        }
        Some(YaziResmi { w, h, rgba, ust, sol: pay + en * hiza })
    }
}

// ───── video ─────

#[cfg(windows)]
pub fn pencresiz(k: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    k.creation_flags(0x0800_0000)
}
#[cfg(not(windows))]
pub fn pencresiz(k: &mut Command) -> &mut Command {
    k
}

/// (en, boy, fps, kare sayısı; bilinmiyorsa 0)
fn video_bilgi(yol: &Path) -> Result<(u32, u32, f64, i64)> {
    let c = pencresiz(&mut Command::new("ffprobe"))
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,r_frame_rate,nb_frames", "-of", "csv=p=0"])
        .arg(yol)
        .output()?;
    let s = String::from_utf8_lossy(&c.stdout);
    let p: Vec<&str> = s.trim().split(',').collect();
    if p.len() < 3 {
        bail!("video okunamadı: {}", yol.display());
    }
    let mut pay = p[2].split('/').map(|a| a.parse::<f64>().unwrap_or(0.0));
    let (a, b) = (pay.next().unwrap_or(30.0), pay.next().unwrap_or(1.0));
    let fps = if b > 0.0 && a > 0.0 { a / b } else { 30.0 };
    let kare = p.get(3).and_then(|k| k.parse::<i64>().ok()).unwrap_or(0);
    Ok((p[0].parse()?, p[1].parse()?, fps, kare))
}

/// Video dosyasını sırayla okur; geri ya da uzağa atlanınca ffmpeg yeniden başlar.
struct Okuyucu {
    yol: PathBuf,
    asil: (u32, u32),
    fps: f64,
    /// Toplam kare (0: bilinmiyor).
    adet: i64,
    w: u32,
    h: u32,
    surec: Option<(Child, ChildStdout)>,
    sirada: i64,
    tampon: Vec<u8>,
    doku: Option<Doku>,
}

impl Okuyucu {
    fn durdur(&mut self) {
        if let Some((mut c, _)) = self.surec.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// `t` anının karesini dokuya koyar. `en`: ekranda kapladığı genişlik (gereksiz büyük çözülmez).
    fn kare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, t: f64, en: u32) -> Result<()> {
        let w = (en.clamp(64, self.asil.0.max(64)).div_ceil(16) * 16).min(self.asil.0.max(2)) & !1;
        let h = ((w as u64 * self.asil.1 as u64 / self.asil.0.max(1) as u64) as u32).max(2) & !1;
        let n = (t.max(0.0) * self.fps + 0.001).floor() as i64;
        // Sondan sonrası son karede kalır; doğrudan oraya atlanınca da (sarma, tek kare) boş dönmez.
        let n = if self.adet > 0 { n.min(self.adet - 1) } else { n };
        let buyut = w > self.w + self.w / 4 || w * 2 < self.w;
        if self.doku.is_some() && n == self.sirada - 1 && !buyut {
            return Ok(());
        }
        if self.surec.is_none() || buyut || n < self.sirada || n > self.sirada + 90 {
            self.durdur();
            (self.w, self.h) = (w, h);
            let mut komut = Command::new("ffmpeg");
            let mut c = pencresiz(&mut komut);
            // WebM saydamlığı (alfa) yalnız libvpx çözücüsüyle okunur; ffmpeg'in kendi VP9'u alfayı atar.
            if self.yol.extension().and_then(|u| u.to_str()).is_some_and(|u| u.eq_ignore_ascii_case("webm")) {
                c = c.args(["-c:v", "libvpx-vp9"]);
            }
            let mut c = c
                // Yarım kare önceden ara: yuvarlama yüzünden istenen kare atlanmasın.
                .args(["-v", "error", "-nostdin", "-ss", &format!("{:.4}", ((n as f64 - 0.5) / self.fps).max(0.0)), "-i"])
                .arg(&self.yol)
                .args(["-an", "-vf", &format!("scale={w}:{h}"), "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?;
            let cikis = c.stdout.take().context("boru yok")?;
            self.surec = Some((c, cikis));
            self.sirada = n;
        }
        self.tampon.resize((self.w * self.h * 4) as usize, 0);
        let mut okundu = false;
        while self.sirada <= n {
            let Some((_, cikis)) = self.surec.as_mut() else { break };
            if cikis.read_exact(&mut self.tampon).is_err() {
                break; // video bitti: son kare kalır
            }
            self.sirada += 1;
            okundu = true;
        }
        if okundu {
            // ffmpeg düz (straight) alfa verir; çizim resimlerdeki gibi ön çarpımlı ister, yoksa saydam yerlerde
            // gizli renk (magenta) dikdörtgen ve mor kenar olarak görünür.
            for p in self.tampon.chunks_exact_mut(4) {
                let a = p[3] as u16;
                if a < 255 {
                    for c in &mut p[..3] {
                        *c = ((*c as u16 * a + 127) / 255) as u8;
                    }
                }
            }
            match &self.doku {
                Some(d) if d.w == self.w && d.h == self.h => yukle(queue, &d.tex, 0, d.w, d.h, &self.tampon),
                _ => self.doku = Some(doku_yap(device, queue, self.w, self.h, &[&self.tampon])),
            }
        }
        Ok(())
    }
}

impl Drop for Okuyucu {
    fn drop(&mut self) {
        self.durdur();
    }
}

#[derive(Default)]
struct VideoSonuc {
    /// Karşılanan istek (an, genişlik).
    istek: Option<(f64, u32)>,
    doku: Option<(u64, wgpu::TextureView)>,
    hata: bool,
}

/// Kendi iş parçacığında okunan video: `iste` hemen döner, `hazir_mi` o anın gelip gelmediğini söyler.
pub struct Video {
    gonder: Sender<(f64, u32)>,
    sonuc: Arc<(Mutex<VideoSonuc>, Condvar)>,
    son_istek: Option<(f64, u32)>,
}

impl Video {
    pub fn ac(yol: PathBuf, device: &wgpu::Device, queue: &wgpu::Queue, uyan: &Uyandir) -> Video {
        let (gonder, rx) = channel::<(f64, u32)>();
        let sonuc: Arc<(Mutex<VideoSonuc>, Condvar)> = Arc::default();
        let (s, device, queue, uyan) = (sonuc.clone(), device.clone(), queue.clone(), uyan.clone());
        std::thread::spawn(move || {
            let mut okuyucu = video_bilgi(&yol)
                .ok()
                .map(|(aw, ah, fps, adet)| Okuyucu { yol, asil: (aw, ah), fps, adet, w: 0, h: 0, surec: None, sirada: -1, tampon: vec![], doku: None });
            while let Ok(mut istek) = rx.recv() {
                // Arada birikenlerden yalnız sonuncusu çözülür.
                while let Ok(yeni) = rx.try_recv() {
                    istek = yeni;
                }
                let tamam = okuyucu.as_mut().is_some_and(|o| o.kare(&device, &queue, istek.0, istek.1).is_ok());
                if let Ok(mut r) = s.0.lock() {
                    r.istek = Some(istek);
                    r.hata = !tamam;
                    r.doku = okuyucu.as_ref().and_then(|o| o.doku.as_ref()).map(|d| (d.no, d.view.clone()));
                }
                s.1.notify_all();
                uyandir(&uyan);
            }
        });
        Video { gonder, sonuc, son_istek: None }
    }

    pub fn iste(&mut self, t: f64, en: u32) {
        if self.son_istek != Some((t, en)) {
            self.son_istek = Some((t, en));
            let _ = self.gonder.send((t, en));
        }
    }

    pub fn hazir_mi(&self) -> bool {
        self.sonuc.0.lock().is_ok_and(|r| r.istek == self.son_istek)
    }

    pub fn bekle(&self) {
        let Ok(mut r) = self.sonuc.0.lock() else { return };
        while r.istek != self.son_istek {
            let Ok((g, zaman)) = self.sonuc.1.wait_timeout(r, std::time::Duration::from_secs(30)) else { return };
            r = g;
            if zaman.timed_out() {
                return;
            }
        }
    }

    pub fn doku(&self) -> Option<(u64, wgpu::TextureView)> {
        self.sonuc.0.lock().ok().and_then(|r| r.doku.clone())
    }
}
