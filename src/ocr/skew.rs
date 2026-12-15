//! ページの傾き（±45° 未満の回転）の推定と補正。
//!
//! 文字の行は細長いので、検出した行の長い辺の向きがページの傾きを表す。
//! 横書きの行（横長）も縦書きの列（縦長）も、向きを 90° で割った余りにそろえれば同じ角度になる。
//! 長い行ほど向きが正確なので、長さで重み付けした中央値を使う。
//! 行の向きがばらばら（図や斜めの飾り文字が多い等）なら、推定できないとして直さない。

use image::{Rgb, RgbImage};
use imageproc::geometric_transformations::{Border, Interpolation, rotate_about_center_no_crop};

use super::Quad;

/// 細長さ（長辺 ÷ 短辺）がこれ未満の領域は、向きが当てにならないので使わない（1 文字だけの領域など）。
const MIN_ASPECT: f32 = 2.5;
/// 推定に必要な行の数。
const MIN_LINES: usize = 3;
/// 中央値からこの角度以内の行を「同じ向き」とみなす。
const AGREE_DEG: f32 = 2.0;
/// 同じ向きの行が（長さの割合で）これ以上あれば、推定を信じる。
const AGREE_RATIO: f32 = 0.6;
/// これ未満の傾きは直さない（直しても読み順は変わらず、画像がわずかにぼやけるだけ）。
pub const MIN_CORRECTION_DEG: f32 = 0.5;
/// これ以上の傾きは 90° の向きと区別できないので直さない。
const MAX_CORRECTION_DEG: f32 = 44.0;

/// 推定した傾き。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkewEstimate {
    /// ページが時計回りに傾いている角度（度）。反時計回りなら負。
    pub degrees: f32,
    /// 推定に使った行の数。
    pub lines: usize,
}

impl SkewEstimate {
    /// 直す価値があるか（小さすぎず、大きすぎない）。
    pub fn worth_correcting(&self) -> bool {
        (MIN_CORRECTION_DEG..MAX_CORRECTION_DEG).contains(&self.degrees.abs())
    }
}

/// 検出した文字領域（4 点）から、ページの傾きを推定する。推定できなければ None。
pub fn estimate_skew(quads: &[Quad]) -> Option<SkewEstimate> {
    let mut samples: Vec<(f32, f32)> = quads.iter().filter_map(line_angle).collect();
    if samples.len() < MIN_LINES {
        return None;
    }
    samples.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: f32 = samples.iter().map(|s| s.1).sum();
    let mut acc = 0.0;
    let median = samples
        .iter()
        .find(|s| {
            acc += s.1;
            acc >= total / 2.0
        })
        .map(|s| s.0)?;
    let agree: f32 = samples.iter().filter(|s| (s.0 - median).abs() <= AGREE_DEG).map(|s| s.1).sum();
    if agree < total * AGREE_RATIO {
        return None;
    }
    Some(SkewEstimate { degrees: median, lines: samples.len() })
}

/// 1 つの領域の、長い辺の向き（-45° 超〜45° 以下に折りたたむ）と重み（長辺の長さ）。
fn line_angle(q: &Quad) -> Option<(f32, f32)> {
    let edge = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0], b[1] - a[1]);
    let len = |e: (f32, f32)| (e.0 * e.0 + e.1 * e.1).sqrt();
    let (e1, e2) = (edge(q[0], q[1]), edge(q[0], q[3]));
    let (long, short) = if len(e1) >= len(e2) { (e1, len(e2)) } else { (e2, len(e1)) };
    if short <= 0.0 || len(long) / short < MIN_ASPECT {
        return None;
    }
    // 画像の座標は y が下向きなので、atan2 の正は「時計回り」
    let mut deg = long.1.atan2(long.0).to_degrees();
    while deg > 45.0 {
        deg -= 90.0;
    }
    while deg <= -45.0 {
        deg += 90.0;
    }
    Some((deg, len(long)))
}

/// 画像を時計回りに `degrees` 度（任意の角度）回す。はみ出さないよう画像を広げ、広げた所は白にする。
pub fn rotate_any(image: &RgbImage, degrees: f32) -> RgbImage {
    rotate_about_center_no_crop(
        image,
        degrees.to_radians(),
        Interpolation::Bilinear,
        Border::Constant(Rgb([255, 255, 255])),
    )
}

/// `rotate_any` と同じ回し方で、元の画像の座標（4 点）を回した後の画像の座標に移す。
pub fn rotate_quads(quads: &[Quad], from: (u32, u32), to: (u32, u32), degrees: f32) -> Vec<Quad> {
    let (s, c) = degrees.to_radians().sin_cos();
    let (cx, cy) = (from.0 as f32 / 2.0, from.1 as f32 / 2.0);
    let (ox, oy) = (to.0 as f32 / 2.0, to.1 as f32 / 2.0);
    let map = |p: [f32; 2]| {
        let (x, y) = (p[0] - cx, p[1] - cy);
        [x * c - y * s + ox, x * s + y * c + oy]
    };
    quads.iter().map(|q| [map(q[0]), map(q[1]), map(q[2]), map(q[3])]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 中心 (cx, cy)・長さ w・太さ h の行を、時計回りに deg 度傾けた 4 点。
    fn line(cx: f32, cy: f32, w: f32, h: f32, deg: f32) -> Quad {
        let (s, c) = deg.to_radians().sin_cos();
        let p = |x: f32, y: f32| [cx + x * c - y * s, cy + x * s + y * c];
        [p(-w / 2.0, -h / 2.0), p(w / 2.0, -h / 2.0), p(w / 2.0, h / 2.0), p(-w / 2.0, h / 2.0)]
    }

    #[test]
    fn horizontal_lines() {
        let qs: Vec<Quad> = (0..5).map(|i| line(300.0, 100.0 + 60.0 * i as f32, 400.0, 30.0, 3.0)).collect();
        let e = estimate_skew(&qs).unwrap();
        assert!((e.degrees - 3.0).abs() < 0.01, "{e:?}");
        assert!(e.worth_correcting());
    }

    #[test]
    fn vertical_columns_give_same_angle() {
        // 縦書きの列（縦長）を反時計回りに 7° 傾けたもの
        let qs: Vec<Quad> = (0..4).map(|i| line(100.0 + 60.0 * i as f32, 300.0, 30.0, 400.0, -7.0)).collect();
        let e = estimate_skew(&qs).unwrap();
        assert!((e.degrees + 7.0).abs() < 0.01, "{e:?}");
    }

    #[test]
    fn disagreeing_lines_are_not_trusted() {
        let qs = vec![
            line(100.0, 100.0, 300.0, 30.0, 10.0),
            line(100.0, 200.0, 300.0, 30.0, -20.0),
            line(100.0, 300.0, 300.0, 30.0, 30.0),
        ];
        assert!(estimate_skew(&qs).is_none());
    }

    #[test]
    fn square_boxes_are_ignored() {
        let qs: Vec<Quad> = (0..5).map(|i| line(100.0, 100.0 * i as f32, 40.0, 40.0, 5.0)).collect();
        assert!(estimate_skew(&qs).is_none());
    }

    #[test]
    fn small_skew_is_left_alone() {
        let e = SkewEstimate { degrees: 0.3, lines: 10 };
        assert!(!e.worth_correcting());
    }

    #[test]
    fn quads_follow_the_image() {
        // 黒い点を 1 つ置いた画像を回し、点の行き先と座標の変換が一致するか
        let mut img = RgbImage::from_pixel(200, 100, Rgb([255, 255, 255]));
        for y in 18..23 {
            for x in 38..43 {
                img.put_pixel(x, y, Rgb([0, 0, 0]));
            }
        }
        let r = rotate_any(&img, 20.0);
        let q = rotate_quads(&[[[40.5, 20.5]; 4]], img.dimensions(), r.dimensions(), 20.0)[0][0];
        assert!(r.get_pixel(q[0].round() as u32, q[1].round() as u32)[0] < 128, "{q:?}");
    }

    #[test]
    fn rotate_any_expands_canvas() {
        let img = RgbImage::from_pixel(100, 50, Rgb([0, 0, 0]));
        let r = rotate_any(&img, 30.0);
        assert!(r.width() > 100 && r.height() > 50);
        // 角（元の画像の外）は白
        assert_eq!(r.get_pixel(0, 0)[0], 255);
    }
}
