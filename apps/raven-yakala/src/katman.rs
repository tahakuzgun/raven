//! Bölge seçme katmanı: ekran donar ve kararır, fareyle seçilen alan aydınlık kalır.
//!
//! - Sürükle: dikdörtgen seç. Bırakınca seçim alınır.
//! - Tek tık: imlecin altındaki pencere (vurgulanır) ya da pencere yoksa monitörün tamamı.
//! - Enter: vurgulanan pencere. Esc ya da sağ tık: iptal (sürüklerken sağ tık yalnız seçimi bırakır).
//! - İmlecin yanında büyüteç: çevredeki pikseller 10 kat, ortadaki pikselin konumu ve rengi.
//!
//! Saf Win32/GDI ile çizilir (egui yok): katman 0,1 saniyede açılır ve arka plan süreci hafif kalır.
//! Görüntü katman açılmadan önce alınır; seçim, kullanıcının gördüğü donmuş kareden kesilir.

use std::cell::RefCell;

use anyhow::{Result, anyhow};
use image::RgbaImage;
use raven_yakala::yakalama::{self, Yakalama};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

/// Raven moru (#8b76ee) ve yazı renkleri, GDI'nin BGR sırasıyla.
const MOR: COLORREF = COLORREF(0x00ee_768b);
const BEYAZ: COLORREF = COLORREF(0x00f4_e9e8);
const ZEMIN: COLORREF = COLORREF(0x0028_1b14);
const SONUK: COLORREF = COLORREF(0x00ab_908a);
/// Donmuş ekranın kararma oranı (0..256): seçili olmayan yer bu kadar parlak kalır.
const KARARMA: u32 = 120;
/// Büyüteç: kaç piksel çevreye bakılır (tek sayı) ve her piksel kaç nokta çizilir.
const BUYUTEC_PIKSEL: i32 = 13;
const BUYUTEC_KAT: i32 = 10;
/// Bu kadar noktadan az sürükleme "tık" sayılır.
const TIK_ESIGI: i32 = 4;

struct Durum {
    /// Sanal masaüstünün sol üstü (pencere koordinatı = sanal - koken).
    koken: (i32, i32),
    boyut: (i32, i32),
    parlak: Bitmap,
    karanlik: Bitmap,
    tampon: Bitmap,
    /// Donmuş görüntünün RGBA'sı (büyüteçteki renk ve sondaki kesim için).
    goruntu: RgbaImage,
    /// Üstten alta z sırasıyla görünür pencerelerin dikdörtgenleri (pencere koordinatında).
    pencereler: Vec<RECT>,
    monitorler: Vec<RECT>,
    fare: (i32, i32),
    surukle_bas: Option<(i32, i32)>,
    secim: Option<RECT>,
    bitti: bool,
    sonuc: Option<RECT>,
    yazi: HFONT,
    kucuk_yazi: HFONT,
}

/// Bellekte bir DIB ve ona bağlı DC.
struct Bitmap {
    dc: HDC,
    bmp: HBITMAP,
    eski: HGDIOBJ,
}

impl Bitmap {
    fn yeni(ekran: HDC, w: i32, h: i32, bgra: Option<&[u8]>) -> Result<Bitmap> {
        unsafe {
            let dc = CreateCompatibleDC(Some(ekran));
            let bmp = CreateCompatibleBitmap(ekran, w, h);
            if dc.is_invalid() || bmp.is_invalid() {
                return Err(anyhow!("bellek bitmap'i kurulamadı"));
            }
            let eski = SelectObject(dc, bmp.into());
            if let Some(veri) = bgra {
                let bi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w,
                        biHeight: -h,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                SetDIBitsToDevice(dc, 0, 0, w as u32, h as u32, 0, 0, 0, h as u32, veri.as_ptr().cast(), &bi, DIB_RGB_COLORS);
            }
            Ok(Bitmap { dc, bmp, eski })
        }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.eski);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

thread_local! {
    static DURUM: RefCell<Option<Durum>> = const { RefCell::new(None) };
}

/// Katmanı açar, seçimi bekler. İptal edilirse `Ok(None)`.
pub fn sec() -> Result<Option<Yakalama>> {
    // Önce ekranı dondur: katman açılmadan önceki görüntü.
    let donuk = yakalama::tum_ekran()?;
    let (gw, gh) = (donuk.rgba.width() as i32, donuk.rgba.height() as i32);
    let koken = (donuk.kok_x, donuk.kok_y);
    let pencereler = pencere_dikdortgenleri(koken);
    let monitorler = yakalama::monitor_bilgileri()?
        .into_iter()
        .map(|m| RECT { left: m.sinir.x - koken.0, top: m.sinir.y - koken.1, right: m.sinir.x - koken.0 + m.sinir.genislik as i32, bottom: m.sinir.y - koken.1 + m.sinir.yukseklik as i32 })
        .collect::<Vec<_>>();

    // RGBA -> BGRA, bir de kararmış kopyası.
    let mut bgra = donuk.rgba.as_raw().clone();
    for p in bgra.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    let karanlik: Vec<u8> = bgra.chunks_exact(4).flat_map(|p| [(p[0] as u32 * KARARMA >> 8) as u8, (p[1] as u32 * KARARMA >> 8) as u8, (p[2] as u32 * KARARMA >> 8) as u8, 255]).collect();

    unsafe {
        let ekran = GetDC(None);
        let parlak_b = Bitmap::yeni(ekran, gw, gh, Some(&bgra))?;
        let karanlik_b = Bitmap::yeni(ekran, gw, gh, Some(&karanlik))?;
        let tampon = Bitmap::yeni(ekran, gw, gh, None)?;
        ReleaseDC(None, ekran);
        let yazi = CreateFontW(-15, 0, 0, 0, FW_SEMIBOLD.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        let kucuk_yazi = CreateFontW(-12, 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        let mut fare = POINT::default();
        let _ = GetCursorPos(&mut fare);

        DURUM.with(|d| {
            *d.borrow_mut() = Some(Durum {
                koken,
                boyut: (gw, gh),
                parlak: parlak_b,
                karanlik: karanlik_b,
                tampon,
                goruntu: donuk.rgba,
                pencereler,
                monitorler,
                fare: (fare.x - koken.0, fare.y - koken.1),
                surukle_bas: None,
                secim: None,
                bitti: false,
                sonuc: None,
                yazi,
                kucuk_yazi,
            })
        });

        let hinst = GetModuleHandleW(None)?;
        let sinif = w!("RavenYakalaKatman");
        let wc = WNDCLASSW { lpfnWndProc: Some(pencere_islevi), hInstance: hinst.into(), lpszClassName: sinif, hCursor: LoadCursorW(None, IDC_CROSS)?, ..Default::default() };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, sinif, w!("Raven Yakala"), WS_POPUP, koken.0, koken.1, gw, gh, None, None, Some(hinst.into()), None)?;
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));

        let mut msg = MSG::default();
        loop {
            if DURUM.with(|d| d.borrow().as_ref().is_none_or(|s| s.bitti)) {
                break;
            }
            if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = DestroyWindow(hwnd);
        let durum = DURUM.with(|d| d.borrow_mut().take());
        let Some(s) = durum else { return Ok(None) };
        let _ = DeleteObject(s.yazi.into());
        let _ = DeleteObject(s.kucuk_yazi.into());
        let Some(r) = s.sonuc else { return Ok(None) };
        let (x, y) = (r.left.max(0), r.top.max(0));
        let (rw, rh) = ((r.right.min(s.boyut.0) - x).max(1) as u32, (r.bottom.min(s.boyut.1) - y).max(1) as u32);
        let kesit = image::imageops::crop_imm(&s.goruntu, x as u32, y as u32, rw, rh).to_image();
        Ok(Some(Yakalama { rgba: kesit, kok_x: s.koken.0 + x, kok_y: s.koken.1 + y }))
    }
}

/// Pencere açmadan katmanın bir karesini çizip PNG'ye yazar (deneme ve ekran görüntüsü için).
/// `fare` imleç, `secim` sürüklenen dikdörtgen; ikisi de sanal masaüstü koordinatında.
pub fn deneme_karesi(cikti: &std::path::Path, fare: (i32, i32), secim: Option<(i32, i32, i32, i32)>) -> Result<()> {
    let donuk = yakalama::tum_ekran()?;
    let (gw, gh) = (donuk.rgba.width() as i32, donuk.rgba.height() as i32);
    let koken = (donuk.kok_x, donuk.kok_y);
    let mut bgra = donuk.rgba.as_raw().clone();
    for p in bgra.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    let karanlik: Vec<u8> = bgra.chunks_exact(4).flat_map(|p| [(p[0] as u32 * KARARMA >> 8) as u8, (p[1] as u32 * KARARMA >> 8) as u8, (p[2] as u32 * KARARMA >> 8) as u8, 255]).collect();
    unsafe {
        let ekran = GetDC(None);
        let s = Durum {
            koken,
            boyut: (gw, gh),
            parlak: Bitmap::yeni(ekran, gw, gh, Some(&bgra))?,
            karanlik: Bitmap::yeni(ekran, gw, gh, Some(&karanlik))?,
            tampon: Bitmap::yeni(ekran, gw, gh, None)?,
            goruntu: donuk.rgba,
            pencereler: pencere_dikdortgenleri(koken),
            monitorler: yakalama::monitor_bilgileri()?
                .into_iter()
                .map(|m| RECT { left: m.sinir.x - koken.0, top: m.sinir.y - koken.1, right: m.sinir.x - koken.0 + m.sinir.genislik as i32, bottom: m.sinir.y - koken.1 + m.sinir.yukseklik as i32 })
                .collect(),
            fare: (fare.0 - koken.0, fare.1 - koken.1),
            surukle_bas: secim.map(|(x, y, _, _)| (x - koken.0, y - koken.1)),
            secim: secim.map(|(x, y, w, h)| RECT { left: x - koken.0, top: y - koken.1, right: x - koken.0 + w, bottom: y - koken.1 + h }),
            bitti: false,
            sonuc: None,
            yazi: CreateFontW(-15, 0, 0, 0, FW_SEMIBOLD.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI")),
            kucuk_yazi: CreateFontW(-12, 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI")),
        };
        tampona_ciz(&s);
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: gw, biHeight: -gh, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut veri = vec![0u8; (gw * gh * 4) as usize];
        GetDIBits(s.tampon.dc, s.tampon.bmp, 0, gh as u32, Some(veri.as_mut_ptr().cast()), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, ekran);
        let _ = DeleteObject(s.yazi.into());
        let _ = DeleteObject(s.kucuk_yazi.into());
        for p in veri.chunks_exact_mut(4) {
            p.swap(0, 2);
            p[3] = 255;
        }
        RgbaImage::from_raw(gw as u32, gh as u32, veri).ok_or_else(|| anyhow!("görüntü kurulamadı"))?.save(cikti)?;
    }
    Ok(())
}

/// Sürükleme dikdörtgeni (köşeler sıralı).
fn duz(a: (i32, i32), b: (i32, i32)) -> RECT {
    RECT { left: a.0.min(b.0), top: a.1.min(b.1), right: a.0.max(b.0) + 1, bottom: a.1.max(b.1) + 1 }
}

fn icinde(r: &RECT, p: (i32, i32)) -> bool {
    p.0 >= r.left && p.0 < r.right && p.1 >= r.top && p.1 < r.bottom
}

/// İmlecin altındaki pencere, yoksa monitör.
fn imlec_alti(s: &Durum) -> Option<RECT> {
    s.pencereler.iter().find(|r| icinde(r, s.fare)).or_else(|| s.monitorler.iter().find(|r| icinde(r, s.fare))).copied()
}

unsafe extern "system" fn pencere_islevi(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let konum = || ((lp.0 & 0xffff) as i16 as i32, ((lp.0 >> 16) & 0xffff) as i16 as i32);
    let mut yeniden = false;
    let sonuc = DURUM.with(|d| {
        let mut b = d.borrow_mut();
        let Some(s) = b.as_mut() else { return None };
        match msg {
            WM_MOUSEMOVE => {
                s.fare = konum();
                if let Some(bas) = s.surukle_bas {
                    s.secim = Some(duz(bas, s.fare));
                }
                yeniden = true;
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                s.fare = konum();
                s.surukle_bas = Some(s.fare);
                unsafe { SetCapture(hwnd) };
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                let _ = unsafe { ReleaseCapture() };
                if let Some(bas) = s.surukle_bas.take() {
                    let son = konum();
                    let tik = (son.0 - bas.0).abs() < TIK_ESIGI && (son.1 - bas.1).abs() < TIK_ESIGI;
                    s.sonuc = if tik { imlec_alti(s) } else { Some(duz(bas, son)) };
                    s.bitti = true;
                }
                Some(LRESULT(0))
            }
            WM_RBUTTONDOWN => {
                if s.surukle_bas.is_some() {
                    s.surukle_bas = None;
                    s.secim = None;
                    let _ = unsafe { ReleaseCapture() };
                    yeniden = true;
                } else {
                    s.bitti = true;
                }
                Some(LRESULT(0))
            }
            WM_KEYDOWN => {
                if wp.0 == VK_ESCAPE.0 as usize {
                    s.bitti = true;
                } else if wp.0 == VK_RETURN.0 as usize {
                    s.sonuc = s.secim.or_else(|| imlec_alti(s));
                    s.bitti = true;
                }
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_PAINT => {
                unsafe { ciz(hwnd, s) };
                Some(LRESULT(0))
            }
            WM_ACTIVATEAPP if wp.0 == 0 => {
                // Başka bir pencere öne geçerse katman kapanır (görünmez kalıp girdiyi yutmasın).
                s.bitti = true;
                Some(LRESULT(0))
            }
            _ => None,
        }
    });
    if yeniden {
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }
    if let Some(r) = sonuc {
        // Döngü `bitti`yi görsün diye boş bir ileti gönder.
        if DURUM.with(|d| d.borrow().as_ref().is_some_and(|s| s.bitti)) {
            let _ = unsafe { PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0)) };
        }
        return r;
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

unsafe fn ciz(hwnd: HWND, s: &Durum) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        tampona_ciz(s);
        let _ = BitBlt(hdc, 0, 0, s.boyut.0, s.boyut.1, Some(s.tampon.dc), 0, 0, SRCCOPY);
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe fn tampona_ciz(s: &Durum) {
    unsafe {
        let (w, h) = s.boyut;
        let t = s.tampon.dc;
        let _ = BitBlt(t, 0, 0, w, h, Some(s.karanlik.dc), 0, 0, SRCCOPY);

        // Seçili ya da vurgulanan alan aydınlık.
        let (alan, surukleniyor) = match s.secim {
            Some(r) if s.surukle_bas.is_some() => (Some(r), true),
            _ => (imlec_alti(s), false),
        };
        if let Some(r) = alan {
            let _ = BitBlt(t, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(s.parlak.dc), r.left, r.top, SRCCOPY);
            cerceve(t, &r, if surukleniyor { 2 } else { 3 }, MOR);
            if surukleniyor {
                for (x, y) in [(r.left, r.top), (r.right, r.top), (r.left, r.bottom), (r.right, r.bottom)] {
                    dolu_kutu(t, RECT { left: x - 4, top: y - 4, right: x + 4, bottom: y + 4 }, BEYAZ);
                    cerceve(t, &RECT { left: x - 4, top: y - 4, right: x + 4, bottom: y + 4 }, 1, MOR);
                }
            }
            // Boyut etiketi: seçimin üstünde, sığmazsa içinde.
            let metin = format!("{} × {}", r.right - r.left, r.bottom - r.top);
            let (ew, eh) = yazi_olcu(t, s.yazi, &metin);
            let ex = r.left.clamp(4, (w - ew - 20).max(4));
            let ey = if r.top - eh - 14 >= 4 { r.top - eh - 12 } else { r.top + 8 };
            etiket(t, s.yazi, &metin, ex, ey, ew, eh, BEYAZ);
        }

        // Seçim yokken imleçten geçen ince kılavuz çizgileri.
        if !surukleniyor {
            let kalem = CreatePen(PS_DOT, 1, COLORREF(0x0080_8080));
            let eski = SelectObject(t, kalem.into());
            let _ = MoveToEx(t, 0, s.fare.1, None);
            let _ = LineTo(t, w, s.fare.1);
            let _ = MoveToEx(t, s.fare.0, 0, None);
            let _ = LineTo(t, s.fare.0, h);
            SelectObject(t, eski);
            let _ = DeleteObject(kalem.into());
        }

        buyutec(t, s);

        // Üstte kısa yardım.
        let yardim = "Sürükle: alan seç   ·   Tık: pencere   ·   Enter: al   ·   Esc: iptal";
        let (yw, yh) = yazi_olcu(t, s.kucuk_yazi, yardim);
        let birincil = s.monitorler.first().copied().unwrap_or(RECT { left: 0, top: 0, right: w, bottom: h });
        let yx = birincil.left + (birincil.right - birincil.left - yw) / 2;
        etiket(t, s.kucuk_yazi, yardim, yx, birincil.top + 14, yw, yh, SONUK);
    }
}

/// İmlecin yanında 10 kat büyüteç; altında konum ve renk.
unsafe fn buyutec(t: HDC, s: &Durum) {
    unsafe {
        let yari = BUYUTEC_PIKSEL / 2;
        let kenar = BUYUTEC_PIKSEL * BUYUTEC_KAT;
        let (fx, fy) = s.fare;
        let (w, h) = s.boyut;
        let alt_bilgi = 38;
        // Sağ alta koy; sığmazsa sola ya da üste kaydır.
        let mut x = fx + 24;
        let mut y = fy + 24;
        if x + kenar + 4 > w {
            x = fx - 24 - kenar;
        }
        if y + kenar + alt_bilgi + 4 > h {
            y = fy - 24 - kenar - alt_bilgi;
        }
        let kutu = RECT { left: x - 3, top: y - 3, right: x + kenar + 3, bottom: y + kenar + alt_bilgi };
        dolu_kutu(t, kutu, ZEMIN);
        SetStretchBltMode(t, COLORONCOLOR);
        let _ = StretchBlt(t, x, y, kenar, kenar, Some(s.parlak.dc), fx - yari, fy - yari, BUYUTEC_PIKSEL, BUYUTEC_PIKSEL, SRCCOPY);
        // Ortadaki piksel.
        let m = RECT { left: x + yari * BUYUTEC_KAT, top: y + yari * BUYUTEC_KAT, right: x + (yari + 1) * BUYUTEC_KAT, bottom: y + (yari + 1) * BUYUTEC_KAT };
        cerceve(t, &m, 1, BEYAZ);
        cerceve(t, &kutu, 1, MOR);
        let renk = if fx >= 0 && fy >= 0 && fx < s.goruntu.width() as i32 && fy < s.goruntu.height() as i32 {
            let p = s.goruntu.get_pixel(fx as u32, fy as u32).0;
            format!("#{:02X}{:02X}{:02X}", p[0], p[1], p[2])
        } else {
            String::from("-")
        };
        let metin = format!("{}, {}   {}", fx + s.koken.0, fy + s.koken.1, renk);
        SetBkMode(t, TRANSPARENT);
        let eski = SelectObject(t, s.kucuk_yazi.into());
        SetTextColor(t, BEYAZ);
        let genis: Vec<u16> = metin.encode_utf16().collect();
        let _ = TextOutW(t, x + 2, y + kenar + 10, &genis);
        SelectObject(t, eski);
    }
}

unsafe fn yazi_olcu(t: HDC, font: HFONT, metin: &str) -> (i32, i32) {
    unsafe {
        let eski = SelectObject(t, font.into());
        let genis: Vec<u16> = metin.encode_utf16().collect();
        let mut boy = windows::Win32::Foundation::SIZE::default();
        let _ = GetTextExtentPoint32W(t, &genis, &mut boy);
        SelectObject(t, eski);
        (boy.cx, boy.cy)
    }
}

/// Yuvarlak köşeli koyu etiket ve içinde yazı.
unsafe fn etiket(t: HDC, font: HFONT, metin: &str, x: i32, y: i32, ew: i32, eh: i32, renk: COLORREF) {
    unsafe {
        let firca = CreateSolidBrush(ZEMIN);
        let kalem = CreatePen(PS_SOLID, 1, COLORREF(0x0050_3d33));
        let ef = SelectObject(t, firca.into());
        let ek = SelectObject(t, kalem.into());
        let _ = RoundRect(t, x, y, x + ew + 20, y + eh + 10, 10, 10);
        SelectObject(t, ef);
        SelectObject(t, ek);
        let _ = DeleteObject(firca.into());
        let _ = DeleteObject(kalem.into());
        SetBkMode(t, TRANSPARENT);
        SetTextColor(t, renk);
        let eski = SelectObject(t, font.into());
        let genis: Vec<u16> = metin.encode_utf16().collect();
        let _ = TextOutW(t, x + 10, y + 5, &genis);
        SelectObject(t, eski);
    }
}

unsafe fn dolu_kutu(t: HDC, r: RECT, renk: COLORREF) {
    unsafe {
        let firca = CreateSolidBrush(renk);
        FillRect(t, &r, firca);
        let _ = DeleteObject(firca.into());
    }
}

/// `kalinlik` noktalık iç çerçeve.
unsafe fn cerceve(t: HDC, r: &RECT, kalinlik: i32, renk: COLORREF) {
    unsafe {
        let firca = CreateSolidBrush(renk);
        for i in 0..kalinlik {
            let k = RECT { left: r.left - i, top: r.top - i, right: r.right + i, bottom: r.bottom + i };
            FrameRect(t, &k, firca);
        }
        let _ = DeleteObject(firca.into());
    }
}

/// Görünür, simge durumunda olmayan, gizlenmemiş üst düzey pencereler; üstten alta.
fn pencere_dikdortgenleri(koken: (i32, i32)) -> Vec<RECT> {
    unsafe extern "system" fn topla(hwnd: HWND, lp: LPARAM) -> BOOL {
        unsafe {
            let liste = &mut *(lp.0 as *mut Vec<RECT>);
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return BOOL(1);
            }
            let mut gizli = 0u32;
            let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&mut gizli as *mut u32).cast(), 4);
            if gizli != 0 || GetWindowTextLengthW(hwnd) == 0 {
                return BOOL(1);
            }
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            if ex & WS_EX_TOOLWINDOW.0 != 0 {
                return BOOL(1);
            }
            let mut r = RECT::default();
            if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&mut r as *mut RECT).cast(), size_of::<RECT>() as u32).is_err() {
                let _ = GetWindowRect(hwnd, &mut r);
            }
            if r.right - r.left > 40 && r.bottom - r.top > 40 {
                liste.push(r);
            }
            BOOL(1)
        }
    }
    let mut liste: Vec<RECT> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(topla), LPARAM(&mut liste as *mut Vec<RECT> as isize));
    }
    liste.into_iter().map(|r| RECT { left: r.left - koken.0, top: r.top - koken.1, right: r.right - koken.0, bottom: r.bottom - koken.1 }).collect()
}

/// Testler için: sürükleme dikdörtgeni sıralanır ve tık eşiği.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surukleme_ters_yonde_de_dogru() {
        let r = duz((100, 80), (40, 20));
        assert_eq!((r.left, r.top, r.right, r.bottom), (40, 20, 101, 81));
    }

    #[test]
    fn icinde_kenarlar() {
        let r = RECT { left: 0, top: 0, right: 10, bottom: 10 };
        assert!(icinde(&r, (0, 0)));
        assert!(!icinde(&r, (10, 5)));
    }
}
