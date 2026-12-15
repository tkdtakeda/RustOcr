//! 幾何計算：最小外接矩形・点の並べ替え・射影変換による切り出し。

use image::RgbImage;
use imageproc::geometric_transformations::{Border, Interpolation, Projection, warp_into};

use super::Quad;

/// 回転を許した最小外接矩形。
#[derive(Debug, Clone, Copy)]
pub struct RotatedRect {
    pub center: [f32; 2],
    /// 辺 u の向きの長さ。
    pub w: f32,
    /// 辺 v の向きの長さ。
    pub h: f32,
    pub u: [f32; 2],
    pub v: [f32; 2],
}

impl RotatedRect {
    pub fn short_side(&self) -> f32 {
        self.w.min(self.h)
    }

    /// 各辺を d だけ外側へ広げる。
    pub fn expanded(&self, d: f32) -> Self {
        Self { w: self.w + 2.0 * d, h: self.h + 2.0 * d, ..*self }
    }

    pub fn corners(&self) -> [[f32; 2]; 4] {
        let (hw, hh) = (self.w / 2.0, self.h / 2.0);
        let [cx, cy] = self.center;
        let p = |a: f32, b: f32| [cx + self.u[0] * a + self.v[0] * b, cy + self.u[1] * a + self.v[1] * b];
        [p(-hw, -hh), p(hw, -hh), p(hw, hh), p(-hw, hh)]
    }
}

fn cross(o: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// 凸包（Andrew の単調連鎖法）。
pub fn convex_hull(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut pts = points.to_vec();
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let mut hull: Vec<[f32; 2]> = Vec::with_capacity(pts.len() * 2);
    for &p in pts.iter().chain(pts.iter().rev().skip(1)) {
        // 下側 → 上側の順に、右回りの点を取り除く
        while hull.len() >= 2 && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0 {
            hull.pop();
        }
        hull.push(p);
    }
    hull.pop();
    hull
}

/// 点群の最小外接矩形（回転キャリパー法）。点が 3 未満なら None。
pub fn min_area_rect(points: &[[f32; 2]]) -> Option<RotatedRect> {
    let hull = convex_hull(points);
    if hull.len() < 3 {
        return None;
    }
    let mut best: Option<(f32, RotatedRect)> = None;
    for i in 0..hull.len() {
        let a = hull[i];
        let b = hull[(i + 1) % hull.len()];
        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        if len < 1e-6 {
            continue;
        }
        let u = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
        let v = [-u[1], u[0]];
        let (mut min_u, mut max_u, mut min_v, mut max_v) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for p in &hull {
            let pu = p[0] * u[0] + p[1] * u[1];
            let pv = p[0] * v[0] + p[1] * v[1];
            min_u = min_u.min(pu);
            max_u = max_u.max(pu);
            min_v = min_v.min(pv);
            max_v = max_v.max(pv);
        }
        let area = (max_u - min_u) * (max_v - min_v);
        if best.as_ref().is_none_or(|(a0, _)| area < *a0) {
            let cu = (min_u + max_u) / 2.0;
            let cv = (min_v + max_v) / 2.0;
            let center = [u[0] * cu + v[0] * cv, u[1] * cu + v[1] * cv];
            best = Some((area, RotatedRect { center, w: max_u - min_u, h: max_v - min_v, u, v }));
        }
    }
    best.map(|(_, r)| r)
}

/// 4 点を「左上・右上・右下・左下」に並べる（PaddleOCR の get_mini_boxes と同じ規則）。
pub fn order_quad(mut pts: [[f32; 2]; 4]) -> Quad {
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let (l0, l1) = if pts[0][1] <= pts[1][1] { (pts[0], pts[1]) } else { (pts[1], pts[0]) };
    let (r0, r1) = if pts[2][1] <= pts[3][1] { (pts[2], pts[3]) } else { (pts[3], pts[2]) };
    [l0, r0, r1, l1]
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// 4 点で囲まれた領域を、まっすぐな長方形として切り出す。
/// 縦長（高さ ≥ 幅 × 1.5）の場合は縦書きとみなし、左へ 90 度回して横向きにする。
pub fn crop_quad(image: &RgbImage, quad: &Quad) -> (RgbImage, bool) {
    let [tl, tr, br, bl] = *quad;
    let w = dist(tl, tr).max(dist(bl, br)).round().max(1.0) as u32;
    let h = dist(tl, bl).max(dist(tr, br)).round().max(1.0) as u32;
    let from = [(tl[0], tl[1]), (tr[0], tr[1]), (br[0], br[1]), (bl[0], bl[1])];
    let to = [(0.0, 0.0), (w as f32, 0.0), (w as f32, h as f32), (0.0, h as f32)];
    let mut out = RgbImage::new(w, h);
    if let Some(proj) = Projection::from_control_points(from, to) {
        warp_into(image, proj, Interpolation::Bilinear, Border::Replicate, &mut out);
    }
    let vertical = h as f32 >= w as f32 * 1.5;
    if vertical {
        (image::imageops::rotate270(&out), true)
    } else {
        (out, false)
    }
}

/// 凸な 4 角形の内側に点があるか（向きはどちらでもよい）。
pub fn point_in_quad(q: &[[f32; 2]; 4], x: f32, y: f32) -> bool {
    let mut sign = 0.0f32;
    for i in 0..4 {
        let c = cross(q[i], q[(i + 1) % 4], [x, y]);
        if c.abs() < 1e-6 {
            continue;
        }
        if sign == 0.0 {
            sign = c.signum();
        } else if c.signum() != sign {
            return false;
        }
    }
    true
}

/// 4 角形の外接する軸平行の範囲（x0, y0, x1, y1）。
pub fn quad_bounds(q: &Quad) -> (f32, f32, f32, f32) {
    let xs = q.iter().map(|p| p[0]);
    let ys = q.iter().map(|p| p[1]);
    (
        xs.clone().fold(f32::MAX, f32::min),
        ys.clone().fold(f32::MAX, f32::min),
        xs.fold(f32::MIN, f32::max),
        ys.fold(f32::MIN, f32::max),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn min_area_rect_of_axis_aligned_box() {
        let pts = [[0.0, 0.0], [10.0, 0.0], [10.0, 4.0], [0.0, 4.0], [5.0, 2.0]];
        let r = min_area_rect(&pts).unwrap();
        assert!((r.w * r.h - 40.0).abs() < 1e-3);
        assert!((r.short_side() - 4.0).abs() < 1e-3);
    }

    #[test]
    fn order_quad_returns_tl_tr_br_bl() {
        let q = order_quad([[10.0, 5.0], [0.0, 0.0], [0.0, 5.0], [10.0, 0.0]]);
        assert_eq!(q, [[0.0, 0.0], [10.0, 0.0], [10.0, 5.0], [0.0, 5.0]]);
    }

    #[test]
    fn point_in_quad_works() {
        let q = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert!(point_in_quad(&q, 5.0, 5.0));
        assert!(!point_in_quad(&q, 15.0, 5.0));
    }
}
