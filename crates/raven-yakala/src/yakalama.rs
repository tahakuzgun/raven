//! Ekran yakalama: tam ekran (tek monitör ya da hepsi), bölge, etkin pencere ve imleç.
//! Görüntüleri xcap verir (Windows Graphics Capture). Oyunların tam ekranında da siyah çıkmaz.

use anyhow::{Result, anyhow, bail};
use image::{Rgba, RgbaImage, imageops};
use std::ffi::c_void;
use std::ptr::null_mut;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, HGDIOBJ, RGBQUAD, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CURSORINFO, DI_NORMAL, DrawIconEx, GetCursorInfo, GetCursorPos, GetForegroundWindow,
    GetIconInfo, GetWindowRect, HICON, ICONINFO,
};
use xcap::{Monitor, Window};

/// Sanal masaüstünde dikdörtgen (fiziksel piksel).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sinir {
    pub x: i32,
    pub y: i32,
    pub genislik: u32,
    pub yukseklik: u32,
}

/// Yakalanmış görüntü ve görüntünün sanal masaüstündeki sol üst köşesi.
pub struct Yakalama {
    pub rgba: RgbaImage,
    pub kok_x: i32,
    pub kok_y: i32,
}

impl Yakalama {
    /// Fare imlecini görüntüye çizer. İmleç gizliyse bir şey yapmaz.
    pub fn imlec_ekle(&mut self) -> Result<()> {
        imlec_bindir(&mut self.rgba, self.kok_x, self.kok_y)
    }
}

/// Bir monitörün yakalamadan okunabilen bilgisi.
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorBilgi {
    pub index: usize,
    pub ad: String,
    pub birincil: bool,
    pub sinir: Sinir,
    pub olcek: f32,
}

/// Tek monitörün yakalanmış hali (dondurma katmanı için).
pub struct MonitorKaresi {
    pub bilgi: MonitorBilgi,
    pub rgba: RgbaImage,
}

fn bilgi_al(m: &Monitor, index: usize) -> Result<MonitorBilgi> {
    Ok(MonitorBilgi {
        index,
        ad: m.name().unwrap_or_else(|_| format!("Monitör {index}")),
        birincil: m.is_primary().unwrap_or(false),
        sinir: Sinir { x: m.x()?, y: m.y()?, genislik: m.width()?, yukseklik: m.height()? },
        olcek: m.scale_factor().unwrap_or(1.0),
    })
}

/// Bütün monitörlerin bilgisi. Yakalama yapmaz, hızlıdır.
pub fn monitor_bilgileri() -> Result<Vec<MonitorBilgi>> {
    Monitor::all()?.iter().enumerate().map(|(i, m)| bilgi_al(m, i)).collect()
}

/// Bütün monitörleri tek tek yakalar. Dondurma katmanı bunu kullanır.
pub fn dondur() -> Result<Vec<MonitorKaresi>> {
    let mut sonuc = Vec::new();
    for (i, m) in Monitor::all()?.iter().enumerate() {
        sonuc.push(MonitorKaresi { bilgi: bilgi_al(m, i)?, rgba: m.capture_image()? });
    }
    Ok(sonuc)
}

/// Tek bir monitörü yakalar (indeks `monitor_bilgileri` ile aynı sırada).
pub fn monitor_yakala(index: usize) -> Result<RgbaImage> {
    let liste = Monitor::all()?;
    let m = liste
        .get(index)
        .ok_or_else(|| anyhow!("{index}. monitör yok (monitör sayısı: {})", liste.len()))?;
    Ok(m.capture_image()?)
}

/// Fare imlecinin sanal masaüstü koordinatı.
pub fn imlec_konumu() -> Result<(i32, i32)> {
    let mut p = POINT::default();
    // SAFETY: Geçerli bir POINT işaretçisi veriyoruz.
    unsafe { GetCursorPos(&mut p)? };
    Ok((p.x, p.y))
}

/// Pencerenin görünen dikdörtgeni (DWM çerçeve sınırı, yoksa GetWindowRect).
fn pencere_dikdortgeni(hwnd: HWND) -> Option<Sinir> {
    let mut r = RECT::default();
    // SAFETY: `r` yaşayan bir RECT'tir ve boyutu doğru verilmiştir.
    let dwm_ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut RECT as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        )
    }
    .is_ok();
    if !dwm_ok {
        // SAFETY: Aynı RECT işaretçisi; GetWindowRect yalnız yazar.
        unsafe { GetWindowRect(hwnd, &mut r).ok()? };
    }
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 {
        return None;
    }
    Some(Sinir { x: r.left, y: r.top, genislik: w as u32, yukseklik: h as u32 })
}

fn etkin_pencere() -> Option<(HWND, Sinir)> {
    // SAFETY: Yalnız etkin pencere tutamacını okur.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return None;
    }
    pencere_dikdortgeni(hwnd).map(|s| (hwnd, s))
}

/// Etkin monitör: etkin pencerenin ortasının bulunduğu monitör. Pencere yoksa imlecin monitörü.
/// Hiçbiri bulunamazsa 0.
pub fn etkin_monitor_indeksi() -> usize {
    let nokta = etkin_pencere()
        .map(|(_, s)| (s.x + s.genislik as i32 / 2, s.y + s.yukseklik as i32 / 2))
        .or_else(|| imlec_konumu().ok());
    let Some((x, y)) = nokta else { return 0 };
    monitor_bilgileri()
        .ok()
        .and_then(|liste| {
            liste.iter().find(|b| kapsar(b.sinir, x, y)).map(|b| b.index)
        })
        .unwrap_or(0)
}

fn kapsar(s: Sinir, x: i32, y: i32) -> bool {
    x >= s.x && x < s.x + s.genislik as i32 && y >= s.y && y < s.y + s.yukseklik as i32
}

/// İki dikdörtgenin kesişimi.
fn kesisim(a: Sinir, b: Sinir) -> Option<Sinir> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.genislik as i32).min(b.x + b.genislik as i32);
    let y1 = (a.y + a.yukseklik as i32).min(b.y + b.yukseklik as i32);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some(Sinir { x: x0, y: y0, genislik: (x1 - x0) as u32, yukseklik: (y1 - y0) as u32 })
}

/// Tek monitör ya da (None ise) etkin monitör tam ekran.
pub fn tam_ekran(monitor: Option<usize>) -> Result<Yakalama> {
    let index = monitor.unwrap_or_else(etkin_monitor_indeksi);
    let liste = Monitor::all()?;
    let m = liste
        .get(index)
        .ok_or_else(|| anyhow!("{index}. monitör yok (monitör sayısı: {})", liste.len()))?;
    Ok(Yakalama { rgba: m.capture_image()?, kok_x: m.x()?, kok_y: m.y()? })
}

/// Bütün monitörleri tek görüntüde birleştirir. Aradaki boşluklar siyah olur.
pub fn tum_ekran() -> Result<Yakalama> {
    let liste = monitor_bilgileri()?;
    if liste.is_empty() {
        bail!("hiç monitör bulunamadı");
    }
    let x0 = liste.iter().map(|b| b.sinir.x).min().unwrap_or(0);
    let y0 = liste.iter().map(|b| b.sinir.y).min().unwrap_or(0);
    let x1 = liste.iter().map(|b| b.sinir.x + b.sinir.genislik as i32).max().unwrap_or(0);
    let y1 = liste.iter().map(|b| b.sinir.y + b.sinir.yukseklik as i32).max().unwrap_or(0);
    bolge(Sinir { x: x0, y: y0, genislik: (x1 - x0) as u32, yukseklik: (y1 - y0) as u32 })
}

/// Sanal masaüstünde verilen dikdörtgeni yakalar. Birden çok monitöre taşarsa parçaları birleştirir.
pub fn bolge(sinir: Sinir) -> Result<Yakalama> {
    if sinir.genislik == 0 || sinir.yukseklik == 0 {
        bail!("bölge boş olamaz (genişlik ve yükseklik > 0 olmalı)");
    }
    let mut tuval = RgbaImage::from_pixel(sinir.genislik, sinir.yukseklik, Rgba([0, 0, 0, 255]));
    let mut bulundu = false;
    for (i, m) in Monitor::all()?.iter().enumerate() {
        let bilgi = bilgi_al(m, i)?;
        let Some(k) = kesisim(bilgi.sinir, sinir) else { continue };
        let kare = m.capture_image()?;
        let parca = imageops::crop_imm(
            &kare,
            (k.x - bilgi.sinir.x) as u32,
            (k.y - bilgi.sinir.y) as u32,
            k.genislik,
            k.yukseklik,
        )
        .to_image();
        imageops::replace(&mut tuval, &parca, (k.x - sinir.x) as i64, (k.y - sinir.y) as i64);
        bulundu = true;
    }
    if !bulundu {
        bail!("bölge hiçbir monitöre denk gelmiyor");
    }
    Ok(Yakalama { rgba: tuval, kok_x: sinir.x, kok_y: sinir.y })
}

/// Etkin pencere. Windows Graphics Capture ile alır, olmazsa ekrandan kırpar.
pub fn pencere() -> Result<Yakalama> {
    let (hwnd, sinir) = etkin_pencere().ok_or_else(|| anyhow!("etkin pencere bulunamadı"))?;
    if let Ok(pencereler) = Window::all() {
        if let Some(w) = pencereler.iter().find(|w| w.id().ok() == Some(hwnd.0 as u32)) {
            if let Ok(rgba) = w.capture_image() {
                return Ok(Yakalama { rgba, kok_x: sinir.x, kok_y: sinir.y });
            }
        }
    }
    bolge(sinir)
}

/// Görüntünün `kok` noktasına göre imleci çizer. İmleç gizliyse ya da yoksa hiçbir şey yapmaz.
fn imlec_bindir(img: &mut RgbaImage, kok_x: i32, kok_y: i32) -> Result<()> {
    let mut ci = CURSORINFO { cbSize: std::mem::size_of::<CURSORINFO>() as u32, ..Default::default() };
    // SAFETY: cbSize doğru ayarlandı, yapı yerinde yazılır.
    unsafe { GetCursorInfo(&mut ci)? };
    const CURSOR_SHOWING: u32 = 0x1;
    if ci.flags.0 & CURSOR_SHOWING == 0 || ci.hCursor.0.is_null() {
        return Ok(());
    }
    let mut ii = ICONINFO::default();
    // SAFETY: Geçerli imleç tutamacı; dönen bitmap'ler aşağıda silinir.
    unsafe { GetIconInfo(HICON(ci.hCursor.0), &mut ii)? };
    let (hx, hy) = (ii.xHotspot as i32, ii.yHotspot as i32);
    // SAFETY: GetIconInfo'nun verdiği bitmap'ler bize aittir.
    unsafe {
        if !ii.hbmMask.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(ii.hbmMask.0));
        }
        if !ii.hbmColor.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(ii.hbmColor.0));
        }
    }

    let (w, h) = img.dimensions();
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32), // üstten alta satırlar
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        bmiColors: [RGBQUAD::default()],
    };
    // SAFETY: Aşağıdaki GDI çağrıları geçerli tutamaçlarla yapılır; her kaynak sonunda serbest bırakılır.
    // Piksel tamponu DIB yaşarken, yalnız bu blokta kullanılır.
    unsafe {
        let hdc = CreateCompatibleDC(None);
        let mut bitler: *mut c_void = null_mut();
        let dib = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bitler, None, 0)?;
        let eski = SelectObject(hdc, HGDIOBJ(dib.0));
        let tampon = std::slice::from_raw_parts_mut(bitler as *mut u8, (w * h * 4) as usize);
        for (i, p) in img.pixels().enumerate() {
            tampon[i * 4] = p[2];
            tampon[i * 4 + 1] = p[1];
            tampon[i * 4 + 2] = p[0];
            tampon[i * 4 + 3] = 255;
        }
        let x = ci.ptScreenPos.x - kok_x - hx;
        let y = ci.ptScreenPos.y - kok_y - hy;
        let cizim = DrawIconEx(hdc, x, y, HICON(ci.hCursor.0), 0, 0, 0, None, DI_NORMAL);
        if cizim.is_ok() {
            for (i, p) in img.pixels_mut().enumerate() {
                p[0] = tampon[i * 4 + 2];
                p[1] = tampon[i * 4 + 1];
                p[2] = tampon[i * 4];
            }
        }
        SelectObject(hdc, eski);
        let _ = DeleteObject(HGDIOBJ(dib.0));
        let _ = DeleteDC(hdc);
        cizim?;
    }
    Ok(())
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn kesisim_dogru_hesaplanir() {
        let a = Sinir { x: 0, y: 0, genislik: 100, yukseklik: 100 };
        let b = Sinir { x: 50, y: 50, genislik: 100, yukseklik: 100 };
        assert_eq!(kesisim(a, b), Some(Sinir { x: 50, y: 50, genislik: 50, yukseklik: 50 }));
        let c = Sinir { x: 100, y: 0, genislik: 10, yukseklik: 10 };
        assert_eq!(kesisim(a, c), None, "yan yana iki dikdörtgen kesişmez");
    }

    #[test]
    fn bos_bolge_reddedilir() {
        assert!(bolge(Sinir { x: 0, y: 0, genislik: 0, yukseklik: 5 }).is_err());
    }
}
