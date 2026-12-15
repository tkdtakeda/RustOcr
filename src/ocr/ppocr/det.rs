//! 文字領域の検出（DB: Differentiable Binarization）。PaddleOCR の DBPostProcess と同じ手順。

use image::{GrayImage, Luma, RgbImage};
use ndarray::Array4;
use ort::session::Session;
use ort::value::TensorRef;

use super::{bgr_normalized_into, load_session};
use crate::ocr::device::Device;
use crate::ocr::geometry::{min_area_rect, order_quad, point_in_quad};
use crate::ocr::{OcrError, Quad};

pub struct DetParams {
    pub min_side: u32,
    pub max_side: u32,
    pub thresh: f32,
    pub box_thresh: f32,
    pub unclip_ratio: f32,
    pub max_candidates: usize,
}

pub struct DbDetector {
    session: Session,
}

impl DbDetector {
    pub fn load(env: &ort::environment::Environment, path: &std::path::Path, device: Device) -> Result<(Self, Device), OcrError> {
        let placed = load_session(env, path, device)?;
        Ok((Self { session: placed.session }, placed.device))
    }

    pub fn detect(&mut self, image: &RgbImage, p: &DetParams) -> Result<Vec<Quad>, OcrError> {
        let (src_w, src_h) = image.dimensions();
        let (rw, rh) = target_size(src_w, src_h, p.min_side, p.max_side);
        let resized = crate::ocr::resize::resize_rgb(image, rw, rh);
        let mut input = Array4::<f32>::zeros((1, 3, rh as usize, rw as usize));
        bgr_normalized_into(&resized, &mut input, 0, rw as usize);

        let outputs = self.session.run(ort::inputs![TensorRef::from_array_view(&input)?])?;
        let pred = outputs[0].try_extract_array::<f32>()?;
        let shape = pred.shape().to_vec();
        let (ph, pw) = (shape[shape.len() - 2], shape[shape.len() - 1]);
        let prob: Vec<f32> = pred.iter().copied().take(ph * pw).collect();
        drop(outputs);

        let bitmap = dilate_2x2(&binarize(&prob, pw, ph, p.thresh));
        let sx = src_w as f32 / pw as f32;
        let sy = src_h as f32 / ph as f32;

        let mut quads = Vec::new();
        let contours = imageproc::contours::find_contours::<i32>(&bitmap);
        for c in contours
            .iter()
            .filter(|c| c.border_type == imageproc::contours::BorderType::Outer)
            .take(p.max_candidates)
        {
            let pts: Vec<[f32; 2]> = c.points.iter().map(|q| [q.x as f32, q.y as f32]).collect();
            let Some(rect) = min_area_rect(&pts) else { continue };
            if rect.short_side() < 3.0 {
                continue;
            }
            let score = box_score(&prob, pw, ph, &order_quad(rect.corners()));
            if score < p.box_thresh {
                continue;
            }
            // 領域を広げる（pyclipper の unclip に相当：d = 面積 × 比 / 周長）
            let d = rect.w * rect.h * p.unclip_ratio / (2.0 * (rect.w + rect.h));
            let grown = rect.expanded(d);
            if grown.short_side() < 5.0 {
                continue;
            }
            let mut q = order_quad(grown.corners());
            for pt in q.iter_mut() {
                pt[0] = (pt[0] * sx).clamp(0.0, src_w as f32);
                pt[1] = (pt[1] * sy).clamp(0.0, src_h as f32);
            }
            let w = ((q[0][0] - q[1][0]).powi(2) + (q[0][1] - q[1][1]).powi(2)).sqrt();
            let h = ((q[0][0] - q[3][0]).powi(2) + (q[0][1] - q[3][1]).powi(2)).sqrt();
            if w <= 3.0 || h <= 3.0 {
                continue;
            }
            quads.push(q);
        }
        Ok(quads)
    }
}

/// 短辺が min_side 未満なら拡大、長辺が max_side を超えるなら縮小し、32 の倍数にそろえる。
fn target_size(w: u32, h: u32, min_side: u32, max_side: u32) -> (u32, u32) {
    let mut ratio = 1.0f32;
    let short = w.min(h) as f32;
    if short < min_side as f32 {
        ratio = min_side as f32 / short;
    }
    let long = w.max(h) as f32 * ratio;
    if long > max_side as f32 {
        ratio *= max_side as f32 / long;
    }
    let round32 = |v: f32| (((v / 32.0).round() as u32) * 32).max(32);
    (round32(w as f32 * ratio), round32(h as f32 * ratio))
}

fn binarize(prob: &[f32], w: usize, h: usize, thresh: f32) -> GrayImage {
    GrayImage::from_fn(w as u32, h as u32, |x, y| {
        Luma([if prob[y as usize * w + x as usize] > thresh { 255 } else { 0 }])
    })
}

/// 2×2 の膨張（cv2.dilate と同じく、左上方向の近傍を見る）。
fn dilate_2x2(src: &GrayImage) -> GrayImage {
    let (w, h) = src.dimensions();
    GrayImage::from_fn(w, h, |x, y| {
        let mut v = src.get_pixel(x, y)[0];
        if x > 0 {
            v = v.max(src.get_pixel(x - 1, y)[0]);
        }
        if y > 0 {
            v = v.max(src.get_pixel(x, y - 1)[0]);
            if x > 0 {
                v = v.max(src.get_pixel(x - 1, y - 1)[0]);
            }
        }
        Luma([v])
    })
}

/// 4 角形の内側の確率の平均（box_score_fast に相当）。
fn box_score(prob: &[f32], w: usize, h: usize, q: &Quad) -> f32 {
    let (x0, y0, x1, y1) = crate::ocr::geometry::quad_bounds(q);
    let xmin = (x0.floor().max(0.0) as usize).min(w - 1);
    let xmax = (x1.ceil().max(0.0) as usize).min(w - 1);
    let ymin = (y0.floor().max(0.0) as usize).min(h - 1);
    let ymax = (y1.ceil().max(0.0) as usize).min(h - 1);
    let (mut sum, mut n) = (0.0f32, 0u32);
    for y in ymin..=ymax {
        for x in xmin..=xmax {
            if point_in_quad(q, x as f32, y as f32) {
                sum += prob[y * w + x];
                n += 1;
            }
        }
    }
    if n == 0 { 0.0 } else { sum / n as f32 }
}

#[cfg(test)]
mod tests {
    use super::target_size;

    #[test]
    fn small_image_is_upscaled_to_min_side_and_rounded() {
        let (w, h) = target_size(400, 300, 736, 2400);
        assert_eq!(h, 736);
        assert_eq!(w % 32, 0);
    }

    #[test]
    fn huge_image_is_capped() {
        let (w, h) = target_size(8000, 1000, 736, 2400);
        assert!(w <= 2400 + 16);
        assert!(h >= 32);
    }
}
