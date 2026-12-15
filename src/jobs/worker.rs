//! ジョブを 1 つずつ処理する。ファイル → ページ → OCR の順。

use std::cell::{Cell, RefCell};
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use image::{RgbImage, imageops::FilterType};

use super::{FileStatus, Job, JobOptions, JobState, OcrParts, PageResult, Step, Store, now_ms};
use crate::input::LoaderRegistry;
use crate::ocr::orientation::{PageOrienter, rotate_cw};
use crate::ocr::geometry::quad_bounds;
use crate::ocr::skew::{estimate_skew, rotate_any, rotate_quads};
use crate::ocr::{OcrEngine, OcrError, OcrStage, ProgressSink, Quad};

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

/// 傾きの補正の結果。
struct Straighten {
    skew: Option<f32>,
    state: &'static str,
}

/// 向きの推定に使う範囲の余白（文字のある範囲の外側に、画像の幅・高さのこの割合＋固定のピクセル）。
const TRIM_MARGIN_RATIO: f32 = 0.03;
const TRIM_MARGIN_PX: f32 = 8.0;

/// 1 ページの工程ごとの所要時間（速さの調査用。RUST_LOG=rust_ocr=debug でログに出る）。
struct Laps {
    last: Cell<Instant>,
    stage: Cell<Option<OcrStage>>,
    rows: RefCell<Vec<(&'static str, u128)>>,
}

impl Laps {
    fn new() -> Self {
        Self { last: Cell::new(Instant::now()), stage: Cell::new(None), rows: RefCell::new(Vec::new()) }
    }

    /// 前の区切りからここまでを `label` の時間として記録する。
    fn mark(&self, label: &'static str) {
        let now = Instant::now();
        self.rows.borrow_mut().push((label, now.duration_since(self.last.get()).as_millis()));
        self.last.set(now);
    }

    /// OCR の工程が変わったら、それまでの工程の時間を記録する。
    fn stage(&self, s: OcrStage) {
        if self.stage.get() != Some(s) {
            if let Some(prev) = self.stage.replace(Some(s)) {
                self.mark(stage_label(prev));
            } else {
                self.last.set(Instant::now());
            }
        }
    }

    fn finish_stage(&self) {
        if let Some(prev) = self.stage.take() {
            self.mark(stage_label(prev));
        }
    }

    fn summary(&self) -> String {
        let rows = self.rows.borrow();
        let total: u128 = rows.iter().map(|r| r.1).sum();
        let parts: Vec<String> = rows.iter().map(|(l, ms)| format!("{l}={ms}")).collect();
        format!("total={total}ms {}", parts.join(" "))
    }
}

fn stage_label(s: OcrStage) -> &'static str {
    match s {
        OcrStage::Detect => "ocr_detect",
        OcrStage::Classify => "ocr_classify",
        OcrStage::Recognize => "ocr_recognize",
    }
}

/// OCR からの進み具合をジョブへ書き込む。
struct JobSink<'a> {
    worker: &'a Worker,
    id: u64,
    cancel: Arc<AtomicBool>,
    laps: Laps,
}

impl ProgressSink for JobSink<'_> {
    fn report(&self, stage: OcrStage, done: usize, total: usize) {
        self.laps.stage(stage);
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
    /// 向きの推定は、文字のある範囲だけを切り出して行う（余白が広いと、小さな文字の向きを取り違えやすいため）。
    fn decide_turn(&self, id: u64, image: &RgbImage, regions: Option<&[Quad]>, options: &JobOptions) -> Turn {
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
        let trimmed = regions.and_then(|r| trim_to_regions(image, r));
        match orienter.estimate(trimmed.as_ref().unwrap_or(image)) {
            Ok(o) if o.rotate_cw != 0 => Turn { rotation: o.rotate_cw, origin: "auto", confidence: Some(o.confidence) },
            Ok(o) => Turn { confidence: Some(o.confidence), ..none },
            Err(e) => {
                tracing::warn!("ページの向きを推定できませんでした：{e}");
                none
            }
        }
    }

    /// 傾き（±45° 未満）を推定し、必要なら画像（と文字の場所）をまっすぐにする。
    /// 推定できない・小さすぎるときは直さずに続ける（読み取りは止めない）。
    fn straighten(&self, image: &mut RgbImage, regions: &mut Option<Vec<Quad>>, options: &JobOptions) -> Straighten {
        let enabled = match options.target {
            Some(t) => t.deskew,
            None => options.auto_rotate_page,
        };
        if !enabled {
            let state = if options.target.is_some() { "disabled" } else { "off" };
            return Straighten { skew: None, state };
        }
        let level = Straighten { skew: None, state: "level" };
        let Some(found) = regions.as_ref() else { return level };
        match estimate_skew(found) {
            Some(s) if s.worth_correcting() => {
                let rotated = rotate_any(image, -s.degrees);
                *regions = Some(rotate_quads(found, image.dimensions(), rotated.dimensions(), -s.degrees));
                *image = rotated;
                Straighten { skew: Some(s.degrees), state: "corrected" }
            }
            _ => level,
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
        tracing::debug!("job {id} options={}", serde_json::to_string(&options).unwrap_or_default());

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

        let opened = Instant::now();
        let size = bytes.len();
        let mut doc = match loader.open(bytes, &options.load) {
            Ok(d) => d,
            Err(e) => return self.fail(id, fi, e.to_string()),
        };
        tracing::debug!("{name} open {}KB {}ms", size / 1024, opened.elapsed().as_millis());
        let total = doc.page_count();
        self.update(id, |j| j.files[fi].page_total = Some(total));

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
            let sink = JobSink { worker: self, id, cancel: cancel.clone(), laps: Laps::new() };
            let page = match doc.page(pi) {
                Ok(p) => p,
                Err(e) => return self.fail(id, fi, format!("{} ページ目：{e}", pi + 1)),
            };
            sink.laps.mark("load");
            let mut image = page.image;
            let mut turn = Turn { rotation: 0, origin: "none", confidence: None };
            let mut straight = Straighten { skew: None, state: "off" };
            let (source, lines) = match page.embedded_text {
                Some(lines) => ("pdf-text", lines),
                None => {
                    let mut guard = self.engine.lock().unwrap();
                    let Some(engine) = guard.as_mut() else {
                        return self.fail(
                            id,
                            fi,
                            "OCR エンジンを準備できていません（画面右上の「エンジン」の表示を確認してください）".into(),
                        );
                    };
                    // 1) 文字の場所を探す → 2) 傾きを直す → 3) 90° 単位の向きを直す → 4) 読む。
                    //    画像を回さなかったときは、1) の場所をそのまま使う（検出をやり直さない）
                    self.update(id, |j| j.progress.step = Step::Detect);
                    let mut regions = match engine.find_text_regions(&image, &options.ocr) {
                        Ok(r) => r,
                        Err(e) => return self.fail(id, fi, format!("{} ページ目：{e}", pi + 1)),
                    };
                    sink.laps.mark("detect");
                    straight = self.straighten(&mut image, &mut regions, options);
                    sink.laps.mark("skew");
                    turn = self.decide_turn(id, &image, regions.as_deref(), options);
                    if let Some(rotated) = rotate_cw(&image, turn.rotation) {
                        image = rotated;
                    }
                    sink.laps.mark("orient");
                    // 回した画像では、文字の場所を探し直す（検出は正立した文字の方が確か。
                    // 場所を回して使い回すと、縦書きの読む順や手書きの行の分かれ方が崩れることを試験で確認）
                    let reuse = if straight.skew.is_none() && turn.rotation == 0 { regions } else { None };
                    let read = match reuse {
                        Some(r) => engine.recognize_regions(&image, r, &options.ocr, &sink),
                        None => engine.recognize(&image, &options.ocr, &sink),
                    };
                    match read {
                        Ok(lines) => ("ocr", lines),
                        Err(OcrError::Cancelled) => {
                            self.update(id, |j| j.files[fi].status = FileStatus::Cancelled);
                            return;
                        }
                        Err(e) => return self.fail(id, fi, format!("{} ページ目：{e}", pi + 1)),
                    }
                }
            };
            sink.laps.finish_stage();
            let preview = Arc::new(encode_preview(&image));
            sink.laps.mark("preview");
            tracing::debug!("{} p{} {}x{} lines={} {}", name, pi + 1, image.width(), image.height(), lines.len(), sink.laps.summary());
            let result = PageResult {
                index: pi,
                width: image.width(),
                height: image.height(),
                source,
                elapsed_ms: started.elapsed().as_millis() as u64,
                rotation: turn.rotation,
                rotation_origin: turn.origin,
                orientation_confidence: turn.confidence,
                skew: straight.skew,
                deskew_state: straight.state,
                lines,
                preview_jpeg: preview,
            };
            self.update(id, |j| j.files[fi].pages.push(result));
        }
        self.update(id, |j| j.files[fi].status = FileStatus::Done);
    }
}

/// 文字のある範囲（少し余白を付けて）を切り出す。文字が見つからなければ None（画像全体で判定する）。
fn trim_to_regions(image: &RgbImage, regions: &[Quad]) -> Option<RgbImage> {
    let (x0, y0, x1, y1) = regions.iter().map(quad_bounds).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))?;
    let (w, h) = (image.width() as f32, image.height() as f32);
    let mx = w * TRIM_MARGIN_RATIO + TRIM_MARGIN_PX;
    let my = h * TRIM_MARGIN_RATIO + TRIM_MARGIN_PX;
    let left = (x0 - mx).clamp(0.0, w - 1.0) as u32;
    let top = (y0 - my).clamp(0.0, h - 1.0) as u32;
    let right = (x1 + mx).clamp(left as f32 + 1.0, w) as u32;
    let bottom = (y1 + my).clamp(top as f32 + 1.0, h) as u32;
    Some(image::imageops::crop_imm(image, left, top, right - left, bottom - top).to_image())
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
