//! 表示中のページだけを読み直す道具（左右に回す・傾き補正の切り替え・画像として読み直す）。
//!
//! 道具は画像の下の中央に浮かべる（操作する対象のすぐ近くに置き、見出しは情報だけにする）。
//! 結果は差し替えで、Ctrl+Z・知らせの「元に戻す」で前に戻せる。

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rust_ocr::jobs::PageTarget;

use super::app_view::AppView;
use super::toast::ToastKind;
use crate::icons::Fa;
use crate::ocr_service::{PageView, Source};
use crate::theme::Palette;

/// 読み直し方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reread {
    /// 左（-90）・右（+90）に回す。
    Turn(i32),
    /// 傾き補正を切り替える。
    ToggleDeskew,
    /// PDF の文字を使わず、画像として OCR する。
    AsImage,
}

impl AppView {
    /// 表示中のページを読み直す。
    pub(super) fn reread(&mut self, how: Reread, cx: &mut Context<Self>) {
        let (Some(engine), Some(doc), Some(page)) = (self.engine.clone(), self.model.selected_doc, self.model.current_page().cloned()) else {
            return;
        };
        if let Some(reason) = self.reread_blocked(&page, how) {
            self.show_toast(ToastKind::Warn, reason.into(), cx);
            return;
        }
        let deskew_on = page.deskew_state != "disabled";
        let (rotation, deskew, label) = match how {
            Reread::Turn(delta) => {
                let r = (page.rotation as i32 + delta).rem_euclid(360) as u16;
                (r, deskew_on, format!("{}に 90° 回して読み直しました", if delta < 0 { "左" } else { "右" }))
            }
            Reread::ToggleDeskew if deskew_on => (page.rotation, false, "傾きを直さずに読み直しました".to_string()),
            Reread::ToggleDeskew => (page.rotation, true, "傾きを直して読み直しました".to_string()),
            Reread::AsImage => (page.rotation, deskew_on, "画像として読み直しました（OCR）".to_string()),
        };
        let mut options = self.model.settings.job_options();
        // 読み直しは画像として行う（PDF の文字なら回す必要が無いため、回す・傾きは OCR のページだけに出す）
        options.load.pdf_use_text_layer = false;
        options.target = Some(PageTarget { page: page.index, rotation, deskew });
        let d = &self.model.docs[doc];
        let job = engine.submit(vec![(d.name.clone(), d.bytes.to_vec())], options);
        if self.model.mark_reread(job, doc, self.model.selected_page, label) {
            self.commit_edit(cx);
            self.editing = None;
            cx.notify();
            self.watch(engine, job, cx);
        }
    }

    /// 押せない理由（押せるなら None）。理由はボタンの説明にも出す。
    fn reread_blocked(&self, page: &PageView, how: Reread) -> Option<&'static str> {
        if self.model.is_running() {
            return Some("読み取り中は使えません。終わってから押してください");
        }
        match how {
            Reread::Turn(_) | Reread::ToggleDeskew if page.source == Source::PdfText => {
                Some("PDF の文字データをそのまま使っているので、回す必要はありません")
            }
            _ => None,
        }
    }

    /// 画像の下に浮かべる道具の帯。ページが無ければ出さない。
    pub(super) fn render_page_tools(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let page = self.model.current_page()?.clone();
        let blocked = |how| self.reread_blocked(&page, how);
        let turn = |id: &'static str, icon: Fa, delta: i32, word: &str, key: &str| {
            let reason = blocked(Reread::Turn(delta));
            // 上部の「元に戻す」の矢印と見分けられるよう、向きを言葉でも添える
            Button::new(id)
                .ghost()
                .small()
                .icon(Icon::from(icon))
                .label(format!("{word}へ 90°"))
                .tooltip(reason.map_or_else(|| format!("{word}に 90° 回して、このページを読み直す（{key}）"), str::to_string))
                .disabled(reason.is_some())
                .on_click(cx.listener(move |this, _, _, cx| this.reread(Reread::Turn(delta), cx)))
        };
        let pdf_text = page.source == Source::PdfText;
        let rotation_note = match (page.rotation, page.rotation_origin) {
            (0, _) => None,
            (r, "auto") => Some(format!("自動で {r}° 回して読みました")),
            (r, _) => Some(format!("{r}° 回して読みました")),
        };
        let deskew = match page.deskew_state {
            "corrected" => Some((true, format!("傾き {:.1}°", page.skew.unwrap_or(0.0).abs()))),
            "disabled" => Some((false, "傾き補正なし".to_string())),
            _ => None,
        };
        let deskew_reason = blocked(Reread::ToggleDeskew);
        Some(
            h_flex()
                .absolute()
                .bottom(px(12.))
                .left_0()
                .right_0()
                .justify_center()
                .child(
                    h_flex()
                        .id("page-tools")
                        .gap_1()
                        .px_2()
                        .py_1()
                        .rounded_lg()
                        .bg(Palette::raised())
                        .border_1()
                        .border_color(Palette::border())
                        .shadow_md()
                        .text_sm()
                        .when(!pdf_text, |bar| {
                            bar.child(turn("turn-left", Fa::RotateLeft, -90, "左", "["))
                                .child(turn("turn-right", Fa::RotateRight, 90, "右", "]"))
                                .when_some(rotation_note, |bar, note| {
                                    bar.child(div().px_1().text_xs().text_color(Palette::text_muted()).child(note))
                                })
                        })
                        .when_some(deskew.filter(|_| !pdf_text), |bar, (on, text)| {
                            bar.child(separator()).child(
                                Button::new("deskew")
                                    .ghost()
                                    .small()
                                    .icon(Icon::from(Fa::RulerHorizontal))
                                    .label(text)
                                    .tooltip(deskew_reason.map_or_else(
                                        || {
                                            if on {
                                                "まっすぐにしてから読みました。押すと、傾きを直さずに読み直します".to_string()
                                            } else {
                                                "傾きを直さずに読みました。押すと、傾きを直して読み直します".to_string()
                                            }
                                        },
                                        str::to_string,
                                    ))
                                    .disabled(deskew_reason.is_some())
                                    .on_click(cx.listener(|this, _, _, cx| this.reread(Reread::ToggleDeskew, cx))),
                            )
                        })
                        .when(pdf_text, |bar| {
                            let reason = blocked(Reread::AsImage);
                            bar.child(
                                Button::new("reread-image")
                                    .ghost()
                                    .small()
                                    .icon(Icon::from(Fa::ArrowsRotate))
                                    .label("画像として読み直す")
                                    .tooltip(reason.unwrap_or("PDF の文字の並びがおかしいときに。このページだけ OCR し直します（元に戻せます）"))
                                    .disabled(reason.is_some())
                                    .on_click(cx.listener(|this, _, _, cx| this.reread(Reread::AsImage, cx))),
                            )
                        }),
                )
                .into_any_element(),
        )
    }
}

fn separator() -> impl IntoElement {
    div().w(px(1.)).h(px(18.)).mx_1().bg(Palette::border())
}
