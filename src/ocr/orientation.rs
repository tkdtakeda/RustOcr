//! ページ全体の向き（0 / 90 / 180 / 270 度）の推定と、画像の回転。
//!
//! 行ごとの向き（0 / 180 度）は ppocr の cls が受け持つ。こちらはその前段で、
//! 横向きに取り込まれたページを正立させてから文字を探すためのもの。
//! 推定の部品は `PageOrienter` を満たせば差し替えられる（OCR エンジンとは独立）。

use image::RgbImage;
use image::imageops::{rotate90, rotate180, rotate270};

use super::OcrError;

/// 推定の結果。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageOrientation {
    /// 正立させるために、時計回りに回す角度（0 / 90 / 180 / 270）。
    pub rotate_cw: u16,
    /// 推定の確からしさ（0.0〜1.0）。
    pub confidence: f32,
}

/// ページの向きを推定する部品。
pub trait PageOrienter: Send {
    /// 画面やログに出す名前。
    fn name(&self) -> String;
    /// 自信が低いときは `rotate_cw = 0`（回さない）を返すこと。
    fn estimate(&mut self, image: &RgbImage) -> Result<PageOrientation, OcrError>;
}

/// 角度を 0 / 90 / 180 / 270 にそろえる（負の値や 360 以上も受け付ける）。
pub fn normalize_rotation(degrees: i32) -> u16 {
    let r = degrees.rem_euclid(360);
    ((r + 45) / 90 % 4 * 90) as u16
}

/// 時計回りに回した画像を返す。0 度なら `None`（複製しない）。
pub fn rotate_cw(image: &RgbImage, degrees: u16) -> Option<RgbImage> {
    match normalize_rotation(degrees as i32) {
        90 => Some(rotate90(image)),
        180 => Some(rotate180(image)),
        270 => Some(rotate270(image)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_angles() {
        assert_eq!(normalize_rotation(0), 0);
        assert_eq!(normalize_rotation(-90), 270);
        assert_eq!(normalize_rotation(450), 90);
        assert_eq!(normalize_rotation(180), 180);
        assert_eq!(normalize_rotation(-450), 270);
    }

    #[test]
    fn rotates_clockwise() {
        // 横 3 × 縦 2。左上だけ黒い
        let mut img = RgbImage::from_pixel(3, 2, image::Rgb([255, 255, 255]));
        img.put_pixel(0, 0, image::Rgb([0, 0, 0]));
        assert!(rotate_cw(&img, 0).is_none());
        let r = rotate_cw(&img, 90).unwrap();
        assert_eq!(r.dimensions(), (2, 3));
        // 時計回りに 90 度回すと、左上は右上に来る
        assert_eq!(r.get_pixel(1, 0)[0], 0);
        let r = rotate_cw(&img, 270).unwrap();
        // 反時計回りに 90 度：左上は左下に来る
        assert_eq!(r.get_pixel(0, 2)[0], 0);
    }
}
