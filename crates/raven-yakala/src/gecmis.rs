//! Yakalama geçmişi: son 500 kayıt, `%LOCALAPPDATA%\Raven\yakala_gecmis.json` dosyasında.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Geçmişte tutulan en fazla kayıt sayısı.
pub const EN_FAZLA: usize = 500;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kayit {
    /// RFC 3339 yerel zaman.
    pub zaman: String,
    /// `ekran`, `bolge`, `pencere` ya da `kayit`.
    pub tur: String,
    pub yol: String,
    pub genislik: u32,
    pub yukseklik: u32,
}

impl Kayit {
    /// Şimdiki zamanla yeni bir kayıt oluşturur.
    pub fn yeni(tur: &str, yol: &Path, genislik: u32, yukseklik: u32) -> Self {
        Kayit {
            zaman: chrono::Local::now().to_rfc3339(),
            tur: tur.to_string(),
            yol: yol.display().to_string(),
            genislik,
            yukseklik,
        }
    }
}

/// Varsayılan geçmiş dosyası.
pub fn varsayilan_yol() -> PathBuf {
    match std::env::var_os("LOCALAPPDATA") {
        Some(p) => PathBuf::from(p).join("Raven").join("yakala_gecmis.json"),
        None => PathBuf::from("yakala_gecmis.json"),
    }
}

/// Dosyayı okur. Dosya yoksa boş liste döner. Bozuksa `.json.bozuk` adıyla kenara alınır ve boş başlanır.
pub fn oku(yol: &Path) -> Result<Vec<Kayit>> {
    let metin = match std::fs::read_to_string(yol) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).with_context(|| format!("geçmiş okunamadı: {}", yol.display())),
    };
    match serde_json::from_str(&metin) {
        Ok(liste) => Ok(liste),
        Err(_) => {
            let _ = std::fs::rename(yol, yol.with_extension("json.bozuk"));
            Ok(Vec::new())
        }
    }
}

/// Listeyi geçici dosyaya yazar, sonra asıl dosyanın yerine taşır. Yarım yazma kalmaz.
pub fn yaz(yol: &Path, kayitlar: &[Kayit]) -> Result<()> {
    if let Some(klasor) = yol.parent() {
        std::fs::create_dir_all(klasor)?;
    }
    let gecici = yol.with_extension("json.tmp");
    std::fs::write(&gecici, serde_json::to_string_pretty(kayitlar)?)?;
    std::fs::rename(&gecici, yol)?;
    Ok(())
}

/// Kaydı sona ekler. Listede `EN_FAZLA`'dan fazla olursa en eskileri atar.
pub fn ekle_yola(yol: &Path, kayit: Kayit) -> Result<()> {
    let mut liste = oku(yol)?;
    liste.push(kayit);
    if liste.len() > EN_FAZLA {
        let fazla = liste.len() - EN_FAZLA;
        liste.drain(..fazla);
    }
    yaz(yol, &liste)
}

/// En yeni `n` kaydı, en yeni başta.
pub fn son_yola(yol: &Path, n: usize) -> Result<Vec<Kayit>> {
    Ok(oku(yol)?.into_iter().rev().take(n).collect())
}

/// Varsayılan geçmiş dosyasına ekler.
pub fn ekle(kayit: Kayit) -> Result<()> {
    ekle_yola(&varsayilan_yol(), kayit)
}

#[cfg(test)]
mod testler {
    use super::*;

    fn ornek(n: u32) -> Kayit {
        Kayit { zaman: "2026-01-01T00:00:00+03:00".into(), tur: "ekran".into(), yol: format!("{n}.png"), genislik: n, yukseklik: 1 }
    }

    #[test]
    fn ekle_ve_son_sirasi_dogru() {
        let klasor = crate::gecici_klasor("gecmis");
        let yol = klasor.join("g.json");
        for n in 1..=3 {
            ekle_yola(&yol, ornek(n)).unwrap();
        }
        let son = son_yola(&yol, 2).unwrap();
        assert_eq!(son.len(), 2);
        assert_eq!(son[0].genislik, 3, "en yeni başta olmalı");
        assert_eq!(son[1].genislik, 2);
    }

    #[test]
    fn en_fazla_500_tutulur_eskiler_atilir() {
        let klasor = crate::gecici_klasor("gecmis-sinir");
        let yol = klasor.join("g.json");
        let kayitlar: Vec<Kayit> = (1..=EN_FAZLA as u32 + 2).map(ornek).collect();
        yaz(&yol, &kayitlar).unwrap();
        ekle_yola(&yol, ornek(9999)).unwrap();
        let hepsi = oku(&yol).unwrap();
        assert_eq!(hepsi.len(), EN_FAZLA);
        assert_eq!(hepsi[0].genislik, 4, "ilk 3 kayıt (1, 2, 3) atılmış olmalı");
        assert_eq!(hepsi.last().unwrap().genislik, 9999);
    }

    #[test]
    fn bozuk_dosya_kenara_alinir() {
        let klasor = crate::gecici_klasor("gecmis-bozuk");
        let yol = klasor.join("g.json");
        std::fs::write(&yol, "{{bozuk").unwrap();
        assert!(oku(&yol).unwrap().is_empty());
        assert!(klasor.join("g.json.bozuk").exists());
    }

    #[test]
    fn yok_dosya_bos_liste() {
        let klasor = crate::gecici_klasor("gecmis-yok");
        assert!(oku(&klasor.join("yok.json")).unwrap().is_empty());
    }
}
