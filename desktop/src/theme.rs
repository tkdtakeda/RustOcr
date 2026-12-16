//! 色と文字（色彩理論にもとづく配色。ブラウザ版の tokens.css と同じ値）。
//!
//! 主色は落ち着いた青、地は白、補助は類似色の青緑、要確認は分裂補色の琥珀。
//! 部品は `Palette` の意味づけした名前だけを使い、値はここにしか書かない。

use gpui_kit::component::Theme;
use gpui_kit::{App, Hsla, px, rgb, rgba};

/// 意味づけした色。
pub struct Palette;

impl Palette {
    pub fn primary() -> Hsla {
        rgb(0x2f6690).into()
    }
    pub fn primary_hover() -> Hsla {
        rgb(0x244f71).into()
    }
    pub fn primary_strong() -> Hsla {
        rgb(0x1b3c56).into()
    }
    pub fn primary_weak() -> Hsla {
        rgb(0xeef4f9).into()
    }
    pub fn primary_soft() -> Hsla {
        rgb(0xdde9f3).into()
    }
    pub fn surface() -> Hsla {
        rgb(0xf3f6f9).into()
    }
    pub fn raised() -> Hsla {
        rgb(0xffffff).into()
    }
    pub fn border() -> Hsla {
        rgb(0xd5dde6).into()
    }
    pub fn border_soft() -> Hsla {
        rgb(0xe7ecf1).into()
    }
    pub fn text() -> Hsla {
        rgb(0x1b242d).into()
    }
    pub fn text_muted() -> Hsla {
        rgb(0x5a6979).into()
    }
    pub fn text_faint() -> Hsla {
        rgb(0x93a1b0).into()
    }
    pub fn warn() -> Hsla {
        rgb(0xa8690f).into()
    }
    pub fn warn_weak() -> Hsla {
        rgb(0xfdf6e8).into()
    }
    pub fn ok() -> Hsla {
        rgb(0x2a6e45).into()
    }
    pub fn ok_weak() -> Hsla {
        rgb(0xe8f4ec).into()
    }
    pub fn danger() -> Hsla {
        rgb(0xa5342c).into()
    }
    pub fn danger_weak() -> Hsla {
        rgb(0xfbeceb).into()
    }
    /// 画像の上の文字の枠。
    pub fn box_line() -> Hsla {
        rgba(0x2f6690e6).into()
    }
    pub fn box_fill() -> Hsla {
        rgba(0x2f669012).into()
    }
    pub fn box_active_fill() -> Hsla {
        rgba(0x2f669038).into()
    }
    pub fn box_warn() -> Hsla {
        rgba(0xa8690ff2).into()
    }
}

/// 画面の部品集（gpui-component）の色・文字を、上の配色に合わせる。
pub fn apply(cx: &mut App) {
    // Theme::update で変えると、部品ごとの色（ボタンの主色など）にも同じ値が行き渡る
    Theme::update(cx, |theme| {
        theme.primary = Palette::primary();
        theme.primary_hover = Palette::primary_hover();
        theme.primary_active = Palette::primary_strong();
        theme.primary_foreground = Palette::raised();
        theme.button_primary = Palette::primary();
        theme.button_primary_hover = Palette::primary_hover();
        theme.button_primary_active = Palette::primary_strong();
        theme.button_primary_foreground = Palette::raised();
        theme.ring = rgb(0x3f78a8).into();
        theme.background = Palette::raised();
        theme.foreground = Palette::text();
        theme.border = Palette::border();
        theme.input = Palette::border();
        theme.muted = Palette::surface();
        theme.muted_foreground = Palette::text_muted();
        theme.accent = Palette::primary_weak();
        theme.list_active = Palette::primary_weak();
        theme.list_active_border = Palette::primary();
        theme.warning = Palette::warn();
        theme.success = Palette::ok();
        theme.danger = Palette::danger();
        theme.button_danger = Palette::danger();
        theme.button_danger_foreground = Palette::raised();
        theme.radius = px(6.);
        theme.font_size = px(15.);
        // Windows は日本語の字形をそろえるため、游ゴシック UI を使う（無ければ Windows が代わりを選ぶ）
        if cfg!(windows) {
            theme.font_family = "Yu Gothic UI".into();
        }
    });
}
