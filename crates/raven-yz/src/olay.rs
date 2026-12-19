//! Sağlayıcı akışından çıkan olaylar. Ayrıştırıcı alt sürecin stdout satırlarını bunlara çevirir;
//! oturum bunları panelin ve komut satırının göstereceği öğelere ekler.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AracCagrisi {
    pub kimlik: Option<String>,
    pub ad: String,
    pub ozet: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AracSonucu {
    pub kimlik: Option<String>,
    pub ad: Option<String>,
    pub sonuc: String,
    pub hata: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bitis {
    pub basarili: bool,
    pub iptal: bool,
    pub maliyet: Option<f64>,
    pub giris_token: Option<u64>,
    pub cikis_token: Option<u64>,
    pub toplam_token: Option<u64>,
    pub sure_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Olay {
    /// Ajanın yazdığı metin parçası (ekrana eklenir).
    Metin(String),
    /// Araç çağrısı: ad ve kısa özet/argüman.
    Arac(AracCagrisi),
    /// Araç sonucu: kısaltılmış çıktı.
    AracSonuc(AracSonucu),
    /// Sağlayıcının oturum kimliği (devam ettirmek için).
    Oturum(String),
    /// Tur bitti; maliyet/token/süre varsa burada.
    Bitis(Bitis),
    /// Hata metni (kırmızı gösterilir).
    Hata(String),
}
