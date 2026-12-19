//! Bildirim alanı (tepsi) simgesi, gizli pencere ve mesaj döngüsü. Kısayollar buradan işlenir.

use anyhow::Result;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetMessageW, HICON, IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTSIZE, LR_LOADFROMFILE, LoadIconW, LoadImageW, MF_CHECKED, MF_SEPARATOR, MF_STRING, MSG,
    PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow,
    TPM_BOTTOMALIGN, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_APP, WM_COMMAND, WM_DESTROY, WM_NULL, WM_RBUTTONUP, WNDCLASSW,
};
use windows::core::{PCWSTR, w};

use raven_yakala::ayar::Ayar;
use raven_yakala::kayit;
use raven_yakala::kisayol::{self, Dinleyici, Kisayol, Tanim};

use crate::eylem::{self, Eylem, KIMLIKLER};
use crate::otomatik;

/// Tepsi simgesinin geri çağrı iletisi.
const WM_TEPSI: u32 = WM_APP + 1;
/// Kısayol iletisi. wParam, `KIMLIKLER` dizisindeki indekstir.
const WM_KISAYOL: u32 = WM_APP + 2;
/// Arka plan işi bitti. Bildirim kuyruğunu boşaltır.
const WM_BILDIRIM: u32 = WM_APP + 3;
/// İkinci örnek açıldı.
pub const WM_IKINCI: u32 = WM_APP + 4;

const M_BOLGE: usize = 101;
const M_TAM: usize = 102;
const M_PENCERE: usize = 103;
const M_KAYIT: usize = 104;
const M_RENK: usize = 105;
const M_KLASOR: usize = 106;
const M_RAVEN: usize = 107;
const M_OTOBASLAT: usize = 108;
const M_CIKIS: usize = 199;

/// Raven'ın pencere programı: bu exe ile aynı klasörde.
fn raven_penceresi() -> Option<std::path::PathBuf> {
    let k = std::env::current_exe().ok()?.parent()?.to_path_buf();
    ["RavenStudio.exe", "RavenAtolye.exe"].iter().map(|a| k.join(a)).find(|p| p.is_file())
}

/// Tepsi simgesi: exe'nin yanındaki `raven.ico` (beyaz kartal), yoksa sistem simgesi.
fn simge() -> windows::core::Result<HICON> {
    let ico = std::env::current_exe().ok().and_then(|e| e.parent().map(|k| k.join("raven.ico"))).filter(|p| p.is_file());
    if let Some(yol) = ico {
        let v = ssz(&yol.to_string_lossy());
        // SAFETY: dosya yolu NUL ile biten geniş metin; dönen tutamaç süreç boyunca tutulur.
        if let Ok(h) = unsafe { LoadImageW(None, PCWSTR(v.as_ptr()), IMAGE_ICON, 0, 0, LR_LOADFROMFILE | LR_DEFAULTSIZE) } {
            return Ok(HICON(h.0));
        }
    }
    // SAFETY: hazır sistem simgesi.
    unsafe { LoadIconW(None, IDI_APPLICATION) }
}

static HWND_DEGER: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_MESAJI: AtomicU32 = AtomicU32::new(0);
static BILDIRIMLER: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

pub fn pencere_sinifi() -> PCWSTR {
    w!("RavenYakalaTepsi")
}

/// Arka plan iş parçacıklarından çağrılır. Metni kuyruğa koyar ve pencereye haber verir.
pub fn bildirim_kuyruguna_ekle(metin: String) {
    if let Ok(mut k) = BILDIRIMLER.lock() {
        k.push_back(metin);
    }
    let hwnd = HWND_DEGER.load(Ordering::SeqCst);
    if hwnd != 0 {
        // SAFETY: Pencere sürdüğü sürece geçerli. Kapanmışsa mesaj sessizce düşer.
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut c_void)), WM_BILDIRIM, WPARAM(0), LPARAM(0));
        }
    }
}

/// Sonunda NUL ile biten UTF-16 dizisi.
fn ssz(metin: &str) -> Vec<u16> {
    metin.encode_utf16().chain(std::iter::once(0)).collect()
}

/// UTF-16 alanına NUL sonlu kopya yazar (sığmayan kısım kesilir).
fn yaz_wide(alan: &mut [u16], metin: &str) {
    if alan.is_empty() {
        return;
    }
    let v: Vec<u16> = metin.encode_utf16().take(alan.len() - 1).collect();
    alan[..v.len()].copy_from_slice(&v);
    alan[v.len()] = 0;
}

fn yeni_nid(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    }
}

/// Tepsi simgesini ekler. Explorer yeniden başlarsa da çağrılır.
fn tepsi_ekle(hwnd: HWND) -> Result<()> {
    // SAFETY: Hazır sistem simgesini okur. Pencere tutamacı bu süreçte açıldı.
    unsafe {
        let mut nid = yeni_nid(hwnd);
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TEPSI;
        nid.hIcon = simge()?;
        yaz_wide(&mut nid.szTip, "Raven");
        Shell_NotifyIconW(NIM_ADD, &nid).ok()?;
    }
    Ok(())
}

fn tepsi_sil(hwnd: HWND) {
    // SAFETY: Yalnız bu süreçin eklediği simgeyi siler.
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &yeni_nid(hwnd));
    }
}

/// Tepsi balonu gösterir.
fn balon(metin: &str) {
    let hwnd = HWND(HWND_DEGER.load(Ordering::SeqCst) as *mut c_void);
    if hwnd.0.is_null() {
        return;
    }
    let mut nid = yeni_nid(hwnd);
    nid.uFlags = NIF_INFO;
    yaz_wide(&mut nid.szInfoTitle, "Raven Yakala");
    yaz_wide(&mut nid.szInfo, metin);
    nid.dwInfoFlags = NIIF_INFO;
    // SAFETY: Aynı simgeyi günceller.
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
    }
}

fn eylemi_calistir_ve_bildir(e: Eylem) {
    let metin = match eylem::calistir(e) {
        Ok(m) => m,
        Err(err) => format!("Hata: {err:#}"),
    };
    // Bölge seçimi iptal edilince metin boştur: balon gösterilmez.
    if !metin.is_empty() {
        balon(&metin);
    }
}

fn kuyrugu_bosalt() {
    let satirlar: Vec<String> = match BILDIRIMLER.lock() {
        Ok(mut k) => k.drain(..).collect(),
        Err(_) => Vec::new(),
    };
    for s in satirlar {
        balon(&s);
    }
}

fn menu_goster(hwnd: HWND) {
    let ayar = Ayar::yukle().unwrap_or_default();
    let k = &ayar.kisayollar;
    // SAFETY: Açılır menüyü oluşturur, gösterir, sonra yok eder. Tutamaçlar bu çağrıya aittir.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let ekle = |id: usize, metin: String| {
            let v = ssz(&metin);
            let _ = AppendMenuW(menu, MF_STRING, id, PCWSTR(v.as_ptr()));
        };
        ekle(M_RAVEN, "Raven'ı aç".to_string());
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        ekle(M_BOLGE, format!("Bölge yakala\t{}", k.bolge));
        ekle(M_TAM, format!("Tam ekran\t{}", k.tam_ekran));
        ekle(M_PENCERE, format!("Etkin pencere\t{}", k.pencere));
        ekle(M_KAYIT, format!("Kayıt başlat / durdur\t{}", k.kayit));
        ekle(M_RENK, "Renk al (imleç altı)".to_string());
        ekle(M_KLASOR, "Kayıt klasörünü aç".to_string());
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let v = ssz("Windows açılışında başlat");
        let _ = AppendMenuW(menu, if ayar.otobaslat { MF_STRING | MF_CHECKED } else { MF_STRING }, M_OTOBASLAT, PCWSTR(v.as_ptr()));
        ekle(M_CIKIS, "Çıkış".to_string());
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, p.x, p.y, Some(0), hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
}

unsafe extern "system" fn pencere_yordami(hwnd: HWND, mesaj: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match mesaj {
        WM_TEPSI => {
            let olay = (lp.0 as u32) & 0xFFFF;
            if olay == WM_RBUTTONUP {
                menu_goster(hwnd);
            } else if olay == windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONDBLCLK {
                // Simgeye çift tık: Raven penceresi.
                if let Some(exe) = raven_penceresi() {
                    let _ = std::process::Command::new(exe).spawn();
                }
            }
        }
        WM_COMMAND => match wp.0 & 0xFFFF {
            M_BOLGE => eylemi_calistir_ve_bildir(Eylem::Bolge),
            M_TAM => eylemi_calistir_ve_bildir(Eylem::TamEkran),
            M_PENCERE => eylemi_calistir_ve_bildir(Eylem::Pencere),
            M_KAYIT => eylemi_calistir_ve_bildir(Eylem::Kayit),
            M_RENK => eylemi_calistir_ve_bildir(Eylem::Renk),
            M_RAVEN => match raven_penceresi() {
                Some(exe) => {
                    let _ = std::process::Command::new(exe).spawn();
                }
                None => balon("Raven pencere programı bulunamadı."),
            },
            M_OTOBASLAT => {
                let mut ayar = Ayar::yukle().unwrap_or_default();
                ayar.otobaslat = !ayar.otobaslat;
                let sonuc = crate::otomatik::ayarla(ayar.otobaslat).and_then(|_| ayar.kaydet());
                balon(&match sonuc {
                    Ok(()) if ayar.otobaslat => "Raven, Windows açılışında başlayacak.".to_string(),
                    Ok(()) => "Windows açılışında başlatma kapatıldı.".to_string(),
                    Err(e) => format!("Ayar kaydedilemedi: {e:#}"),
                });
            }
            M_KLASOR => {
                let _ = std::process::Command::new("explorer")
                    .arg(Ayar::yukle().unwrap_or_default().klasor())
                    .spawn();
            }
            M_CIKIS => {
                // SAFETY: Bu pencere bu süreçte açıldı.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            }
            _ => {}
        },
        WM_KISAYOL => {
            if let Some((_, e)) = KIMLIKLER.get(wp.0) {
                eylemi_calistir_ve_bildir(*e);
            }
        }
        WM_BILDIRIM => kuyrugu_bosalt(),
        WM_IKINCI => balon("Raven Yakala zaten çalışıyor."),
        WM_DESTROY => {
            tepsi_sil(hwnd);
            // SAFETY: Mesaj döngüsünü sonlandırır.
            unsafe { PostQuitMessage(0) };
        }
        _ => {
            let tb = TASKBAR_MESAJI.load(Ordering::SeqCst);
            if tb != 0 && mesaj == tb {
                let _ = tepsi_ekle(hwnd);
            } else {
                // SAFETY: Varsayılan işleyici, mesajı olduğu gibi aktarır.
                return unsafe { DefWindowProcW(hwnd, mesaj, wp, lp) };
            }
        }
    }
    LRESULT(0)
}

/// Kısayolları okur ve kaydeder. Okunamayan ya da kurulamayan kısayollar için uyarı metinleri döner.
fn kisayollari_kur(ayar: &Ayar) -> Result<(Dinleyici, Vec<String>)> {
    let k = &ayar.kisayollar;
    let liste = [
        ("bolge", &k.bolge),
        ("tam", &k.tam_ekran),
        ("pencere", &k.pencere),
        ("kayit", &k.kayit),
    ];
    let mut tanimlar = Vec::new();
    let mut uyarilar = Vec::new();
    for (kimlik, metin) in liste {
        match metin.parse::<Kisayol>() {
            Ok(kisayol) => tanimlar.push(Tanim { kimlik: kimlik.to_string(), kisayol }),
            Err(e) => uyarilar.push(format!("{kimlik} kısayolu okunamadı: {e}")),
        }
    }
    let hwnd = HWND_DEGER.load(Ordering::SeqCst);
    let (dinleyici, sonuclar) = kisayol::baslat(tanimlar, move |kimlik: &str| {
        if let Some(i) = KIMLIKLER.iter().position(|(k, _)| *k == kimlik) {
            // SAFETY: Pencere tutamacı ana iş parçacığında açıldı, mesaj göndermek güvenlidir.
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as *mut c_void)), WM_KISAYOL, WPARAM(i), LPARAM(0));
            }
        }
    })?;
    for s in sonuclar {
        if let Err(e) = s.baglama {
            uyarilar.push(format!("{} kısayolu kurulamadı: {e}", s.kimlik));
        }
    }
    Ok((dinleyici, uyarilar))
}

/// Tepsi modunu çalıştırır. Yalnız bir örnek çalışır (tekil.rs).
pub fn calistir() -> Result<()> {
    let _tutamac = match crate::tekil::birincil_mi()? {
        Some(t) => t,
        None => return Ok(()),
    };
    let ayar = match Ayar::yukle() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("ayar okunamadı, varsayılan kullanılıyor: {e:#}");
            Ayar::default()
        }
    };
    if let Err(e) = otomatik::ayarla(ayar.otobaslat) {
        eprintln!("açılış ayarı yazılamadı: {e:#}");
    }

    // SAFETY: Pencere sınıfını kaydeder ve gizli pencere oluşturur. Tutamaçlar süreç boyunca yaşar.
    unsafe {
        let hinst = GetModuleHandleW(None)?;
        let sinif = WNDCLASSW {
            lpfnWndProc: Some(pencere_yordami),
            hInstance: hinst.into(),
            lpszClassName: pencere_sinifi(),
            ..Default::default()
        };
        RegisterClassW(&sinif);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            pencere_sinifi(),
            w!("Raven Yakala"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst.into()),
            None,
        )?;
        HWND_DEGER.store(hwnd.0 as isize, Ordering::SeqCst);
        TASKBAR_MESAJI.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::SeqCst);
        tepsi_ekle(hwnd)?;
    }

    let dinleyici = match kisayollari_kur(&ayar) {
        Ok((d, uyarilar)) => {
            for u in uyarilar {
                balon(&u);
            }
            Some(d)
        }
        Err(e) => {
            balon(&format!("Kısayollar kurulamadı: {e:#}"));
            None
        }
    };

    // SAFETY: Standart mesaj döngüsü. WM_QUIT ile biter.
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    drop(dinleyici);
    // Çıkarken çalışan kaydı düzgünce kapat (MP4 bozulmasın).
    if kayit::kayit_aktif_mi() {
        let _ = kayit::durdur_sinyali_gonder();
        let bitis = Instant::now() + Duration::from_secs(25);
        while kayit::kayit_aktif_mi() && Instant::now() < bitis {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    Ok(())
}
