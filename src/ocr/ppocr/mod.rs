//! PP-OCR（PaddleOCR）を ONNX Runtime で動かす実装。
//! 検出（det）→ 向き判定（cls、任意）→ 認識（rec）の 3 段。

mod cls;
mod det;
mod rec;

use std::path::{Path, PathBuf};

use image::RgbImage;
use ndarray::Array4;
use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;

use super::geometry::crop_quad;
use super::{OcrEngine, OcrError, OcrOptions, OcrStage, ProgressSink, Quad, TextLine};

/// 使うモデルファイルの場所。
#[derive(Debug, Clone)]
pub struct ModelFiles {
    pub label: String,
    pub det: PathBuf,
    pub rec: PathBuf,
    pub cls: Option<PathBuf>,
}

pub struct PpOcrEngine {
    label: String,
    det: det::DbDetector,
    cls: Option<cls::AngleClassifier>,
    rec: rec::CtcRecognizer,
}

impl PpOcrEngine {
    pub fn load(env: &Environment, files: &ModelFiles) -> Result<Self, OcrError> {
        Ok(Self {
            label: files.label.clone(),
            det: det::DbDetector::load(env, &files.det)?,
            cls: match &files.cls {
                Some(p) if p.exists() => Some(cls::AngleClassifier::load(env, p)?),
                _ => None,
            },
            rec: rec::CtcRecognizer::load(env, &files.rec)?,
        })
    }
}

impl OcrEngine for PpOcrEngine {
    fn name(&self) -> String {
        self.label.clone()
    }

    fn recognize(
        &mut self,
        image: &RgbImage,
        options: &OcrOptions,
        sink: &dyn ProgressSink,
    ) -> Result<Vec<TextLine>, OcrError> {
        sink.report(OcrStage::Detect, 0, 1);
        let quads = self.detect(image, options)?;
        sink.report(OcrStage::Detect, 1, 1);
        self.recognize_regions(image, quads, options, sink)
    }

    fn find_text_regions(&mut self, image: &RgbImage, options: &OcrOptions) -> Result<Option<Vec<Quad>>, OcrError> {
        self.detect(image, options).map(Some)
    }

    fn recognize_regions(
        &mut self,
        image: &RgbImage,
        quads: Vec<Quad>,
        options: &OcrOptions,
        sink: &dyn ProgressSink,
    ) -> Result<Vec<TextLine>, OcrError> {
        if sink.is_cancelled() {
            return Err(OcrError::Cancelled);
        }

        let (mut crops, verticals): (Vec<RgbImage>, Vec<bool>) =
            quads.iter().map(|q| crop_quad(image, q)).unzip();

        let mut flipped = 0;
        if options.use_angle_cls
            && let Some(cls) = self.cls.as_mut() {
                sink.report(OcrStage::Classify, 0, crops.len());
                flipped = cls.fix_orientation(&mut crops)?;
            }
        // 半数を超える行が逆さまなら、ページ全体が逆さまとみなして読む順を決める
        let page_flipped = crops.len() >= 2 && flipped * 2 > crops.len();

        let total = crops.len();
        let texts = self.rec.recognize(&crops, |done| {
            sink.report(OcrStage::Recognize, done, total);
            !sink.is_cancelled()
        })?;
        sink.report(OcrStage::Recognize, total, total);

        let lines = quads
            .into_iter()
            .zip(verticals)
            .zip(texts)
            .filter(|(_, (text, score))| !text.is_empty() && *score >= options.drop_score)
            .map(|((quad, vertical), (text, score))| TextLine { text, score, quad, vertical, source: "ocr", row: 0 })
            .collect();
        Ok(super::layout::reading_order(lines, page_flipped))
    }
}

impl PpOcrEngine {
    fn detect(&mut self, image: &RgbImage, options: &OcrOptions) -> Result<Vec<Quad>, OcrError> {
        let (min_side, max_side) = options.quality.det_sides();
        self.det.detect(
            image,
            &det::DetParams {
                min_side,
                max_side,
                thresh: 0.3,
                box_thresh: options.box_thresh,
                unclip_ratio: options.unclip_ratio,
                max_candidates: 1000,
            },
        )
    }
}

pub(crate) fn load_session(env: &Environment, path: &Path) -> Result<Session, OcrError> {
    if !path.exists() {
        return Err(OcrError::Model(format!("{} がありません", path.display())));
    }
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let build = || -> Result<Session, String> {
        Session::builder(env)
            .map_err(|e| e.to_string())?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| e.to_string())?
            .with_intra_threads(threads)
            .map_err(|e| e.to_string())?
            .commit_from_file(path)
            .map_err(|e| e.to_string())
    };
    build().map_err(|e| OcrError::Model(format!("{}：{e}", path.display())))
}

/// RGB 画像を BGR・(x/255-0.5)/0.5 で正規化して、入力配列の batch 番目の左詰めに書き込む。
pub(crate) fn bgr_normalized_into(img: &RgbImage, arr: &mut Array4<f32>, batch: usize, max_w: usize) {
    let w = (img.width() as usize).min(max_w).min(arr.shape()[3]);
    let h = (img.height() as usize).min(arr.shape()[2]);
    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel(x as u32, y as u32);
            for (ch, &v) in [p[2], p[1], p[0]].iter().enumerate() {
                arr[[batch, ch, y, x]] = (v as f32 / 255.0 - 0.5) / 0.5;
            }
        }
    }
}
