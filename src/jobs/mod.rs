//! 読み取りの仕事（ジョブ）の受付・状態管理。処理そのものは worker.rs。
//!
//! 画面は数百ミリ秒ごとに状態を取りに来る（ポーリング）。状態はここ 1 か所で持つ。

mod worker;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::input::{LoadOptions, LoaderRegistry};
use crate::ocr::{OcrEngine, OcrOptions, OcrStage, TextLine};

/// 覚えておくジョブの数（古いものから消す）。
const KEEP_JOBS: usize = 30;

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct JobOptions {
    pub ocr: OcrOptions,
    pub load: LoadOptions,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    Waiting,
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    /// 前のジョブが終わるのを待っている
    Queued,
    Running,
    /// 中止を受け付け、区切りのよいところで止めようとしている
    Cancelling,
    Done,
    Cancelled,
}

/// いま行っている工程。
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Waiting,
    Loading,
    Detect,
    Classify,
    Recognize,
    Finished,
}

impl From<OcrStage> for Step {
    fn from(s: OcrStage) -> Self {
        match s {
            OcrStage::Detect => Step::Detect,
            OcrStage::Classify => Step::Classify,
            OcrStage::Recognize => Step::Recognize,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PageResult {
    pub index: usize,
    pub width: u32,
    pub height: u32,
    /// 文字の出どころ（"ocr" | "pdf-text"）
    pub source: &'static str,
    pub elapsed_ms: u64,
    pub lines: Vec<TextLine>,
    #[serde(skip)]
    pub preview_jpeg: Arc<Vec<u8>>,
}

#[derive(Debug, Serialize)]
pub struct FileEntry {
    pub name: String,
    pub size: usize,
    pub status: FileStatus,
    pub format: Option<String>,
    pub error: Option<String>,
    pub page_total: Option<usize>,
    pub pages: Vec<PageResult>,
    #[serde(skip)]
    pub bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub file_index: usize,
    pub page_index: usize,
    pub step: Step,
    /// 工程内の進み（認識した行数など）
    pub done: usize,
    pub total: usize,
    /// 最後に状態が変わった時刻（停止の可能性を画面で判断するため）
    pub updated_at: u64,
}

#[derive(Debug, Serialize)]
pub struct Job {
    pub id: u64,
    pub state: JobState,
    pub created_at: u64,
    pub started_at: Option<u64>,
    pub finished_at: Option<u64>,
    pub engine: String,
    pub options: JobOptions,
    pub files: Vec<FileEntry>,
    pub progress: Progress,
    /// 状態が変わるたびに増える番号（画面が差分の有無を判断する）
    pub revision: u64,
    #[serde(skip)]
    pub cancel: Arc<AtomicBool>,
}

impl Job {
    fn touch(&mut self) {
        self.revision += 1;
        self.progress.updated_at = now_ms();
    }
}

/// 受け付けたファイル 1 件。
pub struct IncomingFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Default)]
struct Store {
    jobs: VecDeque<Job>,
    next_id: u64,
}

/// エンジンの状態（使えない場合は理由）。
#[derive(Debug, Clone, Serialize)]
pub struct EngineStatus {
    pub ready: bool,
    pub name: String,
    pub reason: Option<String>,
}

#[derive(Clone)]
pub struct JobManager {
    store: Arc<Mutex<Store>>,
    tx: mpsc::Sender<u64>,
    engine_status: EngineStatus,
}

impl JobManager {
    /// 処理用のスレッドを 1 本起こす。ジョブは届いた順に 1 つずつ処理する。
    pub fn start(engine: Result<Box<dyn OcrEngine>, String>, loaders: Arc<LoaderRegistry>) -> Self {
        let engine_status = match &engine {
            Ok(e) => EngineStatus { ready: true, name: e.name(), reason: None },
            Err(r) => EngineStatus { ready: false, name: "未準備".into(), reason: Some(r.clone()) },
        };
        let store = Arc::new(Mutex::new(Store { jobs: VecDeque::new(), next_id: 1 }));
        let (tx, rx) = mpsc::channel::<u64>();
        let worker = worker::Worker::new(store.clone(), engine.ok(), loaders);
        std::thread::Builder::new()
            .name("ocr-worker".into())
            .spawn(move || {
                for id in rx {
                    worker.run(id);
                }
            })
            .expect("ワーカーを起動できませんでした");
        Self { store, tx, engine_status }
    }

    pub fn engine_status(&self) -> &EngineStatus {
        &self.engine_status
    }

    pub fn submit(&self, files: Vec<IncomingFile>, options: JobOptions) -> u64 {
        let mut s = self.store.lock().unwrap();
        let id = s.next_id;
        s.next_id += 1;
        let job = Job {
            id,
            state: JobState::Queued,
            created_at: now_ms(),
            started_at: None,
            finished_at: None,
            engine: self.engine_status.name.clone(),
            options,
            files: files
                .into_iter()
                .map(|f| FileEntry {
                    size: f.bytes.len(),
                    name: f.name,
                    status: FileStatus::Waiting,
                    format: None,
                    error: None,
                    page_total: None,
                    pages: Vec::new(),
                    bytes: Some(f.bytes),
                })
                .collect(),
            progress: Progress { file_index: 0, page_index: 0, step: Step::Waiting, done: 0, total: 0, updated_at: now_ms() },
            revision: 1,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        s.jobs.push_back(job);
        while s.jobs.len() > KEEP_JOBS {
            // 実行中のものは消さない
            match s.jobs.iter().position(|j| matches!(j.state, JobState::Done | JobState::Cancelled)) {
                Some(i) => {
                    s.jobs.remove(i);
                }
                None => break,
            }
        }
        drop(s);
        let _ = self.tx.send(id);
        id
    }

    /// ジョブの状態を JSON にして返す（ロックを短く保つため、ここで直列化する）。
    pub fn snapshot(&self, id: u64) -> Option<serde_json::Value> {
        let s = self.store.lock().unwrap();
        let job = s.jobs.iter().find(|j| j.id == id)?;
        let mut v = serde_json::to_value(job).ok()?;
        if let Some(obj) = v.as_object_mut() {
            let ahead = s.jobs.iter().filter(|j| j.id < id && matches!(j.state, JobState::Queued | JobState::Running)).count();
            obj.insert("queue_ahead".into(), ahead.into());
            obj.insert("server_time".into(), now_ms().into());
        }
        Some(v)
    }

    pub fn cancel(&self, id: u64) -> bool {
        let mut s = self.store.lock().unwrap();
        let Some(job) = s.jobs.iter_mut().find(|j| j.id == id) else { return false };
        job.cancel.store(true, Ordering::SeqCst);
        if matches!(job.state, JobState::Queued | JobState::Running) {
            job.state = JobState::Cancelling;
            job.touch();
        }
        true
    }

    pub fn preview(&self, id: u64, file: usize, page: usize) -> Option<Arc<Vec<u8>>> {
        let s = self.store.lock().unwrap();
        let job = s.jobs.iter().find(|j| j.id == id)?;
        let p = job.files.get(file)?.pages.iter().find(|p| p.index == page)?;
        Some(p.preview_jpeg.clone())
    }
}
