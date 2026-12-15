//! PDF。PDFium で 1 ページずつ画像にする。文字データがあれば、それも取り出す。

use std::path::{Path, PathBuf};

use pdfium_render::prelude::*;

use super::{DocumentLoader, LoadError, LoadOptions, LoadedPage, OpenedDocument, flatten_to_rgb};
use crate::ocr::TextLine;

pub struct PdfLoader {
    pdfium: Result<Pdfium, String>,
}

impl PdfLoader {
    /// `dir` にある PDFium（pdfium.dll / libpdfium.so）を読み込む。無ければ PDF は使えない状態になる。
    pub fn new(dir: &Path) -> Self {
        let path: PathBuf = Pdfium::pdfium_platform_library_name_at_path(dir);
        let pdfium = Pdfium::bind_to_library(&path).map(Pdfium::new).map_err(|e| {
            format!(
                "PDF 用の部品（{}）を読み込めませんでした。build.bat をもう一度実行してください。詳細：{e}",
                path.display()
            )
        });
        Self { pdfium }
    }
}

struct PdfDoc<'a> {
    doc: PdfDocument<'a>,
    options: LoadOptions,
}

fn err(e: impl std::fmt::Display) -> LoadError {
    LoadError::Corrupt(e.to_string())
}

impl OpenedDocument for PdfDoc<'_> {
    fn page_count(&self) -> usize {
        self.doc.pages().len() as usize
    }

    fn page(&mut self, index: usize) -> Result<LoadedPage, LoadError> {
        let page = self.doc.pages().get(index as PdfPageIndex).map_err(|_| LoadError::NoSuchPage(index + 1))?;
        let scale = self.options.pdf_dpi.clamp(72, 600) as f32 / 72.0;
        let image = page
            .render_with_config(&PdfRenderConfig::new().scale_page_by_factor(scale))
            .and_then(|b| b.as_image())
            .map_err(err)?;
        let embedded_text = if self.options.pdf_use_text_layer { text_layer(&page, scale) } else { None };
        Ok(LoadedPage { image: flatten_to_rgb(image), embedded_text })
    }
}

/// 文字データを行として取り出す。意味のある文字が少なければ（スキャン PDF など）None。
fn text_layer(page: &PdfPage, scale: f32) -> Option<Vec<TextLine>> {
    let text = page.text().ok()?;
    let page_h = page.height().value;
    let lines: Vec<TextLine> = text
        .segments()
        .iter()
        .filter_map(|seg| {
            let s = seg.text().trim().to_string();
            if s.is_empty() {
                return None;
            }
            let b = seg.bounds();
            let (x0, x1) = (b.left().value * scale, b.right().value * scale);
            let (y0, y1) = ((page_h - b.top().value) * scale, (page_h - b.bottom().value) * scale);
            Some(TextLine {
                text: s,
                score: 1.0,
                quad: [[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
                vertical: false,
                source: "pdf-text",
                row: 0,
            })
        })
        .collect();
    let chars: usize = lines.iter().map(|l| l.text.chars().filter(|c| !c.is_whitespace()).count()).sum();
    (chars >= 5).then(|| crate::ocr::layout::reading_order(lines, false))
}

impl DocumentLoader for PdfLoader {
    fn name(&self) -> &'static str {
        "PDF"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["pdf"]
    }

    fn sniff(&self, head: &[u8]) -> bool {
        head.starts_with(b"%PDF")
    }

    fn unavailable_reason(&self) -> Option<String> {
        self.pdfium.as_ref().err().cloned()
    }

    fn open<'a>(&'a self, bytes: Vec<u8>, options: &LoadOptions) -> Result<Box<dyn OpenedDocument + 'a>, LoadError> {
        let pdfium = self.pdfium.as_ref().map_err(|e| LoadError::Unsupported(e.clone()))?;
        let doc = pdfium.load_pdf_from_byte_vec(bytes, None).map_err(|e| match e {
            PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                LoadError::Unsupported("パスワード付きの PDF は読み込めません。パスワードを外してから入れてください".into())
            }
            other => err(other),
        })?;
        Ok(Box::new(PdfDoc { doc, options: options.clone() }))
    }
}
