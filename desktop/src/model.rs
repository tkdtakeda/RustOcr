//! 画面が持つ状態（受け付けたファイルと、読み取り結果・選択中の場所）。描画とは分けて、試験しやすくする。

use std::sync::Arc;

use crate::ocr_service::{FileState, JobView, PageView};

/// 「要確認」にする基準（確からしさがこれ未満）。ブラウザ版の既定と同じ 80%。
pub const REVIEW_THRESHOLD: f32 = 0.80;

/// 1 ファイルの状態。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocState {
    /// 追加しただけ（まだ読み取っていない）
    Added,
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
}

impl DocState {
    pub fn label(self) -> &'static str {
        match self {
            DocState::Added => "未読み取り",
            DocState::Queued => "順番待ち",
            DocState::Running => "読み取り中",
            DocState::Done => "完了",
            DocState::Failed => "失敗",
            DocState::Cancelled => "中止",
        }
    }
}

/// 受け付けた 1 ファイル。
#[derive(Debug, Clone)]
pub struct Doc {
    pub name: String,
    pub size: usize,
    /// 読み取りに渡すまで持つ中身。
    pub bytes: Option<Arc<Vec<u8>>>,
    pub state: DocState,
    pub error: Option<String>,
    pub pages: Vec<PageView>,
    /// どのジョブの何番目のファイルとして読んだか。
    pub job: Option<(u64, usize)>,
}

impl Doc {
    pub fn new(name: String, bytes: Vec<u8>) -> Self {
        Self { name, size: bytes.len(), bytes: Some(Arc::new(bytes)), state: DocState::Added, error: None, pages: Vec::new(), job: None }
    }

    pub fn line_count(&self) -> usize {
        self.pages.iter().map(|p| p.lines.len()).sum()
    }

    pub fn review_count(&self) -> usize {
        self.pages.iter().flat_map(|p| &p.lines).filter(|l| l.score < REVIEW_THRESHOLD).count()
    }
}

/// 進み具合の表示用。
#[derive(Debug, Clone, Default)]
pub struct Progress {
    pub text: String,
    /// 0.0〜1.0
    pub ratio: f32,
}

#[derive(Debug, Default)]
pub struct Workspace {
    pub docs: Vec<Doc>,
    pub selected_doc: Option<usize>,
    pub selected_page: usize,
    pub selected_line: Option<usize>,
    /// 実行中のジョブ（番号と、その時点の状態の番号）。
    pub job: Option<(u64, u64)>,
    pub progress: Progress,
}

impl Workspace {
    /// ファイルを足す。最初に足したものを選ぶ。戻り値は足した数。
    pub fn add(&mut self, files: Vec<(String, Vec<u8>)>) -> usize {
        let first_new = self.docs.len();
        let n = files.len();
        self.docs.extend(files.into_iter().map(|(name, bytes)| Doc::new(name, bytes)));
        if n > 0 {
            self.select_doc(first_new);
        }
        n
    }

    pub fn select_doc(&mut self, index: usize) {
        if index < self.docs.len() {
            self.selected_doc = Some(index);
            self.selected_page = 0;
            self.selected_line = None;
        }
    }

    pub fn current_doc(&self) -> Option<&Doc> {
        self.selected_doc.and_then(|i| self.docs.get(i))
    }

    /// ページを前後に動かす（端では止まる）。動いたら true。
    pub fn step_page(&mut self, delta: isize) -> bool {
        let total = self.current_doc().map_or(0, |d| d.pages.len());
        let next = self.selected_page as isize + delta;
        if total == 0 || next < 0 || next >= total as isize {
            return false;
        }
        self.selected_page = next as usize;
        self.selected_line = None;
        true
    }

    pub fn current_page(&self) -> Option<&PageView> {
        self.current_doc().and_then(|d| d.pages.get(self.selected_page))
    }

    /// まだ読み取っていないファイル（番号と、名前・中身）。
    pub fn pending(&self) -> Vec<(usize, String, Arc<Vec<u8>>)> {
        self.docs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.state == DocState::Added)
            .filter_map(|(i, d)| d.bytes.clone().map(|b| (i, d.name.clone(), b)))
            .collect()
    }

    pub fn is_running(&self) -> bool {
        self.job.is_some()
    }

    /// ジョブを受け付けたことを記録する。
    pub fn mark_submitted(&mut self, job_id: u64, doc_indexes: &[usize]) {
        for (k, &i) in doc_indexes.iter().enumerate() {
            if let Some(d) = self.docs.get_mut(i) {
                d.state = DocState::Queued;
                d.job = Some((job_id, k));
            }
        }
        self.job = Some((job_id, 0));
        self.progress = Progress { text: "開始待ち".into(), ratio: 0.0 };
    }

    /// ジョブの写しを反映する。終わったら true。
    pub fn apply(&mut self, view: &JobView) -> bool {
        let Some((job_id, _)) = self.job else { return true };
        self.job = Some((job_id, view.revision));
        let file_total = view.files.len().max(1);
        for d in self.docs.iter_mut() {
            let Some((id, k)) = d.job else { continue };
            if id != job_id {
                continue;
            }
            let Some(f) = view.files.get(k) else { continue };
            d.state = match f.state {
                FileState::Waiting => DocState::Queued,
                FileState::Running => DocState::Running,
                FileState::Done => DocState::Done,
                FileState::Failed => DocState::Failed,
                FileState::Cancelled => DocState::Cancelled,
            };
            d.error = f.error.clone();
            d.pages = f.pages.clone();
            if matches!(d.state, DocState::Done | DocState::Failed) {
                d.bytes = None; // 読み終えたら中身は手放す（結果の画像は pages が持つ）
            }
        }
        let step_part = if view.total > 0 { view.done as f32 / view.total as f32 } else { 0.0 };
        self.progress = Progress {
            text: if view.finished {
                self.summary()
            } else {
                let n = (view.file_index + 1).min(file_total);
                let pages = match view.files.get(view.file_index).and_then(|f| f.page_total) {
                    Some(t) if t > 1 => format!("（{} / {t} 頁）", (view.page_index + 1).min(t)),
                    _ => String::new(),
                };
                format!("{n} / {file_total} 件目{pages}：{}", view.step)
            },
            ratio: ((view.file_index as f32 + step_part.min(1.0)) / file_total as f32).clamp(0.0, 1.0),
        };
        if view.finished {
            self.job = None;
        }
        view.finished
    }

    /// 終わったときの一言（例：「3 件完了・要確認 2 行」）。
    pub fn summary(&self) -> String {
        let done = self.docs.iter().filter(|d| d.state == DocState::Done).count();
        let failed = self.docs.iter().filter(|d| d.state == DocState::Failed).count();
        let review: usize = self.docs.iter().map(Doc::review_count).sum();
        let mut s = format!("{done} 件完了");
        if failed > 0 {
            s += &format!("・失敗 {failed} 件");
        }
        if review > 0 {
            s += &format!("・要確認 {review} 行");
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ocr_service::{FileView, LineView};

    fn page(scores: &[f32]) -> PageView {
        PageView {
            index: 0,
            width: 100,
            height: 100,
            lines: scores.iter().map(|&s| LineView { text: "a".into(), score: s, rect: [0.0; 4] }).collect(),
            preview: Arc::new(Vec::new()),
            rotation: 0,
            skew: None,
        }
    }

    #[test]
    fn add_selects_first_new_file() {
        let mut w = Workspace::default();
        w.add(vec![("a.png".into(), vec![1])]);
        w.add(vec![("b.png".into(), vec![2]), ("c.png".into(), vec![3])]);
        assert_eq!(w.selected_doc, Some(1));
        assert_eq!(w.pending().len(), 3);
    }

    #[test]
    fn apply_moves_results_into_docs() {
        let mut w = Workspace::default();
        w.add(vec![("a.png".into(), vec![1]), ("b.png".into(), vec![2])]);
        w.mark_submitted(7, &[0, 1]);
        assert!(w.pending().is_empty());
        let view = JobView {
            revision: 3,
            finished: true,
            file_index: 1,
            page_index: 0,
            step: "完了",
            done: 0,
            total: 0,
            files: vec![
                FileView { state: FileState::Done, error: None, page_total: Some(1), pages: vec![page(&[0.95, 0.5])] },
                FileView { state: FileState::Failed, error: Some("壊れています".into()), page_total: None, pages: vec![] },
            ],
        };
        assert!(w.apply(&view));
        assert_eq!(w.docs[0].state, DocState::Done);
        assert_eq!(w.docs[0].review_count(), 1);
        assert_eq!(w.docs[1].state, DocState::Failed);
        assert!(!w.is_running());
        assert_eq!(w.progress.text, "1 件完了・失敗 1 件・要確認 1 行");
    }

    #[test]
    fn step_page_stays_inside() {
        let mut w = Workspace::default();
        w.add(vec![("a.pdf".into(), vec![1])]);
        assert!(!w.step_page(1), "読む前はページが無い");
        w.docs[0].pages = vec![page(&[0.9]), page(&[0.9])];
        w.selected_line = Some(0);
        assert!(w.step_page(1));
        assert_eq!((w.selected_page, w.selected_line), (1, None));
        assert!(!w.step_page(1));
        assert!(w.step_page(-1));
        assert!(!w.step_page(-1));
    }
}
