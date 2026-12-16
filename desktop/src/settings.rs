//! 利用者が変えられる設定。ブラウザ版の「読み取り設定」と同じ項目・同じ初期値。
//!
//! 設定は JSON で保存し、次に起動したときも使う（Windows：%APPDATA%\RustOcr\desktop-settings.json）。

use std::collections::BTreeMap;
use std::path::PathBuf;

use rust_ocr::input::LoadOptions;
use rust_ocr::jobs::JobOptions;
use rust_ocr::ocr::{OcrOptions, QualityPreset};
use serde::{Deserialize, Serialize};

/// 同じ行に並んだ項目の区切り。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JoinSameRow {
    Space,
    Tab,
}

impl JoinSameRow {
    pub fn separator(self) -> &'static str {
        match self {
            JoinSameRow::Space => " ",
            JoinSameRow::Tab => "\t",
        }
    }
}

/// 出力の形式（上部バーの「保存」で使う）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Clipboard,
    Txt,
    Csv,
    Json,
    Md,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 5] =
        [ExportFormat::Clipboard, ExportFormat::Txt, ExportFormat::Csv, ExportFormat::Json, ExportFormat::Md];

    /// メニューに出す名前。
    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Clipboard => "クリップボードにコピー",
            ExportFormat::Txt => "テキスト（.txt）で保存",
            ExportFormat::Csv => "CSV（Excel 向け・行ごと）で保存",
            ExportFormat::Json => "JSON（位置・確からしさ付き）で保存",
            ExportFormat::Md => "Markdown（.md）で保存",
        }
    }

    /// ボタンに出す短い動詞。
    pub fn verb(self) -> &'static str {
        match self {
            ExportFormat::Clipboard => "コピー",
            ExportFormat::Txt => ".txt で保存",
            ExportFormat::Csv => "CSV で保存",
            ExportFormat::Json => "JSON で保存",
            ExportFormat::Md => ".md で保存",
        }
    }

    pub fn extension(self) -> Option<&'static str> {
        match self {
            ExportFormat::Clipboard => None,
            ExportFormat::Txt => Some("txt"),
            ExportFormat::Csv => Some("csv"),
            ExportFormat::Json => Some("json"),
            ExportFormat::Md => Some("md"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 速さと精度
    pub quality: QualityPreset,
    /// 向き・傾きを自動で直して読む
    pub use_angle_cls: bool,
    /// PDF に文字データがあれば、それを使う
    pub pdf_use_text_layer: bool,
    /// PDF を画像にするときの細かさ（dpi）
    pub pdf_dpi: u32,
    /// これ未満の確からしさ（%）の行は出さない
    pub drop_score: u8,
    /// これ未満の確からしさ（%）の行を「要確認」にする
    pub review_threshold: u8,
    /// 表記の補正（id → 使うか）。書いていないものは補正ごとの初期値。
    pub filters: BTreeMap<String, bool>,
    pub join_same_row: JoinSameRow,
    /// 複数ページのとき「--- 2 ページ ---」の区切りを入れる
    pub page_separator: bool,
    /// 前回使った出力の形式
    pub export_format: ExportFormat,
    /// 前回保存したフォルダ
    pub last_dir: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            quality: QualityPreset::Balanced,
            use_angle_cls: true,
            pdf_use_text_layer: true,
            pdf_dpi: 200,
            drop_score: 30,
            review_threshold: 80,
            filters: BTreeMap::new(),
            join_same_row: JoinSameRow::Space,
            page_separator: true,
            export_format: ExportFormat::Clipboard,
            last_dir: None,
        }
    }
}

/// 設定の項目（変更の数え方・反映の知らせ方に使う）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Quality,
    UseAngleCls,
    PdfUseTextLayer,
    PdfDpi,
    DropScore,
    ReviewThreshold,
    Filter(&'static str),
    JoinSameRow,
    PageSeparator,
}

impl Key {
    /// 設定の塊。
    pub const READ: [Key; 5] = [Key::Quality, Key::UseAngleCls, Key::PdfUseTextLayer, Key::PdfDpi, Key::DropScore];
    pub const OUTPUT: [Key; 2] = [Key::JoinSameRow, Key::PageSeparator];
}

impl Settings {
    /// 読み取りに渡す指定（ブラウザ版の optionsFromSettings と同じ）。
    pub fn job_options(&self) -> JobOptions {
        JobOptions {
            ocr: OcrOptions {
                quality: self.quality,
                use_angle_cls: self.use_angle_cls,
                drop_score: f32::from(self.drop_score.min(100)) / 100.0,
                ..OcrOptions::default()
            },
            load: LoadOptions { pdf_dpi: self.pdf_dpi, pdf_use_text_layer: self.pdf_use_text_layer },
            // 「向きを自動で直す」1 つで、ページの向きと行の向きの両方を切り替える
            auto_rotate_page: self.use_angle_cls,
            target: None,
        }
    }

    /// 表記の補正を使うか（書いていなければ、補正ごとの初期値）。
    pub fn filter_on(&self, id: &str, default_on: bool) -> bool {
        self.filters.get(id).copied().unwrap_or(default_on)
    }

    /// 初期値から変えているか。
    pub fn is_changed(&self, key: Key) -> bool {
        let d = Settings::default();
        match key {
            Key::Quality => self.quality != d.quality,
            Key::UseAngleCls => self.use_angle_cls != d.use_angle_cls,
            Key::PdfUseTextLayer => self.pdf_use_text_layer != d.pdf_use_text_layer,
            Key::PdfDpi => self.pdf_dpi != d.pdf_dpi,
            Key::DropScore => self.drop_score != d.drop_score,
            Key::ReviewThreshold => self.review_threshold != d.review_threshold,
            Key::Filter(id) => {
                let default_on = crate::filters::find(id).is_some_and(|f| f.default_on);
                self.filter_on(id, default_on) != default_on
            }
            Key::JoinSameRow => self.join_same_row != d.join_same_row,
            Key::PageSeparator => self.page_separator != d.page_separator,
        }
    }

    pub fn changed_in(&self, keys: &[Key]) -> usize {
        keys.iter().filter(|k| self.is_changed(**k)).count()
    }

    /// 初期値から変えた項目の数（出力の形式は「前回の選択」なので数えない）。
    pub fn changed_count(&self) -> usize {
        let filters: Vec<Key> = crate::filters::ALL.iter().map(|f| Key::Filter(f.id)).collect();
        self.changed_in(&Key::READ) + self.changed_in(&[Key::ReviewThreshold]) + self.changed_in(&filters) + self.changed_in(&Key::OUTPUT)
    }

    /// 前回の設定を読む。無い・壊れているときは初期値（壊れた設定で起動できなくならないように）。
    pub fn load() -> Self {
        config_file(SETTINGS_FILE)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// 保存する。失敗しても画面の操作は続けられるよう、理由を返すだけにする。
    pub fn save(&self) -> Result<(), String> {
        save_json(SETTINGS_FILE, self)
    }
}

const SETTINGS_FILE: &str = "desktop-settings.json";

/// 速さと精度の呼び名（設定・履歴で同じ言葉を使う）。
pub const QUALITY_LABELS: [(QualityPreset, &str); 3] =
    [(QualityPreset::Fast, "速さ優先"), (QualityPreset::Balanced, "標準"), (QualityPreset::Precise, "精度優先")];

pub fn quality_label(q: QualityPreset) -> &'static str {
    QUALITY_LABELS.iter().find(|(k, _)| *k == q).map_or("", |(_, l)| l)
}

/// 設定フォルダの JSON を書く（無ければフォルダを作る）。失敗しても操作は続けられるよう、理由を返すだけにする。
pub fn save_json(name: &str, value: &impl Serialize) -> Result<(), String> {
    let path = config_file(name).ok_or("設定の保存先が見つかりません")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| e.to_string())
}

/// 保存の画面で最初に開くフォルダ（前回のフォルダ、無ければ「ドキュメント」）。
pub fn save_dir(settings: &Settings) -> PathBuf {
    if let Some(d) = settings.last_dir.as_ref().filter(|d| d.is_dir()) {
        return d.clone();
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
    let docs = home.join("Documents");
    if docs.is_dir() { docs } else { home }
}

/// 設定フォルダの中のファイル。Windows は %APPDATA%\RustOcr、ほかは $XDG_CONFIG_HOME（無ければ ~/.config）/rustocr。
pub fn config_file(name: &str) -> Option<PathBuf> {
    let dir = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?).join("RustOcr")
    } else if let Some(x) = std::env::var_os("XDG_CONFIG_HOME") {
        PathBuf::from(x).join("rustocr")
    } else {
        PathBuf::from(std::env::var_os("HOME")?).join(".config").join("rustocr")
    };
    Some(dir.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_browser_version() {
        let s = Settings::default();
        let o = s.job_options();
        assert_eq!(o.ocr.drop_score, 0.3);
        assert!(o.load.pdf_use_text_layer && o.auto_rotate_page);
        assert_eq!((o.load.pdf_dpi, s.review_threshold), (200, 80));
        assert_eq!(s.changed_count(), 0);
    }

    #[test]
    fn counts_changes_and_reads_old_files() {
        let mut s = Settings { review_threshold: 90, use_angle_cls: false, ..Settings::default() };
        s.filters.insert("halfwidthAlnum".into(), true);
        s.filters.insert("choon".into(), true); // 初期値と同じなので数えない
        assert_eq!(s.changed_count(), 3);
        assert!(!s.job_options().auto_rotate_page);
        // 項目が足りない・余分な古い設定ファイルでも読める
        let old: Settings = serde_json::from_str(r#"{"pdf_dpi":300,"unknown":1}"#).unwrap();
        assert_eq!((old.pdf_dpi, old.review_threshold), (300, 80));
    }
}
