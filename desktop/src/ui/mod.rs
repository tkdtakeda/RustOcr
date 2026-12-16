//! 画面。全体（app_view）と、役割ごとの部分（ファイル一覧・画像・文字・知らせ）。

mod app_view;
mod file_list;
mod text_pane;
mod toast;
mod viewer;

pub use app_view::{AppView, bind_keys};
