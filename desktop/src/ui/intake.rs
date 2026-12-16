//! ファイルの出し入れ：ドロップ・貼り付け・選ぶ・起動時の引数・サンプル、と一覧から外す（元に戻せる）。

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::*;

use super::app_view::{AppView, OpenFiles, Paste};
use super::toast::ToastKind;
use crate::model::DocId;
use crate::samples;
use crate::undo::Change;

impl AppView {
    /// 名前と中身を受け付ける。
    pub(super) fn add_files(&mut self, files: Vec<(String, Vec<u8>)>, cx: &mut Context<Self>) {
        let n = files.len();
        if n == 0 {
            return;
        }
        self.add_tagged(files.into_iter().map(|(name, bytes)| (name, bytes, None)).collect());
        self.show_toast(ToastKind::Info, format!("{n} 件を追加しました。「読み取る」で始めます"), cx);
    }

    fn add_tagged(&mut self, files: Vec<(String, Vec<u8>, Option<&'static str>)>) {
        let first = self.model.docs.len();
        self.model.add_tagged(files);
        for i in first..self.model.docs.len() {
            self.cache_raw_image(i);
        }
        self.editing = None;
    }

    pub(super) fn add_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let mut files = Vec::new();
        let mut failed = Vec::new();
        for p in paths.iter().filter(|p| p.is_file()) {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            match std::fs::read(p) {
                Ok(bytes) => files.push((name, bytes)),
                Err(e) => failed.push(format!("{name}（{e}）")),
            }
        }
        if !failed.is_empty() {
            self.show_toast(ToastKind::Error, format!("開けないファイルがあります：{}", failed.join("、")), cx);
        }
        self.add_files(files, cx);
    }

    /// 読み取る前でも、PNG・JPEG ならその場で画像を出す（入れたことがすぐわかるように）。
    pub(super) fn cache_raw_image(&mut self, doc: usize) {
        let Some((id, bytes)) = self.model.docs.get(doc).map(|d| (d.id, d.bytes.clone())) else { return };
        let format = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            ImageFormat::Png
        } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            ImageFormat::Jpeg
        } else {
            return;
        };
        self.images.insert((id, usize::MAX), Arc::new(Image::from_bytes(format, bytes.to_vec())));
    }

    pub(super) fn on_drop_paths(&mut self, paths: &ExternalPaths, _: &mut Window, cx: &mut Context<Self>) {
        self.add_paths(paths.paths(), cx);
    }

    pub(super) fn open_files(&mut self, _: &OpenFiles, _: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("読み取るファイルを選ぶ".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                this.update(cx, |this, cx| this.add_paths(&paths, cx)).ok();
            }
        })
        .detach();
    }

    pub(super) fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            self.show_toast(ToastKind::Warn, "貼り付けられるものがありません（画像やファイルをコピーしてから Ctrl+V）".into(), cx);
            return;
        };
        let mut files = Vec::new();
        let mut paths = Vec::new();
        for entry in item.entries() {
            match entry {
                ClipboardEntry::Image(image) => {
                    self.paste_serial += 1;
                    let ext = match image.format {
                        ImageFormat::Jpeg => "jpg",
                        ImageFormat::Bmp => "bmp",
                        ImageFormat::Tiff => "tif",
                        ImageFormat::Webp => "webp",
                        ImageFormat::Gif => "gif",
                        _ => "png",
                    };
                    files.push((format!("貼り付けた画像 {}.{ext}", self.paste_serial), image.bytes.clone()));
                }
                ClipboardEntry::ExternalPaths(p) => paths.extend(p.paths().iter().cloned()),
                ClipboardEntry::String(s) => {
                    let p = PathBuf::from(s.text().trim().trim_matches('"'));
                    if p.is_file() {
                        paths.push(p);
                    }
                }
            }
        }
        if files.is_empty() && paths.is_empty() {
            self.show_toast(ToastKind::Warn, "貼り付けられるのは画像かファイルです".into(), cx);
            return;
        }
        self.add_paths(&paths, cx);
        self.add_files(files, cx);
    }

    // ── サンプル ──

    /// 入れてあるサンプルの種類。
    pub(super) fn loaded_samples(&self) -> Vec<&'static str> {
        self.model.docs.iter().filter_map(|d| d.sample).collect()
    }

    /// サンプルを入れる（すでに入っているものは重ねて入れない）。
    pub(super) fn load_samples(&mut self, ids: &[&'static str], cx: &mut Context<Self>) {
        let loaded = self.loaded_samples();
        let files: Vec<_> = ids
            .iter()
            .filter(|id| !loaded.contains(id))
            .filter_map(|id| samples::find(id))
            .map(|s| (s.file.to_string(), s.bytes.to_vec(), Some(s.id)))
            .collect();
        if files.is_empty() {
            self.show_toast(ToastKind::Info, "そのサンプルはもう入っています".into(), cx);
            return;
        }
        let n = files.len();
        self.add_tagged(files);
        self.show_toast(ToastKind::Done, format!("サンプル {n} 件を入れました。右上の「読み取る」で読み取れます"), cx);
    }

    /// サンプルだけを一覧から外す（自分で入れたファイルは残す）。
    pub(super) fn clear_samples(&mut self, cx: &mut Context<Self>) {
        let ids = self.model.sample_ids();
        self.remove_docs(&ids, "サンプル", cx);
    }

    // ── 一覧から外す ──

    /// 選んでいるファイルを外す（Delete・行の ×）。
    pub(super) fn remove_selected_doc(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.model.current_doc().map(|d| d.id) {
            self.remove_docs(&[id], "", cx);
        }
    }

    /// ファイルを外す。`what` は知らせの言葉（「サンプル」など。空なら件数か名前）。Ctrl+Z・知らせで戻せる。
    pub(super) fn remove_docs(&mut self, ids: &[DocId], what: &str, cx: &mut Context<Self>) {
        if ids.is_empty() {
            return;
        }
        if self.model.is_running() {
            self.show_toast(ToastKind::Warn, "読み取り中は外せません。終わるか中止してから外してください".into(), cx);
            return;
        }
        self.commit_edit(cx);
        let removed = self.model.remove_docs(ids);
        for (_, d) in &removed {
            self.images.retain(|(id, _), _| *id != d.id);
        }
        let subject = match (what, removed.as_slice()) {
            ("", [(_, d)]) => format!("「{}」", d.name),
            ("", list) => format!("{} 件", list.len()),
            (what, list) => format!("{what} {} 件", list.len()),
        };
        let kept = if what == "サンプル" { "（自分で入れたファイルは残っています）" } else { "" };
        let text = format!("{subject}を一覧から外しました{kept}");
        let label = format!("{subject}を一覧から外す");
        let id = self.record(label, Change::RemoveDocs { removed });
        self.show_undo_toast(text, id, cx);
    }

    /// 選ぶファイルを上下に動かす（ファイル一覧の ↑↓）。
    pub(super) fn step_doc(&mut self, delta: isize, cx: &mut Context<Self>) {
        let n = self.model.docs.len();
        if n == 0 {
            return;
        }
        self.commit_edit(cx);
        let next = self.model.selected_doc.map_or(0, |i| (i as isize + delta).clamp(0, n as isize - 1) as usize);
        self.model.select_doc(next);
        cx.notify();
    }
}
