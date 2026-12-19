use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static SAYI: AtomicU64 = AtomicU64::new(0);

/// Workspace içindeki `test_veri/gecici` altında benzersiz geçici klasör; düşünce temizler.
pub struct Gecici {
    yol: PathBuf,
}

impl Gecici {
    pub fn yeni(ad: &str) -> Self {
        let kok = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test_veri/gecici");
        let n = SAYI.fetch_add(1, Ordering::Relaxed);
        let ps = std::process::id();
        let yol = kok.join(format!("disk_{ad}_{ps}_{n}"));
        let _ = fs::remove_dir_all(&yol);
        fs::create_dir_all(&yol).unwrap();
        Self { yol }
    }

    pub fn yol(&self) -> &Path {
        &self.yol
    }
}

impl Drop for Gecici {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.yol);
    }
}

pub fn gecici(ad: &str) -> Gecici {
    Gecici::yeni(ad)
}
