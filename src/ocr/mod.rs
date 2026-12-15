//! OCR エンジンの共通型と抽象（エンジン実装はこの trait を満たせば差し替え可能）。
//!
//! 依存の向き：jobs → ocr（trait）← ppocr（実装）。
//! 新しいエンジン（例：PaddleOCR-VL を呼ぶ外部プロセス）を足すときは
//! `OcrEngine` を実装し、`main.rs` の組み立てで登録するだけでよい。

pub mod device;
pub mod doc_orientation;
pub mod geometry;
pub mod layout;
pub mod orientation;
pub mod ppocr;
pub mod resize;
pub mod skew;

use image::RgbImage;
use serde::{Deserialize, Serialize};

/// 4 点（左上・右上・右下・左下）。画像のピクセル座標。
pub type Quad = [[f32; 2]; 4];

/// 読み取った 1 行。
#[derive(Debug, Clone, Serialize)]
pub struct TextLine {
    pub text: String,
    /// 認識の確からしさ（0.0〜1.0）。
    pub score: f32,
    pub quad: Quad,
    /// 縦書きとして読んだか。
    pub vertical: bool,
    /// どこから得た文字か（"ocr" | "pdf-text"）。
    pub source: &'static str,
    /// 読む順に並べたときの行（段）番号。同じ番号は同じ行。
    pub row: u32,
}

/// 速度と精度のどちらを優先するか（検出時の画像の大きさを変える）。
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QualityPreset {
    Fast,
    Balanced,
    Precise,
}

impl QualityPreset {
    /// 検出に使う画像の短辺の最小値と長辺の上限（ピクセル）。
    pub fn det_sides(self) -> (u32, u32) {
        match self {
            QualityPreset::Fast => (640, 1600),
            QualityPreset::Balanced => (736, 2400),
            QualityPreset::Precise => (960, 3200),
        }
    }
}

/// 利用者が画面から変えられる設定。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct OcrOptions {
    pub quality: QualityPreset,
    /// 上下逆さまの行を自動で直すか。
    pub use_angle_cls: bool,
    /// 文字領域とみなす確からしさの下限。
    pub box_thresh: f32,
    /// 文字領域の広げ具合。
    pub unclip_ratio: f32,
    /// これ未満の確からしさの行は捨てる。
    pub drop_score: f32,
}

impl Default for OcrOptions {
    fn default() -> Self {
        Self {
            quality: QualityPreset::Balanced,
            use_angle_cls: true,
            box_thresh: 0.5,
            unclip_ratio: 1.6,
            drop_score: 0.3,
        }
    }
}

/// OCR の内部工程。
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OcrStage {
    Detect,
    Classify,
    Recognize,
}

/// 進み具合の報告先と中止の問い合わせ先。
pub trait ProgressSink {
    fn report(&self, stage: OcrStage, done: usize, total: usize);
    fn is_cancelled(&self) -> bool;
}

#[derive(Debug, thiserror::Error)]
pub enum OcrError {
    #[error("中止しました")]
    Cancelled,
    #[error("推論に失敗しました：{0}")]
    Inference(String),
    #[error("モデルを読み込めませんでした：{0}")]
    Model(String),
}

impl From<ort::Error> for OcrError {
    fn from(e: ort::Error) -> Self {
        OcrError::Inference(e.to_string())
    }
}

/// OCR エンジンの抽象。
pub trait OcrEngine: Send {
    /// 画面に出す名前（例：「PP-OCRv6 small」）。
    fn name(&self) -> String;
    fn recognize(
        &mut self,
        image: &RgbImage,
        options: &OcrOptions,
        sink: &dyn ProgressSink,
    ) -> Result<Vec<TextLine>, OcrError>;

    /// 文字のある場所だけを探す（ページの傾き・向きの推定に使う）。
    /// 対応しないエンジンは None を返す（傾きは直さずに読む）。
    fn find_text_regions(&mut self, _image: &RgbImage, _options: &OcrOptions) -> Result<Option<Vec<Quad>>, OcrError> {
        Ok(None)
    }

    /// `find_text_regions` で見つけた場所を、そのまま使って読む（同じ画像なら検出をやり直さずに済む）。
    /// 既定では場所を使わず、最初から読む。
    fn recognize_regions(
        &mut self,
        image: &RgbImage,
        _regions: Vec<Quad>,
        options: &OcrOptions,
        sink: &dyn ProgressSink,
    ) -> Result<Vec<TextLine>, OcrError> {
        self.recognize(image, options, sink)
    }
}
