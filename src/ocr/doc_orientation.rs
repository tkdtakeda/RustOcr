//! 文書画像の向き分類モデル（PP-LCNet、4 クラス：0 / 90 / 180 / 270）で、ページの向きを推定する。
//!
//! モデル：RapidAI の rapid_orientation.onnx（Apache-2.0）。入力は 224×224・ImageNet 正規化。
//! ラベルは「正立した画像を時計回りに何度回したものか」を表す。
//!
//! ページの一部だけを見ると、余白や図で迷うことがあるため、長辺方向の 3 か所を切り出して平均する。
//! 平均した確からしさが低いときは回さない。余白が広いと小さな文字の向きを取り違えやすいので、
//! 呼び出し側（jobs::worker）で文字のある範囲だけを切り出して渡す（縦書き・文字の少ないページでも 0.88 以上になる）。
//! 上下逆さまは、回さなくても行ごとの向き判定（cls）で読めるため、迷ったときに回さない側へ倒す。

use std::path::Path;

use image::imageops::FilterType;
use image::RgbImage;
use ndarray::Array4;
use ort::environment::Environment;
use ort::session::Session;
use ort::value::TensorRef;

use super::orientation::{PageOrientation, PageOrienter, normalize_rotation};
use super::ppocr::load_session;
use super::OcrError;

const SIZE: u32 = 224;
const RESIZE_SHORT: u32 = 256;
/// 長辺方向のどこを切り出すか（0.0 = 端、1.0 = 反対の端）。
const CROP_AT: [f32; 3] = [0.2, 0.5, 0.8];
/// これ未満の確からしさでは回さない（試験で、正しい横書きは 0.87 以上、迷う例は 0.5 前後）。
const MIN_CONFIDENCE: f32 = 0.55;
const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const STD: [f32; 3] = [0.229, 0.224, 0.225];

pub struct DocOrientationClassifier {
    session: Session,
    /// 出力の並び順に対応する角度（モデルの metadata "character" から読む）。
    labels: Vec<u16>,
}

impl DocOrientationClassifier {
    pub fn load(env: &Environment, path: &Path) -> Result<Self, OcrError> {
        let session = load_session(env, path)?;
        let labels = session
            .metadata()
            .ok()
            .and_then(|m| m.custom("character"))
            .map(|s| s.lines().filter_map(|l| l.trim().parse::<i32>().ok()).map(normalize_rotation).collect::<Vec<_>>())
            .filter(|v| v.len() == 4)
            .unwrap_or_else(|| vec![0, 90, 180, 270]);
        Ok(Self { session, labels })
    }

    /// 短辺を 256 にそろえ、長辺方向の 3 か所から 224×224 を切り出して正規化する。
    fn prepare(image: &RgbImage) -> Array4<f32> {
        let (w, h) = image.dimensions();
        let scale = RESIZE_SHORT as f32 / w.min(h).max(1) as f32;
        let rw = ((w as f32 * scale).round() as u32).max(SIZE);
        let rh = ((h as f32 * scale).round() as u32).max(SIZE);
        let resized = image::imageops::resize(image, rw, rh, FilterType::Triangle);

        let mut input = Array4::<f32>::zeros((CROP_AT.len(), 3, SIZE as usize, SIZE as usize));
        for (b, at) in CROP_AT.iter().enumerate() {
            let (x0, y0) = if rw > rh {
                (((rw - SIZE) as f32 * at) as u32, (rh - SIZE) / 2)
            } else {
                ((rw - SIZE) / 2, ((rh - SIZE) as f32 * at) as u32)
            };
            for y in 0..SIZE {
                for x in 0..SIZE {
                    let p = resized.get_pixel(x0 + x, y0 + y);
                    for c in 0..3 {
                        input[[b, c, y as usize, x as usize]] = (p[c] as f32 / 255.0 - MEAN[c]) / STD[c];
                    }
                }
            }
        }
        input
    }
}

impl PageOrienter for DocOrientationClassifier {
    fn name(&self) -> String {
        "PP-LCNet 文書の向き".into()
    }

    fn estimate(&mut self, image: &RgbImage) -> Result<PageOrientation, OcrError> {
        let input = Self::prepare(image);
        let outputs = self.session.run(ort::inputs![TensorRef::from_array_view(&input)?])?;
        let probs = outputs[0].try_extract_array::<f32>()?;
        let n = probs.shape()[0].max(1);
        let classes = probs.shape()[1].min(self.labels.len());
        let mean: Vec<f32> = (0..classes).map(|k| (0..n).map(|b| probs[[b, k]]).sum::<f32>() / n as f32).collect();
        let (best, confidence) = mean
            .iter()
            .copied()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0, 0.0));
        // ラベル L ＝ 正立画像を時計回りに L 度回したもの → 時計回りに (360 - L) 度回すと戻る
        let rotate_cw = normalize_rotation(360 - self.labels[best] as i32);
        Ok(PageOrientation { rotate_cw: if confidence < MIN_CONFIDENCE { 0 } else { rotate_cw }, confidence })
    }
}
