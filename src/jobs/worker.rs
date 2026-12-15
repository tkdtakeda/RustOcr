//! ジョブを 1 つずつ処理する。ファイル → ページ → OCR の順。

use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use image::{RgbImage, imageops::FilterType};

use super::{FileStatus, Job, JobOptions, JobState, OcrParts, PageResult, Step, Store, now_ms};
use crate::input::LoaderRegistry;
use crate::ocr::orientation::{PageOrienter, rotate_cw};
use crate::ocr::{OcrEngine, OcrError, OcrStage, ProgressSink};

/// 画面に送る確認用画像の長辺の上限（ピクセル）。
const PREVIEW_MAX_SIDE: u32 = 2400;

pub struct Worker {
    store: Arc<Mutex<Store>>,
    engine: Mutex<Option<Box<dyn OcrEngine>>>,
    orienter: Mutex<Option<Box<dyn PageOrienter>>>,
    loaders: Arc<LoaderRegistry>,
}

/// ページをどの向きで読むか。
struct Turn {
    rotation: u16,
    origin: &'static str,
    confidence: Option<f32>,
}

/// OCR からの進み具合をジョブへ書き込む。
struct JobSink<'a> {
    worker: &'a Worker,
    id: u64,
    cancel: Arc<AtomicBool>,
}

impl ProgressSink for JobSink<'_> {
    fn report(&self, stage: OcrStage, done: usize, total: usize) {
        self.worker.update(self.id, |j| {
            j.progress.step = stage.into();
            j.progress.done = done;
            j.progress.total = total;
        });
    }

    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

impl Worker {
    pub fn new(store: Arc<Mutex<Store>>, parts: Option<OcrParts>, loaders: Arc<LoaderRegistry>) -> Self {
        let (engine, orienter) = match parts {
            Some(p) => (Some(p.engine), p.orienter),
            None => (None, None),
        };
        Self { store, engine: Mutex::new(engine), orienter: Mutex::new(orienter), loaders }
    }

    /// 指定があればその向き、無ければ（設定が有効なら）推定した向き。推定の失敗は「回さない」で続ける。
    fn decide_turn(&self, id: u64, image: &RgbImage, options: &JobOptions) -> Turn {
        if let Some(t) = options.target {
            return Turn { rotation: t.rotation, origin: "manual", confidence: None };
        }
        let none = Turn { rotation: 0, origin: "none", confidence: None };
        if !options.auto_rotate_page {
            return none;
        }
        let mut guard = self.orienter.lock().unwrap();
        let Some(orienter) = guard.as_mut() else { return none };
        self.update(id, |j| j.progress.step = Step::Orient);
        match orienter.estimate(image) {
            Ok(o) if o.rotate_cw != 0 => Turn { rotation: o.rotate_cw, origin: "auto", confidence: Some(o.confidence) },
            Ok(o) => Turn { confidence: Some(o.confidence), ..none },
            Err(e) => {
                tracing::warn!("ページの向きを推定できませんでした：{e}");
                none
            }
        }
    }

    fn update(&self, id: u64, f: impl FnOnce(&mut Job)) {
        let mut s = self.store.lock().unwrap();
        if let Some(j) = s.jobs.iter_mut().find(|j| j.id == id) {
            f(j);
            j.touch();
        }
    }

    pub fn run(&self, id: u64) {
        let Some((cancel, options, file_count)) = ({
            let s = self.store.lock().unwrap();
            s.jobs.iter().find(|j| j.id == id).map(|j| (j.cancel.clone(), j.options.clone(), j.files.len()))
        }) else {
            return;
        };
        self.update(id, |j| {
            if j.state == JobState::Queued {
                j.state = JobState::Running;
            }
            j.started_at = Some(now_ms());
        });

        for fi in 0..file_count {
            if cancel.load(Ordering::SeqCst) {
                break;
            }
            self.process_file(id, fi, &options, &cancel);
        }

        let cancelled = cancel.load(Ordering::SeqCst);
        self.update(id, |j| {
            for f in j.files.iter_mut().filter(|f| matches!(f.status, FileStatus::Waiting | FileStatus::Running)) {
                f.status = FileStatus::Cancelled;
                f.bytes = None;
            }
            j.state = if cancelled { JobState::Cancelled } else { JobState::Done };
            j.progress.step = Step::Finished;
            j.finished_at = Some(now_ms());
        });
    }

    fn fail(&self, id: u64, fi: usize, message: String) {
        self.update(id, |j| {
            let f = &mut j.files[fi];
            f.status = FileStatus::Failed;
            f.error = Some(message);
            f.bytes = None;
        });
    }

    fn process_file(&self, id: u64, fi: usize, options: &JobOptions, cancel: &Arc<AtomicBool>) {
        let mut taken: Option<(String, Vec<u8>)> = None;
        self.update(id, |j| {
            j.progress.file_index = fi;
            j.progress.page_index = 0;
            j.progress.step = Step::Loading;
            j.progress.done = 0;
            j.progress.total = 0;
            let f = &mut j.files[fi];
            f.status = FileStatus::Running;
            taken = f.bytes.take().map(|b| (f.name.clone(), b));
        });
        let Some((name, bytes)) = taken else {
            return self.fail(id, fi, "ファイルの中身を受け取れませんでした".into());
        };

        let head: Vec<u8> = bytes.iter().take(16).copied().collect();
        let Some(loader) = self.loaders.find(&name, &head) else {
            let ext = std::path::Path::new(&name).extension().and_then(|e| e.to_str()).unwrap_or("なし");
            return self.fail(id, fi, format!("この形式（拡張子：{ext}）には対応していません"));
        };
        self.update(id, |j| j.files[fi].format = Some(loader.name().to_string()));

        let mut doc = match loader.open(bytes, &options.load) {
            Ok(d) => d,
            Err(e) => return self.fail(id, fi, e.to_string()),
        };
        let total = doc.page_count();
        self.update(id, |j| j.files[fi].page_total = Some(total));

        let sink = JobSink { worker: self, id, cancel: cancel.clone() };
        for pi in 0..total {
            if options.target.is_some_and(|t| t.page != pi) {
                continue;
            }
            if cancel.load(Ordering::SeqCst) {
                self.update(id, |j| j.files[fi].status = FileStatus::Cancelled);
                return;
            }
            self.update(id, |j| {
                j.progress.page_index = pi;
                j.progress.step = Step::Loading;
                j.progress.done = 0;
                j.progress.total = 0;
            });
            let started = Instant::now();
            let page = match doc.page(pi) {
                Ok(p) => p,
                Err(e) => return self.fail(id, fi, format!("{} ページ目：{e}", pi + 1)),
            };
            let mut image = page.image;
            let mut turn = Turn { rotation: 0, origin: "none", confidence: None };
            let (source, lines) = match page.embedded_text {
                Some(lines) => ("pdf-text", lines),
                None => {
                    turn = self.decide_turn(id, &image, options);
                    if let Some(rotated) = rotate_cw(&image, turn.rotation) {
                        image = rotated;
                    }
                    let mut guard = self.engine.lock().unwrap();
                    let Some(engine) = guard.as_mut() else {
                        return self.fail(
                            id,
                            fi,
                            "OCR エンジンを準備できていません（画面右上の「エンジン」の表示を確認してください）".into(),
                        );
                    };
                    match engine.recognize(&image, &options.ocr, &sink) {
                        Ok(lines) => ("ocr", lines),
                        Err(OcrError::Cancelled) => {
                            self.update(id, |j| j.files[fi].status = FileStatus::Cancelled);
                            return;
                        }
                        Err(e) => return self.fail(id, fi, format!("{} ページ目：{e}", pi + 1)),
                    }
                }
            };
            let preview = Arc::new(encode_preview(&image));
            let result = PageResult {
                index: pi,
                width: image.width(),
                height: image.height(),
                source,
                elapsed_ms: started.elapsed().as_millis() as u64,
                rotation: turn.rotation,
                rotation_origin: turn.origin,
                orientation_confidence: turn.confidence,
                lines,
                preview_jpeg: preview,
            };
            self.update(id, |j| j.files[fi].pages.push(result));
        }
        self.update(id, |j| j.files[fi].status = FileStatus::Done);
    }
}

/// 確認用の JPEG を作る。大きすぎる画像は縮める（座標は画面側で縮尺を合わせる）。
fn encode_preview(img: &RgbImage) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let long = w.max(h);
    let owned;
    let src = if long > PREVIEW_MAX_SIDE {
        let r = PREVIEW_MAX_SIDE as f32 / long as f32;
        owned = image::imageops::resize(img, (w as f32 * r) as u32, (h as f32 * r) as u32, FilterType::Triangle);
        &owned
    } else {
        img
    };
    let mut out = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(Cursor::new(&mut out), 85);
    let _ = src.write_with_encoder(enc);
    out
}
