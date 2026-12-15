//! 推論をどの装置で動かすか（CPU / GPU）と、ONNX Runtime のセッションの作り方。
//!
//! GPU は Windows の DirectML（DirectX 12 対応の GPU。Intel Iris Xe などの内蔵 GPU も含む）で使う。
//! GPU で動かせないモデル・環境では、自動で CPU に戻す（戻したことは `Placed::device` でわかる）。

use std::path::Path;

use ort::environment::Environment;
use ort::ep;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;

use super::OcrError;

/// 1 つのモデルを動かす装置。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Cpu,
    Gpu,
}

impl Device {
    pub fn label(self) -> &'static str {
        match self {
            Device::Cpu => "CPU",
            Device::Gpu => "GPU",
        }
    }
}

/// どのモデルを GPU で動かすかの方針。起動時に環境変数 `RUST_OCR_DEVICE` で選ぶ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accel {
    /// すべて CPU（既定）。
    Cpu,
    /// 文字の場所を探す処理（検出）だけ GPU。画像の大きさがページごとに 1 回しか変わらず、GPU に向く。
    GpuDetect,
    /// すべて GPU。
    Gpu,
}

impl Accel {
    /// `cpu` / `gpu-det` / `gpu`。それ以外・未指定は CPU。
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "gpu" | "gpu-all" => Accel::Gpu,
            "gpu-det" | "gpu-detect" => Accel::GpuDetect,
            _ => Accel::Cpu,
        }
    }

    pub fn from_env() -> Self {
        std::env::var("RUST_OCR_DEVICE").map(|v| Self::parse(&v)).unwrap_or(Accel::Cpu)
    }

    pub fn uses_gpu(self) -> bool {
        self != Accel::Cpu
    }

    pub fn label(self) -> &'static str {
        match self {
            Accel::Cpu => "CPU",
            Accel::GpuDetect => "GPU（検出だけ）",
            Accel::Gpu => "GPU（すべて）",
        }
    }

    /// 検出モデルの装置。
    pub fn detect(self) -> Device {
        if self.uses_gpu() { Device::Gpu } else { Device::Cpu }
    }

    /// 検出以外（行の向き・認識・ページの向き）の装置。
    pub fn others(self) -> Device {
        if self == Accel::Gpu { Device::Gpu } else { Device::Cpu }
    }
}

/// 作ったセッションと、実際に使っている装置。
pub struct Placed {
    pub session: Session,
    pub device: Device,
}

/// モデルを読み込んでセッションを作る。GPU を頼まれて使えなければ CPU で作り直す。
pub(crate) fn load_session(env: &Environment, path: &Path, want: Device) -> Result<Placed, OcrError> {
    if !path.exists() {
        return Err(OcrError::Model(format!("{} がありません", path.display())));
    }
    if want == Device::Gpu {
        match build(env, path, Device::Gpu) {
            Ok(session) => return Ok(Placed { session, device: Device::Gpu }),
            Err(e) => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                println!("GPU を使えないため CPU で動かします（{name}）：{e}");
            }
        }
    }
    build(env, path, Device::Cpu)
        .map(|session| Placed { session, device: Device::Cpu })
        .map_err(|e| OcrError::Model(format!("{}：{e}", path.display())))
}

fn build(env: &Environment, path: &Path, device: Device) -> Result<Session, String> {
    // スレッド数は ONNX Runtime の既定（物理コア数）に任せる。論理コア数（ハイパースレッディング込み）で
    // 回すと、同じ計算資源を取り合って遅くなることがある（高性能コアと省電力コアが混在する CPU で 1 分 → 10 秒）
    let builder = Session::builder(env)
        .map_err(|e| e.to_string())?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| e.to_string())?;
    let mut builder = match device {
        Device::Cpu => builder,
        // DirectML はメモリの再利用計画と並列実行に対応しないため、どちらも切る（ONNX Runtime の指定どおり）
        Device::Gpu => builder
            .with_memory_pattern(false)
            .map_err(|e| e.to_string())?
            .with_parallel_execution(false)
            .map_err(|e| e.to_string())?
            .with_execution_providers([ep::DirectML::default().build().error_on_failure()])
            .map_err(|e| e.to_string())?,
    };
    builder.commit_from_file(path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_accel() {
        assert_eq!(Accel::parse("gpu"), Accel::Gpu);
        assert_eq!(Accel::parse(" GPU-DET "), Accel::GpuDetect);
        assert_eq!(Accel::parse(""), Accel::Cpu);
        assert_eq!(Accel::parse("npu"), Accel::Cpu);
    }

    #[test]
    fn placement() {
        assert_eq!((Accel::Cpu.detect(), Accel::Cpu.others()), (Device::Cpu, Device::Cpu));
        assert_eq!((Accel::GpuDetect.detect(), Accel::GpuDetect.others()), (Device::Gpu, Device::Cpu));
        assert_eq!((Accel::Gpu.detect(), Accel::Gpu.others()), (Device::Gpu, Device::Gpu));
    }
}
