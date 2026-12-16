//! GPU で速くなるかを、利用者の PC で確かめる（gpu-check.bat から呼ぶ）。
//!
//! `rust-ocr.exe --gpu-check 保存先 画像…`：画像ごとに（PDF などは 1 ページ目）次の 4 通りで読み、
//! 所要時間と、標準の CPU との文字の違い（編集距離。空白は除く）を並べ、読み取った文字も保存する。
//!   1. CPU（標準の部品 = runtime の ONNX Runtime）… 自分を `--bench-cpu` で起動し直して測る
//!      （ONNX Runtime は 1 プロセスに 1 つしか読み込めないため）
//!   2. CPU（GPU 版の部品 = runtime\directml。CPU でも動く）
//!   3. GPU（検出だけ）
//!   4. GPU（すべて）
//!
//! 各方式とも 1 回目は準備（GPU は初回に重い）として測らず、2 回目と 3 回目の速い方を使う。
//! ページの向き・傾きの処理は含めない（OCR 本体の比較）。

use std::path::Path;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::app::{AppPaths, build_loaders, build_parts, init_runtime};
use crate::input::LoadOptions;
use crate::ocr::device::Accel;
use crate::ocr::{OcrEngine, OcrOptions, OcrStage, ProgressSink};

const GPU_MODES: [(Accel, &str); 3] = [
    (Accel::Cpu, "CPU（GPU 版の部品）"),
    (Accel::GpuDetect, "GPU（検出だけ）"),
    (Accel::Gpu, "GPU（すべて）"),
];
const TIMED_RUNS: usize = 2;

/// 1 つの方式で 1 枚を読んだ結果（`--bench-cpu` の出力にも使う）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Measured {
    pub detect_ms: u64,
    pub read_ms: u64,
    pub text: String,
    pub engine: String,
}

impl Measured {
    fn total_ms(&self) -> u64 {
        self.detect_ms + self.read_ms
    }
}

struct Quiet;

impl ProgressSink for Quiet {
    fn report(&self, _: OcrStage, _: usize, _: usize) {}
    fn is_cancelled(&self) -> bool {
        false
    }
}

/// `--bench-cpu 画像`：標準の部品で CPU だけで読み、結果を JSON 1 行で出す（gpu-check の子プロセス用）。
pub fn bench_cpu(paths: &AppPaths, image_path: &Path) -> Result<String, String> {
    let image = load_first_page(paths, image_path)?;
    let rt = init_runtime(paths, Accel::Cpu)?;
    let mut parts = build_parts(paths, &rt.env, Accel::Cpu)?;
    let m = measure(parts.engine.as_mut(), &image, &OcrOptions::default())?;
    serde_json::to_string(&m).map_err(|e| e.to_string())
}

/// 比べた結果を文章で返す（画面に出し、ファイルにも保存する）。
pub fn run(paths: &AppPaths, images: &[&Path]) -> Result<String, String> {
    let pages: Vec<(&Path, image::RgbImage)> =
        images.iter().map(|p| load_first_page(paths, p).map(|img| (*p, img))).collect::<Result<_, _>>()?;

    // 1. 標準の部品の CPU（別プロセス）
    let mut standard = Vec::new();
    for (path, _) in &pages {
        println!("CPU（標準の部品）で読んでいます…：{}", file_name(path));
        standard.push(bench_in_child(path)?);
    }

    // 2〜4. GPU 版の部品（CPU でも動く）で 3 通り
    let rt = init_runtime(paths, Accel::Gpu)?;
    if !rt.accel.uses_gpu() {
        return Err("GPU 用の部品がありません。build.bat を実行してから、もう一度お試しください".into());
    }
    let options = OcrOptions::default();
    let mut by_mode: Vec<Vec<Measured>> = Vec::new();
    for (accel, label) in GPU_MODES {
        let mut parts = build_parts(paths, &rt.env, accel)?;
        let mut rows = Vec::new();
        for (path, image) in &pages {
            println!("{label} で読んでいます…：{}", file_name(path));
            rows.push(measure(parts.engine.as_mut(), image, &options)?);
        }
        by_mode.push(rows);
    }

    let mut out = String::new();
    let mut texts = String::new();
    for (i, (path, image)) in pages.iter().enumerate() {
        let mut rows: Vec<(&str, &Measured)> = vec![("CPU（標準の部品）", &standard[i])];
        for (m, (_, label)) in GPU_MODES.iter().enumerate() {
            rows.push((label, &by_mode[m][i]));
        }
        out += &summary(path, image, &rows);
        for (label, m) in &rows {
            texts += &format!("\n===== {}：{} =====\n{}\n", file_name(path), label, m.text);
        }
    }
    out += "\n――― 以下、方式ごとに読み取った文字（見比べ用）―――\n";
    out += &texts;
    Ok(out)
}

/// 自分自身を `--bench-cpu` で起動して、標準の部品の CPU の結果を受け取る。
fn bench_in_child(image_path: &Path) -> Result<Measured, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let output = std::process::Command::new(exe)
        .arg("--bench-cpu")
        .arg(image_path)
        .output()
        .map_err(|e| format!("CPU（標準の部品）の計測を起動できません：{e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout.lines().rev().find(|l| l.starts_with('{')).ok_or_else(|| {
        format!("CPU（標準の部品）の計測に失敗しました：{}", String::from_utf8_lossy(&output.stderr).trim())
    })?;
    serde_json::from_str(line).map_err(|e| e.to_string())
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn load_first_page(paths: &AppPaths, image_path: &Path) -> Result<image::RgbImage, String> {
    let bytes = std::fs::read(image_path).map_err(|e| format!("{} を開けません：{e}", image_path.display()))?;
    let name = file_name(image_path);
    let head: Vec<u8> = bytes.iter().take(16).copied().collect();
    let loaders = build_loaders(paths);
    let loader = loaders.find(&name, &head).ok_or_else(|| format!("{name} の形式には対応していません"))?;
    let options = LoadOptions { pdf_use_text_layer: false, ..LoadOptions::default() };
    let mut doc = loader.open(bytes, &options).map_err(|e| e.to_string())?;
    doc.page(0).map(|p| p.image).map_err(|e| e.to_string())
}

fn measure(engine: &mut dyn OcrEngine, image: &image::RgbImage, options: &OcrOptions) -> Result<Measured, String> {
    let mut best: Option<Measured> = None;
    for run in 0..=TIMED_RUNS {
        let t0 = Instant::now();
        let regions = engine.find_text_regions(image, options).map_err(|e| e.to_string())?.unwrap_or_default();
        let t1 = Instant::now();
        let lines = engine.recognize_regions(image, regions, options, &Quiet).map_err(|e| e.to_string())?;
        let t2 = Instant::now();
        if run == 0 {
            continue; // 準備（初回）は測らない
        }
        let m = Measured {
            detect_ms: ms(t1 - t0),
            read_ms: ms(t2 - t1),
            text: lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n"),
            engine: engine.name(),
        };
        if best.as_ref().is_none_or(|b| m.total_ms() < b.total_ms()) {
            best = Some(m);
        }
    }
    best.ok_or_else(|| "測れませんでした".into())
}

fn ms(d: Duration) -> u64 {
    d.as_millis() as u64
}

fn secs(ms: u64) -> String {
    format!("{:.1} 秒", ms as f32 / 1000.0)
}

fn summary(path: &Path, image: &image::RgbImage, rows: &[(&str, &Measured)]) -> String {
    let base = rows[0].1;
    let mut out = format!("GPU の確認：{}（{}×{}）\n", file_name(path), image.width(), image.height());
    for (label, m) in rows {
        let ratio = m.total_ms() as f32 / base.total_ms().max(1) as f32;
        let (diff, chars) = char_diff(&base.text, &m.text);
        let same = if diff == 0 {
            "標準の CPU と同じ".to_string()
        } else {
            format!("標準の CPU と {diff} 文字違う（{:.2}%）", diff as f32 * 100.0 / chars.max(1) as f32)
        };
        out += &format!(
            "■ {label}\n   合計 {}（標準の CPU の {ratio:.2} 倍）＝ 検出 {} ＋ 認識 {}\n   文字：{same}\n   使った装置：{}\n",
            secs(m.total_ms()),
            secs(m.detect_ms),
            secs(m.read_ms),
            m.engine
        );
    }
    let gpu_used = rows.iter().any(|(_, m)| m.engine.contains("GPU"));
    if !gpu_used {
        out += "GPU を使えませんでした（上に出た理由をご確認ください）。\n";
    }
    out + "\n"
}

/// 標準の文字（空白を除く）に対する編集距離と、標準の文字数。
fn char_diff(base: &str, other: &str) -> (usize, usize) {
    let a: Vec<char> = base.chars().filter(|c| !c.is_whitespace()).collect();
    let b: Vec<char> = other.chars().filter(|c| !c.is_whitespace()).collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = Vec::with_capacity(b.len() + 1);
        cur.push(i + 1);
        for (j, cb) in b.iter().enumerate() {
            cur.push((prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + usize::from(ca != cb)));
        }
        prev = cur;
    }
    (prev[b.len()], a.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn character_difference() {
        assert_eq!(char_diff("請求書\n合計", "請求書 合計"), (0, 5));
        assert_eq!(char_diff("請求書", "講求書"), (1, 3));
        // 1 行増えても、ずれた行をすべて違うとは数えない
        assert_eq!(char_diff("A\nB\nC", "X\nA\nB\nC"), (1, 3));
    }
}
