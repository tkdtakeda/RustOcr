//! RustOcr の画面（GPUI）。ブラウザを使わず、1 つの窓で読み取りまで行う。
//!
//! 組み立て：素材（アイコン）→ 部品集の初期化 → 配色 → キー操作 → 窓。
//! 読み取りの処理は `rust_ocr`（リポジトリ直下の src/）を直接呼ぶ（ocr_service.rs）。
//! 診断用の起動（`--gpu-check` など）は cli.rs。

// 黒いコンソール窓を出さない（ログは RUST_LOG を設定したときだけファイルに書く）
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod assets;
mod cli;
mod export;
mod filters;
mod help;
mod history;
mod icons;
mod model;
mod ocr_service;
mod samples;
mod settings;
mod theme;
mod ui;
mod undo;

use gpui_kit::*;

fn main() {
    init_log();
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = cli::run(&args) {
        std::process::exit(code);
    }
    rust_ocr::power::keep_full_speed();
    gpui_kit::application().with_assets(assets::AppAssets).run(|cx| {
        gpui_kit::init(cx);
        theme::apply(cx);
        ui::bind_keys(cx);
        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(960.), px(600.))),
                titlebar: Some(TitlebarOptions { title: Some("文字読み取り（RustOcr）".into()), ..Default::default() }),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| ui::AppView::new(window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

/// RUST_LOG があればログをファイルに書く（工程別の所要時間などの調査用。run-debug.bat）。
/// 書き先は RUST_OCR_LOG（無ければ今のフォルダの RustOcr.log）。
fn init_log() {
    if std::env::var("RUST_LOG").is_err() {
        return;
    }
    let path = std::env::var("RUST_OCR_LOG").unwrap_or_else(|_| "RustOcr.log".into());
    if let Ok(file) = std::fs::File::create(path) {
        tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(file))
            .init();
    }
}
