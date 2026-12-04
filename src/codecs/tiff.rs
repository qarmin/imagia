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
        tiff::ColorType::RGB(b) | tiff::ColorType::CMYK(b @ (8 | 16)) => (ColorType::Rgb, b),
        tiff::ColorType::RGBA(b) => (ColorType::Rgba, b),
        other => return Err(Error::unsupported(CODEC, format!("{other:?}"))),
    };
    let cmyk = matches!(decoder.colortype(), Ok(tiff::ColorType::CMYK(_)));
    options.limits.check(w, h, if cmyk { 4 } else { color.channels() }, 2)?;
    let planar = decoder
        .find_tag_unsigned::<u16>(tiff::tags::Tag::PlanarConfiguration)
        .map_err(|e| Error::corrupt(CODEC, e))?
        == Some(2);
    let mut result = DecodingResult::U8(Vec::new());
    decoder
        .read_image_to_buffer(&mut result)
        .map_err(|e| Error::corrupt(CODEC, e))?;
    let channels = if cmyk { 4 } else { color.channels() };
    match result {
        DecodingResult::U8(v) if cmyk && bits == 8 => Image::from_u8(w, h, color, cmyk_to_rgb(&v, 255)),
        DecodingResult::U16(v) if cmyk && bits == 16 => Image::from_u16(w, h, 16, color, cmyk_to_rgb(&v, 65535)),
        DecodingResult::U8(v) if bits == 8 => Image::from_u8(w, h, color, interleave(v, planar, channels)),
        DecodingResult::U16(v) if bits == 16 => Image::from_u16(w, h, 16, color, interleave(v, planar, channels)),
        _ => Err(Error::unsupported(CODEC, format!("{bits}-bit samples"))),
    }
}

fn cmyk_to_rgb<T: Copy + Into<u32> + TryFrom<u32>>(cmyk: &[T], max: u32) -> Vec<T> {
    let mut out = Vec::with_capacity(cmyk.len() / 4 * 3);
    for px in cmyk.as_chunks::<4>().0 {
        let k = max - px[3].into();
        for &ink in &px[..3] {
            let v = (max - ink.into()) * k / max;
            out.push(T::try_from(v).unwrap_or(px[0]));
        }
    }
    out
}

fn interleave<T: Copy + Default>(planes: Vec<T>, planar: bool, channels: usize) -> Vec<T> {
    if !planar || channels == 1 || !planes.len().is_multiple_of(channels) {
        return planes;
    }
    let plane_len = planes.len() / channels;
    let mut out = vec![T::default(); planes.len()];
    for (c, plane) in planes.chunks_exact(plane_len).enumerate() {
        for (dst, &v) in out[c..].iter_mut().step_by(channels).zip(plane) {
            *dst = v;
        }
    }
    out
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
