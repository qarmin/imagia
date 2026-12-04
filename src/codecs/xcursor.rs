//! X11 cursor files (Xcursor, magic `Xcur`, little-endian): a file header, a table of contents and image chunks of
//! `width height xhot yhot delay` followed by premultiplied ARGB pixels. The first image chunk is decoded (alpha is
//! un-premultiplied); the encoder writes one image with the hotspot at 0,0.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "xcursor";
const MAGIC: &[u8; 4] = b"Xcur";
const FILE_HEADER: u32 = 16;
const FILE_VERSION: u32 = 0x0001_0000;
const IMAGE_TYPE: u32 = 0xFFFD_0002;
const IMAGE_HEADER: u32 = 36;
const MAX_SIDE: u32 = 0x7FFF;

fn word(bytes: &[u8], at: usize) -> Result<u32> {
    let end = at.checked_add(4).ok_or_else(|| Error::corrupt(CODEC, "truncated"))?;
    let slice = bytes.get(at..end).ok_or_else(|| Error::corrupt(CODEC, "truncated"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn unpremultiply(value: u8, alpha: u8) -> u8 {
    match alpha {
        0 => 0,
        255 => value,
        _ => unpremultiply_partial(value, alpha),
    }
}

fn unpremultiply_partial(value: u8, alpha: u8) -> u8 {
    ((u32::from(value) * 255 + u32::from(alpha) / 2) / u32::from(alpha)).min(255) as u8
}

fn premultiply(value: u8, alpha: u8) -> u8 {
    ((u32::from(value) * u32::from(alpha) + 127) / 255) as u8
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !bytes.starts_with(MAGIC) {
        return Err(Error::corrupt(CODEC, "missing magic number"));
    }
    let header = word(bytes, 4)? as usize;
    let count = word(bytes, 12)? as usize;
    let mut chunk = None;
    for i in 0..count.min(bytes.len() / 12) {
        let entry = header + i * 12;
        if word(bytes, entry)? == IMAGE_TYPE {
            chunk = Some(word(bytes, entry + 8)? as usize);
            break;
        }
    }
    let at = chunk.ok_or_else(|| Error::corrupt(CODEC, "no image chunk"))?;
    if word(bytes, at)? < IMAGE_HEADER || word(bytes, at + 4)? != IMAGE_TYPE {
        return Err(Error::corrupt(CODEC, "bad image chunk header"));
    }
    let (w, h) = (word(bytes, at + 16)?, word(bytes, at + 20)?);
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return Err(Error::corrupt(CODEC, format!("size {w}x{h}")));
    }
    options.limits.check(w, h, 4, 1)?;
    let pixels = at + word(bytes, at)? as usize;
    let data = pixels
        .checked_add(w as usize * h as usize * 4)
        .and_then(|end| bytes.get(pixels..end))
        .ok_or_else(|| Error::corrupt(CODEC, "truncated pixels"))?;
    let mut out = Vec::with_capacity(data.len());
    for px in data.chunks_exact(4) {
        let alpha = px[3];
        out.extend_from_slice(&[
            unpremultiply(px[2], alpha),
            unpremultiply(px[1], alpha),
            unpremultiply(px[0], alpha),
            alpha,
        ]);
    }
    Image::new(w, h, 8, ColorType::Rgba, Pixels::U8(out))
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let (color, 8, Pixels::U8(samples)) = (image.color(), image.bits(), image.pixels()) else {
        return Err(Error::unsupported(CODEC, "only 8-bit RGB or RGBA"));
    };
    let channels = match color {
        ColorType::Rgb => 3,
        ColorType::Rgba => 4,
        _ => return Err(Error::unsupported(CODEC, "only 8-bit RGB or RGBA")),
    };
    let (w, h) = (image.width(), image.height());
    if w > MAX_SIDE || h > MAX_SIDE {
        return Err(Error::unsupported(CODEC, "sides above 32767"));
    }
    let toc_entry = FILE_HEADER + 12;
    let mut out = Vec::with_capacity(toc_entry as usize + IMAGE_HEADER as usize + samples.len() / channels * 4);
    out.extend_from_slice(MAGIC);
    for value in [FILE_HEADER, FILE_VERSION, 1, IMAGE_TYPE, w.max(h), toc_entry] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    for value in [IMAGE_HEADER, IMAGE_TYPE, w.max(h), 1, w, h, 0, 0, 0] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    for px in samples.chunks_exact(channels) {
        let alpha = if channels == 4 { px[3] } else { 255 };
        out.extend_from_slice(&[
            premultiply(px[2], alpha),
            premultiply(px[1], alpha),
            premultiply(px[0], alpha),
            alpha,
        ]);
    }
    Ok(out)
}
