//! B44 and B44A: HALF channels in 4x4 blocks of 14 bytes (or 3 bytes when flat), other channels stored raw.

use super::Channel;
use crate::{Error, Result, prelude::*};

fn corrupt(m: &str) -> Error {
    Error::corrupt("exr", m)
}

fn from_ordered(v: u16) -> u16 {
    if v & 0x8000 != 0 { v & 0x7FFF } else { !v }
}

fn unpack14(b: &[u8]) -> [u16; 16] {
    let b: Vec<u32> = b.iter().map(|&x| u32::from(x)).collect();
    let mut s = [0u16; 16];
    s[0] = ((b[0] << 8) | b[1]) as u16;
    let shift = b[2] >> 2;
    let bias = 0x20u32 << shift;
    let step = |prev: u16, delta: u32| (u32::from(prev) + (delta << shift)).wrapping_sub(bias) as u16;
    s[4] = step(s[0], ((b[2] << 4) | (b[3] >> 4)) & 0x3F);
    s[8] = step(s[4], ((b[3] << 2) | (b[4] >> 6)) & 0x3F);
    s[12] = step(s[8], b[4] & 0x3F);
    s[1] = step(s[0], b[5] >> 2);
    s[5] = step(s[4], ((b[5] << 4) | (b[6] >> 4)) & 0x3F);
    s[9] = step(s[8], ((b[6] << 2) | (b[7] >> 6)) & 0x3F);
    s[13] = step(s[12], b[7] & 0x3F);
    s[2] = step(s[1], b[8] >> 2);
    s[6] = step(s[5], ((b[8] << 4) | (b[9] >> 4)) & 0x3F);
    s[10] = step(s[9], ((b[9] << 2) | (b[10] >> 6)) & 0x3F);
    s[14] = step(s[13], b[10] & 0x3F);
    s[3] = step(s[2], b[11] >> 2);
    s[7] = step(s[6], ((b[11] << 4) | (b[12] >> 4)) & 0x3F);
    s[11] = step(s[10], ((b[12] << 2) | (b[13] >> 6)) & 0x3F);
    s[15] = step(s[14], b[13] & 0x3F);
    s.map(from_ordered)
}

fn exp_half(v: u16) -> u16 {
    let x = super::half_to_f32(v);
    if x.is_finite() {
        super::f32_to_half((x / 8.0).exp())
    } else {
        0
    }
}

pub(super) fn decode(packed: &[u8], channels: &[Channel], w: usize, h: usize) -> Result<Vec<u8>> {
    let line_bytes: usize = channels.iter().map(|c| w * c.size()).sum();
    let mut out = vec![0u8; line_bytes * h];
    let (mut at, mut channel_offset) = (0, 0);
    for channel in channels {
        if channel.is_half() {
            for by in (0..h).step_by(4) {
                for bx in (0..w).step_by(4) {
                    let head = packed
                        .get(at..at + 3)
                        .ok_or_else(|| corrupt("truncated B44 block").with_kind(crate::ErrorKind::Truncated))?;
                    let mut s = if head[2] >= 13 << 2 {
                        at += 3;
                        [from_ordered(u16::from_be_bytes([head[0], head[1]])); 16]
                    } else {
                        let b = packed
                            .get(at..at + 14)
                            .ok_or_else(|| corrupt("truncated B44 block").with_kind(crate::ErrorKind::Truncated))?;
                        at += 14;
                        unpack14(b)
                    };
                    if channel.linear {
                        s = s.map(exp_half);
                    }
                    for dy in 0..4.min(h - by) {
                        for dx in 0..4.min(w - bx) {
                            let o = (by + dy) * line_bytes + channel_offset + (bx + dx) * 2;
                            out[o..o + 2].copy_from_slice(&s[dy * 4 + dx].to_le_bytes());
                        }
                    }
                }
            }
        } else {
            let row = w * channel.size();
            for y in 0..h {
                let src = packed
                    .get(at..at + row)
                    .ok_or_else(|| corrupt("truncated B44 block").with_kind(crate::ErrorKind::Truncated))?;
                out[y * line_bytes + channel_offset..][..row].copy_from_slice(src);
                at += row;
            }
        }
        channel_offset += w * channel.size();
    }
    Ok(out)
}

fn to_ordered(s: u16) -> u16 {
    if s & 0x7C00 == 0x7C00 {
        0x8000
    } else if s & 0x8000 != 0 {
        !s
    } else {
        s | 0x8000
    }
}

fn shift_and_round(x: i32, shift: u32) -> i32 {
    let x = x << 1;
    let a = (1 << shift) - 1;
    let shift = shift + 1;
    let b = (x >> shift) & 1;
    (x + a + b) >> shift
}

fn pack(samples: &[u16; 16], flat_blocks: bool) -> Vec<u8> {
    let t = samples.map(to_ordered);
    let t_max = i32::from(*t.iter().max().unwrap_or(&0));
    let mut shift = 0;
    let r = loop {
        let d = t.map(|v| shift_and_round(t_max - i32::from(v), shift));
        let r = [
            d[0] - d[4],
            d[4] - d[8],
            d[8] - d[12],
            d[0] - d[1],
            d[4] - d[5],
            d[8] - d[9],
            d[12] - d[13],
            d[1] - d[2],
            d[5] - d[6],
            d[9] - d[10],
            d[13] - d[14],
            d[2] - d[3],
            d[6] - d[7],
            d[10] - d[11],
            d[14] - d[15],
        ]
        .map(|v| v + 0x20);
        if r.iter().all(|&v| (0..=0x3F).contains(&v)) {
            break r;
        }
        shift += 1;
    };
    let mut b = vec![(t[0] >> 8) as u8, t[0] as u8];
    if flat_blocks && r.iter().all(|&v| v == 0x20) {
        b.push(0xFC);
        return b;
    }
    let r = r.map(|v| v as u8);
    b.push((shift as u8) << 2 | r[0] >> 4);
    b.push(r[0] << 4 | r[1] >> 2);
    b.push(r[1] << 6 | r[2]);
    b.push(r[3] << 2 | r[4] >> 4);
    b.push(r[4] << 4 | r[5] >> 2);
    b.push(r[5] << 6 | r[6]);
    b.push(r[7] << 2 | r[8] >> 4);
    b.push(r[8] << 4 | r[9] >> 2);
    b.push(r[9] << 6 | r[10]);
    b.push(r[11] << 2 | r[12] >> 4);
    b.push(r[12] << 4 | r[13] >> 2);
    b.push(r[13] << 6 | r[14]);
    b
}

/// Inverse of `decode` for channels of one sample type (`half` or 32-bit); `raw` is in scanline order. `flat_blocks` is B44A.
pub(super) fn encode(raw: &[u8], half: bool, flat_blocks: bool, channels: usize, w: usize, h: usize) -> Vec<u8> {
    let size = if half { 2 } else { 4 };
    let line_bytes = channels * w * size;
    let mut out = Vec::with_capacity(raw.len());
    for channel in 0..channels {
        let offset = channel * w * size;
        if !half {
            for y in 0..h {
                out.extend_from_slice(&raw[y * line_bytes + offset..][..w * size]);
            }
            continue;
        }
        let sample = |x: usize, y: usize| {
            let at = y * line_bytes + offset + x * 2;
            u16::from_le_bytes([raw[at], raw[at + 1]])
        };
        for by in (0..h).step_by(4) {
            for bx in (0..w).step_by(4) {
                let mut block = [0u16; 16];
                for dy in 0..4 {
                    for dx in 0..4 {
                        block[dy * 4 + dx] = sample((bx + dx).min(w - 1), (by + dy).min(h - 1));
                    }
                }
                out.extend_from_slice(&pack(&block, flat_blocks));
            }
        }
    }
    out
}
