//! GPU で速くなるかを、利用者の PC で確かめる（`rust-ocr.exe --gpu-check 画像`、gpu-check.bat から呼ぶ）。
//!
//! 同じ画像（1 ページ目）を「CPU」「GPU（検出だけ）」「GPU（すべて）」で読み、所要時間と、
//! 読み取った文字が CPU と同じかを並べる。各方式とも 1 回目は準備（GPU は初回に重い）として測らず、
//! 2 回目と 3 回目の速い方を使う。ページの向き・傾きの処理は含めない（OCR 本体の比較）。

use std::path::Path;
use std::time::{Duration, Instant};

use crate::app::{AppPaths, build_loaders, build_parts, init_runtime};
use crate::input::LoadOptions;
use crate::ocr::device::Accel;
use crate::ocr::{OcrEngine, OcrOptions, OcrStage, ProgressSink};

const MODES: [Accel; 3] = [Accel::Cpu, Accel::GpuDetect, Accel::Gpu];
const TIMED_RUNS: usize = 2;

/// 1 つの方式の結果。
struct Row {
    accel: Accel,
    engine: String,
    detect: Duration,
    read: Duration,
    text: String,
}

impl Row {
    fn total(&self) -> Duration {
        self.detect + self.read
    }
}

struct Quiet;

impl ProgressSink for Quiet {
    fn report(&self, _: OcrStage, _: usize, _: usize) {}
    fn is_cancelled(&self) -> bool {
        false
    }
}

/// 比べた結果を文章で返す（画面に出し、ファイルにも保存する）。
pub fn run(paths: &AppPaths, image_path: &Path) -> Result<String, String> {
    let image = load_first_page(paths, image_path)?;
    // GPU 版の ONNX Runtime は CPU でも動くので、1 回の読み込みで 3 方式を比べられる
    let rt = init_runtime(paths, Accel::Gpu)?;
    if !rt.accel.uses_gpu() {
        return Err("GPU 用の部品がありません。build.bat を実行してから、もう一度お試しください".into());
    }
    let options = OcrOptions::default();
    let mut rows = Vec::new();
    for accel in MODES {
        println!("{} で読んでいます…", accel.label());
        let mut parts = build_parts(paths, &rt.env, accel)?;
        rows.push(measure(parts.engine.as_mut(), accel, &image, &options)?);
    }
    Ok(summary(image_path, &image, &rows))
}

fn load_first_page(paths: &AppPaths, image_path: &Path) -> Result<image::RgbImage, String> {
    let bytes = std::fs::read(image_path).map_err(|e| format!("{} を開けません：{e}", image_path.display()))?;
    let name = image_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let head: Vec<u8> = bytes.iter().take(16).copied().collect();
    let loaders = build_loaders(paths);
    let loader = loaders.find(&name, &head).ok_or_else(|| format!("{name} の形式には対応していません"))?;
    let options = LoadOptions { pdf_use_text_layer: false, ..LoadOptions::default() };
    let mut doc = loader.open(bytes, &options).map_err(|e| e.to_string())?;
    doc.page(0).map(|p| p.image).map_err(|e| e.to_string())
}

fn measure(
    engine: &mut dyn OcrEngine,
    accel: Accel,
    image: &image::RgbImage,
    options: &OcrOptions,
) -> Result<Row, String> {
    let mut best: Option<Row> = None;
    for run in 0..=TIMED_RUNS {
        let t0 = Instant::now();
        let regions = engine.find_text_regions(image, options).map_err(|e| e.to_string())?.unwrap_or_default();
        let t1 = Instant::now();
        let lines = engine.recognize_regions(image, regions, options, &Quiet).map_err(|e| e.to_string())?;
        let t2 = Instant::now();
        if run == 0 {
            continue; // 準備（初回）は測らない
        }
        let row = Row {
            accel,
            engine: engine.name(),
            detect: t1 - t0,
            read: t2 - t1,
            text: lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n"),
        };
        if best.as_ref().is_none_or(|b| row.total() < b.total()) {
            best = Some(row);
        }
    }
    best.ok_or_else(|| "測れませんでした".into())
}

fn secs(d: Duration) -> String {
    format!("{:.1} 秒", d.as_secs_f32())
}

fn summary(image_path: &Path, image: &image::RgbImage, rows: &[Row]) -> String {
    let base = &rows[0];
    let mut out = format!(
        "GPU の確認：{}（{}×{}）\n\n",
        image_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        image.width(),
        image.height()
    );
    for r in rows {
        let ratio = r.total().as_secs_f32() / base.total().as_secs_f32().max(1e-6);
        let same = if r.text == base.text {
            "CPU と同じ".to_string()
        } else {
            format!("CPU と {} 行違う", diff_lines(&base.text, &r.text))
        };
        out += &format!(
            "■ {}\n   合計 {}（CPU の {:.2} 倍）＝ 検出 {} ＋ 認識 {}\n   文字：{}\n   使った装置：{}\n",
            r.accel.label(),
            secs(r.total()),
            ratio,
            secs(r.detect),
            secs(r.read),
            same,
            r.engine
        );
    }
    if rows.iter().skip(1).all(|r| !r.engine.contains("GPU")) {
        out += "\nGPU を使えませんでした（上に出た理由をご確認ください）。CPU のままお使いください。\n";
    } else {
        let fastest = rows.iter().min_by_key(|r| r.total()).unwrap_or(base);
        out += &format!("\nいちばん速かったのは「{}」です。\n", fastest.accel.label());
    }
    out
}

/// 行単位で、違う行の数。
fn diff_lines(a: &str, b: &str) -> usize {
    let (la, lb): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    let changed = la.iter().zip(&lb).filter(|(x, y)| x != y).count();
    changed + la.len().abs_diff(lb.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_different_lines() {
        assert_eq!(diff_lines("a\nb\nc", "a\nb\nc"), 0);
        assert_eq!(diff_lines("a\nb\nc", "a\nx\nc"), 1);
        assert_eq!(diff_lines("a\nb", "a\nb\nc"), 1);
    }
}
