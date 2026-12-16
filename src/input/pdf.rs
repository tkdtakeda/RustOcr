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
    // 文字の位置は「回す前・PDF の座標（左下が原点）」で来る。画像は表示範囲（CropBox）を
    // ページの回転（/Rotate）どおりに回して描いたものなので、同じ向き・原点にそろえる。
    // bounding() は PDFium の FPDF_GetPageBoundingBox：親から引き継いだ MediaBox も含めた、実際に描く範囲。
    // crop() / media() はページ自身に書かれていないと取れない（同梱の text-layer.pdf がそう）。
    let crop = page.boundaries().bounding().or_else(|_| page.boundaries().crop()).or_else(|_| page.boundaries().media()).ok()?.bounds;
    let frame = PageFrame {
        crop: [crop.left().value, crop.bottom().value, crop.right().value, crop.top().value],
        rotation: match page.rotation() {
            Ok(PdfPageRenderRotation::Degrees90) => 90,
            Ok(PdfPageRenderRotation::Degrees180) => 180,
            Ok(PdfPageRenderRotation::Degrees270) => 270,
            _ => 0,
        },
        scale,
    };
    let pieces: Vec<(String, [f32; 4])> = text
        .segments()
        .iter()
        .map(|seg| {
            let b = seg.bounds();
            (seg.text(), frame.to_image([b.left().value, b.bottom().value, b.right().value, b.top().value]))
        })
        .collect();
    let lines: Vec<TextLine> = join_split_pieces(pieces)
        .into_iter()
        .filter_map(|(raw, [x0, y0, x1, y1])| {
            let s = raw.trim().to_string();
            (!s.is_empty()).then_some(TextLine {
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

/// PDFium が途中で切った語をつなぐ（例：「22」と「.131」→「22.131」）。
/// 同じ行（縦に 7 割以上重なる）で、すき間が文字の高さの半分未満、かつ前の片が空白で終わらないものだけ。
/// 矩形は画像の座標 [左, 上, 右, 下]。
fn join_split_pieces(pieces: Vec<(String, [f32; 4])>) -> Vec<(String, [f32; 4])> {
    let mut out: Vec<(String, [f32; 4])> = Vec::with_capacity(pieces.len());
    for (text, r) in pieces {
        if let Some((prev_text, p)) = out.last_mut() {
            let h = (p[3] - p[1]).min(r[3] - r[1]).max(0.1);
            let overlap = p[3].min(r[3]) - p[1].max(r[1]);
            let gap = r[0] - p[2];
            let continues = !prev_text.ends_with(char::is_whitespace) && !prev_text.is_empty();
            if continues && overlap >= 0.7 * h && gap > -0.2 * h && gap < 0.5 * h {
                prev_text.push_str(&text);
                *p = [p[0].min(r[0]), p[1].min(r[1]), p[2].max(r[2]), p[3].max(r[3])];
                continue;
            }
        }
        out.push((text, r));
    }
    out
}

/// PDF の座標から、描いた画像の座標への変換（表示範囲・回転・倍率）。
#[derive(Debug, Clone, Copy)]
struct PageFrame {
    /// 表示範囲 [左, 下, 右, 上]（PDF の座標）
    crop: [f32; 4],
    /// ページの回転（時計回り。0 / 90 / 180 / 270）
    rotation: u16,
    /// 1 ポイントあたりの画素数
    scale: f32,
}

impl PageFrame {
    /// PDF の矩形 [左, 下, 右, 上] を、画像の矩形 [左, 上, 右, 下] にする。
    fn to_image(self, r: [f32; 4]) -> [f32; 4] {
        let a = self.point(r[0], r[1]);
        let b = self.point(r[2], r[3]);
        [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])]
    }

    fn point(self, x: f32, y: f32) -> [f32; 2] {
        let [cx0, cy0, cx1, cy1] = self.crop;
        let p = match self.rotation {
            90 => [y - cy0, x - cx0],
            180 => [cx1 - x, y - cy0],
            270 => [cy1 - y, cx1 - x],
            _ => [x - cx0, cy1 - y],
        };
        [p[0] * self.scale, p[1] * self.scale]
    }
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

#[cfg(test)]
mod frame_tests {
    use super::{PageFrame, join_split_pieces};

    #[test]
    fn joins_a_number_cut_in_two() {
        // 実際の PDF（回転 90°の表）で「22」と「.131」に分かれていた
        let pieces = vec![
            ("1 22.133 22".to_string(), [100.0, 10.0, 200.0, 20.0]),
            (".131".to_string(), [201.0, 10.0, 220.0, 20.0]),
            ("22.015 ".to_string(), [250.0, 10.0, 290.0, 20.0]),
            ("22.027".to_string(), [320.0, 10.0, 360.0, 20.0]),
            ("次の行".to_string(), [361.0, 30.0, 400.0, 40.0]),
        ];
        let texts: Vec<String> = join_split_pieces(pieces).into_iter().map(|p| p.0).collect();
        assert_eq!(texts, ["1 22.133 22.131", "22.015 ", "22.027", "次の行"]);
    }

    /// 幅 100・高さ 200 の縦長のページ。左上寄りの矩形 [10, 150, 30, 190]（PDF の座標）を回す。
    fn frame(rotation: u16) -> PageFrame {
        PageFrame { crop: [0.0, 0.0, 100.0, 200.0], rotation, scale: 2.0 }
    }

    #[test]
    fn upright_page_flips_y() {
        assert_eq!(frame(0).to_image([10.0, 150.0, 30.0, 190.0]), [20.0, 20.0, 60.0, 100.0]);
    }

    #[test]
    fn rotated_pages_follow_clockwise_turn() {
        // 90°：左上の角は右上へ（画像は 横 400 × 縦 200）
        assert_eq!(frame(90).to_image([10.0, 150.0, 30.0, 190.0]), [300.0, 20.0, 380.0, 60.0]);
        // 180°：右下へ（画像は 200 × 400）
        assert_eq!(frame(180).to_image([10.0, 150.0, 30.0, 190.0]), [140.0, 300.0, 180.0, 380.0]);
        // 270°：左下へ（画像は 400 × 200）
        assert_eq!(frame(270).to_image([10.0, 150.0, 30.0, 190.0]), [20.0, 140.0, 100.0, 180.0]);
    }

    #[test]
    fn crop_box_origin_is_removed() {
        let f = PageFrame { crop: [50.0, 20.0, 150.0, 220.0], rotation: 0, scale: 1.0 };
        assert_eq!(f.to_image([60.0, 170.0, 80.0, 210.0]), [10.0, 10.0, 30.0, 50.0]);
    }
}

/// 実際の PDFium で、回転指定・表示範囲のずれがある PDF の文字の枠が、描いた画像の文字に重なるか確かめる。
/// `runtime/` に PDFium が無い環境では飛ばす。
#[cfg(test)]
mod pdfium_tests {
    use std::path::Path;

    use super::PdfLoader;
    use crate::input::{DocumentLoader, LoadOptions};

    #[test]
    fn text_boxes_sit_on_the_rendered_text() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let loader = PdfLoader::new(&root.join("runtime"));
        if let Some(reason) = loader.unavailable_reason() {
            eprintln!("PDFium が無いため飛ばします: {reason}");
            return;
        }
        let bytes = std::fs::read(root.join("tests/fixtures/pdf-rotated.pdf")).unwrap();
        let options = LoadOptions { pdf_dpi: 100, pdf_use_text_layer: true };
        let mut doc = loader.open(bytes, &options).unwrap();
        // ページごとの回転：0, 90, 180, 270, 90（表示範囲をずらしたもの）
        let landscape = [false, true, false, true, true];
        for (index, &wide) in landscape.iter().enumerate() {
            let page = doc.page(index).unwrap();
            let (w, h) = page.image.dimensions();
            assert_eq!(w > h, wide, "{} 頁目の向き", index + 1);
            let lines = page.embedded_text.unwrap_or_else(|| panic!("{} 頁目で文字データが取れない", index + 1));
            assert_eq!(lines.len(), 6, "{} 頁目の行数", index + 1);
            assert!(lines.iter().any(|l| l.text.contains("22.131")));
            for line in &lines {
                let xs = line.quad.iter().map(|p| p[0]);
                let ys = line.quad.iter().map(|p| p[1]);
                let (x0, x1) = (xs.clone().fold(f32::MAX, f32::min), xs.fold(f32::MIN, f32::max));
                let (y0, y1) = (ys.clone().fold(f32::MAX, f32::min), ys.fold(f32::MIN, f32::max));
                assert!(x0 >= -1.0 && y0 >= -1.0 && x1 <= w as f32 + 1.0 && y1 <= h as f32 + 1.0, "{} 頁目「{}」が画像の外", index + 1, line.text);
                let mut dark = 0usize;
                let mut total = 0usize;
                for y in (y0.max(0.0) as u32)..(y1.min(h as f32) as u32) {
                    for x in (x0.max(0.0) as u32)..(x1.min(w as f32) as u32) {
                        total += 1;
                        if page.image.get_pixel(x, y).0[0] < 128 {
                            dark += 1;
                        }
                    }
                }
                // 文字の枠の中は、1 割前後が文字の黒（ずれていると、ほぼ 0）
                assert!(total > 0 && dark * 100 / total >= 5, "{} 頁目「{}」の枠に文字が無い（黒 {dark}/{total}）", index + 1, line.text);
            }
        }
    }
}
