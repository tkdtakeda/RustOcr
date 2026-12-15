//! 画像の拡大・縮小。CPU の SIMD 命令（SSE4.1 / AVX2 など）を使う fast_image_resize で行う。
//!
//! 計算方法は image クレートの `FilterType::Triangle` と同じ双線形（縮小時は範囲を広げて平均）だが、
//! 内部の丸めが違うため画素値がわずかに変わる。速さの差が出るのは大きな画像だけなので、
//! 小さな画像（`FAST_MIN_PIXELS` 未満）は従来どおり image クレートで処理して結果を変えない。
//! 大きさが同じでも縮小処理を通す（image クレートは同じ大きさでも少しならすため、従来と結果をそろえる）。
//! 大きな画像での比較（28 ページ）：処理時間 −19.5%、文字誤り率 1.40% → 1.43%（1 ページ改善・1 ページ悪化）。

use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::RgbImage;

/// これ以上の画素数（約 2000×1500）の画像だけ速い処理を使う。
const FAST_MIN_PIXELS: u64 = 3_000_000;

/// RGB 画像を `width` × `height` に双線形で拡大・縮小する。
pub fn resize_rgb(image: &RgbImage, width: u32, height: u32) -> RgbImage {
    let pixels = image.width() as u64 * image.height() as u64;
    let fast_result = if pixels >= FAST_MIN_PIXELS { fast(image, width, height) } else { None };
    fast_result.unwrap_or_else(|| image::imageops::resize(image, width, height, image::imageops::FilterType::Triangle))
}

fn fast(image: &RgbImage, width: u32, height: u32) -> Option<RgbImage> {
    if width == 0 || height == 0 || image.width() == 0 || image.height() == 0 {
        return None;
    }
    let src = ImageRef::new(image.width(), image.height(), image.as_raw(), PixelType::U8x3).ok()?;
    let mut dst = Image::new(width, height, PixelType::U8x3);
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear));
    Resizer::new().resize(&src, &mut dst, &options).ok()?;
    RgbImage::from_raw(width, height, dst.into_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn keeps_size_and_colour() {
        let img = RgbImage::from_pixel(2400, 1600, Rgb([10, 120, 250]));
        let out = resize_rgb(&img, 1200, 800);
        assert_eq!(out.dimensions(), (1200, 800));
        assert_eq!(out.get_pixel(600, 400), &Rgb([10, 120, 250]));
    }

    #[test]
    fn close_to_image_crate() {
        let img = RgbImage::from_fn(640, 480, |x, y| Rgb([(x % 256) as u8, (y % 256) as u8, ((x * y) % 256) as u8]));
        let a = fast(&img, 213, 160).unwrap();
        let b = image::imageops::resize(&img, 213, 160, image::imageops::FilterType::Triangle);
        let mean = a.as_raw().iter().zip(b.as_raw()).map(|(p, q)| p.abs_diff(*q) as f64).sum::<f64>() / a.as_raw().len() as f64;
        assert!(mean < 2.0, "mean diff {mean}");
    }

    #[test]
    fn small_images_use_the_original_path() {
        let img = RgbImage::from_fn(640, 480, |x, y| Rgb([(x % 256) as u8, (y % 256) as u8, 7]));
        let b = image::imageops::resize(&img, 320, 240, image::imageops::FilterType::Triangle);
        assert_eq!(resize_rgb(&img, 320, 240), b);
    }

    #[test]
    fn zero_size_falls_back() {
        let img = RgbImage::new(10, 10);
        assert_eq!(resize_rgb(&img, 0, 5).dimensions(), (0, 5));
    }
}
