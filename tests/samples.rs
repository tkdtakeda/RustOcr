//! 読み取りの通し試験：samples/ の 11 種を、画面と同じ受付（JobManager）で実際に読む。
//!
//! 確かめること：全件が読めること、縦書き・逆さま・横向き・傾きの補正、PDF の文字データ、
//! 複数ページ。モデルや ONNX Runtime が無い環境（models/・runtime/ を置いていない）では飛ばす。
//!
//! 実行：`cargo test --release --test samples -- --nocapture`

use std::path::Path;
use std::time::{Duration, Instant};

use rust_ocr::app::{AppPaths, build_loaders, build_ocr};
use rust_ocr::jobs::{FileStatus, IncomingFile, JobManager, JobOptions, JobState, PageResult};
use rust_ocr::ocr::device::Accel;

const SAMPLES: [&str; 11] = [
    "invoice.png",
    "table.png",
    "vertical.png",
    "handwriting.png",
    "photo.jpg",
    "upside-down.png",
    "skewed.png",
    "sideways.png",
    "fax-2pages.tif",
    "scan-2pages.pdf",
    "text-layer.pdf",
];
const TIMEOUT: Duration = Duration::from_secs(600);

/// 1 ファイルの結果（試験で見る分だけ写す）。
struct Read {
    name: String,
    status: FileStatus,
    error: Option<String>,
    pages: Vec<Page>,
}

struct Page {
    source: &'static str,
    rotation: u16,
    rotation_origin: &'static str,
    skew: Option<f32>,
    deskew_state: &'static str,
    lines: Vec<String>,
}

impl From<&PageResult> for Page {
    fn from(p: &PageResult) -> Self {
        Self {
            source: p.source,
            rotation: p.rotation,
            rotation_origin: p.rotation_origin,
            skew: p.skew,
            deskew_state: p.deskew_state,
            lines: p.lines.iter().map(|l| l.text.clone()).collect(),
        }
    }
}

#[test]
fn all_samples_read_as_expected() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let paths = AppPaths::discover();
    let ocr = match build_ocr(&paths, Accel::Cpu) {
        Ok(parts) => parts,
        Err(reason) => {
            eprintln!("読み取りの通し試験を飛ばします（モデルか ONNX Runtime がありません）：{reason}");
            return;
        }
    };
    let jobs = JobManager::start(Ok(ocr), build_loaders(&paths));

    let files = SAMPLES
        .iter()
        .map(|name| IncomingFile {
            name: name.to_string(),
            bytes: std::fs::read(root.join("samples").join(name)).expect("samples/ のファイルを読めません"),
        })
        .collect();
    let id = jobs.submit(files, JobOptions::default());
    let reads = wait(&jobs, id);
    let by = |name: &str| reads.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("{name} の結果がありません"));
    let first = |name: &str| &by(name).pages[0];

    for r in &reads {
        assert_eq!(r.status, FileStatus::Done, "{} が読めませんでした：{:?}", r.name, r.error);
        assert!(r.pages.iter().all(|p| !p.lines.is_empty()), "{} に文字の無いページがあります", r.name);
    }

    let vertical = first("vertical.png");
    assert!(vertical.lines[0].starts_with("吾輩"), "縦書きは右の列から読む：{}", vertical.lines[0]);
    assert_eq!(vertical.rotation, 0, "縦書きのページを横向きと取り違えて回さない");

    let upside = first("upside-down.png");
    assert!(upside.lines[0].contains("お知らせ"), "逆さまのスキャンも上から読む：{}", upside.lines[0]);

    let side = first("sideways.png");
    assert_eq!((side.rotation, side.rotation_origin), (270, "auto"), "横向きのスキャンは自動で回す");
    assert!(side.lines[0].contains("見積書"), "回した後に上から読む：{}", side.lines[0]);

    let skewed = first("skewed.png");
    assert_eq!(skewed.deskew_state, "corrected");
    let skew = skewed.skew.expect("傾きの角度がありません").abs();
    assert!((skew - 5.0).abs() < 0.5, "5° の傾きを推定する：{skew}");
    assert_eq!(skewed.lines[..6].join("/"), "御見積書/No./項目/数量/単位/金額", "傾きを直すと表の行の順が崩れない");

    let invoice = first("invoice.png");
    assert!(invoice.skew.is_none() && matches!(invoice.deskew_state, "level" | "off"), "まっすぐなページは直さない");
    assert!(invoice.lines.iter().any(|t| t.contains("請求書")), "請求書の見出しを読む");

    let text_layer = first("text-layer.pdf");
    assert_eq!(text_layer.source, "pdf-text", "文字データ入りの PDF は OCR せずに文字を取り出す");
    assert_eq!(first("scan-2pages.pdf").source, "ocr", "文字データの無い PDF は OCR する");

    for name in ["fax-2pages.tif", "scan-2pages.pdf"] {
        assert_eq!(by(name).pages.len(), 2, "{name} は 2 ページ");
    }
}

/// ジョブが終わるまで待ち、結果を写して返す。
fn wait(jobs: &JobManager, id: u64) -> Vec<Read> {
    let started = Instant::now();
    loop {
        let finished = jobs.inspect(id, |job| matches!(job.state, JobState::Done | JobState::Cancelled)).expect("ジョブが見つかりません");
        if finished {
            break;
        }
        assert!(started.elapsed() < TIMEOUT, "読み取りが {} 秒で終わりませんでした", TIMEOUT.as_secs());
        std::thread::sleep(Duration::from_millis(200));
    }
    jobs.inspect(id, |job| {
        job.files
            .iter()
            .map(|f| Read {
                name: f.name.clone(),
                status: f.status,
                error: f.error.clone(),
                pages: f.pages.iter().map(Page::from).collect(),
            })
            .collect()
    })
    .expect("ジョブが見つかりません")
}
