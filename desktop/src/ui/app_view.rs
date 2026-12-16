//! 画面全体（上部バー・左の帯・ファイル一覧・画像・文字）。ファイルの受け付けと読み取り・読み直しの進み具合の反映もここ。
//!
//! 描画・操作は役割ごとに分け（intake / rail / 各パネル / file_list / viewer / page_tools / text_pane /
//! export_menu / undo_view / toast）、状態は model.rs、設定は settings.rs、元に戻すは undo.rs に置く。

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
use crate::history;
use crate::model::{DocId, Workspace};
use crate::ocr_service::{EngineInfo, OcrService, Source};
use crate::settings::{self, Settings};
use crate::undo::Change;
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
        Undo,
        Redo,
        RemoveDoc,
        SelectPrevDoc,
        SelectNextDoc,
        TurnLeft,
        TurnRight,
        ToggleHelp,
    ]
);

const CONTEXT: &str = "OcrApp";
/// 文字の一覧にフォーカスがあるとき（↑↓・Enter・Space）。
pub(super) const LIST_CONTEXT: &str = "LineList";
/// 行を直しているとき（Esc でやめる）。
pub(super) const EDIT_CONTEXT: &str = "LineEdit";
/// ファイル一覧にフォーカスがあるとき（↑↓・Delete）。
pub(super) const FILES_CONTEXT: &str = "FileList";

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
        KeyBinding::new("f1", ToggleHelp, Some(CONTEXT)),
        KeyBinding::new("ctrl-z", Undo, Some(CONTEXT)),
        KeyBinding::new("ctrl-y", Redo, Some(CONTEXT)),
        KeyBinding::new("ctrl-shift-z", Redo, Some(CONTEXT)),
        // 入力欄では文字として使うので、押されたときに入力欄かどうかを見て譲る（turn_key）
        KeyBinding::new("[", TurnLeft, Some(CONTEXT)),
        KeyBinding::new("]", TurnRight, Some(CONTEXT)),
        KeyBinding::new("up", SelectPrevDoc, Some(FILES_CONTEXT)),
        KeyBinding::new("down", SelectNextDoc, Some(FILES_CONTEXT)),
        KeyBinding::new("delete", RemoveDoc, Some(FILES_CONTEXT)),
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

/// 画像の表示用データ（ファイルの番号・ページの位置ごと）。`usize::MAX` は読み取る前の元画像。
pub(super) type ImageCache = HashMap<(DocId, usize), Arc<Image>>;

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
    pub(super) files_focus: FocusHandle,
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
    /// 履歴で内訳を開いている記録（始めた時刻で見分ける）
    pub(super) history_open: HashSet<i64>,
    /// 取扱説明書で開いている章（空なら全部閉じる）
    pub(super) help_open: &'static str,
    pub(super) flash: Option<(Flash, u64)>,
    pub(super) toast: Option<Toast>,
    serial: u64,
    pub(super) paste_serial: usize,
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
            model: Workspace::with_settings(Settings::load(), history::load()),
            engine: None,
            engine_info: None,
            focus,
            lines_focus: cx.focus_handle(),
            files_focus: cx.focus_handle(),
            search,
            edit_input,
            editing: None,
            text_mode: TextMode::Lines,
            lines_scroll: ScrollHandle::new(),
            images: ImageCache::new(),
            panel: None,
            open_groups: HashSet::from(["read"]),
            history_open: HashSet::new(),
            help_open: "quick",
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

    // ── 読み取り ──

    pub(super) fn start_reading(&mut self, _: &StartReading, _: &mut Window, cx: &mut Context<Self>) {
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
        let engine_name = self.engine_info.as_ref().map(|i| i.name.clone()).unwrap_or_default();
        self.model.mark_submitted(job, &indexes, (history::now_ms(), engine_name));
        self.editing = None;
        cx.notify();
        self.watch(engine, job, cx);
    }

    /// 読み取りの進み具合を一定間隔で写し取る。
    pub(super) fn watch(&mut self, engine: OcrService, job: u64, cx: &mut Context<Self>) {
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
        let applied = self.model.apply(view, history::now_ms());
        for key in &applied.changed {
            self.images.remove(key);
        }
        self.refresh_images();
        match applied.reread {
            Some(Ok(done)) => {
                let label = done.label.replace("読み直しました", "読み直す");
                let change = Change::Page { doc: done.doc, before: Box::new(done.previous), after: Box::new(done.current) };
                let id = self.record(label, change);
                self.show_undo_toast(done.label, id, cx);
            }
            Some(Err(reason)) => self.show_toast(ToastKind::Error, reason, cx),
            None if applied.finished => {
                let summary = self.model.summary();
                // 次にすること（要確認を見る）を知らせに添えて、迷わず進めるようにする
                let action = (self.model.total_review_count() > 0)
                    .then(|| ToastAction::new("要確認へ（F8）", |this, cx| {
                        this.goto_next_review_from_toast(cx);
                    }));
                self.show_toast_with(ToastKind::Done, format!("読み取りが終わりました：{summary}"), action, cx);
            }
            None => {}
        }
        if let Some(record) = applied.record {
            history::push(&mut self.model.log, record);
            self.save_log(cx);
        }
        cx.notify();
        applied.finished
    }

    /// Esc：読み取り中なら中止、そうでなければ開いているパネルを閉じる。
    fn cancel_reading(&mut self, _: &CancelReading, _: &mut Window, cx: &mut Context<Self>) {
        if let (Some(engine), Some((job, _))) = (&self.engine, self.model.job) {
            engine.cancel(job);
            self.show_toast(ToastKind::Info, "中止しています…（区切りのよいところで止まります）".into(), cx);
        } else if self.panel.take().is_some() {
            cx.notify();
        }
    }

    /// [ ] で回す。入力欄で打ったときは文字として譲る。
    fn turn_key(&mut self, delta: i32, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_some() || self.search.read(cx).focus_handle(cx).is_focused(window) {
            cx.propagate();
            return;
        }
        if self.model.current_page().is_some() {
            self.reread(super::page_tools::Reread::Turn(delta), cx);
        }
    }

    /// 読み終えたページの確認用画像を用意する。
    pub(super) fn refresh_images(&mut self) {
        for doc in &self.model.docs {
            for (pi, page) in doc.pages.iter().enumerate() {
                if !page.preview.is_empty() && !self.images.contains_key(&(doc.id, pi)) {
                    let image = Image::from_bytes(ImageFormat::Jpeg, page.preview.to_vec());
                    self.images.insert((doc.id, pi), Arc::new(image));
                }
            }
        }
    }

    // ── 設定 ──

    /// 設定を変えて保存し、変えた欄を光らせる。表記の補正なら、直していない行に当て直す。
    /// Ctrl+Z で戻せる。
    pub(super) fn change_setting(&mut self, key: settings::Key, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let before = self.model.settings.clone();
        change(&mut self.model.settings);
        if self.model.settings == before {
            return;
        }
        let after = Box::new(self.model.settings.clone());
        self.record("設定の変更", Change::Settings { before: Box::new(before), after });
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

    /// 設定をまとめて置き換える（初期値に戻す）。Ctrl+Z・知らせで戻せる。
    pub(super) fn replace_settings(&mut self, settings: Settings, text: String, cx: &mut Context<Self>) {
        let before = Box::new(std::mem::replace(&mut self.model.settings, settings));
        let after = Box::new(self.model.settings.clone());
        self.model.reapply_filters();
        self.save_settings(cx);
        let id = self.record("設定を初期値に戻す", Change::Settings { before, after });
        self.show_undo_toast(text, id, cx);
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
            (Some(_), true) if self.model.docs.is_empty() => "準備完了。ファイルを入れてください".into(),
            (Some(_), true) => "準備完了".into(),
            // 終わった後は、直したり確かめたりした結果をその都度数え直す。
            (_, false) if !running => self.model.summary().into(),
            (_, false) => progress.text.clone().into(),
        };
        let pending = self.model.pending().len();
        let engine_name: SharedString = self.engine_info.as_ref().map(|i| format!("読み取りエンジン：{}", i.name)).unwrap_or_default().into();
        let can_undo = self.model.undo.can_undo();
        let can_redo = self.model.undo.can_redo();
        let undo_hint = self.undo_hint(false);
        let redo_hint = self.undo_hint(true);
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
                    .child(div().id("status").truncate().child(status).when(!engine_name.is_empty(), |d| {
                        d.tooltip(move |window, cx| Tooltip::new(engine_name.clone()).build(window, cx))
                    }))
                    .when(running, |row| {
                        row.child(
                            div().w(px(160.)).h(px(6.)).flex_none().rounded_full().bg(Palette::primary_soft()).child(
                                div().h_full().rounded_full().bg(Palette::primary()).w(relative(progress.ratio.max(0.03))),
                            ),
                        )
                    }),
            )
            // 元に戻す・やり直す：何が戻るかを説明に出す（覚えていなくても選べるように）
            .child(
                h_flex()
                    .child(
                        Button::new("undo")
                            .ghost()
                            .icon(Fa::ArrowRotateLeft)
                            .tooltip(undo_hint)
                            .disabled(!can_undo)
                            .on_click(cx.listener(|this, _, _, cx| this.undo(cx))),
                    )
                    .child(
                        Button::new("redo")
                            .ghost()
                            .icon(Fa::ArrowRotateRight)
                            .tooltip(redo_hint)
                            .disabled(!can_redo)
                            .on_click(cx.listener(|this, _, _, cx| this.redo(cx))),
                    ),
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
        // 押したボタンが消えたり使えなくなったりしてフォーカスが外れても、キー操作が効き続けるようにする
        if window.focused(cx).is_none() {
            self.focus.focus(window, cx);
        }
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
            .on_action(cx.listener(|this, _: &ToggleHelp, _, cx| this.toggle_panel(Panel::Help, cx)))
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.undo(cx)))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.redo(cx)))
            .on_action(cx.listener(|this, _: &TurnLeft, window, cx| this.turn_key(-90, window, cx)))
            .on_action(cx.listener(|this, _: &TurnRight, window, cx| this.turn_key(90, window, cx)))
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

use gpui_kit::component::tooltip::Tooltip;
