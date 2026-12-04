//! OpenEXR (single-part scanline files, version 2): compression none, RLE, ZIPS and ZIP; HALF and FLOAT channels R, G,
//! B, A or Y, A. Values are decoded to 16-bit as stored: clamped to 0..1 and scaled, without gamma or tone mapping.
//! Tiled, deep and multi-part files and the PIZ, PXR24, B44 and DWA compressions are refused.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "exr";

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.at.checked_add(n).ok_or_else(|| corrupt("truncated header"))?;
        let s = self.b.get(self.at..end).ok_or_else(|| corrupt("truncated header"))?;
        self.at = end;
        Ok(s)
    }

    fn i32(&mut self) -> Result<i32> {
        let b = self.take(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn cstring(&mut self) -> Result<&'a [u8]> {
        let rest = self.b.get(self.at..).ok_or_else(|| corrupt("truncated header"))?;
        let end = rest
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| corrupt("unterminated string"))?;
        self.at += end + 1;
        Ok(&rest[..end])
    }
}

pub(crate) fn is_exr(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x76, 0x2F, 0x31, 0x01])
}

struct Channel {
    name: Vec<u8>,
    half: bool,
}

fn half_to_f32(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let (exp, frac) = ((h >> 10) & 31, f32::from(h & 0x3FF));
    match exp {
        0 => sign * frac * (-24f32).exp2(),
        31 => {
            if frac == 0.0 {
                sign * f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => sign * (1.0 + frac / 1024.0) * f32::from(exp as i8 - 15).exp2(),
    }
}

fn to_u16(value: f32) -> u16 {
    if value.is_nan() {
        0
    } else {
        (value.clamp(0.0, 1.0) * 65535.0).round() as u16
    }
}

fn undo_predictor(data: &mut [u8]) {
    for i in 1..data.len() {
        data[i] = (i32::from(data[i - 1]) + i32::from(data[i]) - 128) as u8;
    }
}

fn interleave(data: &[u8]) -> Vec<u8> {
    let half = data.len().div_ceil(2);
    let (first, second) = data.split_at(half);
    let mut out = Vec::with_capacity(data.len());
    for i in 0..half {
        out.push(first[i]);
        if let Some(&b) = second.get(i) {
            out.push(b);
        }
    }
    out
}

fn rle_decode(data: &[u8], expected: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(expected);
    let mut at = 0;
    while at < data.len() && out.len() < expected {
        let count = i32::from(data[at] as i8);
        at += 1;
        if count < 0 {
            let n = (-count) as usize;
            out.extend_from_slice(data.get(at..at + n).ok_or_else(|| corrupt("truncated RLE data"))?);
            at += n;
        } else {
            let value = *data.get(at).ok_or_else(|| corrupt("truncated RLE data"))?;
            at += 1;
            out.resize(out.len() + count as usize + 1, value);
        }
        if out.len() > expected {
            return Err(corrupt("RLE data too long"));
        }
    }
    Ok(out)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !is_exr(bytes) {
        return Err(corrupt("bad magic"));
    }
    let mut r = Reader { b: bytes, at: 4 };
    let version = r.i32()?;
    if version & 0xFF != 2 {
        return Err(corrupt("unknown version"));
    }
    if version & 0xE00 != 0 {
        return Err(Error::unsupported(CODEC, "tiled, deep or multi-part files"));
    }
    let (mut channels, mut compression, mut window) = (Vec::new(), None, None);
    loop {
        let name = r.cstring()?;
        if name.is_empty() {
            break;
        }
        let kind = r.cstring()?;
        let size = usize::try_from(r.i32()?).map_err(|_| corrupt("bad attribute size"))?;
        let value = r.take(size)?;
        match (name, kind) {
            (b"channels", b"chlist") => {
                let mut c = Reader { b: value, at: 0 };
                loop {
                    let name = c.cstring()?;
                    if name.is_empty() {
                        break;
                    }
                    let pixel_type = c.i32()?;
                    c.take(4)?;
                    let (x_sampling, y_sampling) = (c.i32()?, c.i32()?);
                    if x_sampling != 1 || y_sampling != 1 {
                        return Err(Error::unsupported(CODEC, "subsampled channels"));
                    }
                    match pixel_type {
                        1 | 2 => channels.push(Channel {
                            name: name.to_vec(),
                            half: pixel_type == 1,
                        }),
                        _ => return Err(Error::unsupported(CODEC, "UINT channels")),
                    }
                }
            }
            (b"compression", b"compression") => compression = value.first().copied(),
            (b"dataWindow", b"box2i") if value.len() == 16 => {
                let v =
                    |i: usize| i32::from_le_bytes([value[4 * i], value[4 * i + 1], value[4 * i + 2], value[4 * i + 3]]);
                window = Some((v(0), v(1), v(2), v(3)));
            }
            _ => {}
        }
    }
    let (x0, y0, x1, y1) = window.ok_or_else(|| corrupt("no data window"))?;
    let (width, height) = (i64::from(x1) - i64::from(x0) + 1, i64::from(y1) - i64::from(y0) + 1);
    if width <= 0 || height <= 0 || width > i64::from(u32::MAX) || height > i64::from(u32::MAX) {
        return Err(corrupt("bad data window"));
    }
    let (width, height) = (width as usize, height as usize);
    let lines_per_block = match compression.ok_or_else(|| corrupt("no compression attribute"))? {
        0 | 1 | 2 => 1,
        3 => 16,
        _ => {
            return Err(Error::unsupported(
                CODEC,
                "compression other than none, RLE, ZIPS and ZIP",
            ));
        }
    };
    let compression = compression.unwrap_or(0);
    let find = |wanted: &[u8]| channels.iter().position(|c| c.name == wanted);
    let (layout, color): (Vec<usize>, ColorType) =
        if let (Some(rr), Some(g), Some(b)) = (find(b"R"), find(b"G"), find(b"B")) {
            match find(b"A") {
                Some(a) => (vec![rr, g, b, a], ColorType::Rgba),
                None => (vec![rr, g, b], ColorType::Rgb),
            }
        } else if let Some(y) = find(b"Y") {
            match find(b"A") {
                Some(a) => (vec![y, a], ColorType::GrayAlpha),
                None => (vec![y], ColorType::Gray),
            }
        } else {
            return Err(Error::unsupported(CODEC, "no R, G, B or Y channels"));
        };
    options.limits.check(width as u32, height as u32, color.channels(), 2)?;
    let line_bytes: usize = channels.iter().map(|c| width * if c.half { 2 } else { 4 }).sum();
    let blocks = height.div_ceil(lines_per_block);
    let table = r.take(blocks.checked_mul(8).ok_or_else(|| corrupt("bad block count"))?)?;
    let samples_per_pixel = color.channels();
    let mut out = vec![0u16; width * height * samples_per_pixel];
    for block in 0..blocks {
        let at = u64::from_le_bytes(
            table[8 * block..8 * block + 8]
                .try_into()
                .map_err(|_| corrupt("offset table"))?,
        ) as usize;
        let mut c = Reader { b: bytes, at };
        let y = i64::from(c.i32()?) - i64::from(y0);
        let size = usize::try_from(c.i32()?).map_err(|_| corrupt("bad chunk size"))?;
        let packed = c.take(size)?;
        let lines =
            lines_per_block.min(height.saturating_sub(usize::try_from(y).map_err(|_| corrupt("bad scanline"))?));
        if y < 0 || y as usize >= height || lines == 0 {
            return Err(corrupt("scanline outside the data window"));
        }
        let expected = line_bytes * lines;
        let data = if packed.len() == expected && compression != 0 {
            packed.to_vec()
        } else {
            match compression {
                0 => packed.to_vec(),
                1 => {
                    let mut raw = rle_decode(packed, expected)?;
                    undo_predictor(&mut raw);
                    interleave(&raw)
                }
                _ => {
                    let mut raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(packed, expected)
                        .map_err(|_| corrupt("bad zlib data"))?;
                    undo_predictor(&mut raw);
                    interleave(&raw)
                }
            }
        };
        if data.len() < expected {
            return Err(corrupt("short scanline block"));
        }
        for line in 0..lines {
            let mut offset = line * line_bytes;
            let mut planes: Vec<Vec<f32>> = Vec::with_capacity(channels.len());
            for channel in &channels {
                let n = width * if channel.half { 2 } else { 4 };
                let raw = &data[offset..offset + n];
                offset += n;
                planes.push(if channel.half {
                    raw.as_chunks::<2>()
                        .0
                        .iter()
                        .map(|b| half_to_f32(u16::from_le_bytes(*b)))
                        .collect()
                } else {
                    raw.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
                });
            }
            let row = (y as usize + line) * width;
            for x in 0..width {
                for (slot, &source) in layout.iter().enumerate() {
                    out[(row + x) * samples_per_pixel + slot] = to_u16(planes[source][x]);
                }
            }
        }
    }
    Image::from_u16(width as u32, height as u32, 16, color, out)
}
