//! Palm OS bitmaps (versions 0 to 2 headers): 1, 2, 4 bit grayscale (0 is white), 8-bit with an embedded colour
//! table, 16-bit direct colour, and the scanline, RLE and PackBits compressions.

use super::DecodeOptions;
use crate::format::is_palm;
use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "palm";
const COMPRESSED: u16 = 0x8000;
const COLOR_TABLE: u16 = 0x4000;
const DIRECT_COLOR: u16 = 0x0400;

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

fn be16(b: &[u8], at: usize) -> Result<usize> {
    b.get(at..at + 2)
        .map(|v| usize::from(u16::from_be_bytes([v[0], v[1]])))
        .ok_or_else(|| corrupt("truncated header"))
}

fn unpack(data: &[u8], kind: u8, row_bytes: usize, height: usize) -> Result<Vec<u8>> {
    let total = row_bytes * height;
    let mut out = Vec::with_capacity(total);
    let mut at = 0;
    let mut next = || {
        let v = data
            .get(at)
            .copied()
            .ok_or_else(|| corrupt("truncated compressed data"));
        at += 1;
        v
    };
    match kind {
        0 => {
            for row in 0..height {
                let mut col = 0;
                while col < row_bytes {
                    let mask = next()?;
                    for bit in 0..(row_bytes - col).min(8) {
                        let v = if mask & (0x80 >> bit) != 0 {
                            next()?
                        } else if row > 0 {
                            out[(row - 1) * row_bytes + col + bit]
                        } else {
                            0
                        };
                        out.push(v);
                    }
                    col += 8;
                }
            }
        }
        1 => {
            while out.len() < total {
                let (count, value) = (next()?, next()?);
                out.resize(out.len() + usize::from(count), value);
            }
        }
        2 => {
            while out.len() < total {
                let n = next()? as i8;
                if n >= 0 {
                    for _ in 0..=n {
                        out.push(next()?);
                    }
                } else if n != -128 {
                    let value = next()?;
                    out.resize(out.len() + 1 + usize::from(n.unsigned_abs()), value);
                }
            }
        }
        other => return Err(Error::unsupported(CODEC, format!("compression {other}"))),
    }
    if out.len() < total {
        return Err(corrupt("short pixel data"));
    }
    out.truncate(total);
    Ok(out)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !is_palm(bytes) {
        return Err(corrupt("missing header"));
    }
    let (w, h, row_bytes, flags) = (
        be16(bytes, 0)?,
        be16(bytes, 2)?,
        be16(bytes, 4)?,
        be16(bytes, 6)? as u16,
    );
    let bpp = usize::from(bytes[8]);
    let compression = bytes[13];
    options.limits.check(w as u32, h as u32, 3, 1)?;
    let mut at = 16;
    let mut skip = 0;
    let mut table = Vec::new();
    if flags & DIRECT_COLOR != 0 {
        if bpp != 16 || bytes.get(at..at + 3) != Some(&[5, 6, 5]) {
            return Err(Error::unsupported(CODEC, "direct colour layout"));
        }
        // ImageMagick writes the size of compressed data after 4 of the 8 bytes of direct colour info, the format
        // description puts it after all 8
        if flags & COMPRESSED != 0 && at + 4 + be16(bytes, at + 4)? == bytes.len() {
            at += 4;
            skip = 4;
        } else {
            at += 8;
        }
    } else if bpp == 8 {
        if flags & COLOR_TABLE == 0 {
            return Err(Error::unsupported(CODEC, "8-bit image without a colour table"));
        }
        let count = be16(bytes, at)?;
        at += 2;
        let entries = bytes
            .get(at..at + count * 4)
            .ok_or_else(|| corrupt("truncated colour table"))?;
        at += count * 4;
        table = vec![[0u8; 3]; 256];
        for e in entries.as_chunks::<4>().0.iter() {
            table[usize::from(e[0])] = [e[1], e[2], e[3]];
        }
    }
    let rows = if flags & COMPRESSED != 0 {
        let size = be16(bytes, at)?;
        let data = bytes
            .get(at + 2 + skip..at + size.max(2))
            .ok_or_else(|| corrupt("truncated compressed data"))?;
        unpack(data, compression, row_bytes, h)?
    } else {
        bytes
            .get(at..at + row_bytes * h)
            .ok_or_else(|| corrupt("truncated pixel data"))?
            .to_vec()
    };
    let mut out = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        let row = &rows[y * row_bytes..(y + 1) * row_bytes];
        for x in 0..w {
            match bpp {
                16 => {
                    let v = u16::from_be_bytes([row[x * 2], row[x * 2 + 1]]);
                    let scale = |bits: u32, shift: u32| {
                        let max = (1u32 << bits) - 1;
                        (u32::from(v >> shift) & max) * 255 / max
                    };
                    out.extend_from_slice(&[scale(5, 11) as u8, scale(6, 5) as u8, scale(5, 0) as u8]);
                }
                8 => out.extend_from_slice(&table[usize::from(row[x])]),
                _ => {
                    let per_byte = 8 / bpp;
                    let shift = 8 - bpp * (x % per_byte + 1);
                    let max = (1u32 << bpp) - 1;
                    let v = u32::from(row[x / per_byte] >> shift) & max;
                    let gray = ((max - v) * 255 / max) as u8;
                    out.extend_from_slice(&[gray; 3]);
                }
            }
        }
    }
    let color = if bpp == 16 || bpp == 8 {
        ColorType::Rgb
    } else {
        ColorType::Gray
    };
    let image = Image::from_u8(w as u32, h as u32, ColorType::Rgb, out)?;
    Ok(if color == ColorType::Gray {
        image.to_color(ColorType::Gray)
    } else {
        image
    })
}

/// 8-bit with a colour table when the image has at most 256 colours, otherwise 16-bit 5-6-5 direct colour (lossy).
pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    if image.bits() != 8 || image.width() > 65535 || image.height() > 65535 {
        return Err(Error::unsupported(CODEC, "only 8-bit samples and sides up to 65535"));
    }
    let rgb = image.to_color(ColorType::Rgb);
    let samples = rgb.as_u8().unwrap_or_default();
    let (w, h) = (image.width() as usize, image.height() as usize);
    let mut colours: Vec<[u8; 3]> = Vec::new();
    let mut indices = Vec::with_capacity(w * h);
    for px in samples.as_chunks::<3>().0.iter() {
        let px = [px[0], px[1], px[2]];
        let index = colours.iter().position(|&c| c == px).or_else(|| {
            (colours.len() < 256).then(|| {
                colours.push(px);
                colours.len() - 1
            })
        });
        match index {
            Some(i) => indices.push(i as u8),
            None => break,
        }
    }
    let indexed = indices.len() == w * h;
    let bpp = if indexed { 8 } else { 16 };
    let row_bytes = (w * bpp).div_ceil(16) * 2;
    let mut out = Vec::new();
    for v in [
        w as u16,
        h as u16,
        row_bytes as u16,
        if indexed { COLOR_TABLE } else { DIRECT_COLOR },
    ] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    out.extend_from_slice(&[bpp as u8, 1, 0, 0, 0, 0xff, 0, 0]);
    if indexed {
        out.extend_from_slice(&(colours.len() as u16).to_be_bytes());
        for (i, c) in colours.iter().enumerate() {
            out.extend_from_slice(&[i as u8, c[0], c[1], c[2]]);
        }
    } else {
        out.extend_from_slice(&[5, 6, 5, 0, 0, 0, 0, 0]);
    }
    for y in 0..h {
        let start = out.len();
        for x in 0..w {
            if indexed {
                out.push(indices[y * w + x]);
            } else {
                let p = &samples[(y * w + x) * 3..][..3];
                let v = (u16::from(p[0] >> 3) << 11) | (u16::from(p[1] >> 2) << 5) | u16::from(p[2] >> 3);
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
        out.resize(start + row_bytes, 0);
    }
    Ok(out)
}
