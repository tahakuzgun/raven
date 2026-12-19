//! Renk alma: imlecin altındaki pikselin rengi. Monitör WGC ile yakalanıp tek piksel okunur,
//! bu yüzden oyunların tam ekranında da çalışır.

use anyhow::{Result, anyhow};

use crate::yakalama;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Renk {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Renk {
    /// `#RRGGBB` biçimi.
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// `rgb(r, g, b)` biçimi.
    pub fn rgb(self) -> String {
        format!("rgb({}, {}, {})", self.r, self.g, self.b)
    }
}

/// İmlecin altındaki pikselin rengi.
pub fn imlecin_altindaki_renk() -> Result<Renk> {
    let (x, y) = yakalama::imlec_konumu()?;
    let monitorler = yakalama::monitor_bilgileri()?;
    let hedef = monitorler
        .iter()
        .find(|b| {
            let s = b.sinir;
            x >= s.x && x < s.x + s.genislik as i32 && y >= s.y && y < s.y + s.yukseklik as i32
        })
        .ok_or_else(|| anyhow!("imleç hiçbir monitörde değil"))?;
    let kare = yakalama::monitor_yakala(hedef.index)?;
    let px = kare
        .get_pixel_checked((x - hedef.sinir.x) as u32, (y - hedef.sinir.y) as u32)
        .ok_or_else(|| anyhow!("piksel okunamadı"))?;
    Ok(Renk { r: px[0], g: px[1], b: px[2] })
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn hex_ve_rgb_bicimi() {
        let r = Renk { r: 255, g: 10, b: 0 };
        assert_eq!(r.hex(), "#FF0A00");
        assert_eq!(r.rgb(), "rgb(255, 10, 0)");
    }
}
