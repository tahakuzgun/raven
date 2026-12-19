//! Her yapay zekâ oturumunun sistem bağlamı: Raven'ın komutlarının kısa özeti ve açık sekme,
//! açık proje yolu, seçili öğeler.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// `raven --yardim` çıktısının kısaltılmışı; ajan hangi komutlarla Raven'ı sürebileceğini görsün.
pub const RAVEN_OZETI: &str = "\
Raven Video Editor komut satırı: `raven <komut>` ([proje] verilmezse pencerede açık proje).
Önemli komutlar: projeler; nerede; git [proje] <sn> [mesaj] [--aralik a b --oynat]; serit [proje] <a> <b>;
ozet [proje] [sn]; sahne [proje] <id>; kare [proje] <sn...>; duzenle [proje] <komutlar.json|->;
geri-al; notlar; duzeldi <no> <metin>; denetle [--derin] [--yerlesim]; poz <dosya> [--json];
aktar [--bas sn] [--son sn] [--hevc] [--telefon]; ses-olc; yeni <ad> [yatay|dikey|kisa|rust]; olc;
kutuphane; kategori ekle|sil|adlandir|sirala; tasi; gizle/goster; raven yap [--yardim] (kısa komut dili);
raven kur <senaryo.json> [--proje <yol>]; mcp; indir <url> ...; gorsel <islem> ...; disk tara|onbellek|kopya;
yz <claude|codex|deepseek> \"mesaj\" [--klasor <yol>].
FilmCraft penceresi: `filmcraft-cli mcp` (canlı mod, açık pencereye bağlanır; Ayarlar > AI Integrations içinde \"Let AI agents use this window\" açık olmalı) ya da `raven` komut satırı ile sürülür.
Proje dosyaları `.raven.json`; `raven yap --yardim` kısa komut dilini yazar. Değişiklikler açık pencerede anında görünür.";

/// Kısaltılmış komut özeti (sabit metin).
pub fn raven_ozeti() -> &'static str {
    RAVEN_OZETI
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Baglam {
    /// Açık sekme (ör. "video", "indirici", "disk").
    pub sekme: String,
    /// Açık proje dosyası ya da klasörü.
    pub proje: Option<PathBuf>,
    /// Seçili öğeler (klipler, dosyalar, katmanlar...).
    pub secili: Vec<String>,
}

impl Baglam {
    pub fn yeni(sekme: &str, proje: Option<PathBuf>, secili: Vec<String>) -> Self {
        Baglam { sekme: sekme.to_string(), proje, secili }
    }

    /// Bağlamın kısa metni; boş alanlar yazılmaz. Hepsi boşsa boş metin.
    pub fn metin(&self) -> String {
        let mut satirlar = Vec::new();
        if !self.sekme.trim().is_empty() {
            satirlar.push(format!("Açık sekme: {}", self.sekme.trim()));
        }
        if let Some(p) = &self.proje {
            satirlar.push(format!("Açık proje: {}", p.display()));
        }
        if !self.secili.is_empty() {
            satirlar.push(format!("Seçili öğeler: {}", self.secili.join(", ")));
        }
        satirlar.join("\n")
    }
}

/// Oturumun sistem mesajı: Raven özeti ve bağlam birlikte.
pub fn sistem_mesaji(baglam: &Baglam) -> String {
    let b = baglam.metin();
    if b.is_empty() {
        RAVEN_OZETI.to_string()
    } else {
        format!("{RAVEN_OZETI}\n\n{b}")
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn ozet_komutlari_anar() {
        for k in ["raven yap", "raven kur", "denetle", "aktar", "indir", "gorsel", "disk", "filmcraft-cli mcp", "Let AI agents use this window"] {
            assert!(RAVEN_OZETI.contains(k), "{k} eksik");
        }
    }

    #[test]
    fn baglam_metni_alanlari_yazar() {
        let b = Baglam::yeni("video", Some(PathBuf::from("C:/x/P.raven.json")), vec!["k1".into(), "k2".into()]);
        let m = b.metin();
        assert!(m.contains("Açık sekme: video"));
        assert!(m.contains("Açık proje: C:/x/P.raven.json"));
        assert!(m.contains("Seçili öğeler: k1, k2"));
        let s = sistem_mesaji(&b);
        assert!(s.contains("Raven Video Editor komut satırı"));
        assert!(s.contains("Açık proje:"));
        assert!(sistem_mesaji(&Baglam::default()).contains("Raven Video Editor"));
    }
}
