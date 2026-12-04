//! GIMP brush (`.gbr`) version 2: big-endian header of header size, version, width, height, bytes per pixel, the magic
//! `GIMP` and the spacing, a NUL-terminated name, then raw 8-bit gray (alpha mask) or RGBA rows.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "gimpbrush";
const FIXED_HEADER: usize = 28;
const DEFAULT_SPACING: u32 = 20;
pub(crate) const MAGIC: [u8; 4] = *b"GIMP";

fn field(bytes: &[u8], index: usize) -> u32 {
    let at = 4 * index;
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if bytes.len() < FIXED_HEADER || bytes[20..24] != MAGIC {
        return Err(Error::corrupt(CODEC, "bad magic or truncated header"));
    }
    let header_size = field(bytes, 0) as usize;
    let (version, w, h, depth) = (field(bytes, 1), field(bytes, 2), field(bytes, 3), field(bytes, 4));
    if version != 2 {
        return Err(Error::unsupported(CODEC, "brush versions other than 2"));
    }
    let color = match depth {
        1 => ColorType::Gray,
        4 => ColorType::Rgba,
        _ => return Err(Error::unsupported(CODEC, "bytes per pixel other than 1 and 4")),
    };
    if w == 0 || h == 0 {
        return Err(Error::corrupt(CODEC, "zero width or height"));
    }
    if header_size < FIXED_HEADER {
        return Err(Error::corrupt(CODEC, "header size below 28"));
    }
    options.limits.check(w, h, color.channels(), 1)?;
    let len = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(color.channels()))
        .ok_or_else(|| Error::corrupt(CODEC, "pixel data size overflow"))?;
    let end = header_size
        .checked_add(len)
        .ok_or_else(|| Error::corrupt(CODEC, "pixel data size overflow"))?;
    let data = bytes
        .get(header_size..end)
        .ok_or_else(|| Error::corrupt(CODEC, "truncated pixel data"))?;
    Image::new(w, h, 8, color, Pixels::U8(data.to_vec()))
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    if image.bits() != 8 || !matches!(image.color(), ColorType::Gray | ColorType::Rgba) {
        return Err(Error::unsupported(CODEC, "only 8-bit gray and RGBA"));
    }
    let Pixels::U8(samples) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "only 8-bit gray and RGBA"));
    };
    let name = b"imgalifier\0";
    let header_size = (FIXED_HEADER + name.len()) as u32;
    let mut out = Vec::with_capacity(header_size as usize + samples.len());
    for value in [header_size, 2, image.width(), image.height(), image.channels() as u32] {
        out.extend_from_slice(&value.to_be_bytes());
    }
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&DEFAULT_SPACING.to_be_bytes());
    out.extend_from_slice(name);
    out.extend_from_slice(samples);
    Ok(out)
}
