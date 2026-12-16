//! 読み取り設定のパネル：機能ごとの塊に分け、よく使う「読み取り」だけ開いておく（ブラウザ版と同じ項目）。
//!
//! 選択肢は全部見える形（並んだボタン）にして、開いて選ぶ手間と、何があるかを覚えておく負担を減らす。
//! 変えるとすぐ保存し、その欄を光らせて反映を知らせる。

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rust_ocr::ocr::QualityPreset;

use super::app_view::{AppView, Flash};
use super::toast::{ToastAction, ToastKind};
use crate::filters;
use crate::icons::Fa;
use crate::settings::{JoinSameRow, Key, Settings};
use crate::theme::Palette;

impl AppView {
    pub(super) fn render_settings(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.model.settings.clone();
        let filter_keys: Vec<Key> = filters::ALL.iter().map(|f| Key::Filter(f.id)).collect();
        let changed = s.changed_count();
        v_flex()
            .child(self.group(
                "read",
                "読み取り",
                Fa::WandMagicSparkles,
                s.changed_in(&Key::READ),
                vec![
                    self.field(Key::Quality, "速さと精度", None, |this, cx| {
                        this.segmented(
                            "quality",
                            &[(QualityPreset::Fast, "速さ優先"), (QualityPreset::Balanced, "標準"), (QualityPreset::Precise, "精度優先")],
                            s.quality,
                            Key::Quality,
                            |s, v| s.quality = v,
                            cx,
                        )
                    }, cx),
                    self.hint("速さ優先は小さな字を見落としやすく、精度優先は小さな字・手書き向け（遅い）。"),
                    self.check(Key::UseAngleCls, "向き・傾きを自動で直して読む", "斜め・横向き・逆さまに取り込んだページや、逆さまの行を正しい向きにしてから読みます。外すと少し速くなります", s.use_angle_cls, |s, v| s.use_angle_cls = v, cx),
                    self.check(Key::PdfUseTextLayer, "PDF に文字データがあれば、それを使う", "OCR より速く正確です。ページごとに「画像として読み直す」こともできます", s.pdf_use_text_layer, |s, v| s.pdf_use_text_layer = v, cx),
                    self.field(Key::PdfDpi, "PDF を画像にするときの細かさ", None, |this, cx| {
                        this.segmented("dpi", &[(150, "150 dpi（速い）"), (200, "200（標準）"), (300, "300（小さな字）")], s.pdf_dpi, Key::PdfDpi, |s, v| s.pdf_dpi = v, cx)
                    }, cx),
                    self.field(Key::DropScore, "捨てる行の基準（確からしさがこれ未満の行は出さない）", None, |this, cx| {
                        this.stepper("drop", s.drop_score, 0, 70, Key::DropScore, |s, v| s.drop_score = v, cx)
                    }, cx),
                    self.hint("この塊の変更は、次に読み取るときから反映されます。"),
                ],
                cx,
            ))
            .child(self.group(
                "review",
                "確認",
                Fa::MagnifyingGlass,
                s.changed_in(&[Key::ReviewThreshold]),
                vec![
                    self.field(Key::ReviewThreshold, "「要確認」にする基準（確からしさがこれ未満）", None, |this, cx| {
                        this.stepper("review", s.review_threshold, 50, 100, Key::ReviewThreshold, |s, v| s.review_threshold = v, cx)
                    }, cx),
                    self.hint("確からしさ＝OCR が各文字をどれだけ確信して読んだかの平均。手書きは低くなりがちです。すぐに反映されます。"),
                ],
                cx,
            ))
            .child(self.group(
                "filters",
                "表記の補正",
                Fa::SpellCheck,
                s.changed_in(&filter_keys),
                filters::ALL
                    .iter()
                    .map(|f| {
                        let id = f.id;
                        self.check(Key::Filter(id), f.label, f.hint, s.filter_on(id, f.default_on), move |s, v| {
                            s.filters.insert(id.to_string(), v);
                        }, cx)
                    })
                    .chain([self.hint("元の読み取り結果は残るので、外すと元に戻ります。自分で直した行は変わりません。")])
                    .collect(),
                cx,
            ))
            .child(self.group(
                "output",
                "出力のまとめ方",
                Fa::FileExport,
                s.changed_in(&Key::OUTPUT),
                vec![
                    self.field(Key::JoinSameRow, "同じ行に並んだ項目の区切り", None, |this, cx| {
                        this.segmented("join", &[(JoinSameRow::Space, "空白（文章向け）"), (JoinSameRow::Tab, "タブ（Excel に貼る）")], s.join_same_row, Key::JoinSameRow, |s, v| s.join_same_row = v, cx)
                    }, cx),
                    self.check(Key::PageSeparator, "複数ページのとき「--- 2 ページ ---」の区切りを入れる", "", s.page_separator, |s, v| s.page_separator = v, cx),
                ],
                cx,
            ))
            .child(
                h_flex()
                    .p_3()
                    .gap_2()
                    .text_xs()
                    .text_color(Palette::text_muted())
                    .child(
                        Button::new("reset-settings")
                            .small()
                            .icon(Fa::RotateLeft)
                            .label("初期値に戻す")
                            .disabled(changed == 0)
                            .tooltip(if changed == 0 { "初期値から変えた設定はありません" } else { "すべての設定を初期値に戻す（元に戻せます）" })
                            .on_click(cx.listener(|this, _, _, cx| this.reset_settings(cx))),
                    )
                    .child("設定は自動で保存されます"),
            )
    }

    fn reset_settings(&mut self, cx: &mut Context<Self>) {
        let before = self.model.settings.clone();
        let keep = Settings { export_format: before.export_format, last_dir: before.last_dir.clone(), ..Settings::default() };
        self.replace_settings(keep, cx);
        let action = ToastAction::new("元に戻す", move |this, cx| {
            this.replace_settings(before.clone(), cx);
            this.show_toast(ToastKind::Info, "設定を戻しました".into(), cx);
        });
        self.show_toast_with(ToastKind::Done, "設定を初期値に戻しました".into(), Some(action), cx);
    }

    /// 開け閉めできる塊。見出しに「変更 n 件」を出し、閉じていても変えたことが分かるようにする。
    fn group(&self, id: &'static str, title: &str, icon: Fa, changed: usize, children: Vec<AnyElement>, cx: &mut Context<Self>) -> AnyElement {
        let open = self.open_groups.contains(id);
        v_flex()
            .border_b_1()
            .border_color(Palette::border_soft())
            .child(
                h_flex()
                    .id(id)
                    .px_3()
                    .py_2()
                    .gap_2()
                    .cursor_pointer()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .hover(|s| s.bg(Palette::surface()))
                    .child(Icon::from(icon).small().text_color(Palette::primary()))
                    .child(div().flex_1().child(title.to_string()))
                    .when(changed > 0, |row| {
                        row.child(div().px_2().rounded_full().bg(Palette::primary_weak()).text_xs().text_color(Palette::primary()).child(format!("変更 {changed} 件")))
                    })
                    .child(Icon::from(if open { Fa::ChevronDown } else { Fa::ChevronRight }).xsmall().text_color(Palette::text_faint()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // 開くのは一度に 1 つ。スクロールせずに全体が見える。
                        if !this.open_groups.remove(id) {
                            this.open_groups.clear();
                            this.open_groups.insert(id);
                        }
                        cx.notify();
                    })),
            )
            .when(open, |g| g.child(v_flex().px_3().pb_3().gap_3().children(children)))
            .into_any_element()
    }

    /// 見出し付きの欄（変えた直後は光る）。
    fn field(
        &self,
        key: Key,
        label: &str,
        hint: Option<&str>,
        control: impl FnOnce(&Self, &mut Context<Self>) -> AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let control = control(self, cx);
        self.flashable(key, v_flex().gap_1().child(div().text_xs().text_color(Palette::text_muted()).child(label.to_string())).child(control).children(hint.map(|h| self.hint(h))))
    }

    fn flashable(&self, key: Key, inner: impl IntoElement) -> AnyElement {
        let on = self.is_flashing(Flash::Setting(key));
        div()
            .rounded_md()
            .p_1()
            .when(on, |d| d.bg(Palette::primary_weak()))
            .child(inner)
            .into_any_element()
    }

    fn hint(&self, text: &str) -> AnyElement {
        div().text_xs().text_color(Palette::text_faint()).child(text.to_string()).into_any_element()
    }

    /// チェックボックス（説明付き）。
    #[allow(clippy::too_many_arguments)]
    fn check(
        &self,
        key: Key,
        label: &'static str,
        hint: &'static str,
        value: bool,
        set: impl Fn(&mut Settings, bool) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = match key {
            Key::Filter(f) => SharedString::from(format!("check-{f}")),
            other => SharedString::from(format!("check-{other:?}")),
        };
        self.flashable(
            key,
            v_flex()
                .gap_1()
                .child(
                    Checkbox::new(id)
                        .checked(value)
                        .label(label)
                        .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                            let v = *checked;
                            this.change_setting(key, |s| set(s, v), cx);
                        })),
                )
                .when(!hint.is_empty(), |c| c.child(div().pl(px(24.)).child(self.hint(hint)))),
        )
    }

    /// 並んだボタンから 1 つ選ぶ（選択肢が全部見える）。
    fn segmented<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        options: &[(T, &'static str)],
        current: T,
        key: Key,
        set: fn(&mut Settings, T),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        h_flex()
            .gap_1()
            .flex_wrap()
            .children(options.iter().enumerate().map(|(i, &(value, label))| {
                let selected = value == current;
                Button::new((id, i))
                    .small()
                    .label(label)
                    .map(|b| if selected { b.primary() } else { b.outline() })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !selected {
                            this.change_setting(key, |s| set(s, value), cx);
                        }
                    }))
            }))
            .into_any_element()
    }

    /// 数（%）を 5 ずつ増減する。
    #[allow(clippy::too_many_arguments)]
    fn stepper(&self, id: &'static str, value: u8, min: u8, max: u8, key: Key, set: fn(&mut Settings, u8), cx: &mut Context<Self>) -> AnyElement {
        let step = |delta: i16| (i16::from(value) + delta).clamp(i16::from(min), i16::from(max)) as u8;
        let (down, up) = (step(-5), step(5));
        h_flex()
            .gap_2()
            .child(
                Button::new((id, 0usize))
                    .small()
                    .outline()
                    .icon(Fa::Minus)
                    .disabled(value <= min)
                    .tooltip("5% 下げる")
                    .on_click(cx.listener(move |this, _, _, cx| this.change_setting(key, |s| set(s, down), cx))),
            )
            .child(div().w(px(48.)).text_center().font_weight(FontWeight::SEMIBOLD).child(format!("{value}%")))
            .child(
                Button::new((id, 1usize))
                    .small()
                    .outline()
                    .icon(Fa::Plus)
                    .disabled(value >= max)
                    .tooltip("5% 上げる")
                    .on_click(cx.listener(move |this, _, _, cx| this.change_setting(key, |s| set(s, up), cx))),
            )
            .child(div().text_xs().text_color(Palette::text_faint()).child(format!("{min}〜{max}%")))
            .into_any_element()
    }
}
