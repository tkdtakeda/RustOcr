//! 起動時の組み立て：ファイルの場所を探し、ONNX Runtime・モデル・読み込み部品を用意する。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::input::{LoaderRegistry, default_registry};
use crate::jobs::OcrParts;
use crate::ocr::device::Accel;
use crate::ocr::doc_orientation::DocOrientationClassifier;
use crate::ocr::orientation::PageOrienter;
use crate::ocr::ppocr::{ModelFiles, PpOcrEngine};

/// ページの向きの推定に使うモデル（無ければ自動では回さない）。
const ORIENTATION_MODEL: &str = "rapid_orientation.onnx";

/// アプリが使うフォルダ。
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub web: PathBuf,
    pub models: PathBuf,
    pub runtime: PathBuf,
}

impl AppPaths {
    /// 実行ファイルの場所から上へたどって `web` フォルダ（ブラウザ版）か `models` フォルダ（デスクトップ版）が
    /// ある場所を基準にする（配布フォルダでも、cargo run でも動くように）。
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
            .find(|d| d.join("web").join("index.html").exists() || d.join("models").is_dir())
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

/// GPU（DirectML）版の ONNX Runtime を置くフォルダ（`runtime\\directml`）。CPU 版とは別に持つ。
const DIRECTML_DIR: &str = "directml";

/// 読み込んだ ONNX Runtime と、実際に使う装置の方針。
pub struct Runtime {
    pub env: ort::environment::Environment,
    pub accel: Accel,
}

/// ONNX Runtime を読み込む。GPU を頼まれたら DirectML 版を使い、無ければ CPU 版で動かす。
/// 1 つのプロセスで 1 回だけ呼べる（ONNX Runtime の制約）。
pub fn init_runtime(paths: &AppPaths, accel: Accel) -> Result<Runtime, String> {
    let gpu_dir = paths.runtime.join(DIRECTML_DIR);
    let gpu_lib = onnxruntime_path(&gpu_dir);
    let (lib, accel) = if accel.uses_gpu() && gpu_lib.exists() {
        preload_directml(&gpu_dir);
        (gpu_lib, accel)
    } else {
        if accel.uses_gpu() {
            println!("GPU 用の部品（{}）がありません。build.bat を実行してください。CPU で動かします", gpu_lib.display());
        }
        (onnxruntime_path(&paths.runtime), Accel::Cpu)
    };
    if !lib.exists() {
        return Err(format!("{} がありません。build.bat を実行して部品をそろえてください", lib.display()));
    }
    let env = ort::init_from(&lib)
        .map_err(|e| format!("ONNX Runtime を読み込めませんでした：{e}"))?
        .with_name("rust-ocr")
        .build()
        .map_err(|e| format!("ONNX Runtime を初期化できませんでした：{e}"))?;
    Ok(Runtime { env, accel })
}

/// Windows は System32 にも古い DirectML.dll を持つため、同梱の新しいものを先に読み込んでおく
/// （先に読み込んだ同名の DLL が使われる）。読めなくても続ける（GPU が使えなければ CPU に戻る）。
fn preload_directml(dir: &Path) {
    if !cfg!(windows) {
        return;
    }
    let dll = dir.join("DirectML.dll");
    // SAFETY: Microsoft 配布の DirectML.dll を読み込むだけで、関数は呼ばない。終了まで読み込んだままにする
    match unsafe { libloading::Library::new(&dll) } {
        Ok(lib) => std::mem::forget(lib),
        Err(e) => println!("{} を読み込めませんでした：{e}", dll.display()),
    }
}

/// OCR エンジンと向きの推定を用意する。エンジンが用意できなければ、画面に出す理由を返す。
/// 向きの推定は任意：モデルが無い・読めないときは None（理由は起動時に表示）。
pub fn build_ocr(paths: &AppPaths, accel: Accel) -> Result<OcrParts, String> {
    let rt = init_runtime(paths, accel)?;
    build_parts(paths, &rt.env, rt.accel)
}

/// 読み込み済みの ONNX Runtime で、OCR エンジンと向きの推定を用意する。
pub fn build_parts(paths: &AppPaths, env: &ort::environment::Environment, accel: Accel) -> Result<OcrParts, String> {
    let files = model_candidates(&paths.models)
        .into_iter()
        .find(|m| m.det.exists() && m.rec.exists())
        .ok_or_else(|| format!("{} に PP-OCRv6 のモデルがありません。build.bat を実行してください", paths.models.display()))?;
    let engine = PpOcrEngine::load(env, &files, accel).map_err(|e| e.to_string())?;
    let ori_path = paths.models.join(ORIENTATION_MODEL);
    let orienter: Option<Box<dyn PageOrienter>> = if ori_path.exists() {
        match DocOrientationClassifier::load(env, &ori_path, accel.others()) {
            Ok(o) => Some(Box::new(o)),
            Err(e) => {
                println!("ページの向きの推定を使えません：{e}");
                None
            }
        }
    } else {
        println!("ページの向きの推定を使えません：{} がありません（build.bat で取得できます）", ori_path.display());
        None
    };
    Ok(OcrParts { engine: Box::new(engine), orienter })
}

pub fn build_loaders(paths: &AppPaths) -> Arc<LoaderRegistry> {
    Arc::new(default_registry(&paths.runtime))
}
