//! 画面で使うアイコン（Font Awesome Free 7.3.1 の SVG を実行ファイルに埋め込む。アイコンは CC BY 4.0）。
//!
//! アイコンを足すときは、`assets/icons/fa/` に SVG を置き、下の `fa_icons!` に 1 行足す。

use std::borrow::Cow;

use gpui_kit::SharedString;
use gpui_kit::component::IconNamed;

macro_rules! fa_icons {
    ($($name:ident => $file:literal,)*) => {
        /// Font Awesome のアイコン。
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Fa {
            $($name,)*
        }

        impl IconNamed for Fa {
            fn path(self) -> SharedString {
                match self {
                    $(Fa::$name => concat!("fa/", $file, ".svg"),)*
                }
                .into()
            }
        }

        /// `fa/〇〇.svg` の中身（無ければ None）。
        pub fn svg(path: &str) -> Option<Cow<'static, [u8]>> {
            match path {
                $(concat!("fa/", $file, ".svg") => Some(Cow::Borrowed(include_bytes!(concat!("../assets/icons/fa/", $file, ".svg")).as_slice())),)*
                _ => None,
            }
        }
    };
}

fa_icons! {
    FileImport => "file-import",
    Play => "play",
    Stop => "stop",
    CircleCheck => "circle-check",
    TriangleExclamation => "triangle-exclamation",
    CircleXmark => "circle-xmark",
    Xmark => "xmark",
    Copy => "copy",
    AlignLeft => "align-left",
    Image => "image",
    MagnifyingGlass => "magnifying-glass",
    FileLines => "file-lines",
    FolderOpen => "folder-open",
    Paste => "paste",
    HourglassHalf => "hourglass-half",
    ChevronLeft => "chevron-left",
    ChevronRight => "chevron-right",
    RotateRight => "rotate-right",
    RulerHorizontal => "ruler-horizontal",
    Sliders => "sliders",
    Pen => "pen",
    RotateLeft => "rotate-left",
    Check => "check",
    ChevronDown => "chevron-down",
    FileCsv => "file-csv",
    FileCode => "file-code",
    WandMagicSparkles => "wand-magic-sparkles",
    SpellCheck => "spell-check",
    FileExport => "file-export",
    ArrowsRotate => "arrows-rotate",
    Minus => "minus",
    Plus => "plus",
    FlaskVial => "flask-vial",
    ClockRotateLeft => "clock-rotate-left",
    CircleQuestion => "circle-question",
    ArrowRotateLeft => "arrow-rotate-left",
    ArrowRotateRight => "arrow-rotate-right",
    TrashCan => "trash-can",
    Broom => "broom",
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_embedded() {
        for icon in [Fa::FileImport, Fa::Play, Fa::HourglassHalf, Fa::MagnifyingGlass, Fa::RulerHorizontal] {
            let path = icon.path();
            assert!(svg(&path).is_some_and(|b| b.starts_with(b"<svg")), "{path}");
        }
        assert!(svg("fa/nothing.svg").is_none());
    }
}
