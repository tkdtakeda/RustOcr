//! 右下の短い知らせ（入れた・終わった・失敗した を、操作の直後に示す）。数秒で自動で消える。
//! 取り消せる操作には「元に戻す」などのボタンを添える（確認の画面を挟まずに、間違えても戻せるように）。

use std::rc::Rc;

use gpui_kit::component::{Icon, Sizable as _, h_flex};
use gpui_kit::*;

use super::app_view::AppView;
use crate::icons::Fa;
use crate::theme::Palette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Done,
    Warn,
    Error,
}

/// 知らせのボタンを押したときの処理。
pub type ToastRun = Rc<dyn Fn(&mut AppView, &mut Context<AppView>)>;

/// 知らせに添えるボタン（例：「元に戻す」）。押すと知らせは消える。
#[derive(Clone)]
pub struct ToastAction {
    pub label: SharedString,
    pub run: ToastRun,
    /// 「元に戻す」か（後から別の操作をしたら外す）。
    pub undo: bool,
}

impl ToastAction {
    pub fn new(label: impl Into<SharedString>, run: impl Fn(&mut AppView, &mut Context<AppView>) + 'static) -> Self {
        Self { label: label.into(), run: Rc::new(run), undo: false }
    }

    pub fn undo(label: impl Into<SharedString>, run: impl Fn(&mut AppView, &mut Context<AppView>) + 'static) -> Self {
        Self { undo: true, ..Self::new(label, run) }
    }
}

#[derive(Clone)]
pub struct Toast {
    pub kind: ToastKind,
    pub text: SharedString,
    pub action: Option<ToastAction>,
    /// 新しい知らせが出たら、古い知らせの自動で消す予定を無効にするための番号。
    pub serial: u64,
}

impl AppView {
    pub(super) fn render_toast(&mut self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let toast = self.toast.clone()?;
        let (icon, color) = match toast.kind {
            ToastKind::Info => (Fa::CircleCheck, Palette::primary_soft()),
            ToastKind::Done => (Fa::CircleCheck, rgb(0x7fd19b).into()),
            ToastKind::Warn => (Fa::TriangleExclamation, rgb(0xf3c76b).into()),
            ToastKind::Error => (Fa::CircleXmark, rgb(0xf2a29b).into()),
        };
        Some(
            div().absolute().bottom_4().right_4().max_w(px(560.)).child(
                h_flex()
                    .id(("toast", toast.serial))
                    .gap_3()
                    .px_4()
                    .py_3()
                    .rounded_lg()
                    .shadow_lg()
                    .bg(Palette::text())
                    .text_color(Palette::raised())
                    .text_sm()
                    .child(Icon::from(icon).text_color(color))
                    .child(div().flex_1().child(toast.text))
                    .children(toast.action.map(|action| {
                        div()
                            .id("toast-action")
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Palette::primary_soft())
                            .hover(|s| s.bg(Palette::text_muted()))
                            .child(action.label.clone())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.dismiss_toast(cx);
                                (action.run)(this, cx);
                            }))
                    }))
                    .child(
                        div()
                            .id("toast-close")
                            .p_1()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|s| s.bg(Palette::text_muted()))
                            .child(Icon::from(Fa::Xmark).small())
                            .on_click(cx.listener(|this, _, _, cx| this.dismiss_toast(cx))),
                    ),
            ),
        )
    }
}
