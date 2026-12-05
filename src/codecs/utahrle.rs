//! Utah Raster Toolkit RLE (magic `52 CC`, little-endian): a 15-byte header, optional background colour, colour map and
//! comment, then per-scanline opcodes, rows stored bottom-up. 8-bit planes only; 1 plane (optionally through a colour
//! map), 3 planes and an optional alpha plane.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "utahrle";
const HEADER: usize = 15;
const FLAG_NO_BACKGROUND: u8 = 0x02;
const FLAG_ALPHA: u8 = 0x04;
const FLAG_COMMENT: u8 = 0x08;
const ALPHA_CHANNEL: usize = 255;

const OP_SKIP_LINES: u8 = 1;
const OP_SET_COLOR: u8 = 2;
const OP_SKIP_PIXELS: u8 = 3;
const OP_BYTE_DATA: u8 = 5;
const OP_RUN_DATA: u8 = 6;
const OP_EOF: u8 = 7;

pub(crate) fn is_utah_rle(bytes: &[u8]) -> bool {
    bytes.len() >= HEADER && bytes[0] == 0x52 && bytes[1] == 0xCC
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(n)
            .ok_or_else(|| Error::corrupt(CODEC, "truncated"))?;
        let slice = self
            .bytes
            .get(self.at..end)
            .ok_or_else(|| Error::corrupt(CODEC, "truncated"))?;
        self.at = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<usize> {
        let b = self.take(2)?;
        Ok(usize::from(u16::from_le_bytes([b[0], b[1]])))
    }
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !is_utah_rle(bytes) {
        return Err(Error::corrupt(CODEC, "missing magic number"));
    }
    let mut r = Reader { bytes, at: 2 };
    let (_xpos, _ypos, w, h) = (r.u16()?, r.u16()?, r.u16()?, r.u16()?);
    let (flags, planes, pixel_bits, map_channels, map_log) = (r.u8()?, r.u8()?, r.u8()?, r.u8()?, r.u8()?);
    let planes = usize::from(planes);
    let has_alpha = flags & FLAG_ALPHA != 0;
    if w == 0 || h == 0 {
        return Err(Error::corrupt(CODEC, format!("size {w}x{h}")));
    }
    if pixel_bits != 8 {
        return Err(Error::unsupported(CODEC, format!("{pixel_bits}-bit pixels")));
    }
    if !matches!(planes, 1 | 3) {
        return Err(Error::unsupported(CODEC, format!("{planes} colour planes")));
    }
    if map_log > 8 {
        return Err(Error::unsupported(CODEC, format!("colour map of 2^{map_log} entries")));
    }
    options.limits.check(w as u32, h as u32, 4, 1)?;

    let mut background = vec![0u8; planes];
    if flags & FLAG_NO_BACKGROUND != 0 {
        r.u8()?;
    } else {
        background.copy_from_slice(r.take(planes)?);
        if planes % 2 == 0 {
            r.u8()?;
        }
    }

    let map_len = 1usize << map_log;
    let mut map: Vec<Vec<u8>> = Vec::new();
    for _ in 0..map_channels {
        let raw = r.take(map_len * 2)?;
        map.push(raw.as_chunks::<2>().0.iter().map(|c| c[1]).collect());
    }
    if flags & FLAG_COMMENT != 0 {
        let length = r.u16()?;
        r.take(length + (length & 1))?;
    }

    let stored = planes + usize::from(has_alpha);
    let mut canvas = vec![0u8; w * h * stored];
    for pixel in canvas.chunks_exact_mut(stored) {
        pixel[..planes].copy_from_slice(&background);
        if has_alpha {
            pixel[planes] = 255;
        }
    }

    let (mut x, mut y, mut channel) = (0usize, 0usize, 0usize);
    let plane_slot = |channel: usize| match channel {
        ALPHA_CHANNEL if has_alpha => Some(planes),
        c if c < planes => Some(c),
        _ => None,
    };
    loop {
        let op = r.u8()?;
        let operand = r.u8()?;
        let value = if op & 0x40 != 0 { r.u16()? } else { usize::from(operand) };
        match op & 0x3F {
            OP_SKIP_LINES => {
                y += value;
                x = 0;
                channel = 0;
            }
            OP_SET_COLOR => {
                channel = value;
                x = 0;
            }
            OP_SKIP_PIXELS => x += value,
            OP_BYTE_DATA => {
                let count = value + 1;
                let data = r.take(count)?;
                if count & 1 != 0 {
                    r.u8()?;
                }
                if let (Some(slot), true) = (plane_slot(channel), y < h) {
                    for (i, &v) in data.iter().enumerate() {
                        if x + i < w {
                            canvas[(y * w + x + i) * stored + slot] = v;
                        }
                    }
                }
                x += count;
            }
            OP_RUN_DATA => {
                let count = value + 1;
                let v = r.take(2)?[0];
                if let (Some(slot), true) = (plane_slot(channel), y < h) {
                    for i in x..(x + count).min(w) {
                        canvas[(y * w + i) * stored + slot] = v;
                    }
                }
                x += count;
            }
            OP_EOF => break,
            other => return Err(Error::corrupt(CODEC, format!("opcode {other}"))),
        }
    }

    let (color, out_planes) = match (planes, has_alpha, map.len()) {
        (1, false, 0 | 1) => (ColorType::Gray, 1),
        (1, true, 0 | 1) => (ColorType::GrayAlpha, 2),
        (1, false, _) => (ColorType::Rgb, 3),
        (1, true, _) => (ColorType::Rgba, 4),
        (_, false, _) => (ColorType::Rgb, 3),
        (_, true, _) => (ColorType::Rgba, 4),
    };
    let lookup = |plane: usize, v: u8| match map.len() {
        0 => v,
        n => map[plane.min(n - 1)][usize::from(v).min(map_len - 1)],
    };
    let mut out = Vec::with_capacity(w * h * out_planes);
    for row in (0..h).rev() {
        for pixel in canvas[row * w * stored..(row + 1) * w * stored].chunks_exact(stored) {
            if planes == 1 {
                for plane in 0..out_planes - usize::from(has_alpha) {
                    out.push(lookup(plane, pixel[0]));
                }
            } else {
                for (plane, &v) in pixel[..planes].iter().enumerate() {
                    out.push(lookup(plane, v));
                }
            }
            if has_alpha {
                out.push(pixel[planes]);
            }
        }
    }
    Image::from_u8(w as u32, h as u32, color, out)
}

fn push_op(out: &mut Vec<u8>, op: u8, value: usize) {
    if value < 256 {
        out.extend_from_slice(&[op, value as u8]);
    } else {
        out.extend_from_slice(&[op | 0x40, 0, value as u8, (value >> 8) as u8]);
    }
}

fn encode_plane(out: &mut Vec<u8>, samples: impl Iterator<Item = u8>) {
    let samples: Vec<u8> = samples.collect();
    let mut i = 0;
    while i < samples.len() {
        let run = samples[i..].iter().take(256).take_while(|&&v| v == samples[i]).count();
        if run >= 4 {
            push_op(out, OP_RUN_DATA, run - 1);
            out.extend_from_slice(&[samples[i], 0]);
            i += run;
            continue;
        }
        let mut end = i;
        while end < samples.len() && end - i < 256 {
            let ahead = samples[end..]
                .iter()
                .take(4)
                .take_while(|&&v| v == samples[end])
                .count();
            if ahead >= 4 {
                break;
            }
            end += 1;
        }
        let end = end.max(i + 1);
        push_op(out, OP_BYTE_DATA, end - i - 1);
        out.extend_from_slice(&samples[i..end]);
        if (end - i) & 1 != 0 {
            out.push(0);
        }
        i = end;
    }
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let (Pixels::U8(samples), 8) = (image.pixels(), image.bits()) else {
        return Err(Error::unsupported(CODEC, "only 8-bit samples"));
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w > 65535 || h > 65535 {
        return Err(Error::unsupported(CODEC, "sides above 65535"));
    }
    let channels = image.channels();
    let (planes, has_alpha) = match image.color() {
        ColorType::Gray => (1, false),
        ColorType::GrayAlpha => (1, true),
        ColorType::Rgb => (3, false),
        ColorType::Rgba => (3, true),
    };
    let mut out = vec![0x52, 0xCC, 0, 0, 0, 0];
    out.extend_from_slice(&(w as u16).to_le_bytes());
    out.extend_from_slice(&(h as u16).to_le_bytes());
    out.extend_from_slice(&[
        FLAG_NO_BACKGROUND | if has_alpha { FLAG_ALPHA } else { 0 },
        planes as u8,
        8,
        0,
        0,
        0,
    ]);
    let stored = planes + usize::from(has_alpha);
    for y in (0..h).rev() {
        let row = &samples[y * w * channels..(y + 1) * w * channels];
        for slot in 0..stored {
            // ImageMagick does not reset the channel at a line skip, so every plane names its channel
            let channel = if has_alpha && slot == planes {
                ALPHA_CHANNEL
            } else {
                slot
            };
            push_op(&mut out, OP_SET_COLOR, channel);
            encode_plane(&mut out, row.chunks_exact(channels).map(|p| p[slot]));
        }
        if y > 0 {
            push_op(&mut out, OP_SKIP_LINES, 1);
        }
    }
    push_op(&mut out, OP_EOF, 0);
    Ok(out)
}
