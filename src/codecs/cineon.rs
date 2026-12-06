//! Kodak Cineon: gray or RGB, 8, 10, 12 and 16 bits, pixel interleaved, either byte order, orientation 0. The code values
//! are returned as stored (no log to linear conversion). 10-bit samples use packing 5 or 6 (three per 32-bit word),
//! 12-bit samples one per 16-bit word (ImageMagick writes them with packing 5, left justified). Encodes 8, 10 and 16-bit gray and RGB.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "cineon";
const HEADER: usize = 2048;
const MAGIC: u32 = 0x802A_5FD7;

fn u32_at(b: &[u8], at: usize, big: bool) -> Result<usize> {
    let s: [u8; 4] = b
        .get(at..at + 4)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| Error::corrupt(CODEC, "truncated header"))?;
    Ok((if big {
        u32::from_be_bytes(s)
    } else {
        u32::from_le_bytes(s)
    }) as usize)
}

pub(crate) fn looks_like_cineon(bytes: &[u8]) -> bool {
    bytes.starts_with(&MAGIC.to_be_bytes()) || bytes.starts_with(&MAGIC.to_le_bytes())
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if bytes.len() < 0x2B0 || !looks_like_cineon(bytes) {
        return Err(Error::corrupt(CODEC, "missing header"));
    }
    let big = bytes.starts_with(&MAGIC.to_be_bytes());
    let offset = u32_at(bytes, 4, big)?;
    let channels = usize::from(bytes[193]);
    let (color, channels) = match channels {
        1 => (ColorType::Gray, 1),
        3 => (ColorType::Rgb, 3),
        n => return Err(Error::unsupported(CODEC, format!("{n} channels"))),
    };
    if bytes[192] != 0 {
        return Err(Error::unsupported(CODEC, format!("orientation {}", bytes[192])));
    }
    let depth = usize::from(bytes[196 + 2]);
    let (w, h) = (u32_at(bytes, 196 + 4, big)?, u32_at(bytes, 196 + 8, big)?);
    if w == 0 || h == 0 {
        return Err(Error::corrupt(CODEC, "empty image"));
    }
    for c in 1..channels {
        let at = 196 + 28 * c;
        if usize::from(bytes[at + 2]) != depth || u32_at(bytes, at + 4, big)? != w || u32_at(bytes, at + 8, big)? != h {
            return Err(Error::unsupported(CODEC, "channels of different sizes"));
        }
    }
    let (interleave, packing, signed) = (bytes[0x2A8], bytes[0x2A9], bytes[0x2AA]);
    if interleave != 0 || signed != 0 {
        return Err(Error::unsupported(
            CODEC,
            "interleaved by line or channel, or signed samples",
        ));
    }
    options.limits.check(w as u32, h as u32, channels, 2)?;
    let samples_per_row = w * channels;
    let (row_bytes, bits) = match (depth, packing) {
        (8, _) => (samples_per_row, 8u8),
        (16, _) => (samples_per_row * 2, 16),
        (10, 5 | 6) => (samples_per_row.div_ceil(3) * 4, 10),
        (12, 3..=6) => (samples_per_row * 2, 12),
        _ => {
            return Err(Error::unsupported(
                CODEC,
                format!("{depth}-bit samples with packing {packing}"),
            ));
        }
    };
    // writers differ on padding rows to 32-bit words (ImageMagick pads 8-bit rows, not 16-bit ones): take the padded layout when the file is long enough
    let padded = row_bytes.div_ceil(4) * 4;
    let available = bytes.len().saturating_sub(offset);
    let stride = if packing >= 5 && available >= padded.saturating_mul(h) {
        padded
    } else {
        row_bytes
    };
    let data = bytes
        .get(offset..)
        .and_then(|d| d.get(..stride.checked_mul(h)?))
        .ok_or_else(|| Error::corrupt(CODEC, "truncated data"))?;
    let u16_at = |row: &[u8], i: usize| {
        let s = [row[2 * i], row[2 * i + 1]];
        if big {
            u16::from_be_bytes(s)
        } else {
            u16::from_le_bytes(s)
        }
    };
    let mut out: Vec<u16> = Vec::with_capacity(samples_per_row * h);
    for row in data.chunks_exact(stride) {
        match depth {
            8 => out.extend(row[..samples_per_row].iter().map(|&v| u16::from(v))),
            16 => out.extend((0..samples_per_row).map(|i| u16_at(row, i))),
            12 => out.extend((0..samples_per_row).map(|i| {
                let v = u16_at(row, i);
                if matches!(packing, 3 | 5) { v >> 4 } else { v & 0xFFF }
            })),
            _ => {
                let shift = if packing == 5 { 2 } else { 0 };
                for i in 0..samples_per_row.div_ceil(3) {
                    let word = u32_at(row, i * 4, big)? as u32;
                    out.extend((0..3).map(|k| ((word >> (shift + 20 - 10 * k)) & 0x3FF) as u16));
                }
                let extra = out.len() % samples_per_row;
                if extra != 0 {
                    out.truncate(out.len() - extra);
                }
            }
        }
    }
    Image::from_samples(w as u32, h as u32, bits, color, out)
}

fn put32(out: &mut [u8], at: usize, v: u32) {
    out[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

fn put_f32(out: &mut [u8], at: usize, v: f32) {
    out[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let bits = image.bits();
    if !matches!(bits, 8 | 10 | 16) {
        return Err(Error::unsupported(CODEC, format!("{bits}-bit samples")));
    }
    let (w, h, channels) = (image.width() as usize, image.height() as usize, image.channels());
    if !matches!(image.color(), ColorType::Gray | ColorType::Rgb) {
        return Err(Error::unsupported(CODEC, "only gray and RGB"));
    }
    let samples = image.samples_u16();
    let mut out = vec![0u8; HEADER];
    put32(&mut out, 0, MAGIC);
    put32(&mut out, 4, HEADER as u32);
    put32(&mut out, 8, 1024);
    put32(&mut out, 12, 1024);
    out[24..28].copy_from_slice(b"V4.5");
    out[193] = channels as u8;
    for c in 0..channels {
        let at = 196 + 28 * c;
        out[at + 1] = if channels == 1 { 0 } else { c as u8 + 1 };
        out[at + 2] = bits;
        put32(&mut out, at + 4, w as u32);
        put32(&mut out, at + 8, h as u32);
        put_f32(&mut out, at + 20, f32::from(((1u32 << bits) - 1) as u16));
        put_f32(&mut out, at + 24, 2.048);
    }
    out[0x2A9] = 5;
    for row in samples.chunks_exact(w * channels) {
        match bits {
            8 => {
                out.extend(row.iter().map(|&v| v as u8));
                out.resize(out.len().next_multiple_of(4), 0);
            }
            16 => out.extend(row.iter().flat_map(|v| v.to_be_bytes())),
            _ => {
                for triple in row.chunks(3) {
                    let word = triple
                        .iter()
                        .enumerate()
                        .fold(0u32, |a, (k, &v)| a | (u32::from(v) << (22 - 10 * k)));
                    out.extend_from_slice(&word.to_be_bytes());
                }
            }
        }
    }
    let size = out.len() as u32;
    put32(&mut out, 16, size);
    Ok(out)
}
