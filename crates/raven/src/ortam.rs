//! Yapay zekâ araçlarının (MCP) programdan istediği işler.

use crate::calisma::Kareci;
use crate::{betik, kutuphane, render};
use anyhow::{Context, Result, bail};
use raven_yardimci::Kucuk;
use raven_yardimci::mcp::Ortam;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Makine {
    kareci: Option<Kareci>,
}

impl Makine {
    pub fn kareci(&mut self) -> Result<&mut Kareci> {
        if self.kareci.is_none() {
            self.kareci = Some(Kareci::yeni()?);
        }
        self.kareci.as_mut().context("çizici yok")
    }
}

impl Ortam for Makine {
    fn projeler(&mut self) -> Result<Vec<(String, String, PathBuf)>> {
        Ok(kutuphane::tara().projeler.into_iter().map(|p| (p.ad, p.kategori, p.yol)).collect())
    }

    fn kare_png(&mut self, proje: &Path, t: f64, genislik: u32) -> Result<Vec<u8>> {
        let k = self.kareci()?;
        let png = k.png(proje, t, genislik)?;
        if let Some((ad, hata)) = k.betikler.hatalar.iter().next() {
            bail!("'{ad}' sahnesi derlenemedi:\n{hata}");
        }
        Ok(png)
    }

    fn kare_kucuk(&mut self, proje: &Path, t: f64) -> Result<Kucuk> {
        let (w, h, rgba) = self.kareci()?.rgba(proje, t, 320)?;
        Ok(Kucuk { w, h, rgba })
    }

    fn betik_yaz(&mut self, proje: &Path, ad: &str, kaynak: &str) -> Result<String> {
        if ad.is_empty() || !ad.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            bail!("sahne adı yalnız İngiliz harfi, rakam ve alt çizgi olabilir");
        }
        if crate::sahneler::ADLAR.contains(&ad) {
            bail!("'{ad}' gömülü bir sahnenin adı, başka ad ver");
        }
        let klasor = proje.parent().context("proje klasörü yok")?.join("betik");
        std::fs::create_dir_all(&klasor)?;
        let dosya = klasor.join(format!("{ad}.rs"));
        std::fs::write(&dosya, kaynak)?;
        let (_, cikti) = betik::derle(&std::path::absolute(&dosya)?).context("derleme hatası")?;
        let uyarilar: Vec<&str> = cikti.lines().filter(|s| s.contains("warning")).take(10).collect();
        Ok(format!("Derlendi: {}\n{}", dosya.display(), uyarilar.join("\n")))
    }

    fn serit_png(&mut self, proje: &Path, bas: f64, son: f64, adet: usize, genislik: u32) -> Result<Vec<u8>> {
        self.kareci()?.serit(proje, bas, son, adet, genislik)
    }

    fn yeni_proje(&mut self, ad: &str, dikey: bool, kategori: &str) -> Result<PathBuf> {
        let yol = kutuphane::yeni(ad, if dikey { kutuphane::Sablon::Dikey } else { kutuphane::Sablon::Yatay })?;
        // Şablonun örnek sahnesi olmadan, boş başlar.
        let mut p = raven_model::Proje::oku(&yol)?;
        p.sahneler.clear();
        if !kategori.is_empty() {
            p.kategori = kategori.into();
        }
        p.yaz(&yol)?;
        Ok(yol)
    }

    fn aktar(&mut self, proje: &Path, bas: f64, son: Option<f64>, cikti: Option<PathBuf>) -> Result<String> {
        let ayar = render::Ayar { bas, son, cikti: cikti.unwrap_or_else(|| render::varsayilan_cikti(proje)), kalite: 17, hevc: false, telefon: false };
        let b = render::aktar(proje, &ayar, &mut |_, _| true)?;
        Ok(format!("{} yazıldı: {} kare, {:.1} sn'de ({:.0} kare/sn), {:.1} MB. {}", ayar.cikti.display(), b.kare, b.saniye, b.kare as f64 / b.saniye, b.mb, b.ses_uyarisi))
    }
}
