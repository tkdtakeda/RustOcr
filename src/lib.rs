//! RustOcr：PaddleOCR（PP-OCR）で画像・PDF の文字を読み取る。
//!
//! 部品の依存の向き：http → jobs → (ocr, input)。ocr と input はお互いを知らない
//! （input は ocr の TextLine 型だけを使う）。

pub mod app;
pub mod gpu_check;
pub mod http;
pub mod input;
pub mod jobs;
pub mod ocr;
pub mod power;
