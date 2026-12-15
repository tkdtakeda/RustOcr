//! TIFF（複数ページ・FAX 圧縮を含む）。

use std::io::Cursor;

use image::{GrayImage, RgbImage, RgbaImage};
use tiff::ColorType;
use tiff::decoder::{Decoder, DecodingResult, Limits};
use tiff::tags::{PhotometricInterpretation, Tag};

use super::{DocumentLoader, LoadError, LoadOptions, LoadedPage, OpenedDocument, flatten_to_rgb};

pub struct TiffLoader;

struct TiffDocument {
    bytes: Vec<u8>,
    pages: usize,
}

fn err(e: impl std::fmt::Display) -> LoadError {
    LoadError::Corrupt(e.to_string())
}

fn decoder(bytes: &[u8]) -> Result<Decoder<Cursor<&[u8]>>, LoadError> {
    Ok(Decoder::new(Cursor::new(bytes)).map_err(err)?.with_limits(Limits::unlimited()))
}

impl OpenedDocument for TiffDocument {
    fn page_count(&self) -> usize {
        self.pages
    }

    fn page(&mut self, index: usize) -> Result<LoadedPage, LoadError> {
        if index >= self.pages {
            return Err(LoadError::NoSuchPage(index + 1));
        }
        let mut d = decoder(&self.bytes)?;
        for _ in 0..index {
            d.next_image().map_err(err)?;
        }
        let (w, h) = d.dimensions().map_err(err)?;
        let color = d.colortype().map_err(err)?;
        let white_is_zero = d
            .get_tag_u32(Tag::PhotometricInterpretation)
            .ok()
            .is_some_and(|v| v == PhotometricInterpretation::WhiteIsZero.to_u16() as u32);
        let data = d.read_image().map_err(err)?;
        let image = to_rgb(w, h, color, data, white_is_zero)?;
        Ok(LoadedPage { image, embedded_text: None })
    }
}

/// 8 ビットにそろえる。
fn to_u8(data: DecodingResult) -> Result<Vec<u8>, LoadError> {
    Ok(match data {
        DecodingResult::U8(v) => v,
        DecodingResult::U16(v) => v.into_iter().map(|x| (x >> 8) as u8).collect(),
        DecodingResult::F32(v) => v.into_iter().map(|x| (x.clamp(0.0, 1.0) * 255.0) as u8).collect(),
        _ => return Err(LoadError::Unsupported("この TIFF の画素形式には対応していません".into())),
    })
}

fn to_rgb(w: u32, h: u32, color: ColorType, data: DecodingResult, white_is_zero: bool) -> Result<RgbImage, LoadError> {
    let bad = || LoadError::Corrupt("TIFF の画素数が合いません".into());
    let gray_from = |v: Vec<u8>| GrayImage::from_raw(w, h, v).ok_or_else(bad);
    let mut img = match color {
        ColorType::Gray(1) => {
            // 1 ビット：行ごとにバイト境界へそろえて詰められている
            let raw = to_u8(data)?;
            let stride = w.div_ceil(8) as usize;
            if raw.len() < stride * h as usize {
                return Err(bad());
            }
            image::DynamicImage::ImageLuma8(GrayImage::from_fn(w, h, |x, y| {
                let byte = raw[y as usize * stride + (x / 8) as usize];
                image::Luma([if (byte >> (7 - x % 8)) & 1 == 1 { 255 } else { 0 }])
            }))
        }
        ColorType::Gray(_) => image::DynamicImage::ImageLuma8(gray_from(to_u8(data)?)?),
        ColorType::GrayA(_) => {
            let v = to_u8(data)?;
            image::DynamicImage::ImageLumaA8(image::GrayAlphaImage::from_raw(w, h, v).ok_or_else(bad)?)
        }
        ColorType::RGB(_) => image::DynamicImage::ImageRgb8(RgbImage::from_raw(w, h, to_u8(data)?).ok_or_else(bad)?),
        ColorType::RGBA(_) => image::DynamicImage::ImageRgba8(RgbaImage::from_raw(w, h, to_u8(data)?).ok_or_else(bad)?),
        ColorType::CMYK(_) => {
            let v = to_u8(data)?;
            if v.len() < (w * h * 4) as usize {
                return Err(bad());
            }
            image::DynamicImage::ImageRgb8(RgbImage::from_fn(w, h, |x, y| {
                let i = ((y * w + x) * 4) as usize;
                let k = 255 - v[i + 3] as u32;
                let c = |c: u8| ((255 - c as u32) * k / 255) as u8;
                image::Rgb([c(v[i]), c(v[i + 1]), c(v[i + 2])])
            }))
        }
        other => return Err(LoadError::Unsupported(format!("この TIFF の色形式（{other:?}）には対応していません"))),
    };
    if white_is_zero {
        img.invert();
    }
    Ok(flatten_to_rgb(img))
}

impl DocumentLoader for TiffLoader {
    fn name(&self) -> &'static str {
        "TIFF（複数ページ可）"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["tif", "tiff"]
    }

    fn sniff(&self, head: &[u8]) -> bool {
        head.starts_with(b"II*\0") || head.starts_with(b"MM\0*") || head.starts_with(b"II+\0") || head.starts_with(b"MM\0+")
    }

    fn open<'a>(&'a self, bytes: Vec<u8>, _o: &LoadOptions) -> Result<Box<dyn OpenedDocument + 'a>, LoadError> {
        let mut d = decoder(&bytes)?;
        let mut pages = 1;
        while d.more_images() {
            d.next_image().map_err(err)?;
            pages += 1;
        }
        Ok(Box::new(TiffDocument { bytes, pages }))
    }
}
