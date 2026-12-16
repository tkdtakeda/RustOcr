//! 右下の短い知らせ（入れた・終わった・失敗した を、操作の直後に示す）。数秒で自動で消える。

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

#[derive(Debug, Clone)]
pub struct Toast {
    pub kind: ToastKind,
    pub text: SharedString,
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
