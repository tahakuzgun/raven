//! Sahnelerin sık kullandığı küçük işlevler. `rastgele` Remotion'un random(seed) işleviyle aynı sonucu verir
//! (eski videolar birebir aynı parçacıklarla gelsin).

/// Yumuşak geçiş 0..1.
pub fn ss(a: f64, b: f64, x: f64) -> f64 {
    let u = ((x - a) / (b - a)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Alev titremesi 0..1: düzensiz ama sakin.
pub fn titre(t: f64, i: f64) -> f64 {
    0.5 + 0.24 * (t * 7.1 + i * 2.3).sin() + 0.16 * (t * 12.7 + i * 5.1).sin() + 0.1 * (t * 21.3 + i).sin()
}

/// Tohumdan 0..1 arası sabit sayı.
pub fn rastgele(tohum: &str) -> f64 {
    let mut h: u32 = 0;
    for c in tohum.encode_utf16() {
        h = (h << 5).wrapping_sub(h).wrapping_add(c as u32);
    }
    let u = h.wrapping_add(0x6d2b79f5);
    let mut t = (u ^ (u >> 15)).wrapping_mul(u | 1);
    t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
    (t ^ (t >> 14)) as f64 / 4294967296.0
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn rastgele_aralikta_ve_sabit() {
        let a = rastgele("y-17-x0");
        assert!((0.0..1.0).contains(&a));
        assert_eq!(a, rastgele("y-17-x0"));
        assert_ne!(a, rastgele("y-17-x1"));
    }
}
