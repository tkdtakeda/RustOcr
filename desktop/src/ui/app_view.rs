//! 画面全体（上部バー・ファイル一覧・画像・文字）。ファイルの受け付けと読み取りの開始・進み具合の反映もここ。
//!
//! 描画は役割ごとに file_list.rs / viewer.rs / text_pane.rs / toast.rs に分け、状態は model.rs に置く。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::toast::{Toast, ToastKind};
use crate::icons::Fa;
use crate::model::Workspace;
use crate::ocr_service::{EngineInfo, OcrService};
use crate::theme::Palette;

actions!(ocr_app, [Paste, OpenFiles, StartReading, CancelReading, CopyAll, PrevPage, NextPage]);

/// キー操作の割り当て（画面全体）。
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-v", Paste, Some(CONTEXT)),
        KeyBinding::new("ctrl-o", OpenFiles, Some(CONTEXT)),
        KeyBinding::new("ctrl-enter", StartReading, Some(CONTEXT)),
        KeyBinding::new("escape", CancelReading, Some(CONTEXT)),
        KeyBinding::new("pageup", PrevPage, Some(CONTEXT)),
        KeyBinding::new("pagedown", NextPage, Some(CONTEXT)),
    ]);
}

const CONTEXT: &str = "OcrApp";
const POLL_EVERY: Duration = Duration::from_millis(200);

/// 画像の表示用データ（ファイル番号・ページ番号ごとに 1 回だけ作る）。
pub(super) type ImageCache = HashMap<(usize, usize), Arc<Image>>;

pub struct AppView {
    pub(super) model: Workspace,
    engine: Option<OcrService>,
    engine_info: Option<EngineInfo>,
    focus: FocusHandle,
    pub(super) search: Entity<InputState>,
    pub(super) lines_scroll: ScrollHandle,
    pub(super) images: ImageCache,
    pub(super) toast: Option<Toast>,
    toast_serial: u64,
    paste_serial: usize,
    _subscriptions: Vec<Subscription>,
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("読み取った文字を探す（日本語も入力できます）"));
        let subscriptions = vec![cx.subscribe_in(&search, window, |_, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })];
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self::start_engine(cx);
        let mut this = Self {
            model: Workspace::default(),
            engine: None,
            engine_info: None,
            focus,
            search,
            lines_scroll: ScrollHandle::new(),
            images: ImageCache::new(),
            toast: None,
            toast_serial: 0,
            paste_serial: 0,
            _subscriptions: subscriptions,
        };
        // 起動時に渡されたファイル（exe やショートカットへのドロップ、「プログラムから開く」）を受け付ける
        let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
        if !args.is_empty() {
            this.add_paths(&args, cx);
        }
        this
    }

    /// モデルの読み込みは数秒かかるので、画面を先に出してから裏で行う。
    fn start_engine(cx: &mut Context<Self>) {
        let task = cx.background_spawn(async { OcrService::start(rust_ocr::ocr::device::Accel::from_env()) });
        cx.spawn(async move |this, cx| {
            let service = task.await;
            this.update(cx, |this, cx| {
                let info = service.engine();
                if !info.ready {
                    let reason = info.reason.clone().unwrap_or_default();
                    this.show_toast(ToastKind::Error, format!("読み取りの準備ができませんでした：{reason}"), cx);
                }
                this.engine_info = Some(info);
                this.engine = Some(service);
                cx.notify();
            })
        })
        .detach();
    }

    // ── ファイルの受け付け ──

    /// 名前と中身を受け付ける。
    pub(super) fn add_files(&mut self, files: Vec<(String, Vec<u8>)>, cx: &mut Context<Self>) {
        if files.is_empty() {
            return;
        }
        let first = self.model.docs.len();
        let n = self.model.add(files);
        for i in first..self.model.docs.len() {
            self.cache_raw_image(i);
        }
        self.show_toast(ToastKind::Info, format!("{n} 件を追加しました。「読み取る」で始めます"), cx);
        cx.notify();
    }

    fn add_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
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
    fn cache_raw_image(&mut self, doc: usize) {
        let Some(bytes) = self.model.docs.get(doc).and_then(|d| d.bytes.clone()) else { return };
        let format = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
            ImageFormat::Png
        } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            ImageFormat::Jpeg
        } else {
            return;
        };
        self.images.insert((doc, usize::MAX), Arc::new(Image::from_bytes(format, bytes.to_vec())));
    }

    fn on_drop_paths(&mut self, paths: &ExternalPaths, _: &mut Window, cx: &mut Context<Self>) {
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

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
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

    // ── 読み取り ──

    fn start_reading(&mut self, _: &StartReading, _: &mut Window, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            self.show_toast(ToastKind::Warn, "読み取りの準備中です。数秒お待ちください".into(), cx);
            return;
        };
        if self.model.is_running() {
            return;
        }
        let pending = self.model.pending();
        if pending.is_empty() {
            self.show_toast(ToastKind::Warn, "読み取るファイルがありません。ドロップ・Ctrl+V・「追加」で入れてください".into(), cx);
            return;
        }
        let indexes: Vec<usize> = pending.iter().map(|(i, _, _)| *i).collect();
        let files = pending.into_iter().map(|(_, name, bytes)| (name, bytes.to_vec())).collect();
        let job = engine.submit(files);
        self.model.mark_submitted(job, &indexes);
        cx.notify();
        self.watch(engine, job, cx);
    }

    /// 読み取りの進み具合を一定間隔で写し取る。
    fn watch(&mut self, engine: OcrService, job: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                let revision = this.update(cx, |this, _| this.model.job.map(|(_, r)| r).unwrap_or(0))?;
                let Some(view) = engine.poll(job, revision) else { continue };
                let finished = this.update(cx, |this, cx| {
                    let finished = this.model.apply(&view);
                    this.refresh_images();
                    if finished {
                        let summary = this.model.summary();
                        this.show_toast(ToastKind::Done, format!("読み取りが終わりました：{summary}"), cx);
                    }
                    cx.notify();
                    finished
                })?;
                if finished {
                    break;
                }
            }
            anyhow::Ok(())
        })
        .detach();
    }

    fn cancel_reading(&mut self, _: &CancelReading, _: &mut Window, cx: &mut Context<Self>) {
        if let (Some(engine), Some((job, _))) = (&self.engine, self.model.job) {
            engine.cancel(job);
            self.show_toast(ToastKind::Info, "中止しています…（区切りのよいところで止まります）".into(), cx);
        }
    }

    /// 読み終えたページの確認用画像を用意する。
    fn refresh_images(&mut self) {
        for (di, doc) in self.model.docs.iter().enumerate() {
            for (pi, page) in doc.pages.iter().enumerate() {
                if !page.preview.is_empty() && !self.images.contains_key(&(di, pi)) {
                    let image = Image::from_bytes(ImageFormat::Jpeg, page.preview.to_vec());
                    self.images.insert((di, pi), Arc::new(image));
                }
            }
        }
    }

    // ── 文字 ──

    pub(super) fn select_line(&mut self, line: usize, cx: &mut Context<Self>) {
        self.model.selected_line = Some(line);
        self.lines_scroll.scroll_to_item(line);
        cx.notify();
    }

    pub(super) fn copy_all(&mut self, _: &CopyAll, _: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = self.model.current_page() else { return };
        let text: Vec<&str> = page.lines.iter().map(|l| l.text.as_str()).collect();
        cx.write_to_clipboard(ClipboardItem::new_string(text.join("\n")));
        self.show_toast(ToastKind::Done, format!("{} 行をコピーしました", text.len()), cx);
    }

    // ── 知らせ ──

    pub(super) fn show_toast(&mut self, kind: ToastKind, text: String, cx: &mut Context<Self>) {
        self.toast_serial += 1;
        let serial = self.toast_serial;
        self.toast = Some(Toast { kind, text: text.into(), serial });
        cx.notify();
        let stay = if kind == ToastKind::Error { Duration::from_secs(8) } else { Duration::from_secs(4) };
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(stay).await;
            this.update(cx, |this, cx| {
                if this.toast.as_ref().is_some_and(|t| t.serial == serial) {
                    this.toast = None;
                    cx.notify();
                }
            })
        })
        .detach();
    }

    pub(super) fn dismiss_toast(&mut self, cx: &mut Context<Self>) {
        self.toast = None;
        cx.notify();
    }

    // ── 描画 ──

    fn render_top_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let running = self.model.is_running();
        let progress = self.model.progress.clone();
        let status: SharedString = match (&self.engine_info, progress.text.is_empty()) {
            (None, _) => "読み取りの準備中…".into(),
            (Some(info), true) if !info.ready => "読み取りを使えません（理由は右下の知らせ）".into(),
            (Some(info), true) => format!("準備完了（{}）", info.name).into(),
            (_, false) => progress.text.clone().into(),
        };
        let pending = self.model.pending().len();
        h_flex()
            .h(px(52.))
            .px_4()
            .gap_3()
            .border_b_1()
            .border_color(Palette::border())
            .bg(Palette::raised())
            .child(
                h_flex()
                    .gap_2()
                    .text_color(Palette::primary_strong())
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(Icon::from(Fa::FileLines).text_color(Palette::primary()))
                    .child("文字読み取り"),
            )
            .child(
                h_flex()
                    .flex_1()
                    .gap_2()
                    .text_sm()
                    .text_color(Palette::text_muted())
                    .when(running, |row| row.child(Icon::from(Fa::HourglassHalf).small().text_color(Palette::primary())))
                    .child(status)
                    .when(running, |row| {
                        row.child(
                            div().w(px(160.)).h(px(6.)).rounded_full().bg(Palette::primary_soft()).child(
                                div().h_full().rounded_full().bg(Palette::primary()).w(relative(progress.ratio.max(0.03))),
                            ),
                        )
                    }),
            )
            .child(
                Button::new("add")
                    .icon(Fa::FileImport)
                    .label("追加")
                    .tooltip("ファイルを追加（Ctrl+O）。ドロップ・Ctrl+V でも入れられます")
                    .on_click(cx.listener(|this, _, window, cx| this.open_files(&OpenFiles, window, cx))),
            )
            .map(|bar| {
                if running {
                    bar.child(
                        Button::new("cancel")
                            .icon(Fa::Stop)
                            .label("中止")
                            .tooltip("読み取りを中止（Esc）")
                            .on_click(cx.listener(|this, _, window, cx| this.cancel_reading(&CancelReading, window, cx))),
                    )
                } else {
                    let label = if pending > 0 { format!("読み取る（{pending} 件）") } else { "読み取る".to_string() };
                    bar.child(
                        Button::new("start")
                            .primary()
                            .icon(Fa::Play)
                            .label(label)
                            .disabled(pending == 0 || self.engine.is_none())
                            .tooltip("追加したファイルを読み取る（Ctrl+Enter）")
                            .on_click(cx.listener(|this, _, window, cx| this.start_reading(&StartReading, window, cx))),
                    )
                }
            })
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("app")
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::open_files))
            .on_action(cx.listener(Self::start_reading))
            .on_action(cx.listener(Self::cancel_reading))
            .on_action(cx.listener(Self::copy_all))
            .on_action(cx.listener(|this, _: &PrevPage, _, cx| this.step_page(-1, cx)))
            .on_action(cx.listener(|this, _: &NextPage, _, cx| this.step_page(1, cx)))
            .on_drop(cx.listener(Self::on_drop_paths))
            .drag_over::<ExternalPaths>(|style, _, _, _| style.bg(Palette::primary_weak()))
            .size_full()
            .relative()
            .bg(Palette::surface())
            .text_color(Palette::text())
            .child(self.render_top_bar(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .child(self.render_file_list(cx))
                    .child(self.render_viewer(window, cx))
                    .child(self.render_text_pane(cx)),
            )
            .children(self.render_toast(cx))
    }
}
