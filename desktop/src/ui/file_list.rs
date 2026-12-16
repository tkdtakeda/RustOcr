//! 左：受け付けたファイルの一覧（状態・行数・要確認の数）。↑↓ で選び、× か Delete で外す（元に戻せる）。

use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::tooltip::Tooltip;

use super::app_view::{AppView, FILES_CONTEXT, OpenFiles, RemoveDoc, SelectNextDoc, SelectPrevDoc};
use crate::icons::Fa;
use crate::model::{Doc, DocState};
use crate::theme::Palette;

impl AppView {
    pub(super) fn render_file_list(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.model.selected_doc;
        let count = self.model.docs.len();
        let threshold = self.model.settings.review_threshold;
        let running = self.model.is_running();
        let samples = self.model.sample_ids().len();
        v_flex()
            .id("file-list")
            .key_context(FILES_CONTEXT)
            .track_focus(&self.files_focus)
            .on_action(cx.listener(|this, _: &SelectPrevDoc, _, cx| this.step_doc(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNextDoc, _, cx| this.step_doc(1, cx)))
            .on_action(cx.listener(|this, _: &RemoveDoc, _, cx| this.remove_selected_doc(cx)))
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
                        let id = doc.id;
                        let remove = div()
                            .id(("remove", i))
                            .p_1()
                            .rounded_md()
                            .text_color(Palette::text_faint())
                            .cursor_pointer()
                            .hover(|s| s.bg(Palette::danger_weak()).text_color(Palette::danger()))
                            .child(Icon::from(Fa::Xmark).xsmall())
                            .tooltip(move |window, cx| {
                                Tooltip::new(if running { "読み取り中は外せません" } else { "一覧から外す（Delete）。Ctrl+Z で戻せます" }).build(window, cx)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.remove_docs(&[id], "", cx);
                            }));
                        file_row(i, doc, selected == Some(i), threshold, remove).on_click(cx.listener(move |this, _, window, cx| {
                            this.commit_edit(cx);
                            this.files_focus.focus(window, cx);
                            this.model.select_doc(i);
                            cx.notify();
                        }))
                    })),
            )
            // サンプルはファイルの並びに混ざるので、片付けるボタンも一覧のそばに置く。
            // 一覧（スクロールする）とは線で区切り、行の続きに見えないようにする
            .when(samples > 0, |list| {
                list.child(
                    h_flex().px_3().pt_2().border_t_1().border_color(Palette::border()).child(
                        Button::new("files-clear-samples")
                            .xsmall()
                            .ghost()
                            .icon(Fa::Broom)
                            .label(format!("サンプルだけを消す（{samples}）"))
                            .tooltip("自分で入れたファイルは残します。Ctrl+Z で戻せます")
                            .on_click(cx.listener(|this, _, _, cx| this.clear_samples(cx))),
                    ),
                )
            })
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

fn file_row(index: usize, doc: &Doc, selected: bool, threshold: u8, remove: impl IntoElement) -> Stateful<Div> {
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
        .group("file-row")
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
                        .when(doc.sample.is_some(), |row| {
                            row.child(Icon::from(Fa::FlaskVial).xsmall().text_color(Palette::text_faint()))
                        })
                        .child(div().flex_1().min_w_0().truncate().text_sm().child(doc.name.clone()))
                        // 読み取る前は札を出さない（全部同じ札が並ぶと、変化のある札が目に入りにくくなる）
                        .when(doc.state != DocState::Added, |row| {
                            row.child(
                                h_flex()
                                    .gap_1()
                                    .px_2()
                                    .rounded_full()
                                    .bg(bg)
                                    .text_xs()
                                    .text_color(color)
                                    .child(Icon::from(icon).xsmall())
                                    .child(badge),
                            )
                        }),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().min_w_0().text_xs().text_color(Palette::text_muted()).truncate().child(detail))
                        // × は選んでいる行とマウスを乗せた行にだけ出す（並びを静かに保つ）
                        .child(div().map(|d| if selected { d } else { d.invisible().group_hover("file-row", |s| s.visible()) }).child(remove)),
                ),
        )
}
