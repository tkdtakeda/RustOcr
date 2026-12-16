//! 画面。全体（app_view）と、役割ごとの部分（受け付け・ファイル一覧・画像・ページの道具・文字・脇のパネル・知らせ・元に戻す）。

mod app_view;
mod export_menu;
mod file_list;
mod help_panel;
mod history_panel;
mod intake;
mod page_tools;
mod rail;
mod samples_panel;
mod settings_panel;
mod text_pane;
mod toast;
mod undo_view;
mod viewer;

pub use app_view::{AppView, bind_keys};
