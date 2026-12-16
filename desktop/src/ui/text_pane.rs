//! 右：読み取った文字。行ごとに確かめて、その場で直す（全文表示にも切り替えられる）。
//!
//! キーボード：↑↓ 行の移動 ／ Enter 直す ／ 直している間の Enter 確定して次の行へ・Shift+Enter 前の行へ
//!             Esc やめる ／ Space 確認済みにする ／ F8 次の要確認へ（ブラウザ版と同じ）

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::app_view::{AppView, CancelEdit, EDIT_CONTEXT, EditLine, Flash, LIST_CONTEXT, SelectNextLine, SelectPrevLine, TextMode, ToggleReviewed};
use super::help_panel::kbd;
use super::toast::ToastKind;
use crate::export;
use crate::icons::Fa;
use crate::model::LineSnapshot;
use crate::ocr_service::LineView;
use crate::undo::Change;
use crate::theme::Palette;

impl AppView {
    // ── 選ぶ ──

    pub(super) fn select_line(&mut self, line: usize, cx: &mut Context<Self>) {
        self.model.selected_line = Some(line);
        if let Some(pos) = self.shown_lines(cx).iter().position(|(i, _)| *i == line) {
            self.lines_scroll.scroll_to_item(pos);
        }
        cx.notify();
    }

    /// 探す欄で絞った後の行（元の行番号つき）。
    fn shown_lines(&self, cx: &App) -> Vec<(usize, LineView)> {
        let query = self.search.read(cx).value().to_string();
        let lines = self.model.current_page().map(|p| p.lines.clone()).unwrap_or_default();
        lines.into_iter().enumerate().filter(|(_, l)| query.is_empty() || l.text.contains(query.as_str())).collect()
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let shown = self.shown_lines(cx);
        if shown.is_empty() {
            return;
        }
        let here = self.model.selected_line.and_then(|l| shown.iter().position(|(i, _)| *i == l));
        let next = match here {
            Some(p) => (p as isize + delta).clamp(0, shown.len() as isize - 1) as usize,
            None => 0,
        };
        self.select_line(shown[next].0, cx);
    }

    /// 次の「要確認」の行へ（ページをまたぐ）。
    pub(super) fn goto_next_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.goto_next_review_from_toast(cx) {
            self.lines_focus.focus(window, cx);
        }
    }

    /// 次の要確認を選ぶ（ファイルもまたぐ）。見つかれば true。
    pub(super) fn goto_next_review_from_toast(&mut self, cx: &mut Context<Self>) -> bool {
        self.commit_edit(cx);
        let threshold = self.model.settings.review_threshold;
        // いまのファイルに無ければ、要確認のある次のファイルへ移る
        if self.model.next_review().is_none()
            && let Some(start) = self.model.selected_doc
        {
            let n = self.model.docs.len();
            if let Some(next) = (1..n).map(|k| (start + k) % n).find(|&i| self.model.docs[i].review_count(threshold) > 0) {
                self.model.select_doc(next);
            }
        }
        match self.model.next_review() {
            Some((page, line)) => {
                self.model.selected_page = page;
                self.text_mode = TextMode::Lines;
                self.select_line(line, cx);
                true
            }
            None => {
                self.show_toast(ToastKind::Info, "要確認の行はありません".into(), cx);
                false
            }
        }
    }

    // ── 直す ──

    fn start_edit(&mut self, line: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.model.current_page().and_then(|p| p.lines.get(line)).map(|l| l.text.clone()) else { return };
        self.select_line(line, cx);
        self.editing = Some(line);
        self.edit_input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        cx.notify();
    }

    /// 直した文字を確定する（同じ文字なら「確かめた」）。光らせて反映を知らせる。
    pub(super) fn commit_edit(&mut self, cx: &mut Context<Self>) {
        let Some(line) = self.editing.take() else { return };
        let Some(doc) = self.model.selected_doc else { return };
        let page = self.model.selected_page;
        let text = self.edit_input.read(cx).value().to_string();
        if let Some(before) = self.model.edit_line(doc, page, line, &text) {
            let label = if before.text == text { format!("{} 行目を確認済みにする", line + 1) } else { format!("{} 行目の修正", line + 1) };
            self.record_line(doc, page, line, before, label);
            self.flash(Flash::Line { doc, page, line }, cx);
        }
        cx.notify();
    }

    pub(super) fn commit_and_move(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(line) = self.editing else { return };
        self.commit_edit(cx);
        let total = self.model.current_page().map_or(0, |p| p.lines.len());
        let next = line as isize + delta;
        if next >= 0 && (next as usize) < total {
            self.start_edit(next as usize, window, cx);
        } else {
            self.lines_focus.focus(window, cx);
        }
    }

    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.lines_focus.focus(window, cx);
        cx.notify();
    }

    fn toggle_reviewed(&mut self, line: usize, cx: &mut Context<Self>) {
        let Some(doc) = self.model.selected_doc else { return };
        let page = self.model.selected_page;
        let before = self.model.docs.get(doc).and_then(|d| d.pages.get(page)).and_then(|p| p.lines.get(line)).map(LineSnapshot::of);
        if let Some(before) = before.filter(|_| self.model.toggle_reviewed(doc, page, line)) {
            let label = if before.reviewed { "確認済みを外す" } else { "確認済みにする" };
            self.record_line(doc, page, line, before, format!("{} 行目を{label}", line + 1));
            self.flash(Flash::Line { doc, page, line }, cx);
        }
    }

    /// 1 行の変更を元に戻せるよう積む（変わっていなければ積まない）。
    fn record_line(&mut self, doc: usize, page: usize, line: usize, before: LineSnapshot, label: String) -> Option<u64> {
        let d = self.model.docs.get(doc)?;
        let p = d.pages.get(page)?;
        let after = LineSnapshot::of(p.lines.get(line)?);
        if after == before {
            return None;
        }
        let change = Change::Line { doc: d.id, page: p.index, line, before, after };
        Some(self.record(label, change))
    }

    /// 元の読み取りに戻す（「直した文字に戻す」で取り消せる）。
    fn revert_line(&mut self, line: usize, cx: &mut Context<Self>) {
        let Some(doc) = self.model.selected_doc else { return };
        let page = self.model.selected_page;
        let Some(before) = self.model.revert_line(doc, page, line) else { return };
        self.flash(Flash::Line { doc, page, line }, cx);
        if let Some(id) = self.record_line(doc, page, line, before, format!("{} 行目を元の読み取りに戻す", line + 1)) {
            self.show_undo_toast(format!("{} 行目を元の読み取りに戻しました", line + 1), id, cx);
        }
    }

    // ── 描画 ──

    pub(super) fn render_text_pane(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let threshold = self.model.settings.review_threshold;
        let page = self.model.current_page().cloned();
        let doc = self.model.current_doc().cloned();
        let review = doc.as_ref().map_or(0, |d| d.review_count(threshold));
        let has_result = doc.as_ref().is_some_and(|d| d.has_result());
        let n = page.as_ref().map_or(0, |p| p.lines.len());
        let mode = self.text_mode;
        v_flex()
            .w(relative(0.32))
            .min_w(px(320.))
            .max_w(px(440.))
            .h_full()
            .flex_none()
            .bg(Palette::raised())
            .child(
                h_flex()
                    .h(px(44.))
                    .px_3()
                    .gap_2()
                    .border_b_1()
                    .border_color(Palette::border_soft())
                    .text_sm()
                    .child(Icon::from(Fa::AlignLeft).small().text_color(Palette::primary()))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("読み取った文字 {n} 行")))
                    .map(|row| {
                        if review > 0 {
                            row.child(
                                Button::new("next-review")
                                    .xsmall()
                                    .warning()
                                    .icon(Fa::TriangleExclamation)
                                    .label(format!("要確認 {review}"))
                                    .tooltip("次の要確認の行へ（F8）")
                                    .on_click(cx.listener(|this, _, window, cx| this.goto_next_review(window, cx))),
                            )
                        } else if has_result {
                            row.child(badge(Fa::Check, "要確認なし", Palette::ok(), Palette::ok_weak()))
                        } else {
                            row
                        }
                    })
                    .child(div().flex_1())
                    .child(
                        h_flex()
                            .child(mode_button("mode-lines", "行ごと", mode == TextMode::Lines, cx, TextMode::Lines))
                            .child(mode_button("mode-full", "全文", mode == TextMode::Full, cx, TextMode::Full)),
                    )
                    .child(
                        Button::new("copy")
                            .small()
                            .ghost()
                            .icon(Fa::Copy)
                            .tooltip("このファイルの文字をコピー")
                            .disabled(!has_result)
                            .on_click(cx.listener(|this, _, _, cx| this.copy_current(cx))),
                    ),
            )
            .map(|pane| match mode {
                TextMode::Lines => pane
                    .child(
                        div()
                            .p_2()
                            .border_b_1()
                            .border_color(Palette::border_soft())
                            .child(Input::new(&self.search).small().prefix(Icon::from(Fa::MagnifyingGlass).small().text_color(Palette::text_faint()))),
                    )
                    .child(self.render_lines(cx))
                    .child(key_hints(self.editing.is_some())),
                TextMode::Full => pane.child(self.render_full_text(doc.as_ref())),
            })
    }

    fn render_full_text(&self, doc: Option<&crate::model::Doc>) -> impl IntoElement {
        let text = doc.filter(|d| d.has_result()).map(|d| export::text_of(d, &self.model.settings));
        v_flex()
            .id("full-text")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_3()
            .gap_3()
            .map(|v| match text {
                Some(t) => v
                    .child(div().text_sm().whitespace_normal().children(t.lines().map(|l| div().min_h(px(18.)).child(l.replace('\t', "    ")))))
                    .child(div().text_xs().text_color(Palette::text_faint()).child("全文は確認用です。直すときは「行ごと」に切り替えてください。区切り方は「読み取り設定 > 出力のまとめ方」で変えられます。")),
                None => v.child(div().text_sm().text_color(Palette::text_muted()).child("読み取ると、ここに全文が出ます")),
            })
    }

    fn render_lines(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let threshold = self.model.settings.review_threshold;
        let selected = self.model.selected_line;
        let doc = self.model.selected_doc.unwrap_or(usize::MAX);
        let page_pos = self.model.selected_page;
        let shown = self.shown_lines(cx);
        let total = self.model.current_page().map_or(0, |p| p.lines.len());
        let empty_text = match (self.model.current_doc(), total) {
            (None, _) => "ファイルを入れて読み取ると、ここに文字が 1 行ずつ出ます",
            (Some(d), 0) if d.has_result() => "このページでは文字が見つかりませんでした。字が小さい・薄い場合は「読み取り設定」で「精度優先」にして読み直してください",
            (Some(_), 0) => "読み取ると、ここに文字が 1 行ずつ出ます",
            _ => "探している文字は見つかりませんでした",
        };
        let editing = self.editing;
        let mut prev_row = None;
        v_flex()
            .id("lines")
            // 直している間は一覧のキー（Space・↑↓・Enter）を外す。入力欄の中で文字として使えるように。
            .when(self.editing.is_none(), |el| el.key_context(LIST_CONTEXT))
            .track_focus(&self.lines_focus)
            .on_action(cx.listener(|this, _: &SelectPrevLine, _, cx| this.move_selection(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNextLine, _, cx| this.move_selection(1, cx)))
            .on_action(cx.listener(|this, _: &EditLine, window, cx| {
                let line = this.model.selected_line.unwrap_or(0);
                this.start_edit(line, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleReviewed, _, cx| {
                if let Some(line) = this.model.selected_line {
                    this.toggle_reviewed(line, cx);
                }
            }))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.lines_scroll)
            .when(shown.is_empty(), |list| list.child(div().p_4().text_sm().text_color(Palette::text_muted()).child(empty_text)))
            .children(shown.into_iter().map(|(i, line)| {
                let warn = line.needs_review(threshold);
                let active = selected == Some(i);
                let row_start = prev_row.is_some_and(|r| r != line.row);
                prev_row = Some(line.row);
                let flashing = self.is_flashing(Flash::Line { doc, page: page_pos, line: i });
                let body: AnyElement = if editing == Some(i) {
                    div()
                        .flex_1()
                        .min_w_0()
                        .key_context(EDIT_CONTEXT)
                        .on_action(cx.listener(|this, _: &CancelEdit, window, cx| this.cancel_edit(window, cx)))
                        .child(Input::new(&self.edit_input).small())
                        .into_any_element()
                } else {
                    div().flex_1().min_w_0().child(line.text.clone()).into_any_element()
                };
                h_flex()
                    .id(("line", i))
                    .px_3()
                    .py(px(7.))
                    .gap_3()
                    .items_start()
                    .relative()
                    .border_b_1()
                    .border_color(Palette::border_soft())
                    // 表の行の変わり目を少し太い線で示す（同じ行の項目のまとまりが分かるように）
                    .when(row_start, |r| r.border_t_1().border_color(Palette::border()))
                    .cursor_pointer()
                    .map(|row| match (flashing, active, warn) {
                        (true, _, _) => row.bg(Palette::ok_weak()).child(stripe(Palette::ok())),
                        (false, true, _) => row.bg(Palette::primary_weak()).child(stripe(Palette::primary())),
                        (false, false, true) => row.bg(Palette::warn_weak()).child(stripe(Palette::warn())),
                        _ => row.hover(|s| s.bg(Palette::surface())),
                    })
                    .child(div().w(px(28.)).pt(px(2.)).text_xs().text_color(Palette::text_faint()).child(format!("{}", i + 1)))
                    .child(body)
                    .child(self.line_tags(i, &line, threshold, cx))
                    .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                        if this.editing.is_some_and(|l| l == i) {
                            return;
                        }
                        this.commit_edit(cx);
                        if e.click_count() >= 2 {
                            this.start_edit(i, window, cx);
                        } else {
                            this.lines_focus.focus(window, cx);
                            this.select_line(i, cx);
                        }
                    }))
            }))
    }

    /// 行の右端の札：要確認（押すと確認済み）・修正済み（元に戻す）・確認済み。
    fn line_tags(&self, i: usize, line: &LineView, threshold: u8, cx: &mut Context<Self>) -> impl IntoElement {
        let percent = (line.score * 100.0).round();
        h_flex()
            .gap_1()
            .flex_none()
            .map(|tags| {
                if line.edited {
                    let orig = line.orig.clone();
                    tags.child(badge(Fa::Pen, "修正済み", Palette::primary(), Palette::primary_weak())).child(
                        Button::new(("revert", i))
                            .xsmall()
                            .ghost()
                            .icon(Fa::ArrowRotateLeft)
                            .tooltip(format!("元の読み取り「{orig}」に戻す"))
                            .on_click(cx.listener(move |this, _, _, cx| this.revert_line(i, cx))),
                    )
                } else if line.needs_review(threshold) {
                    tags.child(
                        Button::new(("review", i))
                            .xsmall()
                            .warning()
                            .icon(Fa::TriangleExclamation)
                            .label(format!("要確認 {percent}%"))
                            .tooltip(format!("確からしさ {percent}%（基準 {threshold}% 未満）。正しければ押すか Space で確認済みにします"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select_line(i, cx);
                                this.toggle_reviewed(i, cx);
                            })),
                    )
                } else if line.reviewed && line.is_low(threshold) {
                    tags.child(
                        div()
                            .id(("reviewed", i))
                            .cursor_pointer()
                            .child(badge(Fa::Check, "確認済み", Palette::ok(), Palette::ok_weak()))
                            .on_click(cx.listener(move |this, _, _, cx| this.toggle_reviewed(i, cx))),
                    )
                } else {
                    tags
                }
            })
    }
}

/// いま使えるキーだけを出す（覚えることを減らす）。直している間は、確定・やめるのキーに切り替える。
fn key_hints(editing: bool) -> impl IntoElement {
    let keys: &[(&str, &str)] = if editing {
        &[("Enter", "確定して次へ"), ("Shift+Enter", "前へ"), ("Esc", "やめる")]
    } else {
        &[("↑↓", "移動"), ("Enter", "直す"), ("Space", "確認済み"), ("F8", "次の要確認")]
    };
    h_flex()
        .px_3()
        .py_1()
        .gap_3()
        .flex_wrap()
        .border_t_1()
        .border_color(Palette::border_soft())
        .text_xs()
        .text_color(Palette::text_muted())
        .children(keys.iter().map(|(k, what)| h_flex().gap_1().child(kbd(k)).child(*what)))
}

fn mode_button(id: &'static str, label: &'static str, on: bool, cx: &mut Context<AppView>, mode: TextMode) -> impl IntoElement {
    Button::new(id)
        .xsmall()
        .label(label)
        .map(|b| if on { b.primary() } else { b.ghost() })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.commit_edit(cx);
            this.text_mode = mode;
            cx.notify();
        }))
}

/// 小さな札（色だけでなく、アイコンと文字でも区別する）。
pub(super) fn badge(icon: Fa, text: &'static str, fg: Hsla, bg: Hsla) -> impl IntoElement {
    h_flex()
        .gap_1()
        .px_2()
        .rounded_full()
        .bg(bg)
        .text_xs()
        .text_color(fg)
        .child(Icon::from(icon).xsmall())
        .child(text)
}

/// 行の左端の色の帯（選択中・要確認を、色だけでなく形でも示す）。
pub(super) fn stripe(color: Hsla) -> impl IntoElement {
    div().absolute().left_0().top_0().bottom_0().w(px(3.)).bg(color)
}
