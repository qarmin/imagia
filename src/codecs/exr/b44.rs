//! B44 and B44A: HALF channels in 4x4 blocks of 14 bytes (or 3 bytes when flat), other channels stored raw.

use super::Channel;
use crate::{Error, Result};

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
        if !channel.is_half() {
            let row = w * channel.size();
            for y in 0..h {
                let src = packed.get(at..at + row).ok_or_else(|| corrupt("truncated B44 block"))?;
                out[y * line_bytes + channel_offset..][..row].copy_from_slice(src);
                at += row;
            }
        } else {
            for by in (0..h).step_by(4) {
                for bx in (0..w).step_by(4) {
                    let head = packed.get(at..at + 3).ok_or_else(|| corrupt("truncated B44 block"))?;
                    let mut s = if head[2] >= 13 << 2 {
                        at += 3;
                        [from_ordered(u16::from_be_bytes([head[0], head[1]])); 16]
                    } else {
                        let b = packed.get(at..at + 14).ok_or_else(|| corrupt("truncated B44 block"))?;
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
        }
        channel_offset += w * channel.size();
    }
    Ok(out)
}
