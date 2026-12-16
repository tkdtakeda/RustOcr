//! 中央：画像と、読み取った文字の枠。枠をクリックすると、その行を右の一覧で選ぶ。

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::app_view::{AppView, OpenFiles};
use super::app_view::source_icon;
use crate::icons::Fa;
use crate::ocr_service::{LineView, PageView, Source};
use crate::theme::Palette;

/// 画像を枠いっぱいに縦横比を保って置いたときの位置と倍率。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub origin: Point<Pixels>,
    pub scale: f32,
}

impl Fit {
    /// 領域 `bounds` に、幅 `w`・高さ `h` の画像を中央に収める。
    pub fn contain(bounds: Bounds<Pixels>, w: f32, h: f32) -> Self {
        let bw = f32::from(bounds.size.width);
        let bh = f32::from(bounds.size.height);
        let scale = (bw / w.max(1.0)).min(bh / h.max(1.0));
        let origin = point(
            bounds.origin.x + px((bw - w * scale) / 2.0),
            bounds.origin.y + px((bh - h * scale) / 2.0),
        );
        Self { origin, scale }
    }

    pub fn rect(&self, r: [f32; 4]) -> Bounds<Pixels> {
        Bounds::from_corners(
            point(self.origin.x + px(r[0] * self.scale), self.origin.y + px(r[1] * self.scale)),
            point(self.origin.x + px(r[2] * self.scale), self.origin.y + px(r[3] * self.scale)),
        )
    }

    /// 画面上の点を画像の座標に戻す。
    pub fn to_image(self, p: Point<Pixels>) -> (f32, f32) {
        (f32::from(p.x - self.origin.x) / self.scale, f32::from(p.y - self.origin.y) / self.scale)
    }
}

impl AppView {
    pub(super) fn render_viewer(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let doc_index = self.model.selected_doc;
        let title: SharedString = self.model.current_doc().map(|d| d.name.clone()).unwrap_or_default().into();
        let page = self.model.current_page().cloned();
        let page_total = self.model.current_doc().map_or(0, |d| d.pages.len());
        let image = doc_index.and_then(|d| {
            self.images.get(&(d, self.model.selected_page)).or_else(|| self.images.get(&(d, usize::MAX))).cloned()
        });
        let body = match (doc_index, image) {
            (None, _) => empty_state(cx).into_any_element(),
            (Some(_), None) => message("PDF・TIFF などは、読み取ると画像が出ます").into_any_element(),
            (Some(_), Some(image)) => self.page_canvas(image, page.as_ref().map(|p| (p.width, p.height, p.lines.clone())), cx).into_any_element(),
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .border_r_1()
            .border_color(Palette::border())
            .child(
                h_flex()
                    .h(px(44.))
                    .px_3()
                    .gap_2()
                    .border_b_1()
                    .border_color(Palette::border_soft())
                    .bg(Palette::raised())
                    .text_sm()
                    .child(Icon::from(Fa::Image).text_color(Palette::primary()))
                    .child(div().flex_1().min_w_0().truncate().child(title))
                    .when_some(page.as_ref(), |row, p| row.child(self.source_chip(p, cx)).children(page_notes(p)))
                    .when(page_total > 1, |row| row.child(self.page_switcher(page.as_ref().map_or(0, |p| p.index), page_total, cx))),
            )
            .child(div().flex_1().min_h_0().p_4().overflow_hidden().child(body))
    }

    /// 「PDF の文字」「OCR」の別。PDF の文字なら、画像として読み直す手段を添える。
    fn source_chip(&self, page: &PageView, cx: &mut Context<Self>) -> impl IntoElement {
        let running = self.model.is_running();
        h_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_1()
                    .px_2()
                    .py(px(2.))
                    .rounded_md()
                    .bg(Palette::primary_weak())
                    .text_xs()
                    .text_color(Palette::primary())
                    .child(Icon::from(source_icon(page.source)).xsmall())
                    .child(page.source.label()),
            )
            .when(page.source == Source::PdfText, |row| {
                row.child(
                    Button::new("reread-image")
                        .ghost()
                        .small()
                        .icon(Icon::from(Fa::ArrowsRotate))
                        .label("画像として読み直す")
                        .tooltip("PDF の文字の並びがおかしいときに。元に戻せます")
                        .disabled(running)
                        .on_click(cx.listener(|this, _, _, cx| this.reread_as_image(cx))),
                )
            })
    }

    /// ページを動かして、画像と一覧を切り替える。
    pub(super) fn step_page(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.commit_edit(cx);
        if self.model.step_page(delta) {
            cx.notify();
        }
    }

    /// 「‹ 2 / 5 頁 ›」。端では押せない。
    fn page_switcher(&self, index: usize, total: usize, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_1()
            .child(
                Button::new("prev-page")
                    .ghost()
                    .small()
                    .icon(Icon::from(Fa::ChevronLeft))
                    .tooltip("前のページ（PageUp）")
                    .disabled(index == 0)
                    .on_click(cx.listener(|this, _, _, cx| this.step_page(-1, cx))),
            )
            .child(div().text_color(Palette::text_muted()).child(format!("{} / {total} 頁", index + 1)))
            .child(
                Button::new("next-page")
                    .ghost()
                    .small()
                    .icon(Icon::from(Fa::ChevronRight))
                    .tooltip("次のページ（PageDown）")
                    .disabled(index + 1 >= total)
                    .on_click(cx.listener(|this, _, _, cx| this.step_page(1, cx))),
            )
    }

    fn page_canvas(
        &self,
        image: Arc<Image>,
        page: Option<(u32, u32, Vec<LineView>)>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected = self.model.selected_line;
        let threshold = self.model.settings.review_threshold;
        let fit_cell: Rc<Cell<Option<Fit>>> = Rc::new(Cell::new(None));
        let lines = page.as_ref().map(|p| p.2.clone()).unwrap_or_default();
        let size = page.as_ref().map(|p| (p.0 as f32, p.1 as f32));
        let paint_fit = fit_cell.clone();
        let paint_lines = lines.clone();
        div()
            .id("page")
            .relative()
            .size_full()
            .child(img(image).absolute().inset_0().size_full().object_fit(ObjectFit::Contain))
            .when_some(size, |el, (w, h)| {
                el.child(
                    canvas(
                        move |bounds, _, _| Fit::contain(bounds, w, h),
                        move |_, fit, window, _| {
                            paint_fit.set(Some(fit));
                            for (i, line) in paint_lines.iter().enumerate() {
                                let warn = line.needs_review(threshold);
                                let active = selected == Some(i);
                                let border = if warn { Palette::box_warn() } else { Palette::box_line() };
                                let fill = if active { Palette::box_active_fill() } else { Palette::box_fill() };
                                let mut quad = fill_quad(fit.rect(line.rect), fill);
                                quad.border_widths = if active { 2.0.into() } else { 1.0.into() };
                                quad.border_color = border;
                                window.paint_quad(quad);
                            }
                        },
                    )
                    .absolute()
                    .inset_0()
                    .size_full(),
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    let Some(fit) = fit_cell.get() else { return };
                    let (x, y) = fit.to_image(e.position);
                    if let Some(i) = lines.iter().position(|l| x >= l.rect[0] && x <= l.rect[2] && y >= l.rect[1] && y <= l.rect[3]) {
                        this.select_line(i, cx);
                    }
                }),
            )
    }
}

/// 読み取りの前に直したこと（回転・傾き）。何もしていなければ出さない。
fn page_notes(page: &PageView) -> Vec<AnyElement> {
    let mut notes = Vec::new();
    if page.rotation != 0 {
        notes.push(note(Fa::RotateRight, format!("{}° 回して読みました", page.rotation)));
    }
    if let Some(deg) = page.skew {
        notes.push(note(Fa::RulerHorizontal, format!("傾き {deg:.1}° を補正")));
    }
    notes
}

fn note(icon: Fa, text: String) -> AnyElement {
    h_flex()
        .gap_1()
        .px_2()
        .rounded_md()
        .bg(Palette::primary_weak())
        .text_xs()
        .text_color(Palette::primary())
        .child(Icon::from(icon).xsmall())
        .child(text)
        .into_any_element()
}

fn fill_quad(bounds: Bounds<Pixels>, color: Hsla) -> PaintQuad {
    fill(bounds, color)
}

fn message(text: &'static str) -> impl IntoElement {
    v_flex().size_full().items_center().justify_center().text_color(Palette::text_muted()).child(text)
}

/// まだ何も無いとき：入れ方を 3 通り示す（どれでも同じ結果になる）。
fn empty_state(cx: &mut Context<AppView>) -> impl IntoElement {
    v_flex()
        .id("drop")
        .size_full()
        .items_center()
        .justify_center()
        .gap_3()
        .rounded_lg()
        .border_2()
        .border_dashed()
        .border_color(Palette::border())
        .bg(Palette::raised())
        .cursor_pointer()
        .hover(|s| s.border_color(Palette::primary()).bg(Palette::primary_weak()))
        .on_click(cx.listener(|this, _, window, cx| this.open_files(&OpenFiles, window, cx)))
        .child(Icon::from(Fa::FileImport).size(px(40.)).text_color(Palette::primary()))
        .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child("ここにファイルをドロップ"))
        .child(
            h_flex()
                .gap_4()
                .text_sm()
                .text_color(Palette::text_muted())
                .child(h_flex().gap_1().child(Icon::from(Fa::Paste)).child("Ctrl+V で貼り付け"))
                .child(h_flex().gap_1().child(Icon::from(Fa::FolderOpen)).child("クリックして選ぶ")),
        )
        .child(div().text_xs().text_color(Palette::text_faint()).child("画像（PNG・JPEG・TIFF など）と PDF を読めます"))
}

#[cfg(test)]
mod tests {
    // `gpui_kit::*` の `test` 属性と重ならないよう、使う物だけ取り込む。
    use super::Fit;
    use gpui_kit::{Bounds, point, px, size};

    #[test]
    fn contain_centers_and_maps_back() {
        let bounds = Bounds::new(point(px(0.), px(0.)), size(px(400.), px(200.)));
        let fit = Fit::contain(bounds, 100.0, 100.0);
        assert_eq!(fit.scale, 2.0);
        assert_eq!(fit.origin, point(px(100.), px(0.)));
        let r = fit.rect([10.0, 10.0, 20.0, 30.0]);
        assert_eq!(r.origin, point(px(120.), px(20.)));
        assert_eq!(fit.to_image(point(px(120.), px(20.))), (10.0, 10.0));
    }
}
