//! 画面が持つ状態（受け付けたファイル・読み取り結果・選択中の場所・設定）。描画とは分けて、試験しやすくする。

use std::sync::Arc;

use crate::filters;
use crate::history::Record;
use crate::ocr_service::{FileState, JobView, LineView, PageView};
use crate::settings::Settings;
use crate::undo::UndoStack;

/// ファイルの番号。一覧から外したり戻したりしても変わらない（元に戻す・画像の控えに使う）。
pub type DocId = u64;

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
    pub id: DocId,
    pub name: String,
    /// サンプルなら、その種類（「サンプルだけを消す」に使う）。
    pub sample: Option<&'static str>,
    pub size: usize,
    /// 中身（ページを読み直すときにも使うので、読み終えても持っておく）。
    pub bytes: Arc<Vec<u8>>,
    pub state: DocState,
    pub error: Option<String>,
    /// 読み取ったページ（ページ番号の順）。
    pub pages: Vec<PageView>,
    pub page_total: Option<usize>,
    /// どのジョブの何番目のファイルとして読んだか。
    pub job: Option<(u64, usize)>,
}

impl Doc {
    pub fn new(id: DocId, name: String, bytes: Vec<u8>) -> Self {
        Self {
            id,
            name,
            sample: None,
            size: bytes.len(),
            bytes: Arc::new(bytes),
            state: DocState::Added,
            error: None,
            pages: Vec::new(),
            page_total: None,
            job: None,
        }
    }

    pub fn line_count(&self) -> usize {
        self.pages.iter().map(|p| p.lines.len()).sum()
    }

    pub fn review_count(&self, threshold: u8) -> usize {
        self.pages.iter().flat_map(|p| &p.lines).filter(|l| l.needs_review(threshold)).count()
    }

    pub fn has_result(&self) -> bool {
        !self.pages.is_empty()
    }
}

/// 進み具合の表示用。
#[derive(Debug, Clone, Default)]
pub struct Progress {
    pub text: String,
    /// 0.0〜1.0
    pub ratio: f32,
}

/// 1 ページだけの読み直し（「画像として読み直す」など）。元に戻せるよう、前の結果を持つ。
#[derive(Debug, Clone)]
pub struct Reread {
    pub job: u64,
    pub doc: DocId,
    /// ページ番号（0 始まり）。
    pub page: usize,
    pub previous: PageView,
    /// 終わったときの知らせ（例：「画像として読み直しました」）。
    pub label: String,
}

/// 1 行の、直す前の状態（元に戻すため）。
#[derive(Debug, Clone, PartialEq)]
pub struct LineSnapshot {
    pub text: String,
    pub edited: bool,
    pub reviewed: bool,
}

impl LineSnapshot {
    pub fn of(l: &LineView) -> Self {
        Self { text: l.text.clone(), edited: l.edited, reviewed: l.reviewed }
    }
}

/// 読み直しが済んだ（元に戻すための前の結果を持つ）。
#[derive(Debug, Clone)]
pub struct RereadDone {
    pub label: String,
    pub doc: DocId,
    pub previous: PageView,
    pub current: PageView,
}

/// 写しを反映した結果。
#[derive(Debug, Default)]
pub struct Applied {
    pub finished: bool,
    /// 中身が入った・入れ替わったページ（ファイル・ページの位置）。画像を作り直す。
    pub changed: Vec<(DocId, usize)>,
    /// 読み直しが終わったとき：成功なら知らせの文と前の結果（元に戻す用）、失敗なら理由。
    pub reread: Option<Result<RereadDone, String>>,
    /// まとめて読み取ったジョブが終わったときの記録（履歴に残す）。
    pub record: Option<Record>,
}

#[derive(Debug, Default)]
pub struct Workspace {
    pub docs: Vec<Doc>,
    pub selected_doc: Option<usize>,
    /// 選んでいるページの位置（`Doc::pages` の何番目か）。
    pub selected_page: usize,
    pub selected_line: Option<usize>,
    /// 実行中のジョブ（番号と、その時点の状態の番号）。
    pub job: Option<(u64, u64)>,
    pub reread: Option<Reread>,
    pub progress: Progress,
    pub settings: Settings,
    /// 次に付けるファイルの番号。
    next_id: DocId,
    /// 読み取りを始めた時刻（ミリ秒）と、使ったエンジンの名前（履歴用）。
    job_started: Option<(i64, String)>,
    /// 元に戻す・やり直す。
    pub undo: UndoStack,
    /// 読み取りの履歴（新しい順）。
    pub log: Vec<Record>,
}

impl Workspace {
    pub fn with_settings(settings: Settings, log: Vec<Record>) -> Self {
        Self { settings, log, ..Self::default() }
    }

    // ── ファイルと選択 ──

    /// ファイルを足す。最初に足したものを選ぶ。戻り値は足した数。
    #[cfg(test)]
    pub fn add(&mut self, files: Vec<(String, Vec<u8>)>) -> usize {
        self.add_tagged(files.into_iter().map(|(name, bytes)| (name, bytes, None)).collect())
    }

    /// サンプルの印を付けて足せる版。
    pub fn add_tagged(&mut self, files: Vec<(String, Vec<u8>, Option<&'static str>)>) -> usize {
        let first_new = self.docs.len();
        let n = files.len();
        for (name, bytes, sample) in files {
            self.next_id += 1;
            let mut doc = Doc::new(self.next_id, name, bytes);
            doc.sample = sample;
            self.docs.push(doc);
        }
        if n > 0 {
            self.select_doc(first_new);
        }
        n
    }

    pub fn index_of(&self, id: DocId) -> Option<usize> {
        self.docs.iter().position(|d| d.id == id)
    }

    /// ファイルを一覧から外す。戻り値は外したもの（元の位置つき・位置の順）。元に戻すときに使う。
    pub fn remove_docs(&mut self, ids: &[DocId]) -> Vec<(usize, Doc)> {
        let keep = self.selected_doc.and_then(|i| self.docs.get(i)).map(|d| d.id);
        let mut removed = Vec::new();
        for pos in (0..self.docs.len()).rev() {
            if ids.contains(&self.docs[pos].id) {
                removed.push((pos, self.docs.remove(pos)));
            }
        }
        removed.reverse();
        // 選んでいたものが残っていればそのまま、外したなら近くのものを選ぶ
        match keep.and_then(|id| self.index_of(id)) {
            Some(i) => self.selected_doc = Some(i),
            None if self.docs.is_empty() => {
                self.selected_doc = None;
                self.selected_page = 0;
                self.selected_line = None;
            }
            None => self.select_doc(removed.first().map_or(0, |(p, _)| *p).min(self.docs.len() - 1)),
        }
        removed
    }

    /// 外したファイルを元の位置へ戻し、最初のものを選ぶ。
    pub fn restore_docs(&mut self, removed: Vec<(usize, Doc)>) {
        let first = removed.first().map(|(_, d)| d.id);
        for (pos, doc) in removed {
            let pos = pos.min(self.docs.len());
            self.docs.insert(pos, doc);
        }
        if let Some(i) = first.and_then(|id| self.index_of(id)) {
            self.select_doc(i);
        }
    }

    /// サンプルとして入れたファイル。
    pub fn sample_ids(&self) -> Vec<DocId> {
        self.docs.iter().filter(|d| d.sample.is_some()).map(|d| d.id).collect()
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

    pub fn current_page(&self) -> Option<&PageView> {
        self.current_doc().and_then(|d| d.pages.get(self.selected_page))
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

    /// 結果のあるファイル。
    pub fn docs_with_result(&self) -> Vec<&Doc> {
        self.docs.iter().filter(|d| d.has_result()).collect()
    }

    // ── 読み取り ──

    /// まだ読み取っていないファイル（番号と、名前・中身）。
    pub fn pending(&self) -> Vec<(usize, String, Arc<Vec<u8>>)> {
        self.docs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.state == DocState::Added)
            .map(|(i, d)| (i, d.name.clone(), d.bytes.clone()))
            .collect()
    }

    pub fn is_running(&self) -> bool {
        self.job.is_some()
    }

    /// ジョブを受け付けたことを記録する。`started` は履歴用の始めた時刻（ミリ秒）とエンジンの名前。
    pub fn mark_submitted(&mut self, job_id: u64, doc_indexes: &[usize], started: (i64, String)) {
        self.job_started = Some(started);
        for (k, &i) in doc_indexes.iter().enumerate() {
            if let Some(d) = self.docs.get_mut(i) {
                d.state = DocState::Queued;
                d.job = Some((job_id, k));
                d.pages.clear();
                d.page_total = None;
                d.error = None;
            }
        }
        self.job = Some((job_id, 0));
        self.progress = Progress { text: "開始待ち".into(), ratio: 0.0 };
    }

    /// 1 ページの読み直しを受け付けたことを記録する。
    pub fn mark_reread(&mut self, job_id: u64, doc: usize, page_pos: usize, label: String) -> bool {
        let Some(previous) = self.docs.get(doc).and_then(|d| d.pages.get(page_pos)).cloned() else { return false };
        let doc = self.docs[doc].id;
        self.job = Some((job_id, 0));
        self.reread = Some(Reread { job: job_id, doc, page: previous.index, previous, label });
        self.progress = Progress { text: format!("{} ページ目を読み直しています", page_pos + 1), ratio: 0.0 };
        true
    }

    /// ジョブの写しを反映する。読み終えたページは一度だけ取り込む（直した文字を上書きしないため）。
    /// `now_ms` は終わったときの記録に使う時刻。
    pub fn apply(&mut self, view: &JobView, now_ms: i64) -> Applied {
        let Some((job_id, _)) = self.job else { return Applied { finished: true, ..Applied::default() } };
        self.job = Some((job_id, view.revision));
        let mut out = Applied::default();
        if self.reread.as_ref().is_some_and(|r| r.job == job_id) {
            self.apply_reread(view, &mut out);
        } else {
            self.apply_files(job_id, view, &mut out);
        }
        let file_total = view.files.len().max(1);
        let step_part = if view.total > 0 { view.done as f32 / view.total as f32 } else { 0.0 };
        if !view.finished && self.reread.is_none() {
            let n = (view.file_index + 1).min(file_total);
            let pages = match view.files.get(view.file_index).and_then(|f| f.page_total) {
                Some(t) if t > 1 => format!("（{} / {t} 頁）", (view.page_index + 1).min(t)),
                _ => String::new(),
            };
            self.progress = Progress {
                text: format!("{n} / {file_total} 件目{pages}：{}", view.step),
                ratio: ((view.file_index as f32 + step_part.min(1.0)) / file_total as f32).clamp(0.0, 1.0),
            };
        } else if !view.finished {
            self.progress.ratio = step_part.clamp(0.0, 1.0);
        }
        if view.finished {
            if self.reread.is_none()
                && let Some((started, engine)) = self.job_started.take()
            {
                out.record = Some(Record::build(self, job_id, started, now_ms, &engine));
            }
            self.job = None;
            self.reread = None;
            self.progress = Progress { text: self.summary(), ratio: 1.0 };
            out.finished = true;
        }
        out
    }

    fn apply_files(&mut self, job_id: u64, view: &JobView, out: &mut Applied) {
        let settings = self.settings.clone();
        for d in self.docs.iter_mut() {
            let Some((id, k)) = d.job else { continue };
            let Some(f) = view.files.get(k).filter(|_| id == job_id) else { continue };
            d.state = match f.state {
                FileState::Waiting => DocState::Queued,
                FileState::Running => DocState::Running,
                FileState::Done => DocState::Done,
                FileState::Failed => DocState::Failed,
                FileState::Cancelled => DocState::Cancelled,
            };
            d.error = f.error.clone();
            d.page_total = f.page_total;
            for p in &f.pages {
                if d.pages.iter().any(|q| q.index == p.index) {
                    continue;
                }
                d.pages.push(with_filters(p.clone(), &settings));
                d.pages.sort_by_key(|q| q.index);
                let pos = d.pages.iter().position(|q| q.index == p.index).unwrap_or(0);
                out.changed.push((d.id, pos));
            }
        }
    }

    fn apply_reread(&mut self, view: &JobView, out: &mut Applied) {
        let Some(r) = self.reread.clone() else { return };
        let Some(f) = view.files.first() else { return };
        if !view.finished {
            return;
        }
        match (f.state, f.pages.iter().find(|p| p.index == r.page)) {
            (FileState::Done, Some(page)) => {
                let page = with_filters(page.clone(), &self.settings);
                if let Some(pos) = self.replace_page(r.doc, page.clone()) {
                    out.changed.push((r.doc, pos));
                }
                out.reread = Some(Ok(RereadDone { label: r.label, doc: r.doc, previous: r.previous, current: page }));
            }
            (FileState::Cancelled, _) => out.reread = Some(Err("読み直しを中止しました（前の結果のままです）".into())),
            _ => out.reread = Some(Err(f.error.clone().unwrap_or_else(|| "読み直せませんでした".into()))),
        }
    }

    /// 同じページ番号のページを入れ替える（読み直し・元に戻す）。入れ替えた位置を返す。
    pub fn replace_page(&mut self, doc: DocId, page: PageView) -> Option<usize> {
        let di = self.index_of(doc)?;
        let d = &mut self.docs[di];
        let pos = d.pages.iter().position(|p| p.index == page.index)?;
        d.pages[pos] = page;
        if self.selected_doc == Some(di) && self.selected_page == pos {
            self.selected_line = None;
        }
        Some(pos)
    }

    /// 終わったときの一言（例：「3 件完了・要確認 2 行」）。
    pub fn summary(&self) -> String {
        let done = self.docs.iter().filter(|d| d.state == DocState::Done).count();
        let failed = self.docs.iter().filter(|d| d.state == DocState::Failed).count();
        let review = self.total_review_count();
        let mut s = format!("{done} 件完了");
        if failed > 0 {
            s += &format!("・失敗 {failed} 件");
        }
        if review > 0 {
            s += &format!("・要確認 {review} 行");
        }
        s
    }

    pub fn total_review_count(&self) -> usize {
        self.docs.iter().map(|d| d.review_count(self.settings.review_threshold)).sum()
    }

    // ── 文字を直す・確かめる ──

    fn line_mut(&mut self, doc: usize, page: usize, line: usize) -> Option<&mut LineView> {
        self.docs.get_mut(doc)?.pages.get_mut(page)?.lines.get_mut(line)
    }

    /// 文字を直す。同じ文字で確定したら「確かめた」とみなす。戻り値は直す前の状態（元に戻す用）。
    pub fn edit_line(&mut self, doc: usize, page: usize, line: usize, text: &str) -> Option<LineSnapshot> {
        let threshold = self.settings.review_threshold;
        let l = self.line_mut(doc, page, line)?;
        let before = LineSnapshot::of(l);
        if text == l.text {
            if l.needs_review(threshold) {
                l.reviewed = true;
            }
        } else {
            l.text = text.to_string();
            l.edited = text != l.orig;
            l.reviewed = true;
        }
        Some(before)
    }

    pub fn restore_line(&mut self, doc: usize, page: usize, line: usize, snap: &LineSnapshot) {
        if let Some(l) = self.line_mut(doc, page, line) {
            l.text = snap.text.clone();
            l.edited = snap.edited;
            l.reviewed = snap.reviewed;
        }
    }

    /// 元の読み取り（表記の補正は当てる）に戻す。戻り値は戻す前の状態。
    pub fn revert_line(&mut self, doc: usize, page: usize, line: usize) -> Option<LineSnapshot> {
        let settings = self.settings.clone();
        let l = self.line_mut(doc, page, line)?;
        let before = LineSnapshot::of(l);
        l.text = filters::apply_all(&l.orig, &settings);
        l.edited = false;
        l.reviewed = false;
        Some(before)
    }

    /// 要確認の行を「確認済み」にする（もう一度で戻す）。確からしさの低い OCR の行だけ。変えたら true。
    pub fn toggle_reviewed(&mut self, doc: usize, page: usize, line: usize) -> bool {
        let threshold = self.settings.review_threshold;
        match self.line_mut(doc, page, line) {
            Some(l) if l.is_low(threshold) && !l.edited => {
                l.reviewed = !l.reviewed;
                true
            }
            _ => false,
        }
    }

    /// 選んでいる行の次の「要確認」（ページをまたぎ、最後まで行けば最初から）。(ページの位置, 行)。
    pub fn next_review(&self) -> Option<(usize, usize)> {
        let d = self.current_doc()?;
        let threshold = self.settings.review_threshold;
        let all: Vec<(usize, usize)> = d
            .pages
            .iter()
            .enumerate()
            .flat_map(|(pi, p)| p.lines.iter().enumerate().filter(|(_, l)| l.needs_review(threshold)).map(move |(li, _)| (pi, li)))
            .collect();
        let here = (self.selected_page, self.selected_line.map_or(-1, |l| l as isize));
        all.iter().copied().find(|&(p, l)| (p, l as isize) > here).or_else(|| all.first().copied())
    }

    /// 表記の補正の設定が変わったら、利用者が直していない行に当て直す。
    pub fn reapply_filters(&mut self) {
        let settings = self.settings.clone();
        for l in self.docs.iter_mut().flat_map(|d| d.pages.iter_mut()).flat_map(|p| p.lines.iter_mut()) {
            if !l.edited {
                l.text = filters::apply_all(&l.orig, &settings);
            }
        }
    }
}

/// 読み取ったページに表記の補正を当てる（元の文字は orig に残る）。
fn with_filters(mut page: PageView, settings: &Settings) -> PageView {
    for l in &mut page.lines {
        l.text = filters::apply_all(&l.orig, settings);
    }
    page
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ocr_service::{FileView, Source};

    pub(crate) fn line(text: &str, score: f32, row: u32) -> LineView {
        LineView {
            text: text.into(),
            orig: text.into(),
            score,
            rect: [0.0; 4],
            quad: [[0.0; 2]; 4],
            vertical: false,
            source: Source::Ocr,
            row,
            edited: false,
            reviewed: false,
        }
    }

    pub(crate) fn page_of(index: usize, lines: Vec<LineView>) -> PageView {
        PageView {
            index,
            width: 100,
            height: 100,
            source: Source::Ocr,
            lines,
            preview: Arc::new(Vec::new()),
            rotation: 0,
            rotation_origin: "none",
            skew: None,
            deskew_state: "level",
        }
    }

    fn page(scores: &[f32]) -> PageView {
        page_of(0, scores.iter().enumerate().map(|(i, &s)| line("a", s, i as u32)).collect())
    }

    fn job_view(finished: bool, files: Vec<FileView>) -> JobView {
        JobView { revision: 3, finished, file_index: 0, page_index: 0, step: "完了", done: 0, total: 0, files }
    }

    fn done(pages: Vec<PageView>) -> FileView {
        FileView { state: FileState::Done, error: None, page_total: Some(pages.len()), pages }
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
        w.mark_submitted(7, &[0, 1], (0, "e".into()));
        assert!(w.pending().is_empty());
        let failed = FileView { state: FileState::Failed, error: Some("壊れています".into()), page_total: None, pages: vec![] };
        let out = w.apply(&job_view(true, vec![done(vec![page(&[0.95, 0.5])]), failed]), 1000);
        assert!(out.finished);
        assert_eq!(out.changed, vec![(w.docs[0].id, 0)]);
        let record = out.record.expect("終わったら履歴に残す");
        assert_eq!((record.done, record.failed, record.files.len()), (1, 1, 2));
        assert_eq!(w.docs[0].state, DocState::Done);
        assert_eq!(w.docs[0].review_count(80), 1);
        assert_eq!(w.docs[1].state, DocState::Failed);
        assert!(!w.is_running());
        assert_eq!(w.progress.text, "1 件完了・失敗 1 件・要確認 1 行");
    }

    #[test]
    fn later_polls_keep_edits() {
        let mut w = Workspace::default();
        w.add(vec![("a.pdf".into(), vec![1])]);
        w.mark_submitted(1, &[0], (0, "e".into()));
        let first = page_of(0, vec![line("コピ一", 0.5, 0)]);
        w.apply(&job_view(false, vec![done(vec![first.clone()])]), 1000);
        assert_eq!(w.docs[0].pages[0].lines[0].text, "コピー", "表記の補正を当てる");
        w.edit_line(0, 0, 0, "直した");
        let out = w.apply(&job_view(true, vec![done(vec![first, page_of(1, vec![line("b", 0.9, 0)])])]), 1000);
        assert_eq!(out.changed, vec![(w.docs[0].id, 1)]);
        assert_eq!(w.docs[0].pages[0].lines[0].text, "直した");
    }

    #[test]
    fn edit_review_and_revert() {
        let mut w = Workspace::default();
        w.add(vec![("a.png".into(), vec![1])]);
        w.docs[0].pages = vec![page(&[0.5, 0.95, 0.6])];
        // 同じ文字で確定 → 確認済み
        let before = w.edit_line(0, 0, 0, "a").unwrap();
        assert!(w.docs[0].pages[0].lines[0].reviewed && !w.docs[0].pages[0].lines[0].edited);
        w.restore_line(0, 0, 0, &before);
        assert_eq!(w.docs[0].review_count(80), 2);
        // 直す → 修正済み。元に戻す
        w.edit_line(0, 0, 2, "b");
        assert!(w.docs[0].pages[0].lines[2].edited);
        w.revert_line(0, 0, 2);
        assert_eq!(w.docs[0].pages[0].lines[2].text, "a");
        // Space：確からしさの高い行は変えない
        assert!(!w.toggle_reviewed(0, 0, 1));
        assert!(w.toggle_reviewed(0, 0, 0));
        assert_eq!(w.docs[0].review_count(80), 1);
    }

    #[test]
    fn next_review_wraps_across_pages() {
        let mut w = Workspace::default();
        w.add(vec![("a.pdf".into(), vec![1])]);
        w.docs[0].pages = vec![page(&[0.5, 0.9]), page_of(1, vec![line("x", 0.9, 0), line("y", 0.4, 1)])];
        assert_eq!(w.next_review(), Some((0, 0)));
        w.selected_line = Some(0);
        assert_eq!(w.next_review(), Some((1, 1)));
        w.selected_page = 1;
        w.selected_line = Some(1);
        assert_eq!(w.next_review(), Some((0, 0)));
    }

    #[test]
    fn reread_replaces_one_page_and_can_be_undone() {
        let mut w = Workspace::default();
        w.add(vec![("a.pdf".into(), vec![1])]);
        w.docs[0].pages = vec![page(&[0.9]), page_of(1, vec![line("old", 1.0, 0)])];
        assert!(w.mark_reread(5, 0, 1, "画像として読み直しました".into()));
        let fresh = page_of(1, vec![line("new", 0.9, 0)]);
        let out = w.apply(&job_view(true, vec![done(vec![fresh])]), 1000);
        let done = out.reread.unwrap().unwrap();
        assert_eq!((done.label.as_str(), done.previous.lines[0].text.as_str()), ("画像として読み直しました", "old"));
        assert_eq!(out.changed, vec![(w.docs[0].id, 1)]);
        assert_eq!(w.docs[0].pages[1].lines[0].text, "new");
        assert_eq!(w.docs[0].pages.len(), 2);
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
