//! Valve Texture Format (VTF 7.0 to 7.5): a header, an optional low-resolution thumbnail, then the mip levels from the
//! smallest to the largest. Reads the first frame of the largest mip level (uncompressed formats and DXT1/3/5); writes version 7.2
//! with a single mip level and no thumbnail.

use super::DecodeOptions;
use super::dds::{bc1_block, bc4_block};
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "vtf";
const MIN_HEADER: usize = 64;
const ENVMAP_FLAG: u32 = 0x4000;
const HIGH_RES_TAG: [u8; 3] = [0x30, 0, 0];

const RGBA8888: i32 = 0;
const ABGR8888: i32 = 1;
const RGB888: i32 = 2;
const BGR888: i32 = 3;
const RGB565: i32 = 4;
const I8: i32 = 5;
const IA88: i32 = 6;
const ARGB8888: i32 = 11;
const BGRA8888: i32 = 12;
const DXT1: i32 = 13;
const DXT3: i32 = 14;
const DXT5: i32 = 15;
const BGRX8888: i32 = 16;
const BGR565: i32 = 17;
const DXT1_ONE_BIT_ALPHA: i32 = 20;

fn bytes_per_pixel(format: i32) -> Option<usize> {
    match format {
        I8 => Some(1),
        IA88 | RGB565 | BGR565 => Some(2),
        RGB888 | BGR888 => Some(3),
        RGBA8888 | ABGR8888 | ARGB8888 | BGRA8888 | BGRX8888 => Some(4),
        _ => None,
    }
}

fn level_size(format: i32, w: usize, h: usize) -> Option<usize> {
    let blocks = w.div_ceil(4) * h.div_ceil(4);
    match format {
        DXT1 | DXT1_ONE_BIT_ALPHA => Some(blocks * 8),
        DXT3 | DXT5 => Some(blocks * 16),
        _ => bytes_per_pixel(format).map(|bpp| bpp * w * h),
    }
}

fn u16_at(b: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes([b[at], b[at + 1]]))
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn expand(value: u16, bits: u32) -> u8 {
    let v = u32::from(value);
    (v * 255 / ((1 << bits) - 1)) as u8
}

fn decode_blocks(format: i32, data: &[u8], w: usize, h: usize, out: &mut Vec<u8>) {
    let block_size = if matches!(format, DXT1 | DXT1_ONE_BIT_ALPHA) {
        8
    } else {
        16
    };
    let blocks_per_row = w.div_ceil(4);
    let mut rgba = vec![[0u8; 4]; w * h];
    for (n, block) in data.chunks_exact(block_size).enumerate() {
        let mut pixels = match format {
            DXT1 => bc1_block(block, true).0,
            DXT1_ONE_BIT_ALPHA => bc1_block(block, false).0,
            _ => bc1_block(&block[8..], true).0,
        };
        match format {
            DXT3 => pixels
                .iter_mut()
                .enumerate()
                .for_each(|(i, p)| p[3] = ((block[i / 2] >> (4 * (i % 2))) & 15) * 17),
            DXT5 => pixels.iter_mut().zip(bc4_block(block)).for_each(|(p, a)| p[3] = a),
            _ => {}
        }
        let (bx, by) = (n % blocks_per_row, n / blocks_per_row);
        for (i, p) in pixels.iter().enumerate() {
            let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
            if x < w && y < h {
                rgba[y * w + x] = *p;
            }
        }
    }
    if format == DXT1 {
        out.extend(rgba.iter().flat_map(|p| [p[0], p[1], p[2]]));
    } else {
        out.extend(rgba.iter().flatten());
    }
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if bytes.len() < MIN_HEADER || bytes[..4] != *b"VTF\0" {
        return Err(Error::corrupt(CODEC, "bad magic or truncated header"));
    }
    let (major, minor) = (u32_at(bytes, 4), u32_at(bytes, 8));
    if major != 7 || minor > 5 {
        return Err(Error::unsupported(CODEC, "version other than 7.0 to 7.5"));
    }
    let header_size = u32_at(bytes, 12) as usize;
    let (w, h) = (u16_at(bytes, 16), u16_at(bytes, 18));
    let flags = u32_at(bytes, 20);
    let frames = u16_at(bytes, 24);
    let format = u32_at(bytes, 52) as i32;
    let mips = usize::from(bytes[56]);
    let low_format = u32_at(bytes, 57) as i32;
    let (low_w, low_h) = (usize::from(bytes[61]), usize::from(bytes[62]));
    if w == 0 || h == 0 || frames == 0 || mips == 0 {
        return Err(Error::corrupt(CODEC, "zero width, height, frame or mip count"));
    }
    if flags & ENVMAP_FLAG != 0 {
        return Err(Error::unsupported(CODEC, "cube maps"));
    }
    let depth = if minor >= 2 && header_size > 64 {
        u16_at(bytes, 63).max(1)
    } else {
        1
    };
    if depth > 1 {
        return Err(Error::unsupported(CODEC, "volume textures"));
    }
    level_size(format, 1, 1).ok_or_else(|| Error::unsupported(CODEC, "unknown image format"))?;
    let color = match format {
        I8 => ColorType::Gray,
        IA88 => ColorType::GrayAlpha,
        RGB888 | BGR888 | RGB565 | BGR565 | BGRX8888 | DXT1 => ColorType::Rgb,
        _ => ColorType::Rgba,
    };
    options.limits.check(w as u32, h as u32, color.channels(), 1)?;

    let truncated = || Error::corrupt(CODEC, "truncated image data");
    let mut start = None;
    if minor >= 3 {
        let count = bytes
            .get(68..72)
            .map(|_| u32_at(bytes, 68) as usize)
            .ok_or_else(truncated)?;
        for index in 0..count.min(64) {
            let at = header_size
                .max(80)
                .checked_add(index * 8)
                .filter(|&at| at + 8 <= bytes.len())
                .ok_or_else(truncated)?;
            if bytes[at..at + 3] == HIGH_RES_TAG {
                start = Some(u32_at(bytes, at + 4) as usize);
            }
        }
    }
    let mut start = match start {
        Some(offset) => offset,
        None if minor >= 3 => return Err(Error::corrupt(CODEC, "no high resolution image resource")),
        None => {
            let low = if low_format >= 0 && low_w > 0 && low_h > 0 {
                level_size(low_format, low_w, low_h)
                    .ok_or_else(|| Error::unsupported(CODEC, "unknown thumbnail format"))?
            } else {
                0
            };
            header_size.checked_add(low).ok_or_else(truncated)?
        }
    };
    for level in (1..mips).rev() {
        let size = level_size(format, (w >> level).max(1), (h >> level).max(1)).ok_or_else(truncated)?;
        start = size
            .checked_mul(frames)
            .and_then(|total| start.checked_add(total))
            .ok_or_else(truncated)?;
    }
    let data = start
        .checked_add(level_size(format, w, h).ok_or_else(truncated)?)
        .and_then(|end| bytes.get(start..end))
        .ok_or_else(truncated)?;

    let mut out = Vec::with_capacity(w * h * color.channels());
    match format {
        I8 | IA88 | RGB888 | RGBA8888 => out.extend_from_slice(data),
        BGR888 => out.extend(data.as_chunks::<3>().0.iter().flat_map(|p| [p[2], p[1], p[0]])),
        ABGR8888 => out.extend(data.as_chunks::<4>().0.iter().flat_map(|p| [p[3], p[2], p[1], p[0]])),
        ARGB8888 => out.extend(data.as_chunks::<4>().0.iter().flat_map(|p| [p[1], p[2], p[3], p[0]])),
        BGRA8888 => out.extend(data.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]])),
        BGRX8888 => out.extend(data.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]])),
        RGB565 | BGR565 => out.extend(data.as_chunks::<2>().0.iter().flat_map(|p| {
            let v = u16::from_le_bytes([p[0], p[1]]);
            let (hi, mid, lo) = (expand(v >> 11, 5), expand((v >> 5) & 0x3F, 6), expand(v & 0x1F, 5));
            if format == RGB565 { [hi, mid, lo] } else { [lo, mid, hi] }
        })),
        _ => decode_blocks(format, data, w, h, &mut out),
    }
    Image::new(w as u32, h as u32, 8, color, Pixels::U8(out))
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    if image.bits() != 8 {
        return Err(Error::unsupported(CODEC, "only 8 bits"));
    }
    let (w, h) = (image.width(), image.height());
    if w > u32::from(u16::MAX) || h > u32::from(u16::MAX) {
        return Err(Error::unsupported(CODEC, "width or height above 65535"));
    }
    let Pixels::U8(samples) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "only 8 bits"));
    };
    let (format, data): (i32, Vec<u8>) = match image.color() {
        ColorType::Gray => (I8, samples.clone()),
        ColorType::GrayAlpha => (IA88, samples.clone()),
        ColorType::Rgb => (
            BGR888,
            samples
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| [p[2], p[1], p[0]])
                .collect(),
        ),
        ColorType::Rgba => (
            BGRA8888,
            samples
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[2], p[1], p[0], p[3]])
                .collect(),
        ),
    };
    let mut out = Vec::with_capacity(80 + data.len());
    out.extend_from_slice(b"VTF\0");
    out.extend_from_slice(&7u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&80u32.to_le_bytes());
    out.extend_from_slice(&(w as u16).to_le_bytes());
    out.extend_from_slice(&(h as u16).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    for _ in 0..3 {
        out.extend_from_slice(&0.5f32.to_le_bytes());
    }
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&1.0f32.to_le_bytes());
    out.extend_from_slice(&format.to_le_bytes());
    out.push(1);
    out.extend_from_slice(&(-1i32).to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&1u16.to_le_bytes());
    out.resize(80, 0);
    out.extend_from_slice(&data);
    Ok(out)
}
