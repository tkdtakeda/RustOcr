//! 画面の部品が読む素材（アイコンなど）。自前のアイコンを先に探し、無ければ GPUI Kit の素材を使う。

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = crate::icons::svg(path) {
            return Ok(Some(bytes));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}
