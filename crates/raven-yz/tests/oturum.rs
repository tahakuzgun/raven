//! Oturum, geçmiş ve sağlayıcı komut argümanları testleri (ağ/CLI çalıştırmaz).

use raven_yz::baglam::Baglam;
use raven_yz::olay::{AracCagrisi, AracSonucu, Bitis, Olay};
use raven_yz::oturum::{Icerik, Oturum};
use raven_yz::saglayici::{self, Saglayici};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

static SAYAC: AtomicUsize = AtomicUsize::new(0);

fn gecici_klasor(ad: &str) -> std::path::PathBuf {
    let n = SAYAC.fetch_add(1, Ordering::Relaxed);
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../test_veri/gecici")
        .join(format!("oturum_{}_{}_{}", std::process::id(), n, ad));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn icerir(a: &[String], x: &str) -> bool {
    a.iter().any(|s| s == x)
}

#[test]
fn claude_argumanlari_ve_devami() {
    let k = Path::new("C:/calisma");
    let a = saglayici::argumanlar(Saglayici::Claude, "opus", None, k, "Raven özeti", "merhaba");
    for beklenen in ["-p", "--output-format", "stream-json", "--verbose", "--model", "opus", "--append-system-prompt", "Raven özeti"] {
        assert!(icerir(&a, beklenen), "{beklenen} yok: {a:?}");
    }
    assert!(!icerir(&a, "merhaba"), "Claude istemi stdin'den gider");
    let b = saglayici::argumanlar(Saglayici::Claude, "", Some("oturum-1"), k, "", "devam");
    assert!(icerir(&b, "--resume"));
    assert!(icerir(&b, "oturum-1"));
    assert!(!icerir(&b, "--model"), "boş model bayrağı yazılmaz");
    assert!(saglayici::stdin_ile(Saglayici::Claude));
}

#[test]
fn codex_argumanlari_ve_devami() {
    let k = Path::new("C:/calisma");
    let a = saglayici::argumanlar(Saglayici::Codex, "", None, k, "", "merhaba");
    assert_eq!(a[0], "exec");
    for beklenen in ["--json", "--skip-git-repo-check", "-C"] {
        assert!(icerir(&a, beklenen), "{beklenen} yok: {a:?}");
    }
    assert!(icerir(&a, &k.display().to_string()));
    assert_eq!(a.last().map(String::as_str), Some("-"));
    assert!(!icerir(&a, "--model"));
    let b = saglayici::argumanlar(Saglayici::Codex, "gpt-5-codex", Some("th-1"), k, "", "devam");
    assert_eq!(&b[..3], ["exec", "resume", "th-1"]);
    assert!(icerir(&b, "--json"));
    assert!(icerir(&b, "--model"));
    assert!(icerir(&b, "gpt-5-codex"));
    assert!(!icerir(&b, "-C"), "devam ederken -C yok");
    assert_eq!(b.last().map(String::as_str), Some("-"));
    assert!(saglayici::stdin_ile(Saglayici::Codex));
}

#[test]
fn deepseek_argumanlari_ve_devami() {
    let k = Path::new("C:/calisma");
    let a = saglayici::argumanlar(Saglayici::DeepSeek, "", None, k, "sistem", "merhaba");
    assert_eq!(a[0], "run");
    assert!(icerir(&a, "-m"));
    assert!(icerir(&a, "opencode-go/deepseek-v4.1-flash"));
    assert!(icerir(&a, "--variant"));
    assert!(icerir(&a, "high"));
    assert!(icerir(&a, "--format"));
    assert!(icerir(&a, "json"));
    assert_eq!(a.last().map(String::as_str), Some("merhaba"));
    assert!(!icerir(&a, "sistem"), "DeepSeek'te sistem çağıran tarafından mesaja eklenir");
    let b = saglayici::argumanlar(Saglayici::DeepSeek, "baska/model", Some("ses_1"), k, "", "devam");
    assert!(icerir(&b, "-s"));
    assert!(icerir(&b, "ses_1"));
    assert!(icerir(&b, "baska/model"));
    assert!(!saglayici::stdin_ile(Saglayici::DeepSeek));
}

#[test]
fn saglayici_eslesmesi() {
    assert_eq!(Saglayici::coz("claude"), Some(Saglayici::Claude));
    assert_eq!(Saglayici::coz("Codex"), Some(Saglayici::Codex));
    assert_eq!(Saglayici::coz("deepseek"), Some(Saglayici::DeepSeek));
    assert_eq!(Saglayici::coz("opencode"), Some(Saglayici::DeepSeek));
    assert_eq!(Saglayici::coz("bilinmeyen"), None);
    assert_eq!(Saglayici::DeepSeek.varsayilan_model(), "opencode-go/deepseek-v4.1-flash");
}

#[test]
fn olaylar_oge_ve_toplam_olur_gecmise_yazilir() {
    let klasor = gecici_klasor("gecmis");
    let mut o = Oturum::yeni(Saglayici::Claude, &klasor);
    o.id = format!("test-{}", std::process::id());
    o.baglam = Baglam::yeni("video", Some(klasor.join("P.raven.json")), vec!["k1".into()]);
    o.ogeler.push(Icerik::Kullanici("Merhaba".into()));
    o.uygula(Olay::Oturum("sid-1".into()));
    o.uygula(Olay::Metin("Mer".into()));
    o.uygula(Olay::Metin("haba".into()));
    o.uygula(Olay::Arac(AracCagrisi { kimlik: Some("t1".into()), ad: "Bash".into(), ozet: "raven --yardim".into() }));
    o.uygula(Olay::AracSonuc(AracSonucu { kimlik: Some("t1".into()), ad: None, sonuc: "raven <komut>".into(), hata: false }));
    o.uygula(Olay::Hata("bir hata".into()));
    let b = Bitis {
        basarili: true,
        iptal: false,
        maliyet: Some(0.25),
        giris_token: Some(100),
        cikis_token: Some(20),
        toplam_token: Some(120),
        sure_ms: Some(500),
    };
    o.uygula(Olay::Bitis(b.clone()));
    assert_eq!(o.saglayici_oturumu.as_deref(), Some("sid-1"));
    assert!(matches!(&o.ogeler[0], Icerik::Kullanici(m) if m == "Merhaba"));
    assert!(matches!(&o.ogeler[1], Icerik::AjanMetin(m) if m == "Merhaba"));
    assert!(matches!(&o.ogeler[2], Icerik::Arac { ad, sonuc: Some(s), hata: false, .. } if ad == "Bash" && s == "raven <komut>"));
    assert!(matches!(&o.ogeler[3], Icerik::Hata(m) if m == "bir hata"));
    assert_eq!(o.maliyet, Some(0.25));
    assert_eq!(o.token_ozeti(), (Some(100), Some(20), Some(120)));

    let yol = o.kaydet().unwrap();
    assert!(yol.is_file());
    let y = Oturum::yukle(&yol).unwrap();
    assert_eq!(y.id, o.id);
    assert_eq!(y.saglayici_oturumu.as_deref(), Some("sid-1"));
    assert_eq!(y.ogeler, o.ogeler);
    assert_eq!(y.maliyet, Some(0.25));
    assert_eq!(y.son_bitis, Some(b));
    assert_eq!(y.baglam.proje, Some(klasor.join("P.raven.json")));
    let liste = Oturum::gecmis_listele(&klasor);
    assert!(liste.iter().any(|p| p == &yol));
    let _ = std::fs::remove_dir_all(&klasor);
}

#[test]
fn ayni_arac_sonucu_dogru_araca_gider() {
    let mut o = Oturum::yeni(Saglayici::Codex, "C:/calisma");
    o.uygula(Olay::Arac(AracCagrisi { kimlik: Some("a".into()), ad: "komut".into(), ozet: "bir".into() }));
    o.uygula(Olay::Arac(AracCagrisi { kimlik: Some("b".into()), ad: "komut".into(), ozet: "iki".into() }));
    o.uygula(Olay::AracSonuc(AracSonucu { kimlik: Some("b".into()), ad: None, sonuc: "ikinci sonuç".into(), hata: true }));
    assert!(matches!(&o.ogeler[0], Icerik::Arac { sonuc: None, .. }));
    assert!(matches!(&o.ogeler[1], Icerik::Arac { sonuc: Some(s), hata: true, .. } if s == "ikinci sonuç"));
}

#[test]
fn bos_mesaj_alt_surec_baslatmaz() {
    let klasor = gecici_klasor("bos");
    let mut o = Oturum::yeni(Saglayici::Claude, &klasor);
    let e = o.baslat("   \n ", None).err().expect("boş mesaj hata vermeli");
    assert!(format!("{e:#}").contains("message is empty"));
    assert!(o.ogeler.is_empty());
    let _ = std::fs::remove_dir_all(&klasor);
}
