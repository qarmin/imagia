//! GEM raster (`.img`, Atari ST and GEM): eight big-endian header words (version 1, header length in words, planes,
//! pattern length, pixel size in microns, width, height), optionally the XIMG extension (`XIMG`, colour model, palette
//! of 0..1000 per channel), then every plane of every scanline run-length coded: `00 n pattern` repeats a pattern,
//! `80 n bytes` is a literal string, other bytes are runs of 0x00 or 0xFF (bit 7 is the value, bits 0-6 the count) and
//! `00 00 FF n` repeats the scanline. Without a palette only one plane is read, a set bit is black (1-bit gray image).
//! Writes 1-bit gray as such and anything with at most 256 colours as XIMG with a palette.

use super::DecodeOptions;
use crate::format::gem_header;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "gem";
const MICRONS: u16 = 372;

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

fn word(b: &[u8], i: usize) -> usize {
    usize::from(u16::from_be_bytes([b[2 * i], b[2 * i + 1]]))
}

fn plane_line(data: &[u8], at: &mut usize, pattern_len: usize, out: &mut [u8]) -> Result<()> {
    let truncated = || corrupt("truncated data");
    let next = |at: &mut usize| -> Result<u8> {
        let b = *data.get(*at).ok_or_else(truncated)?;
        *at += 1;
        Ok(b)
    };
    let mut filled = 0;
    while filled < out.len() {
        let command = next(at)?;
        match command {
            0 => {
                let count = next(at)?;
                let pattern = data.get(*at..*at + pattern_len).ok_or_else(truncated)?;
                *at += pattern_len;
                for _ in 0..count {
                    for &b in pattern {
                        if filled < out.len() {
                            out[filled] = b;
                            filled += 1;
                        }
                    }
                }
            }
            0x80 => {
                let count = usize::from(next(at)?);
                let src = data.get(*at..*at + count).ok_or_else(truncated)?;
                *at += count;
                let take = count.min(out.len() - filled);
                out[filled..filled + take].copy_from_slice(&src[..take]);
                filled += take;
            }
            _ => {
                let take = usize::from(command & 0x7F).min(out.len() - filled);
                out[filled..filled + take].fill(if command & 0x80 != 0 { 0xFF } else { 0 });
                filled += take;
            }
        }
    }
    Ok(())
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !gem_header(bytes) {
        return Err(corrupt("missing or inconsistent header"));
    }
    let (header_words, planes, pattern_len) = (word(bytes, 1), word(bytes, 2), word(bytes, 3));
    let (w, h) = (word(bytes, 6), word(bytes, 7));
    let ximg = header_words >= 11 && &bytes[16..20] == b"XIMG";
    let palette: Vec<[u8; 3]> = if ximg {
        if word(bytes, 10) != 0 {
            return Err(Error::unsupported(CODEC, "colour model other than RGB"));
        }
        let count = ((header_words * 2).saturating_sub(22) / 6).min(1 << planes);
        (0..count)
            .map(|i| [0, 1, 2].map(|c| ((word(bytes, 11 + 3 * i + c).min(1000) * 255 + 500) / 1000) as u8))
            .collect()
    } else if planes == 1 {
        Vec::new()
    } else {
        return Err(Error::unsupported(CODEC, format!("{planes} planes without a palette")));
    };
    options.limits.check(w as u32, h as u32, 3, 1)?;
    let line_bytes = w.div_ceil(8);
    let data = &bytes[header_words * 2..];
    let mut at = 0;
    let mut indices: Vec<u8> = Vec::with_capacity(w * h);
    let mut lines = vec![vec![0u8; line_bytes]; planes];
    while indices.len() < w * h {
        let mut repeat = 1usize;
        if data[at..].starts_with(&[0, 0, 0xFF]) {
            repeat = usize::from(*data.get(at + 3).ok_or_else(|| corrupt("truncated data"))?).max(1);
            at += 4;
        }
        for line in &mut lines {
            plane_line(data, &mut at, pattern_len, line)?;
        }
        let row: Vec<u8> = (0..w)
            .map(|x| {
                lines
                    .iter()
                    .enumerate()
                    .fold(0u8, |acc, (p, l)| acc | (l[x / 8] >> (7 - x % 8) & 1) << p)
            })
            .collect();
        for _ in 0..repeat.min(h - indices.len() / w) {
            indices.extend_from_slice(&row);
        }
    }
    if !ximg {
        let white: Vec<u8> = indices.iter().map(|&i| 1 - i).collect();
        return Image::new(w as u32, h as u32, 1, ColorType::Gray, Pixels::U8(white));
    }
    let gray = palette.iter().all(|c| c[0] == c[1] && c[1] == c[2]);
    let mut out = Vec::with_capacity(w * h * 3);
    for &i in &indices {
        let c = palette.get(usize::from(i)).copied().unwrap_or([0; 3]);
        if gray {
            out.push(c[0]);
        } else {
            out.extend_from_slice(&c);
        }
    }
    Image::new(
        w as u32,
        h as u32,
        8,
        if gray { ColorType::Gray } else { ColorType::Rgb },
        Pixels::U8(out),
    )
}

fn pack_plane_line(line: &[u8], out: &mut Vec<u8>) {
    let solid = |i: usize| matches!(line[i], 0 | 0xFF) && line.get(i + 1) == Some(&line[i]);
    let mut i = 0;
    while i < line.len() {
        if solid(i) {
            let run = line[i..].iter().take(127).take_while(|&&b| b == line[i]).count();
            out.push(if line[i] == 0 { run as u8 } else { 0x80 | run as u8 });
            i += run;
            continue;
        }
        let start = i;
        while i < line.len() && i - start < 255 && !solid(i) {
            i += 1;
        }
        out.extend_from_slice(&[0x80, (i - start) as u8]);
        out.extend_from_slice(&line[start..i]);
    }
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w > usize::from(u16::MAX) || h > usize::from(u16::MAX) {
        return Err(Error::unsupported(CODEC, "sides above 65535"));
    }
    let bilevel = image.bits() == 1 && image.color() == ColorType::Gray;
    if image.bits() != 8 && !bilevel {
        return Err(Error::unsupported(CODEC, "needs 8-bit samples or a 1-bit gray image"));
    }
    let (indices, palette): (Vec<u8>, Vec<[u8; 3]>) = if bilevel {
        let bits = image.as_u8().unwrap_or_default();
        (bits.iter().map(|&v| 1 - v).collect(), Vec::new())
    } else {
        super::palette::exact(image, 256).ok_or_else(|| Error::unsupported(CODEC, "more than 256 colours"))?
    };
    let planes = if bilevel {
        1
    } else {
        (usize::BITS - (palette.len() - 1).leading_zeros()).max(1) as usize
    };
    let header_words = if bilevel { 8 } else { 11 + 3 * (1 << planes) };
    let mut out = Vec::new();
    for v in [
        1,
        header_words,
        planes,
        1,
        usize::from(MICRONS),
        usize::from(MICRONS),
        w,
        h,
    ] {
        out.extend_from_slice(&(v as u16).to_be_bytes());
    }
    if !bilevel {
        out.extend_from_slice(b"XIMG");
        out.extend_from_slice(&0u16.to_be_bytes());
        for i in 0..1usize << planes {
            for c in palette.get(i).copied().unwrap_or([0; 3]) {
                out.extend_from_slice(&((u32::from(c) * 1000 + 127) / 255).to_be_bytes()[2..]);
            }
        }
    }
    let line_bytes = w.div_ceil(8);
    let mut line = vec![0u8; line_bytes];
    let mut rows: Vec<(u8, Vec<u8>)> = Vec::new();
    for row in indices.chunks_exact(w) {
        let mut encoded = Vec::new();
        for p in 0..planes {
            line.fill(0);
            for (x, &i) in row.iter().enumerate() {
                line[x / 8] |= (i >> p & 1) << (7 - x % 8);
            }
            pack_plane_line(&line, &mut encoded);
        }
        match rows.last_mut() {
            Some((count, body)) if *body == encoded && *count < u8::MAX => *count += 1,
            _ => rows.push((1, encoded)),
        }
    }
    for (count, body) in rows {
        if count > 1 {
            out.extend_from_slice(&[0, 0, 0xFF, count]);
        }
        out.extend_from_slice(&body);
    }
    Ok(out)
}
