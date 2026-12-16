//! 左：受け付けたファイルの一覧（状態・行数・要確認の数）。

use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::app_view::{AppView, OpenFiles};
use crate::icons::Fa;
use crate::model::{Doc, DocState};
use crate::theme::Palette;

impl AppView {
    pub(super) fn render_file_list(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.model.selected_doc;
        let count = self.model.docs.len();
        let threshold = self.model.settings.review_threshold;
        v_flex()
            .w(px(260.))
            .h_full()
            .flex_none()
            .border_r_1()
            .border_color(Palette::border())
            .bg(Palette::surface())
            .child(
                h_flex()
                    .h(px(44.))
                    .px_3()
                    .gap_2()
                    .border_b_1()
                    .border_color(Palette::border_soft())
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(Icon::from(Fa::FolderOpen).small().text_color(Palette::primary()))
                    .child(format!("ファイル {count} 件")),
            )
            .child(
                v_flex()
                    .id("files")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(self.model.docs.iter().enumerate().map(|(i, doc)| {
                        file_row(i, doc, selected == Some(i), threshold).on_click(cx.listener(move |this, _, _, cx| {
                            this.model.select_doc(i);
                            cx.notify();
                        }))
                    })),
            )
            .child(
                div()
                    .id("add-hint")
                    .m_3()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_dashed()
                    .border_color(Palette::border())
                    .text_xs()
                    .text_color(Palette::text_muted())
                    .cursor_pointer()
                    .hover(|s| s.bg(Palette::primary_weak()).border_color(Palette::primary()))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(Icon::from(Fa::FileImport).small())
                            .child("追加：ドロップ・Ctrl+V・クリック"),
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.open_files(&OpenFiles, window, cx))),
            )
    }
}

fn file_row(index: usize, doc: &Doc, selected: bool, threshold: u8) -> Stateful<Div> {
    let review = doc.review_count(threshold);
    let (icon, color, bg) = match doc.state {
        DocState::Done if review > 0 => (Fa::TriangleExclamation, Palette::warn(), Palette::warn_weak()),
        DocState::Done => (Fa::CircleCheck, Palette::ok(), Palette::ok_weak()),
        DocState::Failed => (Fa::CircleXmark, Palette::danger(), Palette::danger_weak()),
        DocState::Running | DocState::Queued => (Fa::HourglassHalf, Palette::primary(), Palette::primary_weak()),
        _ => (Fa::Image, Palette::text_muted(), Palette::surface()),
    };
    let badge = match doc.state {
        DocState::Done if review > 0 => format!("要確認 {review}"),
        state => state.label().to_string(),
    };
    let detail = match (&doc.error, doc.state) {
        (Some(e), _) => e.clone(),
        (None, DocState::Done) => format!("{} KB・{} 頁・{} 行", doc.size / 1024, doc.pages.len(), doc.line_count()),
        _ => format!("{} KB", doc.size.div_ceil(1024)),
    };
    div()
        .id(("file", index))
        .px_3()
        .py_2()
        .relative()
        .border_b_1()
        .border_color(Palette::border_soft())
        .cursor_pointer()
        .map(|row| {
            if selected {
                row.bg(Palette::raised()).child(super::text_pane::stripe(Palette::primary()))
            } else {
                row.hover(|s| s.bg(Palette::primary_weak()))
            }
        })
        .child(
            v_flex()
                .gap_1()
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().min_w_0().truncate().text_sm().child(doc.name.clone()))
                        .child(
                            h_flex()
                                .gap_1()
                                .px_2()
                                .rounded_full()
                                .bg(bg)
                                .text_xs()
                                .text_color(color)
                                .child(Icon::from(icon).xsmall())
                                .child(badge),
                        ),
                )
                .child(div().text_xs().text_color(Palette::text_muted()).truncate().child(detail)),
        )
}
