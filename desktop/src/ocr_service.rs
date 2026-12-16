//! 読み取りの受け付け（`rust_ocr::jobs::JobManager`）を、画面から使いやすい形で包む。
//!
//! ブラウザ版の HTTP を通さず、同じ処理（向き・傾きの補正を含む）を直接呼ぶ。
//! 画面は `poll` で状態を写し取り、ロックを長く持たない。

use std::sync::Arc;

use rust_ocr::app::{AppPaths, build_loaders, build_ocr};
use rust_ocr::jobs::{FileStatus, IncomingFile, Job, JobManager, JobOptions, JobState, Step};
use rust_ocr::ocr::device::Accel;

/// エンジンの状態。
#[derive(Debug, Clone)]
pub struct EngineInfo {
    pub ready: bool,
    pub name: String,
    pub reason: Option<String>,
}

/// 文字の出どころ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// 画像から OCR で読んだ
    Ocr,
    /// PDF に入っていた文字（OCR していない）
    PdfText,
}

impl Source {
    fn parse(s: &str) -> Self {
        if s == "pdf-text" { Source::PdfText } else { Source::Ocr }
    }

    pub fn label(self) -> &'static str {
        match self {
            Source::Ocr => "OCR",
            Source::PdfText => "PDF の文字",
        }
    }

    /// 出力（JSON・CSV）での名前。ブラウザ版と同じ。
    pub fn code(self) -> &'static str {
        match self {
            Source::Ocr => "ocr",
            Source::PdfText => "pdf-text",
        }
    }
}

/// 読み取った 1 行。`text` は画面に出す文字（表記の補正の後、または利用者が直した文字）、`orig` は元の読み取り。
#[derive(Debug, Clone)]
pub struct LineView {
    pub text: String,
    pub orig: String,
    pub score: f32,
    /// 画像（回した後）の上の外接矩形 [左, 上, 右, 下]。
    pub rect: [f32; 4],
    /// 4 隅（JSON 出力用）。
    pub quad: [[f32; 2]; 4],
    pub vertical: bool,
    pub source: Source,
    /// 読む順に並べたときの行（段）番号。同じ番号は同じ行。
    pub row: u32,
    /// 利用者が直した
    pub edited: bool,
    /// 利用者が確かめた（要確認を外した）
    pub reviewed: bool,
}

impl LineView {
    /// 「要確認」か（OCR で、確からしさが基準未満で、まだ直しても確かめてもいない）。
    pub fn needs_review(&self, threshold_percent: u8) -> bool {
        self.source == Source::Ocr && !self.edited && !self.reviewed && self.score * 100.0 < f32::from(threshold_percent)
    }

    /// 確からしさが基準未満か（確かめた後も「確認済み」の札を出すため）。
    pub fn is_low(&self, threshold_percent: u8) -> bool {
        self.source == Source::Ocr && self.score * 100.0 < f32::from(threshold_percent)
    }
}

/// 読み取った 1 ページ。
#[derive(Debug, Clone)]
pub struct PageView {
    pub index: usize,
    /// 元の画像（回した後）の大きさ。文字の枠の座標はこの大きさが基準。
    pub width: u32,
    pub height: u32,
    pub source: Source,
    pub lines: Vec<LineView>,
    /// 確認用の画像（JPEG。長辺 2400 まで縮小）。
    pub preview: Arc<Vec<u8>>,
    pub rotation: u16,
    pub rotation_origin: &'static str,
    pub skew: Option<f32>,
    pub deskew_state: &'static str,
}

/// 1 ファイルの状態。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    Waiting,
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct FileView {
    pub state: FileState,
    pub error: Option<String>,
    pub page_total: Option<usize>,
    pub pages: Vec<PageView>,
}

/// ジョブ全体の写し。
#[derive(Debug, Clone)]
pub struct JobView {
    pub revision: u64,
    pub finished: bool,
    pub file_index: usize,
    pub page_index: usize,
    pub step: &'static str,
    pub done: usize,
    pub total: usize,
    pub files: Vec<FileView>,
}

#[derive(Clone)]
pub struct OcrService {
    jobs: JobManager,
}

impl OcrService {
    /// モデルを読み込んで処理用のスレッドを起こす（数秒かかるので、画面とは別のスレッドで呼ぶ）。
    pub fn start(accel: Accel) -> Self {
        let paths = AppPaths::discover();
        let loaders = build_loaders(&paths);
        Self { jobs: JobManager::start(build_ocr(&paths, accel), loaders) }
    }

    pub fn engine(&self) -> EngineInfo {
        let s = self.jobs.engine_status();
        EngineInfo { ready: s.ready, name: s.name.clone(), reason: s.reason.clone() }
    }

    /// ファイル（名前と中身）をまとめて 1 つのジョブとして受け付ける。
    pub fn submit(&self, files: Vec<(String, Vec<u8>)>, options: JobOptions) -> u64 {
        let files = files.into_iter().map(|(name, bytes)| IncomingFile { name, bytes }).collect();
        self.jobs.submit(files, options)
    }

    pub fn cancel(&self, id: u64) {
        self.jobs.cancel(id);
    }

    /// 状態が `known_revision` から変わっていれば写しを返す。
    pub fn poll(&self, id: u64, known_revision: u64) -> Option<JobView> {
        self.jobs.inspect(id, |job| (job.revision != known_revision).then(|| view(job))).flatten()
    }
}

fn view(job: &Job) -> JobView {
    JobView {
        revision: job.revision,
        finished: matches!(job.state, JobState::Done | JobState::Cancelled),
        file_index: job.progress.file_index,
        page_index: job.progress.page_index,
        step: step_label(job.progress.step),
        done: job.progress.done,
        total: job.progress.total,
        files: job
            .files
            .iter()
            .map(|f| FileView {
                state: match f.status {
                    FileStatus::Waiting => FileState::Waiting,
                    FileStatus::Running => FileState::Running,
                    FileStatus::Done => FileState::Done,
                    FileStatus::Failed => FileState::Failed,
                    FileStatus::Cancelled => FileState::Cancelled,
                },
                error: f.error.clone(),
                page_total: f.page_total,
                pages: f
                    .pages
                    .iter()
                    .map(|p| PageView {
                        index: p.index,
                        width: p.width,
                        height: p.height,
                        source: Source::parse(p.source),
                        lines: p
                            .lines
                            .iter()
                            .map(|l| LineView {
                                text: l.text.clone(),
                                orig: l.text.clone(),
                                score: l.score,
                                rect: bounding_rect(&l.quad),
                                quad: l.quad,
                                vertical: l.vertical,
                                source: Source::parse(l.source),
                                row: l.row,
                                edited: false,
                                reviewed: false,
                            })
                            .collect(),
                        preview: p.preview_jpeg.clone(),
                        rotation: p.rotation,
                        rotation_origin: p.rotation_origin,
                        skew: p.skew,
                        deskew_state: p.deskew_state,
                    })
                    .collect(),
            })
            .collect(),
    }
}

fn step_label(step: Step) -> &'static str {
    match step {
        Step::Waiting => "開始待ち",
        Step::Loading => "読み込み中",
        Step::Orient => "ページの傾き・向きを確認中",
        Step::Detect => "文字の場所を検出中",
        Step::Classify => "行の向きを判定中",
        Step::Recognize => "文字を認識中",
        Step::Finished => "完了",
    }
}

/// 4 点の外接矩形。
fn bounding_rect(quad: &rust_ocr::ocr::Quad) -> [f32; 4] {
    let xs = quad.iter().map(|p| p[0]);
    let ys = quad.iter().map(|p| p[1]);
    [
        xs.clone().fold(f32::MAX, f32::min),
        ys.clone().fold(f32::MAX, f32::min),
        xs.fold(f32::MIN, f32::max),
        ys.fold(f32::MIN, f32::max),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounding_rect_of_tilted_quad() {
        let q = [[10.0, 5.0], [50.0, 8.0], [49.0, 20.0], [9.0, 17.0]];
        assert_eq!(bounding_rect(&q), [9.0, 5.0, 50.0, 20.0]);
    }
}
