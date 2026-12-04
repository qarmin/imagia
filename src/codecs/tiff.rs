//! TIFF through the `tiff` crate: 8- and 16-bit gray, gray+alpha, RGB, RGBA. Encodes with Deflate.

use std::io::Cursor;

use tiff::decoder::{Decoder, DecodingResult};
use tiff::encoder::{Compression, DeflateLevel, TiffEncoder, colortype};

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "tiff";

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let mut limits = tiff::decoder::Limits::default();
    limits.decoding_buffer_size = usize::try_from(options.limits.max_bytes).unwrap_or(usize::MAX);
    let mut decoder = Decoder::new(Cursor::new(bytes))
        .map_err(|e| Error::corrupt(CODEC, e))?
        .with_limits(limits);
    let (w, h) = decoder.dimensions().map_err(|e| Error::corrupt(CODEC, e))?;
    let (color, bits) = match decoder.colortype().map_err(|e| Error::corrupt(CODEC, e))? {
        tiff::ColorType::Gray(b) => (ColorType::Gray, b),
        tiff::ColorType::GrayA(b) => (ColorType::GrayAlpha, b),
        tiff::ColorType::RGB(b) => (ColorType::Rgb, b),
        tiff::ColorType::RGBA(b) => (ColorType::Rgba, b),
        other => return Err(Error::unsupported(CODEC, format!("{other:?}"))),
    };
    options.limits.check(w, h, color.channels(), 2)?;
    match decoder.read_image().map_err(|e| Error::corrupt(CODEC, e))? {
        DecodingResult::U8(v) if bits == 8 => Image::from_u8(w, h, color, v),
        DecodingResult::U16(v) if bits == 16 => Image::from_u16(w, h, 16, color, v),
        _ => Err(Error::unsupported(CODEC, format!("{bits}-bit samples"))),
    }
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    let encoder = TiffEncoder::new(&mut out).map_err(|e| Error::unsupported(CODEC, e))?;
    let mut encoder = encoder.with_compression(Compression::Deflate(DeflateLevel::Balanced));
    let (w, h) = (image.width(), image.height());
    let result = match (image.color(), image.pixels()) {
        (ColorType::Gray, Pixels::U8(v)) => encoder.write_image::<colortype::Gray8>(w, h, v),
        (ColorType::Gray, Pixels::U16(v)) => encoder.write_image::<colortype::Gray16>(w, h, v),
        (ColorType::Rgb, Pixels::U8(v)) => encoder.write_image::<colortype::RGB8>(w, h, v),
        (ColorType::Rgb, Pixels::U16(v)) => encoder.write_image::<colortype::RGB16>(w, h, v),
        (ColorType::Rgba, Pixels::U8(v)) => encoder.write_image::<colortype::RGBA8>(w, h, v),
        (ColorType::Rgba, Pixels::U16(v)) => encoder.write_image::<colortype::RGBA16>(w, h, v),
        (ColorType::GrayAlpha, _) => return Err(Error::unsupported(CODEC, "gray with alpha")),
    };
    result.map_err(|e| Error::unsupported(CODEC, e))?;
    Ok(out.into_inner())
}
