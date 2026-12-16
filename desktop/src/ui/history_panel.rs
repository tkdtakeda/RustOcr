//! 脇のパネル：読み取りの履歴（新しい順）。要約だけを出し、ファイルごとの内訳は押すと開く。
//! 「履歴を消す」は Ctrl+Z・知らせで戻せる。

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::app_view::AppView;
use super::text_pane::badge;
use crate::history::{self, Outcome, Record};
use crate::icons::Fa;
use crate::theme::Palette;
use crate::undo::Change;

impl AppView {
    pub(super) fn render_history(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let log = self.model.log.clone();
        v_flex().p_3().gap_2().map(|panel| {
            if log.is_empty() {
                return panel.child(
                    div()
                        .text_sm()
                        .text_color(Palette::text_muted())
                        .child("まだ記録はありません。読み取るたびに、いつ・何を・どの設定で読み取ったかがここに残ります（読み取った文字は残しません）。"),
                );
            }
            panel
                .child(div().text_xs().text_color(Palette::text_muted()).child(format!(
                    "新しい順に {} 件（最大 {} 件）。読み取った文字は残していません。",
                    log.len(),
                    history::MAX
                )))
                .children({
                    let mut cards = Vec::new();
                    for r in &log {
                        cards.push(self.history_card(r, cx));
                    }
                    cards
                })
                .child(
                    h_flex().pt_1().child(
                        Button::new("history-clear")
                            .small()
                            .danger()
                            .outline()
                            .icon(Fa::TrashCan)
                            .label("履歴を消す")
                            .tooltip("Ctrl+Z で戻せます")
                            .on_click(cx.listener(|this, _, _, cx| this.clear_log(cx))),
                    ),
                )
        })
    }

    fn history_card(&self, r: &Record, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let key = r.started_ms;
        let open = self.history_open.contains(&key);
        let (icon, text, fg, bg) = match r.outcome() {
            Outcome::Done => (Fa::Check, "完了", Palette::ok(), Palette::ok_weak()),
            Outcome::Failed => (Fa::CircleXmark, "失敗あり", Palette::danger(), Palette::danger_weak()),
            Outcome::Cancelled => (Fa::Stop, "中止", Palette::warn(), Palette::warn_weak()),
        };
        v_flex()
            .gap_1()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(Palette::border_soft())
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().text_sm().font_weight(FontWeight::SEMIBOLD).child(r.when()))
                    .child(badge(icon, text, fg, bg)),
            )
            .child(div().text_xs().child(r.summary()))
            .child(div().text_xs().text_color(Palette::text_muted()).child(r.options()))
            .child(
                h_flex()
                    .id(("history-files", key as u64))
                    .gap_1()
                    .text_xs()
                    .text_color(Palette::primary())
                    .cursor_pointer()
                    .child(Icon::from(if open { Fa::ChevronDown } else { Fa::ChevronRight }).xsmall())
                    .child(format!("ファイル {} 件の内訳", r.files.len()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.history_open.remove(&key) {
                            this.history_open.insert(key);
                        }
                        cx.notify();
                    })),
            )
            .when(open, |card| {
                card.child(v_flex().pl_3().gap(px(2.)).text_xs().text_color(Palette::text_muted()).children(r.files.iter().map(|f| {
                    let mut s = format!("{}：{}・{} 頁・{} 行", f.name, f.status, f.pages, f.lines);
                    if let Some(e) = &f.error {
                        s += &format!("（{e}）");
                    }
                    div().child(s)
                })))
            })
    }

    fn clear_log(&mut self, cx: &mut Context<Self>) {
        let before = std::mem::take(&mut self.model.log);
        let n = before.len();
        self.save_log(cx);
        let id = self.record("履歴を消す", Change::Log { before, after: Vec::new() });
        self.show_undo_toast(format!("履歴 {n} 件を消しました"), id, cx);
    }
}
