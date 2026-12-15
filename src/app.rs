//! 起動時の組み立て：ファイルの場所を探し、ONNX Runtime・モデル・読み込み部品を用意する。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::input::{LoaderRegistry, default_registry};
use crate::ocr::OcrEngine;
use crate::ocr::ppocr::{ModelFiles, PpOcrEngine};

/// アプリが使うフォルダ。
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub web: PathBuf,
    pub models: PathBuf,
    pub runtime: PathBuf,
}

impl AppPaths {
    /// 実行ファイルの場所から上へたどって `web` フォルダがある場所を基準にする
    /// （配布フォルダでも、cargo run でも動くように）。
    pub fn discover() -> Self {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            candidates.extend(exe.ancestors().skip(1).take(4).map(Path::to_path_buf));
        }
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd);
        }
        let base = candidates
            .into_iter()
            .find(|d| d.join("web").join("index.html").exists())
            .unwrap_or_else(|| PathBuf::from("."));
        Self { web: base.join("web"), models: base.join("models"), runtime: base.join("runtime") }
    }
}

/// 使うモデルの候補。上から順に、そろっているものを使う。
fn model_candidates(dir: &Path) -> Vec<ModelFiles> {
    let cls = Some(dir.join("ch_ppocr_mobile_v2.0_cls_mobile.onnx"));
    ["medium", "small"]
        .iter()
        .map(|size| ModelFiles {
            label: format!("PP-OCRv6 {size}"),
            det: dir.join(format!("PP-OCRv6_det_{size}.onnx")),
            rec: dir.join(format!("PP-OCRv6_rec_{size}.onnx")),
            cls: cls.clone(),
        })
        .collect()
}

fn onnxruntime_path(dir: &Path) -> PathBuf {
    if cfg!(windows) {
        dir.join("onnxruntime.dll")
    } else if cfg!(target_os = "macos") {
        dir.join("libonnxruntime.dylib")
    } else {
        dir.join("libonnxruntime.so")
    }
}

/// OCR エンジンを用意する。失敗したら、画面に出す理由を返す。
pub fn build_engine(paths: &AppPaths) -> Result<Box<dyn OcrEngine>, String> {
    let lib = onnxruntime_path(&paths.runtime);
    if !lib.exists() {
        return Err(format!("{} がありません。build.bat を実行して部品をそろえてください", lib.display()));
    }
    let env = ort::init_from(&lib)
        .map_err(|e| format!("ONNX Runtime を読み込めませんでした：{e}"))?
        .with_name("rust-ocr")
        .build()
        .map_err(|e| format!("ONNX Runtime を初期化できませんでした：{e}"))?;
    let files = model_candidates(&paths.models)
        .into_iter()
        .find(|m| m.det.exists() && m.rec.exists())
        .ok_or_else(|| format!("{} に PP-OCRv6 のモデルがありません。build.bat を実行してください", paths.models.display()))?;
    let engine = PpOcrEngine::load(&env, &files).map_err(|e| e.to_string())?;
    Ok(Box::new(engine))
}

pub fn build_loaders(paths: &AppPaths) -> Arc<LoaderRegistry> {
    Arc::new(default_registry(&paths.runtime))
}
