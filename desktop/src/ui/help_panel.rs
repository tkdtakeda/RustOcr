//! 脇のパネル：取扱説明書。読みながら操作できるよう、画面を隠さない脇に出す。
//! 章は一度に 1 つだけ開く（スクロールせずに目次が見える）。中身は help.rs。

use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::app_view::AppView;
use crate::help::{self, Block, Chapter};
use crate::icons::Fa;
use crate::theme::Palette;

impl AppView {
    pub(super) fn render_help(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.help_open;
        let mut groups = Vec::new();
        for group in help::groups() {
            groups.push(
            v_flex()
                .child(
                    div()
                        .px_3()
                        .pt_3()
                        .pb_1()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(Palette::text_muted())
                        .child(group),
                )
                .children({
                    let mut list = Vec::new();
                    for c in help::CHAPTERS.iter().filter(|c| c.group == group) {
                        list.push(chapter(c, open == c.id, cx));
                    }
                    list
                }),
            );
        }
        v_flex().children(groups)
    }
}

fn chapter(c: &'static Chapter, open: bool, cx: &mut Context<AppView>) -> impl IntoElement + use<> {
    v_flex()
        .border_b_1()
        .border_color(Palette::border_soft())
        .child(
            h_flex()
                .id(c.id)
                .px_3()
                .py_2()
                .gap_2()
                .cursor_pointer()
                .text_sm()
                .map(|h| if open { h.bg(Palette::primary_weak()).text_color(Palette::primary_strong()) } else { h })
                .hover(|s| s.bg(Palette::primary_weak()))
                .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(c.title))
                .child(Icon::from(if open { Fa::ChevronDown } else { Fa::ChevronRight }).xsmall().text_color(Palette::text_faint()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.help_open = if open { "" } else { c.id };
                    cx.notify();
                })),
        )
        .when(open, |el| el.child(v_flex().px_3().pb_3().pt_1().gap_2().text_sm().children(c.blocks.iter().map(block))))
}

fn block(b: &'static Block) -> AnyElement {
    match b {
        Block::P(text) => div().child(*text).into_any_element(),
        Block::Steps(steps) => v_flex()
            .gap_2()
            .children(steps.iter().enumerate().map(|(i, s)| {
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .flex_none()
                            .size(px(20.))
                            .rounded_full()
                            .bg(Palette::primary())
                            .text_color(Palette::raised())
                            .text_xs()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(format!("{}", i + 1)),
                    )
                    .child(div().flex_1().min_w_0().child(*s))
            }))
            .into_any_element(),
        Block::Table(rows) => v_flex()
            .gap_2()
            .children(rows.iter().map(|(head, body)| {
                v_flex()
                    .pl_2()
                    .border_l_2()
                    .border_color(Palette::primary_soft())
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(*head))
                    .child(div().text_color(Palette::text_muted()).child(*body))
            }))
            .into_any_element(),
        Block::Keys(rows) => v_flex()
            .gap_1()
            .children(rows.iter().map(|(keys, what)| {
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(h_flex().w(px(120.)).flex_none().flex_wrap().gap_1().children(keys.split_whitespace().map(kbd)))
                    .child(div().flex_1().min_w_0().child(*what))
            }))
            .into_any_element(),
    }
}

/// キーの札。
pub(super) fn kbd(key: &str) -> impl IntoElement {
    div()
        .px_1()
        .rounded_sm()
        .border_1()
        .border_color(Palette::border())
        .bg(Palette::surface())
        .text_xs()
        .child(key.to_string())
}
