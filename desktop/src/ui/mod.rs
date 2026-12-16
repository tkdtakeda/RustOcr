//! 画面。全体（app_view）と、役割ごとの部分（ファイル一覧・画像・文字・知らせ）。

mod app_view;
mod export_menu;
mod file_list;
mod rail;
mod settings_panel;
mod text_pane;
mod toast;
mod viewer;

pub use app_view::{AppView, bind_keys};
