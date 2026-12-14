//! 2B dönüşüm (CSS matrix sırası: a b c d e f). `x' = a x + c y + e`, `y' = b x + d y + f`.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Mat(pub [f32; 6]);

impl Default for Mat {
    fn default() -> Self {
        Mat::BIRIM
    }
}

impl Mat {
    pub const BIRIM: Mat = Mat([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    pub fn otele(x: f32, y: f32) -> Mat {
        Mat([1.0, 0.0, 0.0, 1.0, x, y])
    }
    pub fn olcekle(x: f32, y: f32) -> Mat {
        Mat([x, 0.0, 0.0, y, 0.0, 0.0])
    }
    pub fn dondur(derece: f32) -> Mat {
        let (s, c) = derece.to_radians().sin_cos();
        Mat([c, s, -s, c, 0.0, 0.0])
    }
    /// Önce `n`, sonra `self` uygulanır.
    pub fn carp(self, n: Mat) -> Mat {
        let [a, b, c, d, e, f] = self.0;
        let [g, h, i, j, k, l] = n.0;
        Mat([a * g + c * h, b * g + d * h, a * i + c * j, b * i + d * j, a * k + c * l + e, b * k + d * l + f])
    }
    /// `ic` dönüşümünü (ox, oy) noktası etrafında uygular.
    pub fn merkezli(ox: f32, oy: f32, ic: Mat) -> Mat {
        Mat::otele(ox, oy).carp(ic).carp(Mat::otele(-ox, -oy))
    }
    pub fn nokta(self, x: f32, y: f32) -> (f32, f32) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }
}
