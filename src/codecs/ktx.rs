//! Khronos KTX 1.1 container with uncompressed 2D textures: a 64-byte header, key/value data, then per mip level a
//! `u32` image size and the rows padded to 4 bytes. Reads the first mip level of unsigned byte and unsigned short
//! gray, gray-alpha, RGB and RGBA textures in either byte order.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "ktx";
const HEADER: usize = 64;
pub(crate) const MAGIC: [u8; 12] = [0xAB, b'K', b'T', b'X', b' ', b'1', b'1', 0xBB, 0x0D, 0x0A, 0x1A, 0x0A];
const ENDIAN: u32 = 0x0403_0201;
const UNSIGNED_BYTE: u32 = 0x1401;
const UNSIGNED_SHORT: u32 = 0x1403;

fn channels_of(gl_format: u32) -> Option<ColorType> {
    match gl_format {
        0x1903 | 0x1909 | 0x1906 => Some(ColorType::Gray),
        0x8227 | 0x190A => Some(ColorType::GrayAlpha),
        0x1907 => Some(ColorType::Rgb),
        0x1908 => Some(ColorType::Rgba),
        _ => None,
    }
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if bytes.len() < HEADER || bytes[..12] != MAGIC {
        return Err(Error::corrupt(CODEC, "bad magic or truncated header"));
    }
    let little = match [bytes[12], bytes[13], bytes[14], bytes[15]] {
        raw if u32::from_le_bytes(raw) == ENDIAN => true,
        raw if u32::from_be_bytes(raw) == ENDIAN => false,
        _ => return Err(Error::corrupt(CODEC, "bad endianness field")),
    };
    let field = |index: usize| {
        let at = 12 + 4 * index;
        let raw = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
        if little {
            u32::from_le_bytes(raw)
        } else {
            u32::from_be_bytes(raw)
        }
    };
    let (gl_type, gl_format) = (field(1), field(3));
    let (w, h, depth) = (field(6), field(7), field(8));
    let (array, faces, key_value) = (field(9), field(10), field(12));
    if w == 0 || h == 0 {
        return Err(Error::unsupported(CODEC, "textures without width or height"));
    }
    if depth > 1 || array > 1 || faces > 1 {
        return Err(Error::unsupported(CODEC, "3D, array and cube textures"));
    }
    let color = channels_of(gl_format).ok_or_else(|| Error::unsupported(CODEC, "compressed or unknown glFormat"))?;
    let sample_bytes = match gl_type {
        UNSIGNED_BYTE => 1usize,
        UNSIGNED_SHORT => 2,
        _ => return Err(Error::unsupported(CODEC, "glType other than unsigned byte or short")),
    };
    options.limits.check(w, h, color.channels(), sample_bytes)?;
    let (w, h) = (w as usize, h as usize);
    let row = w
        .checked_mul(color.channels() * sample_bytes)
        .ok_or_else(|| Error::corrupt(CODEC, "row size overflow"))?;
    let stride = row.next_multiple_of(4);
    let start = HEADER
        .checked_add(key_value as usize)
        .ok_or_else(|| Error::corrupt(CODEC, "key/value size overflow"))?;
    let size_field = bytes
        .get(start..start + 4)
        .ok_or_else(|| Error::corrupt(CODEC, "missing image size"))?;
    let size_raw = [size_field[0], size_field[1], size_field[2], size_field[3]];
    let image_size = if little {
        u32::from_le_bytes(size_raw)
    } else {
        u32::from_be_bytes(size_raw)
    } as usize;
    if image_size < stride * (h - 1) + row {
        return Err(Error::corrupt(CODEC, "image size smaller than the pixel data"));
    }
    let data = bytes
        .get(start + 4..start.saturating_add(4).saturating_add(image_size))
        .ok_or_else(|| Error::corrupt(CODEC, "truncated pixel data"))?;
    if sample_bytes == 1 {
        let mut out = Vec::with_capacity(row * h);
        for y in 0..h {
            out.extend_from_slice(&data[y * stride..y * stride + row]);
        }
        Image::new(w as u32, h as u32, 8, color, Pixels::U8(out))
    } else {
        let mut out = Vec::with_capacity(row / 2 * h);
        for y in 0..h {
            out.extend(data[y * stride..y * stride + row].as_chunks::<2>().0.iter().map(|c| {
                if little {
                    u16::from_le_bytes([c[0], c[1]])
                } else {
                    u16::from_be_bytes([c[0], c[1]])
                }
            }));
        }
        Image::new(w as u32, h as u32, 16, color, Pixels::U16(out))
    }
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let wide = image.bits() == 16;
    if image.bits() != 8 && !wide {
        return Err(Error::unsupported(CODEC, "only 8 and 16 bits"));
    }
    let (gl_format, internal) = match (image.color(), wide) {
        (ColorType::Gray, false) => (0x1903u32, 0x8229u32),
        (ColorType::GrayAlpha, false) => (0x8227, 0x822B),
        (ColorType::Rgb, false) => (0x1907, 0x8051),
        (ColorType::Rgba, false) => (0x1908, 0x8058),
        (ColorType::Gray, true) => (0x1903, 0x822A),
        (ColorType::GrayAlpha, true) => (0x8227, 0x822C),
        (ColorType::Rgb, true) => (0x1907, 0x8054),
        (ColorType::Rgba, true) => (0x1908, 0x805B),
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    let sample_bytes = if wide { 2 } else { 1 };
    let row = w * image.channels() * sample_bytes;
    let stride = row.next_multiple_of(4);
    let image_size = u32::try_from(stride * h).map_err(|_| Error::unsupported(CODEC, "image above 4 GiB"))?;
    let mut out = Vec::with_capacity(HEADER + 4 + stride * h);
    out.extend_from_slice(&MAGIC);
    let fields = [
        ENDIAN,
        if wide { UNSIGNED_SHORT } else { UNSIGNED_BYTE },
        sample_bytes as u32,
        gl_format,
        internal,
        gl_format,
        w as u32,
        h as u32,
        0,
        0,
        1,
        1,
        0,
    ];
    for value in fields {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&image_size.to_le_bytes());
    let pad = stride - row;
    match image.pixels() {
        Pixels::U8(samples) => {
            for line in samples.chunks_exact(row) {
                out.extend_from_slice(line);
                out.resize(out.len() + pad, 0);
            }
        }
        Pixels::U16(samples) => {
            for line in samples.chunks_exact(row / 2) {
                out.extend(line.iter().flat_map(|v| v.to_le_bytes()));
                out.resize(out.len() + pad, 0);
            }
        }
    }
    Ok(out)
}
