//! 出力：上部バーの「保存」ボタン（前回の形式）と、▼ から選ぶ形式のメニュー。
//!
//! 中身を作るのは export.rs。ここは、クリップボードへの書き込み・保存先の選択・ファイルへの書き込みと知らせ。

use gpui_kit::component::button::{Button, DropdownButton};
use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::component::{Disableable as _, Icon};
use gpui_kit::*;

use super::app_view::AppView;
use super::toast::ToastKind;
use crate::export;
use crate::icons::Fa;
use crate::model::Doc;
use crate::settings::{self, ExportFormat};

fn format_icon(format: ExportFormat) -> Fa {
    match format {
        ExportFormat::Clipboard => Fa::Copy,
        ExportFormat::Txt => Fa::FileLines,
        ExportFormat::Csv => Fa::FileCsv,
        ExportFormat::Json => Fa::FileCode,
        ExportFormat::Md => Fa::FileExport,
    }
}

impl AppView {
    pub(super) fn render_export_button(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let format = self.model.settings.export_format;
        let has_result = !self.model.docs_with_result().is_empty();
        let view = cx.entity().downgrade();
        DropdownButton::new("export")
            .button(
                Button::new("export-main")
                    .icon(format_icon(format))
                    .label(format.verb())
                    .disabled(!has_result)
                    .tooltip(if has_result { "読み取った文字をすべて出力（Ctrl+S）。▼ で形式を選べます" } else { "読み取ると出力できます" })
                    .on_click(cx.listener(move |this, _, _, cx| this.export(format, cx))),
            )
            .disabled(!has_result)
            .dropdown_menu(move |mut menu, _, _| {
                for f in ExportFormat::ALL {
                    let view = view.clone();
                    let mut item = PopupMenuItem::new(f.label()).icon(Icon::from(format_icon(f))).on_click(move |_, _, cx| {
                        view.update(cx, |this, cx| this.export(f, cx)).ok();
                    });
                    if f == format {
                        item = item.checked(true);
                    }
                    menu = menu.item(item);
                }
                menu
            })
    }

    /// 読み取った全ファイルを、指定の形式で出力する（使った形式は次の既定になる）。
    pub(super) fn export(&mut self, format: ExportFormat, cx: &mut Context<Self>) {
        let docs: Vec<Doc> = self.model.docs_with_result().into_iter().cloned().collect();
        if docs.is_empty() {
            self.show_toast(ToastKind::Warn, "出力できる結果がまだありません。先に読み取ってください".into(), cx);
            return;
        }
        if self.model.settings.export_format != format {
            self.model.settings.export_format = format;
            self.save_settings(cx);
        }
        self.export_docs(format, &docs, cx);
    }

    /// 選んでいるファイルの文字をコピーする（文字の一覧の「コピー」）。
    pub(super) fn copy_current(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.model.current_doc().filter(|d| d.has_result()).cloned() else { return };
        self.export_docs(ExportFormat::Clipboard, &[doc], cx);
    }

    fn export_docs(&mut self, format: ExportFormat, docs: &[Doc], cx: &mut Context<Self>) {
        let refs: Vec<&Doc> = docs.iter().collect();
        let engine = self.engine_info.as_ref().map(|i| i.name.clone()).unwrap_or_default();
        let ctx = export::Context { settings: &self.model.settings, engine: &engine, now: jiff::Zoned::now() };
        let text = export::render(format, &refs, &ctx);
        let Some(ext) = format.extension() else {
            let chars = text.chars().count();
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.show_toast(ToastKind::Done, format!("{} 件の文字をコピーしました（{chars} 文字）", docs.len()), cx);
            return;
        };
        let name = format!("{}.{ext}", export::base_name(&refs, &ctx.now));
        let dir = settings::save_dir(&self.model.settings);
        let picked = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn(async move |this, cx| {
            let path = match picked.await {
                Ok(Ok(Some(path))) => path,
                // 保存先の画面そのものが開けなかったときは、黙らずに知らせる。
                Ok(Err(e)) => {
                    return this.update(cx, |this, cx| {
                        this.show_toast(ToastKind::Error, format!("保存先を選ぶ画面を開けませんでした：{e}"), cx)
                    });
                }
                _ => return anyhow::Ok(()),
            };
            let result = std::fs::write(&path, text.as_bytes());
            this.update(cx, |this, cx| match result {
                Ok(()) => {
                    let shown = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    this.model.settings.last_dir = path.parent().map(|p| p.to_path_buf());
                    this.save_settings(cx);
                    this.show_toast(ToastKind::Done, format!("「{shown}」を保存しました"), cx);
                }
                Err(e) => this.show_toast(ToastKind::Error, format!("保存できませんでした：{e}"), cx),
            })
        })
        .detach();
    }
}
