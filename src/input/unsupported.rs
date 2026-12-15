//! 名前は知られているが、読み込めない形式。理由と回避方法を伝えるために登録する。

use super::{DocumentLoader, LoadError, LoadOptions, OpenedDocument};

pub struct UnsupportedLoader {
    name: &'static str,
    extensions: &'static [&'static str],
    reason: &'static str,
}

impl UnsupportedLoader {
    pub fn heic() -> Self {
        Self {
            name: "HEIC / HEIF（iPhone の写真）",
            extensions: &["heic", "heif"],
            reason: "HEIC は読み込めません。JPEG に書き出してから入れてください（iPhone は「設定 > カメラ > フォーマット > 互換性優先」で JPEG になります）",
        }
    }

    pub fn avif() -> Self {
        Self {
            name: "AVIF",
            extensions: &["avif"],
            reason: "AVIF は読み込めません。PNG か JPEG に変換してから入れてください",
        }
    }
}

impl DocumentLoader for UnsupportedLoader {
    fn name(&self) -> &'static str {
        self.name
    }

    fn extensions(&self) -> &'static [&'static str] {
        self.extensions
    }

    fn unavailable_reason(&self) -> Option<String> {
        Some(self.reason.to_string())
    }

    fn open<'a>(&'a self, _b: Vec<u8>, _o: &LoadOptions) -> Result<Box<dyn OpenedDocument + 'a>, LoadError> {
        Err(LoadError::Unsupported(self.reason.to_string()))
    }
}
