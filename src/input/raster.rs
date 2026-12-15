//! 一般的な画像（JPEG・PNG・BMP・GIF・WebP など）。写真の向き（EXIF）も反映する。

use std::io::Cursor;

use image::{ImageDecoder, ImageReader};

use super::{DocumentLoader, LoadError, LoadOptions, LoadedPage, OpenedDocument, flatten_to_rgb};

pub struct RasterLoader;

struct SingleImage(Option<LoadedPage>);

impl OpenedDocument for SingleImage {
    fn page_count(&self) -> usize {
        1
    }
    fn page(&mut self, index: usize) -> Result<LoadedPage, LoadError> {
        if index != 0 {
            return Err(LoadError::NoSuchPage(index + 1));
        }
        self.0.take().ok_or(LoadError::NoSuchPage(1))
    }
}

impl DocumentLoader for RasterLoader {
    fn name(&self) -> &'static str {
        "画像（JPEG・PNG・BMP・GIF・WebP ほか）"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["jpg", "jpeg", "jpe", "jfif", "png", "bmp", "dib", "gif", "webp", "ico", "tga", "pnm", "pbm", "pgm", "ppm", "qoi"]
    }

    fn sniff(&self, head: &[u8]) -> bool {
        head.starts_with(b"\x89PNG")
            || head.starts_with(&[0xFF, 0xD8, 0xFF])
            || head.starts_with(b"GIF8")
            || head.starts_with(b"BM")
            || (head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP")
    }

    fn open<'a>(&'a self, bytes: Vec<u8>, _o: &LoadOptions) -> Result<Box<dyn OpenedDocument + 'a>, LoadError> {
        let reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|e| LoadError::Corrupt(e.to_string()))?;
        let mut decoder = reader.into_decoder().map_err(|e| LoadError::Corrupt(e.to_string()))?;
        let orientation = decoder.orientation().ok();
        let mut img = image::DynamicImage::from_decoder(decoder).map_err(|e| LoadError::Corrupt(e.to_string()))?;
        if let Some(o) = orientation {
            img.apply_orientation(o);
        }
        Ok(Box::new(SingleImage(Some(LoadedPage { image: flatten_to_rgb(img), embedded_text: None }))))
    }
}
