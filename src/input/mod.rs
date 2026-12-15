//! 入力ファイルの読み込み。形式ごとの読み込み部品を登録簿に登録して使う。
//!
//! 新しい形式を足すときは `DocumentLoader` を実装し、`LoaderRegistry::register` するだけでよい
//! （既存の部品は変更しない：開放閉鎖の原則）。

mod pdf;
mod raster;
mod tiff_pages;
mod unsupported;

use std::path::Path;

use image::RgbImage;
use serde::{Deserialize, Serialize};

use crate::ocr::TextLine;

pub use pdf::PdfLoader;
pub use raster::RasterLoader;
pub use tiff_pages::TiffLoader;
pub use unsupported::UnsupportedLoader;

/// 読み込みの設定（画面から変えられる）。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct LoadOptions {
    /// PDF を画像にするときの解像度（dpi）。
    pub pdf_dpi: u32,
    /// PDF に文字データがあれば、OCR せずにそれを使う。
    pub pdf_use_text_layer: bool,
}

impl Default for LoadOptions {
    fn default() -> Self {
        Self { pdf_dpi: 200, pdf_use_text_layer: true }
    }
}

/// 読み込んだ 1 ページ。
pub struct LoadedPage {
    pub image: RgbImage,
    /// PDF の文字データなど、OCR せずに得られた文字。あれば OCR を省く。
    pub embedded_text: Option<Vec<TextLine>>,
}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("{0}")]
    Unsupported(String),
    #[error("ファイルが壊れているか、読み込めない形式です：{0}")]
    Corrupt(String),
    #[error("ページ {0} がありません")]
    NoSuchPage(usize),
}

/// 開いた文書。ページを 1 枚ずつ取り出す（大きな PDF でもメモリを使い過ぎない）。
pub trait OpenedDocument {
    fn page_count(&self) -> usize;
    fn page(&mut self, index: usize) -> Result<LoadedPage, LoadError>;
}

/// 形式ごとの読み込み部品。
pub trait DocumentLoader: Send + Sync {
    /// 画面に出す形式名（例：「PDF」）。
    fn name(&self) -> &'static str;
    /// 受け付ける拡張子（小文字・ドットなし）。
    fn extensions(&self) -> &'static [&'static str];
    /// 中身の先頭から、この部品で読めるかを判断する（拡張子が無い・違う場合のため）。
    fn sniff(&self, _head: &[u8]) -> bool {
        false
    }
    /// 使えない場合はその理由。
    fn unavailable_reason(&self) -> Option<String> {
        None
    }
    fn open<'a>(&'a self, bytes: Vec<u8>, options: &LoadOptions) -> Result<Box<dyn OpenedDocument + 'a>, LoadError>;
}

/// 画面に知らせる、形式ごとの対応状況。
#[derive(Debug, Clone, Serialize)]
pub struct FormatInfo {
    pub name: &'static str,
    pub extensions: Vec<&'static str>,
    pub available: bool,
    pub reason: Option<String>,
}

#[derive(Default)]
pub struct LoaderRegistry {
    loaders: Vec<Box<dyn DocumentLoader>>,
}

impl LoaderRegistry {
    pub fn register(&mut self, loader: Box<dyn DocumentLoader>) -> &mut Self {
        self.loaders.push(loader);
        self
    }

    /// 拡張子を優先し、合わなければ中身の先頭で判断する。
    pub fn find(&self, file_name: &str, head: &[u8]) -> Option<&dyn DocumentLoader> {
        let ext = Path::new(file_name)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        self.loaders
            .iter()
            .find(|l| l.sniff(head))
            .or_else(|| self.loaders.iter().find(|l| l.extensions().contains(&ext.as_str())))
            .map(|b| b.as_ref())
    }

    pub fn formats(&self) -> Vec<FormatInfo> {
        self.loaders
            .iter()
            .map(|l| {
                let reason = l.unavailable_reason();
                FormatInfo { name: l.name(), extensions: l.extensions().to_vec(), available: reason.is_none(), reason }
            })
            .collect()
    }
}

/// 透明部分を白にして RGB にする（透明 PNG の文字が黒地に埋もれないように）。
pub fn flatten_to_rgb(img: image::DynamicImage) -> RgbImage {
    if !img.color().has_alpha() {
        return img.to_rgb8();
    }
    let rgba = img.to_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let p = rgba.get_pixel(x, y);
        let a = p[3] as u32;
        let mix = |c: u8| ((c as u32 * a + 255 * (255 - a)) / 255) as u8;
        image::Rgb([mix(p[0]), mix(p[1]), mix(p[2])])
    })
}

/// 標準の登録内容。
pub fn default_registry(pdfium_dir: &Path) -> LoaderRegistry {
    let mut r = LoaderRegistry::default();
    r.register(Box::new(TiffLoader))
        .register(Box::new(PdfLoader::new(pdfium_dir)))
        .register(Box::new(RasterLoader))
        .register(Box::new(UnsupportedLoader::heic()))
        .register(Box::new(UnsupportedLoader::avif()));
    r
}
