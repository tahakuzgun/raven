//! Ortak veri tipleri: ayar, kelime, Python betiğinden gelen olaylar.

/// Seçilebilir whisper modelleri (küçükten büyüğe).
pub const MODELLER: [&str; 4] = ["tiny", "base", "small", "medium"];

/// Varsayılan dil.
pub const VARSAYILAN_DIL: &str = "tr";

/// Varsayılan model.
pub const VARSAYILAN_MODEL: &str = "small";

#[derive(Clone, Debug, PartialEq)]
pub struct Ayar {
    pub model: String,
    /// "auto" ya da boş: dil algılanır.
    pub dil: String,
    /// Oyuncu adları gibi ipucu kelimeler (`initial_prompt`).
    pub ipucu: String,
}

impl Default for Ayar {
    fn default() -> Self {
        Ayar { model: VARSAYILAN_MODEL.into(), dil: VARSAYILAN_DIL.into(), ipucu: String::new() }
    }
}

impl Ayar {
    pub fn model_gecerli(&self) -> bool {
        MODELLER.contains(&self.model.as_str())
    }

    /// Python betiğine verilecek dil: boş ya da "auto" ise `None`.
    pub fn dil_secimi(&self) -> Option<&str> {
        let d = self.dil.trim();
        if d.is_empty() || d.eq_ignore_ascii_case("auto") { None } else { Some(d) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kelime {
    pub w: String,
    pub bas: f64,
    pub bitis: f64,
}

/// Python betiğinin satır satır yazdığı olaylar.
#[derive(Clone, Debug, PartialEq)]
pub enum Olay {
    Hazir { model: String, dil: Option<String>, sure: f64 },
    Ilerleme(f64),
    Segment { bas: f64, son: f64, metin: String },
    Kelime(Kelime),
    Bitti { sure: f64, dil: Option<String> },
    Hata { kod: String, mesaj: String },
}

/// Başarılı bir yazıya çevirme işinin sonucu.
#[derive(Clone, Debug, Default)]
pub struct Sonuc {
    pub kelimeler: Vec<Kelime>,
    pub sure: f64,
    pub dil: Option<String>,
    pub model: String,
}
