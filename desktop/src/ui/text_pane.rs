//! 右：読み取った文字の一覧。探す欄（日本語入力の確認も兼ねる）と、全部をコピー。

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::app_view::{AppView, CopyAll};
use crate::icons::Fa;
use crate::model::REVIEW_THRESHOLD;
use crate::theme::Palette;

impl AppView {
    pub(super) fn render_text_pane(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.search.read(cx).value().to_string();
        let selected = self.model.selected_line;
        let lines = self.model.current_page().map(|p| p.lines.clone()).unwrap_or_default();
        let review = lines.iter().filter(|l| l.score < REVIEW_THRESHOLD).count();
        let shown: Vec<(usize, &crate::ocr_service::LineView)> =
            lines.iter().enumerate().filter(|(_, l)| query.is_empty() || l.text.contains(query.as_str())).collect();
        let empty_text = if lines.is_empty() {
            "読み取ると、ここに文字が 1 行ずつ出ます"
        } else {
            "探している文字は見つかりませんでした"
        };
        v_flex()
            .w(px(420.))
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
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("読み取った文字 {} 行", lines.len())))
                    .when(review > 0, |row| {
                        row.child(
                            h_flex()
                                .gap_1()
                                .px_2()
                                .rounded_full()
                                .bg(Palette::warn_weak())
                                .text_xs()
                                .text_color(Palette::warn())
                                .child(Icon::from(Fa::TriangleExclamation).xsmall())
                                .child(format!("要確認 {review}")),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        Button::new("copy")
                            .small()
                            .ghost()
                            .icon(Fa::Copy)
                            .label("コピー")
                            .tooltip("このページの文字をすべてコピー")
                            .disabled(lines.is_empty())
                            .on_click(cx.listener(|this, _, window, cx| this.copy_all(&CopyAll, window, cx))),
                    ),
            )
            .child(div().p_2().border_b_1().border_color(Palette::border_soft()).child(Input::new(&self.search).small().prefix(Icon::from(Fa::MagnifyingGlass).small().text_color(Palette::text_faint()))))
            .child(
                v_flex()
                    .id("lines")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.lines_scroll)
                    .when(shown.is_empty(), |list| {
                        list.child(div().p_4().text_sm().text_color(Palette::text_muted()).child(empty_text))
                    })
                    .children(shown.into_iter().map(|(i, line)| {
                        let warn = line.score < REVIEW_THRESHOLD;
                        let active = selected == Some(i);
                        h_flex()
                            .id(("line", i))
                            .px_3()
                            .py(px(7.))
                            .gap_3()
                            .items_start()
                            .relative()
                            .border_b_1()
                            .border_color(Palette::border_soft())
                            .cursor_pointer()
                            .map(|row| match (active, warn) {
                                (true, _) => row.bg(Palette::primary_weak()).child(stripe(Palette::primary())),
                                (false, true) => row.bg(Palette::warn_weak()).child(stripe(Palette::warn())),
                                _ => row.hover(|s| s.bg(Palette::surface())),
                            })
                            .child(div().w(px(28.)).text_xs().text_color(Palette::text_faint()).child(format!("{}", i + 1)))
                            .child(div().flex_1().min_w_0().child(line.text.clone()))
                            .when(warn, |row| {
                                row.child(
                                    div()
                                        .text_xs()
                                        .text_color(Palette::warn())
                                        .child(format!("{}%", (line.score * 100.0).round())),
                                )
                            })
                            .on_click(cx.listener(move |this, _, _, cx| this.select_line(i, cx)))
                    })),
            )
    }
}

/// 行の左端の色の帯（選択中・要確認を、色だけでなく形でも示す）。
pub(super) fn stripe(color: Hsla) -> impl IntoElement {
    div().absolute().left_0().top_0().bottom_0().w(px(3.)).bg(color)
}
