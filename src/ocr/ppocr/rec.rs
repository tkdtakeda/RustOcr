//! 文字列の認識（CTC）。文字の一覧はモデルの metadata「character」から読む。

use image::{RgbImage, imageops::FilterType};
use ndarray::Array4;
use ort::session::Session;
use ort::value::TensorRef;

use super::{bgr_normalized_into, load_session};
use crate::ocr::OcrError;
use crate::ocr::device::Device;

const H: u32 = 48;
const BASE_W: f32 = 320.0;
const BATCH: usize = 6;

pub struct CtcRecognizer {
    session: Session,
    /// 0 番は空白記号（blank）。末尾は半角スペース。
    charset: Vec<String>,
}

impl CtcRecognizer {
    pub fn load(env: &ort::environment::Environment, path: &std::path::Path, device: Device) -> Result<(Self, Device), OcrError> {
        let placed = load_session(env, path, device)?;
        let session = placed.session;
        let raw = session
            .metadata()
            .ok()
            .and_then(|m| m.custom("character"))
            .or_else(|| std::fs::read_to_string(path.with_extension("txt")).ok())
            .ok_or_else(|| {
                OcrError::Model(format!(
                    "{} に文字の一覧がありません（同じ名前の .txt を置いてください）",
                    path.display()
                ))
            })?;
        let mut charset = vec![String::new()];
        charset.extend(raw.lines().map(|s| s.trim_end_matches('\r').to_string()));
        charset.push(" ".to_string());
        Ok((Self { session, charset }, placed.device))
    }

    /// 切り出した行の画像を読む。戻り値は入力と同じ順。
    pub fn recognize(
        &mut self,
        crops: &[RgbImage],
        mut on_batch: impl FnMut(usize) -> bool,
    ) -> Result<Vec<(String, f32)>, OcrError> {
        let n = crops.len();
        let ratio = |im: &RgbImage| im.width() as f32 / im.height().max(1) as f32;
        // 横長の度合いが近いものをまとめて推論すると、余白が減って速い
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| ratio(&crops[a]).total_cmp(&ratio(&crops[b])));

        let mut results = vec![(String::new(), 0.0f32); n];
        for start in (0..n).step_by(BATCH) {
            if !on_batch(start) {
                return Err(OcrError::Cancelled);
            }
            let idx = &order[start..(start + BATCH).min(n)];
            let max_ratio = idx.iter().map(|&i| ratio(&crops[i])).fold(BASE_W / H as f32, f32::max);
            let img_w = ((H as f32 * max_ratio) as u32).max(1);
            let mut input = Array4::<f32>::zeros((idx.len(), 3, H as usize, img_w as usize));
            for (bi, &i) in idx.iter().enumerate() {
                let rw = ((H as f32 * ratio(&crops[i])).ceil() as u32).clamp(1, img_w);
                let resized = image::imageops::resize(&crops[i], rw, H, FilterType::Triangle);
                bgr_normalized_into(&resized, &mut input, bi, rw as usize);
            }
            let outputs = self.session.run(ort::inputs![TensorRef::from_array_view(&input)?])?;
            let probs = outputs[0].try_extract_array::<f32>()?;
            let shape = probs.shape().to_vec();
            let (steps, classes) = (shape[1], shape[2]);
            for (bi, &i) in idx.iter().enumerate() {
                let mut text = String::new();
                let mut scores = Vec::new();
                let mut prev = 0usize;
                for t in 0..steps {
                    let (mut best, mut best_p) = (0usize, f32::MIN);
                    for c in 0..classes {
                        let p = probs[[bi, t, c]];
                        if p > best_p {
                            best = c;
                            best_p = p;
                        }
                    }
                    if best != 0 && best != prev
                        && let Some(ch) = self.charset.get(best) {
                            text.push_str(ch);
                            scores.push(best_p);
                        }
                    prev = best;
                }
                let score = if scores.is_empty() { 0.0 } else { scores.iter().sum::<f32>() / scores.len() as f32 };
                results[i] = (text.trim().to_string(), score);
            }
        }
        Ok(results)
    }
}
