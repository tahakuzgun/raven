//! Kısayol ve tepsi menüsü eylemleri. Her eylem yakalar, kaydeder ve kısa bir sonuç metni döner.

use anyhow::Result;
use raven_yakala::ayar::Ayar;
use raven_yakala::kayit::{self, Kaynak, KayitAyar};
use raven_yakala::{islem, kaydet, renk, yakalama};

use crate::tepsi;

/// Bir kısayolun ya da menü öğesinin eylemi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eylem {
    Bolge,
    TamEkran,
    Pencere,
    Kayit,
    Renk,
}

/// Kısayol kimliği ile eylem. Kimlik, `raven_yakala::kisayol::Tanim` içindeki addır.
pub const KIMLIKLER: [(&str, Eylem); 4] = [
    ("bolge", Eylem::Bolge),
    ("tam", Eylem::TamEkran),
    ("pencere", Eylem::Pencere),
    ("kayit", Eylem::Kayit),
];

/// Bölge seçimi. Şimdilik etkin monitörün tamamını alır.
/// Opus bölge seçme katmanını (dondurulmuş ekran üstünde sürükleme) buraya bağlayacak.
/// Katman açılamazsa bu varsayılan davranış kalır.
pub fn bolge_iste() -> Result<Option<yakalama::Yakalama>> {
    match crate::katman::sec() {
        Ok(secim) => Ok(secim),
        // Katman açılamadıysa (ör. oyun özel tam ekranda) etkin monitörün tamamı alınır.
        Err(_) => yakalama::tam_ekran(None).map(Some),
    }
}

/// Eylemi çalıştırır. Dönen metin tepsi balonunda gösterilir.
pub fn calistir(eylem: Eylem) -> Result<String> {
    let ayar = Ayar::yukle()?;
    match eylem {
        Eylem::Bolge => {
            let Some(mut y) = bolge_iste()? else { return Ok(String::new()) };
            let yol = islem::yakalamayi_kaydet(&mut y, "bolge", &ayar, None, ayar.imlec)?;
            Ok(format!("Kaydedildi: {}", yol.display()))
        }
        Eylem::TamEkran => {
            let mut y = yakalama::tam_ekran(None)?;
            let yol = islem::yakalamayi_kaydet(&mut y, "ekran", &ayar, None, ayar.imlec)?;
            Ok(format!("Kaydedildi: {}", yol.display()))
        }
        Eylem::Pencere => {
            let mut y = yakalama::pencere()?;
            let yol = islem::yakalamayi_kaydet(&mut y, "pencere", &ayar, None, ayar.imlec)?;
            Ok(format!("Kaydedildi: {}", yol.display()))
        }
        Eylem::Renk => {
            let r = renk::imlecin_altindaki_renk()?;
            kaydet::panoya_metin(&r.hex())?;
            Ok(format!("Renk: {} (panoya kopyalandı)", r.hex()))
        }
        Eylem::Kayit => kayit_gecisi(&ayar),
    }
}

/// Kayıt çalışıyorsa durdurur, yoksa başlatır. Başlatılan kayıt arka plan iş parçacığında bekler
/// ve bitince tepsi kuyruğuna bildirim koyar.
fn kayit_gecisi(ayar: &Ayar) -> Result<String> {
    if kayit::durdur_sinyali_gonder()? {
        return Ok("Kayıt durduruluyor. Dosya kapatılınca bildirilecek.".to_string());
    }
    let yol = islem::kayit_yolu(ayar, ayar.kayit_gif)?;
    let kaynak = Kaynak::Monitor(None);
    let (w, h) = kayit::kaynak_boyutu(&kaynak);
    let ka = KayitAyar::ayardan(ayar, kaynak, yol);
    std::thread::Builder::new().name("raven-kayit".into()).spawn(move || {
        let mesaj = match kayit::baslat(&ka) {
            Err(e) => format!("Kayıt başlamadı: {e:#}"),
            Ok(k) => {
                let cikti = k.cikti().display().to_string();
                tepsi::bildirim_kuyruguna_ekle(format!("Kayıt başladı. Durdurmak için Alt+End. ({cikti})"));
                match k.bekle() {
                    Ok(yol) => {
                        islem::kayiti_gecmise_ekle(&yol, w, h);
                        format!("Kayıt bitti: {}", yol.display())
                    }
                    Err(e) => format!("Kayıt hatası: {e:#}"),
                }
            }
        };
        tepsi::bildirim_kuyruguna_ekle(mesaj);
    })?;
    Ok("Kayıt hazırlanıyor...".to_string())
}
