//! 行の向きの判定（0 度 / 180 度）。

use image::{RgbImage, imageops::FilterType};
use ndarray::Array4;
use ort::session::Session;
use ort::value::TensorRef;

use super::{bgr_normalized_into, load_session};
use crate::ocr::OcrError;
use crate::ocr::device::Device;

const H: u32 = 48;
const W: u32 = 192;
const BATCH: usize = 6;
const THRESH: f32 = 0.9;

pub struct AngleClassifier {
    session: Session,
}

impl AngleClassifier {
    pub fn load(env: &ort::environment::Environment, path: &std::path::Path, device: Device) -> Result<Self, OcrError> {
        Ok(Self { session: load_session(env, path, device)?.session })
    }

    /// 180 度回っていると判定した行を、その場で正しい向きに直す。戻り値は直した行の数。
    pub fn fix_orientation(&mut self, crops: &mut [RgbImage]) -> Result<usize, OcrError> {
        let n = crops.len();
        let mut flipped = 0;
        for start in (0..n).step_by(BATCH) {
            let end = (start + BATCH).min(n);
            let mut input = Array4::<f32>::zeros((end - start, 3, H as usize, W as usize));
            for (bi, crop) in crops[start..end].iter().enumerate() {
                let ratio = crop.width() as f32 / crop.height().max(1) as f32;
                let rw = ((H as f32 * ratio).ceil() as u32).clamp(1, W);
                let resized = image::imageops::resize(crop, rw, H, FilterType::Triangle);
                bgr_normalized_into(&resized, &mut input, bi, rw as usize);
            }
            let outputs = self.session.run(ort::inputs![TensorRef::from_array_view(&input)?])?;
            let probs = outputs[0].try_extract_array::<f32>()?;
            let flips: Vec<bool> = (0..end - start)
                .map(|i| probs[[i, 1]] > probs[[i, 0]] && probs[[i, 1]] > THRESH)
                .collect();
            drop(outputs);
            for (i, flip) in flips.into_iter().enumerate() {
                if flip {
                    image::imageops::rotate180_in_place(&mut crops[start + i]);
                    flipped += 1;
                }
            }
        }
        Ok(flipped)
    }
}
