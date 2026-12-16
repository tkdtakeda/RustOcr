//! 元に戻す・やり直す（Ctrl+Z / Ctrl+Y）。
//!
//! 操作ごとに「前」と「後」を 1 件として積む。戻すときは「前」に、やり直すときは「後」に置き換えるだけなので、
//! 新しい種類の操作も `Change` に 1 つ足せば済む。ファイルは番号（DocId）で指すので、外したり戻したりしても崩れない。

use crate::history::Record;
use crate::model::{Doc, DocId, LineSnapshot, Workspace};
use crate::ocr_service::PageView;
use crate::settings::Settings;

/// 積んでおく数の上限（古いものから捨てる）。
const LIMIT: usize = 200;

/// 1 回の操作の前後。
#[derive(Debug, Clone)]
pub enum Change {
    /// 1 行の文字・確認済み。`page` はページ番号（`PageView::index`）。
    Line { doc: DocId, page: usize, line: usize, before: LineSnapshot, after: LineSnapshot },
    /// 1 ページの読み直し（向き・傾き・画像として）。
    Page { doc: DocId, before: Box<PageView>, after: Box<PageView> },
    /// ファイルを一覧から外した（元の位置つき）。
    RemoveDocs { removed: Vec<(usize, Doc)> },
    Settings { before: Box<Settings>, after: Box<Settings> },
    /// 読み取りの履歴を消した。
    Log { before: Vec<Record>, after: Vec<Record> },
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub id: u64,
    /// 何をしたか（「3 行目の修正」など）。戻したときの知らせに使う。
    pub label: String,
    change: Change,
}

#[derive(Debug, Default)]
pub struct UndoStack {
    done: Vec<Entry>,
    undone: Vec<Entry>,
    next: u64,
}

impl UndoStack {
    /// 操作を積む。やり直しの候補は消える（新しい操作で枝分かれさせない）。番号を返す。
    pub fn push(&mut self, label: impl Into<String>, change: Change) -> u64 {
        self.next += 1;
        self.done.push(Entry { id: self.next, label: label.into(), change });
        if self.done.len() > LIMIT {
            self.done.remove(0);
        }
        self.undone.clear();
        self.next
    }

    /// いちばん新しい操作の番号（知らせの「元に戻す」が、まだその操作を指しているか確かめる）。
    pub fn top_id(&self) -> Option<u64> {
        self.done.last().map(|e| e.id)
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// 次に戻す操作の名前。
    pub fn undo_label(&self) -> Option<&str> {
        self.done.last().map(|e| e.label.as_str())
    }

    /// 次にやり直す操作の名前。
    pub fn redo_label(&self) -> Option<&str> {
        self.undone.last().map(|e| e.label.as_str())
    }
}

/// 戻した・やり直したあと、画面が整えること。
#[derive(Debug, Default)]
pub struct Effect {
    pub label: String,
    /// 中身が変わったページ（画像を作り直す）。
    pub pages: Vec<(DocId, usize)>,
    /// ファイルの並びが変わった。
    pub docs: bool,
    pub settings: bool,
    pub log: bool,
    /// 変わった場所（そこを表示して光らせ、何が戻ったか目で分かるようにする）。
    pub focus: Option<Focus>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Focus {
    pub doc: DocId,
    /// ページの位置（`Doc::pages` の何番目か）。
    pub page: usize,
    pub line: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Undo,
    Redo,
}

impl Workspace {
    /// 操作を積む（番号を返す）。
    pub fn record(&mut self, label: impl Into<String>, change: Change) -> u64 {
        self.undo.push(label, change)
    }

    pub fn undo(&mut self) -> Option<Effect> {
        let mut entry = self.undo.done.pop()?;
        let effect = self.apply_change(&mut entry, Way::Undo);
        self.undo.undone.push(entry);
        Some(effect)
    }

    pub fn redo(&mut self) -> Option<Effect> {
        let mut entry = self.undo.undone.pop()?;
        let effect = self.apply_change(&mut entry, Way::Redo);
        self.undo.done.push(entry);
        Some(effect)
    }

    fn apply_change(&mut self, entry: &mut Entry, way: Way) -> Effect {
        let mut effect = Effect { label: entry.label.clone(), ..Effect::default() };
        let undo = way == Way::Undo;
        match &mut entry.change {
            Change::Line { doc, page, line, before, after } => {
                let snap = if undo { before } else { after };
                if let Some((di, pos)) = self.page_position(*doc, *page) {
                    self.restore_line(di, pos, *line, snap);
                    effect.focus = Some(Focus { doc: *doc, page: pos, line: Some(*line) });
                }
            }
            Change::Page { doc, before, after } => {
                let page = if undo { before } else { after };
                if let Some(pos) = self.replace_page(*doc, page.as_ref().clone()) {
                    effect.pages.push((*doc, pos));
                    effect.focus = Some(Focus { doc: *doc, page: pos, line: None });
                }
            }
            Change::RemoveDocs { removed } => {
                if undo {
                    self.restore_docs(removed.clone());
                } else {
                    // 戻した後に読み取った結果も含めて外し直す（次に戻すとき、その結果ごと戻る）
                    let ids: Vec<DocId> = removed.iter().map(|(_, d)| d.id).collect();
                    *removed = self.remove_docs(&ids);
                }
                effect.docs = true;
            }
            Change::Settings { before, after } => {
                self.settings = if undo { before } else { after }.as_ref().clone();
                self.reapply_filters();
                effect.settings = true;
            }
            Change::Log { before, after } => {
                self.log = if undo { before } else { after }.clone();
                effect.log = true;
            }
        }
        effect
    }

    /// ファイルの番号とページ番号から、いまの並びでの位置を探す。
    fn page_position(&self, doc: DocId, page: usize) -> Option<(usize, usize)> {
        let di = self.index_of(doc)?;
        let pos = self.docs[di].pages.iter().position(|p| p.index == page)?;
        Some((di, pos))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{line, page_of};

    fn workspace() -> Workspace {
        let mut w = Workspace::default();
        w.add(vec![("a.png".into(), vec![1]), ("b.png".into(), vec![2]), ("c.png".into(), vec![3])]);
        w.docs[1].pages = vec![page_of(0, vec![line("あ", 0.5, 0), line("い", 0.9, 1)])];
        w
    }

    #[test]
    fn undo_and_redo_a_line_edit() {
        let mut w = workspace();
        let id = w.docs[1].id;
        let before = w.edit_line(1, 0, 0, "直した").unwrap();
        let after = LineSnapshot::of(&w.docs[1].pages[0].lines[0]);
        w.record("1 行目の修正", Change::Line { doc: id, page: 0, line: 0, before, after });
        assert!(w.undo.can_undo());
        let effect = w.undo().unwrap();
        assert_eq!(w.docs[1].pages[0].lines[0].text, "あ");
        assert_eq!(effect.focus, Some(Focus { doc: id, page: 0, line: Some(0) }));
        assert!(w.undo.can_redo());
        w.redo().unwrap();
        assert_eq!(w.docs[1].pages[0].lines[0].text, "直した");
        assert!(w.undo().is_some() && w.undo().is_none(), "積んだ分だけ戻せる");
    }

    #[test]
    fn removing_files_keeps_ids_and_positions() {
        let mut w = workspace();
        let (a, b, c) = (w.docs[0].id, w.docs[1].id, w.docs[2].id);
        w.selected_doc = Some(1);
        let removed = w.remove_docs(&[b]);
        assert_eq!(w.docs.iter().map(|d| d.id).collect::<Vec<_>>(), vec![a, c]);
        assert_eq!(w.selected_doc, Some(1), "外したら隣を選ぶ");
        w.record("「b.png」を外す", Change::RemoveDocs { removed });
        w.undo().unwrap();
        assert_eq!(w.docs.iter().map(|d| d.id).collect::<Vec<_>>(), vec![a, b, c]);
        assert_eq!(w.selected_doc, Some(1));
        assert_eq!(w.docs[1].pages[0].lines.len(), 2, "結果ごと戻る");
        w.redo().unwrap();
        assert_eq!(w.docs.len(), 2);
    }

    #[test]
    fn line_undo_finds_the_file_after_others_were_removed() {
        let mut w = workspace();
        let id = w.docs[1].id;
        let before = w.edit_line(1, 0, 1, "う").unwrap();
        let after = LineSnapshot::of(&w.docs[1].pages[0].lines[1]);
        w.record("2 行目の修正", Change::Line { doc: id, page: 0, line: 1, before, after });
        // 前のファイルを外しても（番号は変わらないので）正しい行を戻せる。外したことは記録しない想定
        let first = w.docs[0].id;
        w.remove_docs(&[first]);
        w.undo().unwrap();
        assert_eq!(w.docs[0].pages[0].lines[1].text, "い");
    }

    #[test]
    fn new_change_clears_redo() {
        let mut w = workspace();
        let settings = Box::new(w.settings.clone());
        let mut changed = w.settings.clone();
        changed.review_threshold = 90;
        w.settings = changed.clone();
        w.record("設定の変更", Change::Settings { before: settings.clone(), after: Box::new(changed) });
        w.undo().unwrap();
        assert_eq!(w.settings.review_threshold, 80);
        w.record("履歴を消す", Change::Log { before: vec![], after: vec![] });
        assert!(!w.undo.can_redo());
    }
}
