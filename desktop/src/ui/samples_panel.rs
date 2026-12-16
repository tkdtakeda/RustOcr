//! 脇のパネル：サンプルデータ。目的ごとに並べ、押せばすぐ入る。入っているものは印を付け、二重に入れない。
//! 「サンプルだけを消す」は自分で入れたファイルを残し、Ctrl+Z・知らせで戻せる。

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::app_view::AppView;
use crate::icons::Fa;
use crate::samples::{self, Sample};
use crate::theme::Palette;

impl AppView {
    pub(super) fn render_samples(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let loaded = self.loaded_samples();
        let count = loaded.len();
        let all_in = count >= samples::ALL.len();
        v_flex()
            .p_3()
            .gap_2()
            .child(div().text_xs().text_color(Palette::text_muted()).child("押すと一覧に入ります。自分で入れたファイルとは別に、まとめて消せます。"))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("samples-all")
                            .primary()
                            .small()
                            .icon(Fa::FlaskVial)
                            .label("すべて入れる")
                            .disabled(all_in)
                            .tooltip(if all_in { "すべて入っています" } else { "まだ入っていないサンプルをまとめて入れる" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                let ids: Vec<&'static str> = samples::ALL.iter().map(|s| s.id).collect();
                                this.load_samples(&ids, cx);
                            })),
                    )
                    .child(
                        Button::new("samples-clear")
                            .small()
                            .danger()
                            .outline()
                            .icon(Fa::Broom)
                            .label(format!("サンプルだけを消す（{count}）"))
                            .disabled(count == 0)
                            .tooltip("自分で入れたファイルは残します。Ctrl+Z で戻せます")
                            .on_click(cx.listener(|this, _, _, cx| this.clear_samples(cx))),
                    ),
            )
            .children(samples::groups().into_iter().map(|group| {
                v_flex()
                    .gap(px(2.))
                    .child(div().pt_1().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(Palette::text_muted()).child(group))
                    .children({
                        let mut rows = Vec::new();
                        for s in samples::ALL.iter().filter(|s| s.group == group) {
                            rows.push(sample_row(s, loaded.contains(&s.id), cx));
                        }
                        rows
                    })
            }))
    }
}

/// 1 行：題・何を確かめるか・入っているか。行のどこを押しても入る。
fn sample_row(s: &'static Sample, loaded: bool, cx: &mut Context<AppView>) -> impl IntoElement + use<> {
    h_flex()
        .id(s.id)
        .gap_2()
        .px_2()
        .py(px(3.))
        .rounded_md()
        .map(|row| {
            if loaded {
                row.bg(Palette::ok_weak())
            } else {
                row.cursor_pointer().hover(|st| st.bg(Palette::primary_weak()))
            }
        })
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().text_sm().truncate().child(s.title))
                .child(div().text_xs().text_color(Palette::text_muted()).truncate().child(s.note)),
        )
        // 右端は記号だけ（＋ 入れる・✓ 入っている）にして、並びを静かに保つ。意味は説明に出す
        .child(if loaded {
            Icon::from(Fa::Check).small().text_color(Palette::ok())
        } else {
            Icon::from(Fa::Plus).small().text_color(Palette::primary())
        })
        .tooltip(move |window, cx| Tooltip::new(if loaded { "入っています（ファイル一覧にあります）" } else { "押すと一覧に入ります" }).build(window, cx))
        .when(!loaded, |row| row.on_click(cx.listener(move |this, _, _, cx| this.load_samples(&[s.id], cx))))
}

use gpui_kit::component::tooltip::Tooltip;
