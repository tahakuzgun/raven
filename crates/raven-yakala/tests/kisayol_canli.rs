//! Gerçek kısayol testi: SendInput ile tuş basılır, dinleyici geri çağrıyı çağırmalı.
//! İki yol sınanır: RegisterHotKey (F22) ve düşük seviye kanca (F23, RAVEN_YAKALA_KANCA ile zorlanır).

use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use raven_yakala::kisayol::{self, Baglama, Kisayol, Tanim};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT,
};

/// Dinleyici tek seferlik global durum kullanır. Testler sırayla çalışsın.
static SIRA: Mutex<()> = Mutex::new(());

fn tus(vk: u16, yukari: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: if yukari { KEYEVENTF_KEYUP } else { KEYEVENT_BASLA },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

const KEYEVENT_BASLA: KEYBD_EVENT_FLAGS = KEYBD_EVENT_FLAGS(0);

/// Ctrl+Shift+Alt+<tuş> bileşimini gönderir.
fn bilesim_gonder(vk: u16) {
    let girdiler = [
        tus(VK_CONTROL.0, false),
        tus(VK_SHIFT.0, false),
        tus(VK_MENU.0, false),
        tus(vk, false),
        tus(vk, true),
        tus(VK_MENU.0, true),
        tus(VK_SHIFT.0, true),
        tus(VK_CONTROL.0, true),
    ];
    // SAFETY: Geçerli INPUT dizisi gönderilir.
    let gonderilen = unsafe { SendInput(&girdiler, std::mem::size_of::<INPUT>() as i32) };
    assert_eq!(gonderilen, girdiler.len() as u32, "SendInput tuşları iletemedi");
}

fn calistir(kimlik_tus: &str, beklenen: &str, zorla_kanca: bool) -> Baglama {
    let _kilit = SIRA.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: Testler SIRA kilidiyle seri çalışır, ortam değişkeni başka iş parçacığında okunmaz.
    unsafe {
        if zorla_kanca {
            std::env::set_var("RAVEN_YAKALA_KANCA", "1");
        } else {
            std::env::remove_var("RAVEN_YAKALA_KANCA");
        }
    }
    let kisayol_degeri: Kisayol = format!("Ctrl+Shift+Alt+{kimlik_tus}").parse().unwrap();
    let (tx, rx) = mpsc::channel::<String>();
    let (dinleyici, sonuclar) = kisayol::baslat(
        vec![Tanim { kimlik: beklenen.to_string(), kisayol: kisayol_degeri }],
        move |kimlik: &str| {
            let _ = tx.send(kimlik.to_string());
        },
    )
    .expect("dinleyici başlamalı");
    let baglama = sonuclar[0].baglama.clone().expect("kısayol kaydedilmeli");
    std::thread::sleep(Duration::from_millis(300));
    bilesim_gonder(match kimlik_tus {
        "F22" => 0x85,
        _ => 0x86,
    });
    let alinan = rx.recv_timeout(Duration::from_secs(5)).expect("kısayol geri çağrısı gelmeli");
    assert_eq!(alinan, beklenen);
    drop(dinleyici);
    baglama
}

#[test]
fn register_hotkey_yolu_calisir() {
    let baglama = calistir("F22", "bolge", false);
    assert_eq!(baglama, Baglama::Hotkey);
}

#[test]
fn kanca_yolu_calisir() {
    let baglama = calistir("F23", "tam", true);
    assert_eq!(baglama, Baglama::Kanca);
}
