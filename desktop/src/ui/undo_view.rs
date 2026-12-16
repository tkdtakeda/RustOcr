//! 元に戻す・やり直すを画面につなぐ（Ctrl+Z / Ctrl+Y・上部の ↶ ↷・知らせの「元に戻す」）。
//!
//! 戻したら、その場所を表示して光らせる（何が戻ったか目で確かめられるように）。

use gpui_kit::*;

use super::app_view::{AppView, Flash, TextMode};
use super::toast::{ToastAction, ToastKind};
use crate::history;
use crate::undo::{Change, Effect};

impl AppView {
    /// 操作を積む。前の知らせの「元に戻す」は、もう最新の操作を指さないので外す。
    pub(super) fn record(&mut self, label: impl Into<String>, change: Change) -> u64 {
        if let Some(toast) = self.toast.as_mut().filter(|t| t.action.as_ref().is_some_and(|a| a.undo)) {
            toast.action = None;
        }
        self.model.record(label, change)
    }

    /// 「元に戻す」付きの知らせ。押すと、その操作がまだ最新なら戻す。
    pub(super) fn show_undo_toast(&mut self, text: String, id: u64, cx: &mut Context<Self>) {
        let action = ToastAction::undo("元に戻す", move |this, cx| {
            if this.model.undo.top_id() == Some(id) {
                this.undo(cx);
            } else {
                this.show_toast(ToastKind::Info, "後から別の操作をしたため、Ctrl+Z で順に戻してください".into(), cx);
            }
        });
        self.show_toast_with(ToastKind::Done, text, Some(action), cx);
    }

    pub(super) fn undo(&mut self, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        match self.model.undo() {
            Some(effect) => {
                let text = format!("元に戻しました：{}", effect.label);
                self.after_change(effect, cx);
                let action = ToastAction::new("やり直す", |this, cx| this.redo(cx));
                self.show_toast_with(ToastKind::Info, text, Some(action), cx);
            }
            None => self.show_toast(ToastKind::Info, "元に戻せる操作はありません".into(), cx),
        }
    }

    pub(super) fn redo(&mut self, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        match self.model.redo() {
            Some(effect) => {
                let text = format!("やり直しました：{}", effect.label);
                self.after_change(effect, cx);
                let action = ToastAction::new("元に戻す", |this, cx| this.undo(cx));
                self.show_toast_with(ToastKind::Info, text, Some(action), cx);
            }
            None => self.show_toast(ToastKind::Info, "やり直せる操作はありません".into(), cx),
        }
    }

    /// 戻した・やり直した後の後始末：画像・保存・表示する場所。
    fn after_change(&mut self, effect: Effect, cx: &mut Context<Self>) {
        self.editing = None;
        for key in &effect.pages {
            self.images.remove(key);
        }
        if effect.docs {
            for i in 0..self.model.docs.len() {
                self.cache_raw_image(i);
            }
        }
        self.refresh_images();
        if effect.settings {
            self.save_settings(cx);
        }
        if effect.log {
            self.save_log(cx);
        }
        if let Some(focus) = effect.focus
            && let Some(di) = self.model.index_of(focus.doc)
        {
            self.model.selected_doc = Some(di);
            self.model.selected_page = focus.page;
            self.model.selected_line = focus.line;
            if let Some(line) = focus.line {
                self.text_mode = TextMode::Lines;
                self.select_line(line, cx);
                self.flash(Flash::Line { doc: di, page: focus.page, line }, cx);
            }
        }
        cx.notify();
    }

    /// 履歴を保存する（失敗しても続けられる）。
    pub(super) fn save_log(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = history::save(&self.model.log) {
            self.show_toast(ToastKind::Warn, format!("履歴を保存できませんでした：{e}"), cx);
        }
        cx.notify();
    }

    /// 上部の ↶ ↷ の説明（何が戻るかを先に見せる）。
    pub(super) fn undo_hint(&self, redo: bool) -> String {
        let (label, key, verb) = if redo {
            (self.model.undo.redo_label(), "Ctrl+Y", "やり直す")
        } else {
            (self.model.undo.undo_label(), "Ctrl+Z", "元に戻す")
        };
        match label {
            Some(l) => format!("{verb}：{l}（{key}）"),
            None => format!("{verb}操作はありません（{key}）"),
        }
    }
}
