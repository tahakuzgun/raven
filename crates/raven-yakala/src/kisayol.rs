//! Genel kısayollar.
//!
//! Önce `RegisterHotKey` dener. Tuş başka bir program tarafından tutuluyorsa (ya da
//! `RAVEN_YAKALA_KANCA` ortam değişkeni varsa) `WH_KEYBOARD_LL` düşük seviye kancasına geçer.
//! Kanca her tuş vuruşunu, etkin pencere ne olursa olsun, görür. Oyun tam ekrandayken de çalışır.
//! Kanca tuşu yutmaz, oyun da tuşu almaya devam eder.

use anyhow::{Result, anyhow, bail};
use std::fmt;
use std::str::FromStr;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, HOT_KEY_MODIFIERS, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE,
    PeekMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
    WM_HOTKEY, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

/// Win32 `MOD_*` bayrakları (saf metin ayrıştırma için burada da tanımlı).
pub const MOD_ALT: u32 = 0x0001;
pub const MOD_CONTROL: u32 = 0x0002;
pub const MOD_SHIFT: u32 = 0x0004;
pub const MOD_WIN: u32 = 0x0008;
/// `RegisterHotKey` için otomatik tekrarı kapatır.
const MOD_NOREPEAT: u32 = 0x4000;

/// Bir değiştirici ve bir sanal tuş kodu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kisayol {
    pub degistirici: u32,
    pub tus: u32,
}

/// Sanal tuş kodu, Windows adı ve takma adları. Gösterimde ilk ad kullanılır.
const ADLAR: &[(u32, &str, &[&str])] = &[
    (0x23, "End", &[]),
    (0x24, "Home", &[]),
    (0x2D, "Insert", &["ins"]),
    (0x2E, "Delete", &["del"]),
    (0x21, "PageUp", &["pgup"]),
    (0x22, "PageDown", &["pgdn"]),
    (0x25, "Left", &[]),
    (0x26, "Up", &[]),
    (0x27, "Right", &[]),
    (0x28, "Down", &[]),
    (0x20, "Space", &[]),
    (0x0D, "Enter", &["return"]),
    (0x09, "Tab", &[]),
    (0x1B, "Escape", &["esc"]),
    (0x08, "Backspace", &[]),
    (0x2C, "PrintScreen", &["prtsc"]),
    (0x13, "Pause", &[]),
];

/// Metin tuş adını sanal tuş koduna çevirir (büyük küçük harf duyarsız).
fn tus_kodu(ad: &str) -> Option<u32> {
    let kucuk = ad.trim().to_ascii_lowercase();
    if kucuk.is_empty() {
        return None;
    }
    let b = kucuk.as_bytes();
    if b.len() == 1 {
        return match b[0] {
            c @ b'a'..=b'z' => Some(0x41 + (c - b'a') as u32),
            c @ b'0'..=b'9' => Some(0x30 + (c - b'0') as u32),
            _ => None,
        };
    }
    if let Some(n) = kucuk.strip_prefix('f').and_then(|s| s.parse::<u32>().ok()) {
        if (1..=24).contains(&n) {
            return Some(0x70 + n - 1);
        }
    }
    if let Some(n) = kucuk.strip_prefix("numpad").and_then(|s| s.parse::<u32>().ok()) {
        if n <= 9 {
            return Some(0x60 + n);
        }
    }
    ADLAR.iter().find_map(|(vk, ad, takma)| {
        (ad.eq_ignore_ascii_case(&kucuk) || takma.contains(&kucuk.as_str())).then_some(*vk)
    })
}

/// Sanal tuş kodunu gösterim adına çevirir.
fn tus_adi(vk: u32) -> String {
    match vk {
        0x41..=0x5A => ((b'A' + (vk - 0x41) as u8) as char).to_string(),
        0x30..=0x39 => ((b'0' + (vk - 0x30) as u8) as char).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x70 + 1),
        0x60..=0x69 => format!("Numpad{}", vk - 0x60),
        _ => ADLAR
            .iter()
            .find(|(k, _, _)| *k == vk)
            .map(|(_, ad, _)| ad.to_string())
            .unwrap_or_else(|| format!("0x{vk:02X}")),
    }
}

impl FromStr for Kisayol {
    type Err = anyhow::Error;

    /// `Ctrl+Shift+End` gibi metni ayrıştırır. Değiştiriciler: Ctrl, Shift, Alt, Win.
    fn from_str(metin: &str) -> Result<Self> {
        let parcalar: Vec<&str> = metin.split('+').map(str::trim).collect();
        let (son, once) = parcalar
            .split_last()
            .ok_or_else(|| anyhow!("kısayol boş"))?;
        let mut degistirici = 0;
        for m in once {
            let bit = match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => MOD_CONTROL,
                "shift" => MOD_SHIFT,
                "alt" => MOD_ALT,
                "win" | "windows" => MOD_WIN,
                _ => bail!("bilinmeyen değiştirici: {m:?} (Ctrl, Shift, Alt, Win)"),
            };
            if degistirici & bit != 0 {
                bail!("değiştirici iki kez yazılmış: {m:?}");
            }
            degistirici |= bit;
        }
        let tus = tus_kodu(son).ok_or_else(|| anyhow!("bilinmeyen tuş: {son:?}"))?;
        Ok(Kisayol { degistirici, tus })
    }
}

impl fmt::Display for Kisayol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parcalar = Vec::new();
        for (bit, ad) in [(MOD_CONTROL, "Ctrl"), (MOD_SHIFT, "Shift"), (MOD_ALT, "Alt"), (MOD_WIN, "Win")] {
            if self.degistirici & bit != 0 {
                parcalar.push(ad.to_string());
            }
        }
        parcalar.push(tus_adi(self.tus));
        write!(f, "{}", parcalar.join("+"))
    }
}

/// Dinleyiciye verilen tanım: geri çağrıya giden kimlik ve kısayol.
#[derive(Debug, Clone)]
pub struct Tanim {
    pub kimlik: String,
    pub kisayol: Kisayol,
}

/// Bir kısayolun nasıl bağlandığı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Baglama {
    /// `RegisterHotKey` ile.
    Hotkey,
    /// `WH_KEYBOARD_LL` kancası ile (tuş başka programda kayıtlıysa).
    Kanca,
}

#[derive(Debug, Clone)]
pub struct KayitSonucu {
    pub kimlik: String,
    pub baglama: std::result::Result<Baglama, String>,
}

type Geri = Arc<dyn Fn(&str) + Send + Sync>;

struct Girdi {
    kisayol: Kisayol,
    kimlik: String,
    /// `true` ise tuş kanca ile dinlenir (RegisterHotKey başarısızsa).
    kanca: bool,
}

struct Durum {
    girdiler: Vec<Girdi>,
    geri: Geri,
    /// Kanca ile eşleşip henüz bırakılmamış tuşlar (otomatik tekrarı engeller).
    basili: Vec<u32>,
}

/// Tek seferde yalnız bir dinleyici çalışır. Durum buradadır.
static DURUM: Mutex<Option<Durum>> = Mutex::new(None);

/// Arka plan dinleyici. Bırakılınca iş parçacığı durur ve kısayollar serbest kalır.
pub struct Dinleyici {
    thread_id: u32,
    is_parcacigi: Option<JoinHandle<()>>,
}

impl Drop for Dinleyici {
    fn drop(&mut self) {
        // SAFETY: İş parçacığı kimliği bu dinleyiciye aittir. Hata olursa iş parçacığı zaten bitmiştir.
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(h) = self.is_parcacigi.take() {
            let _ = h.join();
        }
    }
}

/// Kısayolları kaydeder ve dinlemeye başlar. Tuşa basılınca `geri(kimlik)` iş parçacığında çağrılır.
/// Geri çağrı hızlı olmalıdır (kanca zaman aşımına uğramasın diye). Ağır işi kanala ya da
/// `PostMessage`'a bırakın.
pub fn baslat(
    tanimlar: Vec<Tanim>,
    geri: impl Fn(&str) + Send + Sync + 'static,
) -> Result<(Dinleyici, Vec<KayitSonucu>)> {
    let (tx, rx) = mpsc::channel::<std::result::Result<(u32, Vec<KayitSonucu>), String>>();
    let geri: Geri = Arc::new(geri);
    let kanca_zorla = std::env::var_os("RAVEN_YAKALA_KANCA").is_some();
    let handle = std::thread::Builder::new()
        .name("raven-kisayol".into())
        .spawn(move || dinle_iscisi(tanimlar, geri, kanca_zorla, tx))?;
    match rx.recv() {
        Ok(Ok((tid, sonuclar))) => Ok((
            Dinleyici { thread_id: tid, is_parcacigi: Some(handle) },
            sonuclar,
        )),
        Ok(Err(e)) => {
            let _ = handle.join();
            bail!(e)
        }
        Err(_) => bail!("kısayol iş parçacığı başlamadı"),
    }
}

fn dinle_iscisi(
    tanimlar: Vec<Tanim>,
    geri: Geri,
    kanca_zorla: bool,
    tx: mpsc::Sender<std::result::Result<(u32, Vec<KayitSonucu>), String>>,
) {
    // SAFETY: Mesaj kuyruğunu oluşturur (PostThreadMessage için gerekli).
    let tid = unsafe {
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        GetCurrentThreadId()
    };

    let mut girdiler = Vec::new();
    let mut sonuclar = Vec::new();
    let mut kayitli_id = Vec::new();
    for (i, t) in tanimlar.iter().enumerate() {
        let mut baglama = Err("kaydedilemedi".to_string());
        if !kanca_zorla {
            // SAFETY: Ana iş parçacığında (hwnd yok) kayıt; id benzersiz (indeks + 1).
            let sonuc = unsafe {
                RegisterHotKey(
                    None,
                    (i + 1) as i32,
                    HOT_KEY_MODIFIERS(t.kisayol.degistirici | MOD_NOREPEAT),
                    t.kisayol.tus,
                )
            };
            if sonuc.is_ok() {
                kayitli_id.push((i + 1) as i32);
                baglama = Ok(Baglama::Hotkey);
            }
        }
        girdiler.push(Girdi { kisayol: t.kisayol, kimlik: t.kimlik.clone(), kanca: baglama.is_err() });
        sonuclar.push(KayitSonucu { kimlik: t.kimlik.clone(), baglama });
    }

    let kanca_var = girdiler.iter().any(|g| g.kanca);
    let mut kanca: Option<HHOOK> = None;
    if kanca_var {
        // SAFETY: Düşük seviye klavye kancası; geri çağrı `klavye_kancasi` modül fonksiyonudur.
        let kurulum = unsafe {
            GetModuleHandleW(None).and_then(|modul| {
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(klavye_kancasi), Some(modul.into()), 0)
            })
        };
        match kurulum {
            Ok(h) => {
                kanca = Some(h);
                for s in sonuclar.iter_mut().filter(|s| s.baglama.is_err()) {
                    s.baglama = Ok(Baglama::Kanca);
                }
            }
            Err(e) => {
                for s in sonuclar.iter_mut().filter(|s| s.baglama.is_err()) {
                    s.baglama = Err(format!("kanca kurulamadı: {e}"));
                }
            }
        }
    }

    *DURUM.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(Durum { girdiler, geri: Arc::clone(&geri), basili: Vec::new() });
    let _ = tx.send(Ok((tid, sonuclar)));

    // SAFETY: Standart mesaj döngüsü. WM_QUIT (0) ya da hata (-1) ile çıkar.
    unsafe {
        let mut msg = MSG::default();
        loop {
            let r = GetMessageW(&mut msg, None, 0, 0);
            if r.0 <= 0 {
                break;
            }
            if msg.message == WM_HOTKEY {
                let id = msg.wParam.0 as i32;
                let kimlik = {
                    let kilit = DURUM.lock().unwrap_or_else(|e| e.into_inner());
                    kilit.as_ref().and_then(|d| {
                        d.girdiler.get((id - 1) as usize).map(|g| g.kimlik.clone())
                    })
                };
                if let Some(k) = kimlik {
                    geri(&k);
                }
            } else {
                DispatchMessageW(&msg);
            }
        }
        for id in kayitli_id {
            let _ = UnregisterHotKey(None, id);
        }
        if let Some(h) = kanca {
            let _ = UnhookWindowsHookEx(h);
        }
    }
    *DURUM.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Etkin değiştiricilerin bayraklarını anlık klavye durumundan okur.
fn anlik_degistiriciler() -> u32 {
    // SAFETY: Yalnız anlık tuş durumunu okur.
    let basili = |vk: i32| unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000 != 0;
    let mut d = 0;
    if basili(0x11) {
        d |= MOD_CONTROL;
    }
    if basili(0x10) {
        d |= MOD_SHIFT;
    }
    if basili(0x12) {
        d |= MOD_ALT;
    }
    if basili(0x5B) || basili(0x5C) {
        d |= MOD_WIN;
    }
    d
}

/// WH_KEYBOARD_LL geri çağrısı. Tuşu yutmaz, her zaman zincire devam eder.
unsafe extern "system" fn klavye_kancasi(kod: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if kod >= 0 {
        let olay = wp.0 as u32;
        let asagi = olay == WM_KEYDOWN || olay == WM_SYSKEYDOWN;
        let yukari = olay == WM_KEYUP || olay == WM_SYSKEYUP;
        if asagi || yukari {
            // SAFETY: Windows, WH_KEYBOARD_LL için lParam'ı KBDLLHOOKSTRUCT işaretçisi olarak verir.
            let vk = unsafe { (*(lp.0 as *const KBDLLHOOKSTRUCT)).vkCode };
            let eslesen = {
                let mut kilit = DURUM.lock().unwrap_or_else(|e| e.into_inner());
                match kilit.as_mut() {
                    Some(d) if yukari => {
                        d.basili.retain(|&t| t != vk);
                        None
                    }
                    Some(d) if !d.basili.contains(&vk) => {
                        let mods = anlik_degistiriciler();
                        let bulunan = d
                            .girdiler
                            .iter()
                            .find(|g| g.kanca && g.kisayol.tus == vk && g.kisayol.degistirici == mods)
                            .map(|g| g.kimlik.clone());
                        if bulunan.is_some() {
                            d.basili.push(vk);
                        }
                        bulunan.map(|k| (k, Arc::clone(&d.geri)))
                    }
                    _ => None,
                }
            };
            if let Some((kimlik, geri)) = eslesen {
                geri(&kimlik);
            }
        }
    }
    // SAFETY: Aynı parametrelerle zincirleme çağrı.
    unsafe { CallNextHookEx(None, kod, wp, lp) }
}

#[cfg(test)]
mod testler {
    use super::*;

    fn ayristir(metin: &str) -> Kisayol {
        metin.parse().unwrap_or_else(|e| panic!("{metin}: {e}"))
    }

    #[test]
    fn ctrl_shift_end_ayristirilir() {
        let k = ayristir("Ctrl+Shift+End");
        assert_eq!(k.degistirici, MOD_CONTROL | MOD_SHIFT);
        assert_eq!(k.tus, 0x23);
    }

    #[test]
    fn buyuk_kucuk_harf_ve_takma_adlar() {
        assert_eq!(ayristir("alt+end"), ayristir("Alt+END"));
        assert_eq!(ayristir("Control+Del").tus, 0x2E);
        assert_eq!(ayristir("Win+F12").tus, 0x7B);
        assert_eq!(ayristir("Ctrl+A").tus, 0x41);
        assert_eq!(ayristir("Ctrl+5").tus, 0x35);
        assert_eq!(ayristir("Ctrl+Numpad7").tus, 0x67);
    }

    #[test]
    fn gecersiz_metinler_reddedilir() {
        for kotu in ["", "Ctrl+", "Ctrl+Foo", "Ctrl+Ctrl+A", "Hyper+A", "Ctrl+F25"] {
            assert!(kotu.parse::<Kisayol>().is_err(), "{kotu:?} reddedilmeliydi");
        }
    }

    #[test]
    fn metne_donusum_gidip_gelir() {
        for metin in ["Ctrl+Shift+End", "Alt+End", "Win+Shift+PrintScreen", "F5", "Ctrl+Numpad3"] {
            let k = ayristir(metin);
            assert_eq!(k.to_string().parse::<Kisayol>().unwrap(), k, "{metin}");
        }
        assert_eq!(ayristir("ctrl+shift+end").to_string(), "Ctrl+Shift+End");
    }
}
