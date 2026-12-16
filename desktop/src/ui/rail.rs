//! 左端の細い帯：設定などのパネルを開くアイコン。パネルは既定で閉じ、画像と文字の場所を広く取る。
//!
//! パネルを足すときは `Panel` に 1 つ足し、`render_panel` で中身を返す（段階 2 でサンプル・履歴・取扱説明書を足す）。

use gpui_kit::component::{Icon, Sizable as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::app_view::AppView;
use crate::icons::Fa;
use crate::theme::Palette;

/// 左端のアイコン列の幅。
const RAIL_WIDTH: f32 = 48.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Settings,
}

impl Panel {
    pub const ALL: [Panel; 1] = [Panel::Settings];

    fn icon(self) -> Fa {
        match self {
            Panel::Settings => Fa::Sliders,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Panel::Settings => "読み取り設定（Ctrl+,）",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Panel::Settings => "rail-settings",
        }
    }
}

impl AppView {
    pub(super) fn toggle_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        self.panel = if self.panel == Some(panel) { None } else { Some(panel) };
        cx.notify();
    }

    /// パネルのアイコンに添える数（例：初期値から変えた設定の数）。
    fn panel_badge(&self, panel: Panel) -> Option<usize> {
        match panel {
            Panel::Settings => Some(self.model.settings.changed_count()).filter(|n| *n > 0),
        }
    }

    pub(super) fn render_rail(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .w(px(RAIL_WIDTH))
            .h_full()
            .flex_none()
            .py_2()
            .gap_1()
            .items_center()
            .bg(Palette::raised())
            .border_r_1()
            .border_color(Palette::border())
            .children(Panel::ALL.into_iter().map(|panel| {
                let open = self.panel == Some(panel);
                let badge = self.panel_badge(panel);
                div()
                    .id(panel.id())
                    .relative()
                    .size(px(36.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .cursor_pointer()
                    .map(|b| if open { b.bg(Palette::primary_weak()).text_color(Palette::primary()) } else { b.text_color(Palette::text_muted()) })
                    .hover(|s| s.bg(Palette::primary_weak()).text_color(Palette::primary()))
                    .child(Icon::from(panel.icon()))
                    .when_some(badge, |b, n| {
                        b.child(
                            div()
                                .absolute()
                                .top(px(2.))
                                .right(px(2.))
                                .min_w(px(14.))
                                .h(px(14.))
                                .px(px(3.))
                                .rounded_full()
                                .bg(Palette::primary())
                                .text_color(Palette::raised())
                                .text_size(px(10.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(n.to_string()),
                        )
                    })
                    .tooltip(move |window, cx| Tooltip::new(panel.label()).build(window, cx))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_panel(panel, cx)))
            }))
    }

    /// 開いているパネル（閉じていれば何も出さない）。
    pub(super) fn render_panel(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panel = self.panel?;
        let (title, body) = match panel {
            Panel::Settings => ("読み取り設定", self.render_settings(cx).into_any_element()),
        };
        Some(
            v_flex()
                .id("side-panel")
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(RAIL_WIDTH))
                .w(px(320.))
                .bg(Palette::raised())
                .border_r_1()
                .border_color(Palette::border())
                .shadow_lg()
                .occlude()
                .child(
                    gpui_kit::component::h_flex()
                        .h(px(44.))
                        .px_3()
                        .gap_2()
                        .border_b_1()
                        .border_color(Palette::border_soft())
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(Icon::from(panel.icon()).small().text_color(Palette::primary()))
                        .child(div().flex_1().child(title))
                        .child(
                            div()
                                .id("panel-close")
                                .p_1()
                                .rounded_md()
                                .cursor_pointer()
                                .text_color(Palette::text_muted())
                                .hover(|s| s.bg(Palette::surface()))
                                .child(Icon::from(Fa::Xmark).small())
                                .tooltip(|window, cx| Tooltip::new("閉じる").build(window, cx))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.panel = None;
                                    cx.notify();
                                })),
                        ),
                )
                .child(div().id("panel-body").flex_1().min_h_0().overflow_y_scroll().child(body))
                .into_any_element(),
        )
    }
}

/// gpui-component の Tooltip（文字だけの短い説明）。
use gpui_kit::component::tooltip::Tooltip;
