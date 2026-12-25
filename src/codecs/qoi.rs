//! QOI, the Quite OK Image format (<https://qoiformat.org>). 8-bit RGB and RGBA; gray is written as RGB, 16-bit is refused.

use super::{
    DecodeOptions,
    realign::{realigned, sample_difference},
};
use crate::{ColorType, Error, Image, Pixels, Result, prelude::*};

const CODEC: &str = "qoi";
const HEADER: usize = 14;
const END: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 1];

fn hash(px: [u8; 4]) -> usize {
    (usize::from(px[0]) * 3 + usize::from(px[1]) * 5 + usize::from(px[2]) * 7 + usize::from(px[3]) * 11) % 64
}

/// Decodes into `out`, returns the end position and the pixels decoded; `data` ends with 8 padding bytes so chunk reads need no checks, the caller compares the returned position with the real length.
fn decode_pixels<const CH: usize>(data: &[u8], out: &mut [u8]) -> (usize, usize) {
    let real_len = data.len() - 8;
    let mut index = [[0u8; 4]; 64];
    let mut px = [0, 0, 0, 255];
    let mut pos = 0;
    let mut i = 0;
    let count = out.len() / CH;
    while i < count && pos <= real_len {
        let b = data[pos];
        pos += 1;
        let mut run = 0;
        match b {
            0xFE => {
                px = [data[pos], data[pos + 1], data[pos + 2], px[3]];
                pos += 3;
            }
            0xFF => {
                px = [data[pos], data[pos + 1], data[pos + 2], data[pos + 3]];
                pos += 4;
            }
            _ => match b >> 6 {
                0 => px = index[usize::from(b)],
                1 => {
                    px[0] = px[0].wrapping_add(((b >> 4) & 3).wrapping_sub(2));
                    px[1] = px[1].wrapping_add(((b >> 2) & 3).wrapping_sub(2));
                    px[2] = px[2].wrapping_add((b & 3).wrapping_sub(2));
                }
                2 => {
                    let b2 = data[pos];
                    pos += 1;
                    let dg = (b & 0x3F).wrapping_sub(32);
                    px[0] = px[0].wrapping_add(dg).wrapping_add((b2 >> 4).wrapping_sub(8));
                    px[1] = px[1].wrapping_add(dg);
                    px[2] = px[2].wrapping_add(dg).wrapping_add((b2 & 0xF).wrapping_sub(8));
                }
                _ => run = usize::from(b & 0x3F),
            },
        }
        if pos > real_len {
            break;
        }
        index[hash(px)] = px;
        if run == 0 {
            out[i * CH..(i + 1) * CH].copy_from_slice(&px[..CH]);
            i += 1;
            continue;
        }
        let repeat = (run + 1).min(count - i);
        for dst in out[i * CH..(i + repeat) * CH].as_chunks_mut::<CH>().0 {
            dst.copy_from_slice(&px[..CH]);
        }
        i += repeat;
    }
    (if i < count { usize::MAX } else { pos }, i)
}

/// Size and layout from the header alone, the same as [`decode`] gives.
pub(crate) fn info(bytes: &[u8]) -> Option<crate::Info> {
    let head = bytes.get(..HEADER).filter(|head| head.starts_with(b"qoif"))?;
    let channels = match head[12] {
        channels @ (3 | 4) => usize::from(channels),
        _ => return None,
    };
    Some(crate::Info {
        format: crate::Format::Qoi,
        width: u32::from_be_bytes([head[4], head[5], head[6], head[7]]),
        height: u32::from_be_bytes([head[8], head[9], head[10], head[11]]),
        bits: 8,
        channels,
    })
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let min_len = if options.partial { HEADER } else { HEADER + END.len() };
    if bytes.len() < min_len || &bytes[..4] != b"qoif" {
        return Err(Error::corrupt(CODEC, "missing header").with_kind(crate::ErrorKind::BadHeader));
    }
    let width = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let height = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let (channels, color) = match bytes[12] {
        3 => (3, ColorType::Rgb),
        4 => (4, ColorType::Rgba),
        other => return Err(Error::corrupt(CODEC, format!("{other} channels"))),
    };
    options.limits.check(width, height, channels, 1)?;
    let pixels = width as usize * height as usize;
    let body = &bytes[HEADER..];
    let data = if body.ends_with(&END) || !options.partial {
        &body[..body.len() - END.len()]
    } else {
        body
    };
    // a run chunk of one byte covers at most 62 pixels
    if pixels / 62 > data.len() && !options.partial {
        return Err(Error::corrupt(CODEC, "data too short for the image size").with_kind(crate::ErrorKind::Truncated));
    }
    let mut padded = Vec::with_capacity(data.len() + 8);
    padded.extend_from_slice(data);
    padded.extend_from_slice(&[0; 8]);
    let mut out = vec![0u8; pixels * channels];
    let (consumed, decoded) = if channels == 3 {
        decode_pixels::<3>(&padded, &mut out)
    } else {
        decode_pixels::<4>(&padded, &mut out)
    };
    let unread = consumed < data.len() && !body[consumed..].starts_with(&END);
    if options.partial
        && data.len() < body.len()
        && (unread
            && options
                .limits
                .check(width, height.saturating_mul(2), channels, 1)
                .is_ok()
            || consumed > data.len())
        && let Some(rows) = realigned_rows(&padded, &out[..decoded * channels], pixels, width as usize, channels)
    {
        crate::report::record_rows(height as usize, height as usize);
        return Image::from_u8(width, height, color, rows);
    }
    if consumed < data.len() && options.strict {
        return Err(Error::corrupt(CODEC, "data after the last pixel"));
    }
    if consumed > data.len() {
        if !options.partial {
            return Err(Error::corrupt(CODEC, "truncated data").with_kind(crate::ErrorKind::Truncated));
        }
        crate::report::record_rows(decoded / width.max(1) as usize, height as usize);
    }
    Image::from_u8(width, height, color, out)
}

/// The rows of a file whose end marker is there but whose chunks hold another number of pixels than the header says, because some of them are damaged; `decoded` are the pixels of a first pass that stops at the size of the picture. The limits must allow a picture twice as high.
fn realigned_rows(padded: &[u8], decoded: &[u8], pixels: usize, width: usize, channels: usize) -> Option<Vec<u8>> {
    let mut longer = Vec::new();
    let values = if decoded.len() < pixels * channels {
        decoded
    } else {
        longer.resize(pixels * 2 * channels, 0);
        let (_, count) = if channels == 3 {
            decode_pixels::<3>(padded, &mut longer)
        } else {
            decode_pixels::<4>(padded, &mut longer)
        };
        if count == pixels * 2 {
            return None;
        }
        &longer[..count * channels]
    };
    realigned(values, width * channels, pixels.checked_div(width)?, sample_difference)
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let Pixels::U8(samples) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "more than 8 bits per sample"));
    };
    if image.bits() != 8 {
        return Err(Error::unsupported(CODEC, format!("{}-bit samples", image.bits())));
    }
    let channels = image.channels();
    let alpha = image.color().has_alpha();
    let to_rgba = |p: &[u8]| match channels {
        1 => [p[0], p[0], p[0], 255],
        2 => [p[0], p[0], p[0], p[1]],
        3 => [p[0], p[1], p[2], 255],
        _ => [p[0], p[1], p[2], p[3]],
    };
    let mut out = Vec::with_capacity(samples.len() / 2 + 32);
    out.extend_from_slice(b"qoif");
    out.extend_from_slice(&image.width().to_be_bytes());
    out.extend_from_slice(&image.height().to_be_bytes());
    out.extend_from_slice(&[if alpha { 4 } else { 3 }, 0]);
    let mut index = [[0u8; 4]; 64];
    let mut prev = [0, 0, 0, 255];
    let mut run = 0u8;
    let count = image.pixel_count();
    for (i, p) in samples.chunks_exact(channels).enumerate() {
        let px = to_rgba(p);
        if px == prev {
            run += 1;
            if run == 62 || i + 1 == count {
                out.push(0xC0 | (run - 1));
                run = 0;
            }
            continue;
        }
        if run > 0 {
            out.push(0xC0 | (run - 1));
            run = 0;
        }
        let h = hash(px);
        if index[h] == px {
            out.push(h as u8);
        } else {
            index[h] = px;
            if px[3] == prev[3] {
                let d = |c: usize| i32::from(px[c].wrapping_sub(prev[c]) as i8);
                let (dr, dg, db) = (d(0), d(1), d(2));
                let (dr_dg, db_dg) = (dr - dg, db - dg);
                if [dr, dg, db].iter().all(|v| (-2..=1).contains(v)) {
                    out.push(0x40 | ((dr + 2) << 4) as u8 | ((dg + 2) << 2) as u8 | (db + 2) as u8);
                } else if (-32..=31).contains(&dg) && (-8..=7).contains(&dr_dg) && (-8..=7).contains(&db_dg) {
                    out.push(0x80 | (dg + 32) as u8);
                    out.push(((dr_dg + 8) << 4) as u8 | (db_dg + 8) as u8);
                } else {
                    out.push(0xFE);
                    out.extend_from_slice(&px[..3]);
                }
            } else {
                out.push(0xFF);
                out.extend_from_slice(&px);
            }
        }
        prev = px;
    }
    out.extend_from_slice(&END);
    Ok(out)
}
