//! 画面全体（上部バー・左の帯・ファイル一覧・画像・文字）。ファイルの受け付けと読み取り・読み直しの進み具合の反映もここ。
//!
//! 描画は役割ごとに分け（rail / settings_panel / file_list / viewer / text_pane / export_menu / toast）、
//! 状態は model.rs、設定は settings.rs に置く。

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::rail::Panel;
use super::toast::{Toast, ToastAction, ToastKind};
use crate::icons::Fa;
use crate::model::Workspace;
use crate::ocr_service::{EngineInfo, OcrService, Source};
use crate::settings::{self, Settings};
use crate::theme::Palette;

actions!(
    ocr_app,
    [
        Paste,
        OpenFiles,
        StartReading,
        CancelReading,
        CopyAll,
        SaveDefault,
        PrevPage,
        NextPage,
        NextReview,
        ToggleSettings,
        SelectPrevLine,
        SelectNextLine,
        EditLine,
        ToggleReviewed,
        CancelEdit,
    ]
);

const CONTEXT: &str = "OcrApp";
/// 文字の一覧にフォーカスがあるとき（↑↓・Enter・Space）。
pub(super) const LIST_CONTEXT: &str = "LineList";
/// 行を直しているとき（Esc でやめる）。
pub(super) const EDIT_CONTEXT: &str = "LineEdit";

/// キー操作の割り当て。
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-v", Paste, Some(CONTEXT)),
        KeyBinding::new("ctrl-o", OpenFiles, Some(CONTEXT)),
        KeyBinding::new("ctrl-enter", StartReading, Some(CONTEXT)),
        KeyBinding::new("escape", CancelReading, Some(CONTEXT)),
        KeyBinding::new("ctrl-s", SaveDefault, Some(CONTEXT)),
        KeyBinding::new("ctrl-,", ToggleSettings, Some(CONTEXT)),
        KeyBinding::new("pageup", PrevPage, Some(CONTEXT)),
        KeyBinding::new("pagedown", NextPage, Some(CONTEXT)),
        KeyBinding::new("f8", NextReview, Some(CONTEXT)),
        KeyBinding::new("up", SelectPrevLine, Some(LIST_CONTEXT)),
        KeyBinding::new("down", SelectNextLine, Some(LIST_CONTEXT)),
        KeyBinding::new("enter", EditLine, Some(LIST_CONTEXT)),
        KeyBinding::new("space", ToggleReviewed, Some(LIST_CONTEXT)),
        KeyBinding::new("escape", CancelEdit, Some(EDIT_CONTEXT)),
    ]);
}

const POLL_EVERY: Duration = Duration::from_millis(200);
/// 反映を知らせる光り方の長さ。
const FLASH_FOR: Duration = Duration::from_millis(900);

/// 画像の表示用データ（ファイル番号・ページの位置ごと）。`usize::MAX` は読み取る前の元画像。
pub(super) type ImageCache = HashMap<(usize, usize), Arc<Image>>;

/// 文字の出し方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TextMode {
    /// 行ごと（確かめて直す）
    Lines,
    /// 全文（出力と同じまとめ方で確かめる）
    Full,
}

/// 反映したことを短く光らせて示す場所。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Flash {
    Line { doc: usize, page: usize, line: usize },
    Setting(settings::Key),
}

pub struct AppView {
    pub(super) model: Workspace,
    pub(super) engine: Option<OcrService>,
    pub(super) engine_info: Option<EngineInfo>,
    focus: FocusHandle,
    pub(super) lines_focus: FocusHandle,
    pub(super) search: Entity<InputState>,
    pub(super) edit_input: Entity<InputState>,
    /// 直している行（いま選んでいるページの何行目か）
    pub(super) editing: Option<usize>,
    pub(super) text_mode: TextMode,
    pub(super) lines_scroll: ScrollHandle,
    pub(super) images: ImageCache,
    /// 左の帯から開いているパネル（既定は閉じる）
    pub(super) panel: Option<Panel>,
    /// 設定パネルで開いている塊
    pub(super) open_groups: HashSet<&'static str>,
    pub(super) flash: Option<(Flash, u64)>,
    pub(super) toast: Option<Toast>,
    serial: u64,
    paste_serial: usize,
    _subscriptions: Vec<Subscription>,
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("読み取った文字を探す（日本語も入力できます）"));
        let edit_input = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&search, window, |_, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&edit_input, window, |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { shift, .. } => this.commit_and_move(if *shift { -1 } else { 1 }, window, cx),
                InputEvent::Blur => this.commit_edit(cx),
                _ => {}
            }),
        ];
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self::start_engine(cx);
        let mut this = Self {
            model: Workspace::with_settings(Settings::load()),
            engine: None,
            engine_info: None,
            focus,
            lines_focus: cx.focus_handle(),
            search,
            edit_input,
            editing: None,
            text_mode: TextMode::Lines,
            lines_scroll: ScrollHandle::new(),
            images: ImageCache::new(),
            panel: None,
            open_groups: HashSet::from(["read"]),
            flash: None,
            toast: None,
            serial: 0,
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
        self.editing = None;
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
        let Some(bytes) = self.model.docs.get(doc).map(|d| d.bytes.clone()) else { return };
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
        let job = engine.submit(files, self.model.settings.job_options());
        self.model.mark_submitted(job, &indexes);
        self.editing = None;
        cx.notify();
        self.watch(engine, job, cx);
    }

    /// 選んでいるページを、PDF の文字を使わずに画像として読み直す。
    pub(super) fn reread_as_image(&mut self, cx: &mut Context<Self>) {
        let (Some(engine), Some(doc), Some(page)) = (self.engine.clone(), self.model.selected_doc, self.model.current_page().cloned()) else {
            return;
        };
        if self.model.is_running() {
            self.show_toast(ToastKind::Warn, "いまの読み取りが終わってから実行してください".into(), cx);
            return;
        }
        let mut options = self.model.settings.job_options();
        options.load.pdf_use_text_layer = false;
        options.target = Some(rust_ocr::jobs::PageTarget { page: page.index, rotation: page.rotation, deskew: true });
        let d = &self.model.docs[doc];
        let job = engine.submit(vec![(d.name.clone(), d.bytes.to_vec())], options);
        if self.model.mark_reread(job, doc, self.model.selected_page, "画像として読み直しました（OCR）".into()) {
            self.editing = None;
            cx.notify();
            self.watch(engine, job, cx);
        }
    }

    /// 読み取りの進み具合を一定間隔で写し取る。
    fn watch(&mut self, engine: OcrService, job: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                let revision = this.update(cx, |this, _| this.model.job.map(|(_, r)| r).unwrap_or(0))?;
                let Some(view) = engine.poll(job, revision) else { continue };
                let finished = this.update(cx, |this, cx| this.on_progress(&view, cx))?;
                if finished {
                    break;
                }
            }
            anyhow::Ok(())
        })
        .detach();
    }

    fn on_progress(&mut self, view: &crate::ocr_service::JobView, cx: &mut Context<Self>) -> bool {
        let applied = self.model.apply(view);
        for key in &applied.changed {
            self.images.remove(key);
        }
        self.refresh_images();
        match applied.reread {
            Some(Ok(done)) => {
                let action = ToastAction::new("元に戻す", move |this, cx| {
                    if let Some(pos) = this.model.replace_page(done.doc, done.previous.clone()) {
                        this.images.remove(&(done.doc, pos));
                        this.refresh_images();
                        this.show_toast(ToastKind::Info, "読み直す前の結果に戻しました".into(), cx);
                    }
                });
                self.show_toast_with(ToastKind::Done, done.label, Some(action), cx);
            }
            Some(Err(reason)) => self.show_toast(ToastKind::Error, reason, cx),
            None if applied.finished => {
                let summary = self.model.summary();
                self.show_toast(ToastKind::Done, format!("読み取りが終わりました：{summary}"), cx);
            }
            None => {}
        }
        cx.notify();
        applied.finished
    }

    fn cancel_reading(&mut self, _: &CancelReading, _: &mut Window, cx: &mut Context<Self>) {
        if let (Some(engine), Some((job, _))) = (&self.engine, self.model.job) {
            engine.cancel(job);
            self.show_toast(ToastKind::Info, "中止しています…（区切りのよいところで止まります）".into(), cx);
        }
    }

    /// 読み終えたページの確認用画像を用意する。
    pub(super) fn refresh_images(&mut self) {
        for (di, doc) in self.model.docs.iter().enumerate() {
            for (pi, page) in doc.pages.iter().enumerate() {
                if !page.preview.is_empty() && !self.images.contains_key(&(di, pi)) {
                    let image = Image::from_bytes(ImageFormat::Jpeg, page.preview.to_vec());
                    self.images.insert((di, pi), Arc::new(image));
                }
            }
        }
    }

    // ── 設定 ──

    /// 設定を変えて保存し、変えた欄を光らせる。表記の補正なら、直していない行に当て直す。
    pub(super) fn change_setting(&mut self, key: settings::Key, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        change(&mut self.model.settings);
        if matches!(key, settings::Key::Filter(_)) {
            self.model.reapply_filters();
        }
        self.save_settings(cx);
        self.flash(Flash::Setting(key), cx);
    }

    pub(super) fn save_settings(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = self.model.settings.save() {
            self.show_toast(ToastKind::Warn, format!("設定を保存できませんでした（この起動中は使えます）：{e}"), cx);
        }
        cx.notify();
    }

    pub(super) fn replace_settings(&mut self, settings: Settings, cx: &mut Context<Self>) {
        self.model.settings = settings;
        self.model.reapply_filters();
        self.save_settings(cx);
    }

    // ── 知らせ・光らせる ──

    pub(super) fn show_toast(&mut self, kind: ToastKind, text: String, cx: &mut Context<Self>) {
        self.show_toast_with(kind, text, None, cx);
    }

    pub(super) fn show_toast_with(&mut self, kind: ToastKind, text: String, action: Option<ToastAction>, cx: &mut Context<Self>) {
        self.serial += 1;
        let serial = self.serial;
        // 「元に戻す」付きは押す時間を残すため長めに出す
        let stay = match (kind, action.is_some()) {
            (ToastKind::Error, _) | (_, true) => Duration::from_secs(8),
            _ => Duration::from_secs(4),
        };
        self.toast = Some(Toast { kind, text: text.into(), action, serial });
        cx.notify();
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

    /// 入力したことが反映されたと、目で分かるように短く光らせる。
    pub(super) fn flash(&mut self, target: Flash, cx: &mut Context<Self>) {
        self.serial += 1;
        let serial = self.serial;
        self.flash = Some((target, serial));
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FLASH_FOR).await;
            this.update(cx, |this, cx| {
                if this.flash.is_some_and(|(_, s)| s == serial) {
                    this.flash = None;
                    cx.notify();
                }
            })
        })
        .detach();
    }

    pub(super) fn is_flashing(&self, target: Flash) -> bool {
        self.flash.is_some_and(|(t, _)| t == target)
    }

    // ── 描画 ──

    fn render_top_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let running = self.model.is_running();
        let progress = self.model.progress.clone();
        let status: SharedString = match (&self.engine_info, progress.text.is_empty()) {
            (None, _) => "読み取りの準備中…".into(),
            (Some(info), true) if !info.ready => "読み取りを使えません（理由は右下の知らせ）".into(),
            (Some(info), true) => format!("準備完了（{}）", info.name).into(),
            // 終わった後は、直したり確かめたりした結果をその都度数え直す。
            (_, false) if !running => self.model.summary().into(),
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
                    .min_w_0()
                    .gap_2()
                    .text_sm()
                    .text_color(Palette::text_muted())
                    .when(running, |row| row.child(Icon::from(Fa::HourglassHalf).small().text_color(Palette::primary())))
                    .child(div().truncate().child(status))
                    .when(running, |row| {
                        row.child(
                            div().w(px(160.)).h(px(6.)).flex_none().rounded_full().bg(Palette::primary_soft()).child(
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
            .child(self.render_export_button(cx))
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
            .on_action(cx.listener(|this, _: &CopyAll, _, cx| this.copy_current(cx)))
            .on_action(cx.listener(|this, _: &SaveDefault, _, cx| this.export(this.model.settings.export_format, cx)))
            .on_action(cx.listener(|this, _: &ToggleSettings, _, cx| this.toggle_panel(Panel::Settings, cx)))
            .on_action(cx.listener(|this, _: &PrevPage, _, cx| this.step_page(-1, cx)))
            .on_action(cx.listener(|this, _: &NextPage, _, cx| this.step_page(1, cx)))
            .on_action(cx.listener(|this, _: &NextReview, window, cx| this.goto_next_review(window, cx)))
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
                    .relative()
                    .items_start()
                    .child(self.render_rail(cx))
                    .child(self.render_file_list(cx))
                    .child(self.render_viewer(window, cx))
                    .child(self.render_text_pane(window, cx))
                    // 脇の画面は上に重ねて出す。開いても画像の広さは変わらない。
                    .children(self.render_panel(cx)),
            )
            .children(self.render_toast(cx))
    }
}

/// ページの文字の出どころの表示（画像の見出しに出す）。
pub(super) fn source_icon(source: Source) -> Fa {
    match source {
        Source::Ocr => Fa::Image,
        Source::PdfText => Fa::FileLines,
    }
}
