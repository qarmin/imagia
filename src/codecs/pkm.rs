//! PKM container of an ETC1 texture: `PKM 10` or `PKM 20`, texture type 0 (ETC1 RGB), padded and real sizes in
//! big-endian 16-bit fields, then 8-byte 4x4 blocks in row-major order. The decoder handles individual and
//! differential blocks with both flip directions; the encoder writes individual blocks (flip 0) only, lossy.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "pkm";
const HEADER: usize = 16;
const BLOCK: usize = 8;
const MODIFIERS: [[i32; 4]; 8] = [
    [2, 8, -2, -8],
    [5, 17, -5, -17],
    [9, 29, -9, -29],
    [13, 42, -13, -42],
    [18, 60, -18, -60],
    [24, 80, -24, -80],
    [33, 106, -33, -106],
    [47, 183, -47, -183],
];

fn field(bytes: &[u8], at: usize) -> usize {
    usize::from(u16::from_be_bytes([bytes[at], bytes[at + 1]]))
}

fn expand5(value: i32) -> i32 {
    (value << 3) | (value >> 2)
}

fn clamp(value: i32) -> u8 {
    value.clamp(0, 255) as u8
}

fn decode_block(block: &[u8]) -> [[u8; 3]; 16] {
    let diff = block[3] & 2 != 0;
    let flip = block[3] & 1 != 0;
    let tables = [usize::from(block[3] >> 5), usize::from((block[3] >> 2) & 7)];
    let mut bases = [[0i32; 3]; 2];
    for channel in 0..3 {
        let byte = i32::from(block[channel]);
        if diff {
            let first = byte >> 3;
            let delta = byte & 7;
            let second = (first + if delta >= 4 { delta - 8 } else { delta }).clamp(0, 31);
            bases[0][channel] = expand5(first);
            bases[1][channel] = expand5(second);
        } else {
            bases[0][channel] = (byte >> 4) * 17;
            bases[1][channel] = (byte & 15) * 17;
        }
    }
    let indices = u32::from_be_bytes([block[4], block[5], block[6], block[7]]);
    let mut out = [[0u8; 3]; 16];
    for y in 0..4 {
        for x in 0..4 {
            let bit = x * 4 + y;
            let index = ((((indices >> (16 + bit)) & 1) << 1) | ((indices >> bit) & 1)) as usize;
            let sub = usize::from(if flip { y >= 2 } else { x >= 2 });
            let modifier = MODIFIERS[tables[sub]][index];
            for channel in 0..3 {
                out[y * 4 + x][channel] = clamp(bases[sub][channel] + modifier);
            }
        }
    }
    out
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if bytes.len() < HEADER || &bytes[..4] != b"PKM " || !matches!(&bytes[4..6], b"10" | b"20") {
        return Err(Error::corrupt(CODEC, "bad magic or truncated header"));
    }
    if field(bytes, 6) != 0 {
        return Err(Error::unsupported(CODEC, "texture types other than ETC1 RGB"));
    }
    let (w, h) = (field(bytes, 12), field(bytes, 14));
    if w == 0 || h == 0 {
        return Err(Error::corrupt(CODEC, "zero width or height"));
    }
    options.limits.check(w as u32, h as u32, 3, 1)?;
    let (blocks_x, blocks_y) = (w.div_ceil(4), h.div_ceil(4));
    let data = bytes
        .get(HEADER..HEADER + blocks_x * blocks_y * BLOCK)
        .ok_or_else(|| Error::corrupt(CODEC, "truncated block data"))?;
    let mut out = vec![0u8; w * h * 3];
    for (n, block) in data.as_chunks::<BLOCK>().0.iter().enumerate() {
        let (bx, by) = (n % blocks_x * 4, n / blocks_x * 4);
        let pixels = decode_block(block);
        for y in 0..4.min(h - by) {
            for x in 0..4.min(w - bx) {
                let at = ((by + y) * w + bx + x) * 3;
                out[at..at + 3].copy_from_slice(&pixels[y * 4 + x]);
            }
        }
    }
    Image::new(w as u32, h as u32, 8, ColorType::Rgb, Pixels::U8(out))
}

fn encode_block(pixels: &[[u8; 3]; 16]) -> [u8; BLOCK] {
    let mut out = [0u8; BLOCK];
    let mut nibbles = [[0u8; 3]; 2];
    let mut tables = [0usize; 2];
    let mut indices = 0u32;
    for sub in 0..2 {
        let cells: [(usize, usize); 8] = std::array::from_fn(|i| (sub * 2 + i / 4, i % 4));
        let mut sums = [0i32; 3];
        for &(x, y) in &cells {
            for channel in 0..3 {
                sums[channel] += i32::from(pixels[y * 4 + x][channel]);
            }
        }
        let mut base = [0i32; 3];
        for channel in 0..3 {
            let nibble = (sums[channel] * 15 + 4 * 255) / (8 * 255);
            nibbles[sub][channel] = nibble as u8;
            base[channel] = nibble * 17;
        }
        let mut best = (i64::MAX, 0usize, [0usize; 8]);
        for (table, modifiers) in MODIFIERS.iter().enumerate() {
            let mut error = 0i64;
            let mut picks = [0usize; 8];
            for (cell, &(x, y)) in cells.iter().enumerate() {
                let pixel = pixels[y * 4 + x];
                let mut cell_best = (i64::MAX, 0usize);
                for (index, modifier) in modifiers.iter().enumerate() {
                    let cost: i64 = (0..3)
                        .map(|c| {
                            let d = i64::from(clamp(base[c] + modifier)) - i64::from(pixel[c]);
                            d * d
                        })
                        .sum();
                    if cost < cell_best.0 {
                        cell_best = (cost, index);
                    }
                }
                error += cell_best.0;
                picks[cell] = cell_best.1;
            }
            if error < best.0 {
                best = (error, table, picks);
            }
        }
        tables[sub] = best.1;
        for (cell, &(x, y)) in cells.iter().enumerate() {
            let bit = x * 4 + y;
            let index = best.2[cell] as u32;
            indices |= ((index >> 1) << (16 + bit)) | ((index & 1) << bit);
        }
    }
    for channel in 0..3 {
        out[channel] = (nibbles[0][channel] << 4) | nibbles[1][channel];
    }
    out[3] = ((tables[0] as u8) << 5) | ((tables[1] as u8) << 2);
    out[4..].copy_from_slice(&indices.to_be_bytes());
    out
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let Pixels::U8(samples) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "only 8-bit RGB"));
    };
    if image.bits() != 8 || image.color() != ColorType::Rgb {
        return Err(Error::unsupported(CODEC, "only 8-bit RGB"));
    }
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w > usize::from(u16::MAX) || h > usize::from(u16::MAX) {
        return Err(Error::unsupported(CODEC, "dimensions above 65535"));
    }
    let (blocks_x, blocks_y) = (w.div_ceil(4), h.div_ceil(4));
    let mut out = Vec::with_capacity(HEADER + blocks_x * blocks_y * BLOCK);
    out.extend_from_slice(b"PKM 10\0\0");
    for value in [blocks_x * 4, blocks_y * 4, w, h] {
        out.extend_from_slice(&(value as u16).to_be_bytes());
    }
    for by in 0..blocks_y {
        for bx in 0..blocks_x {
            let mut pixels = [[0u8; 3]; 16];
            for y in 0..4 {
                for x in 0..4 {
                    let at = ((by * 4 + y).min(h - 1) * w + (bx * 4 + x).min(w - 1)) * 3;
                    pixels[y * 4 + x].copy_from_slice(&samples[at..at + 3]);
                }
            }
            out.extend_from_slice(&encode_block(&pixels));
        }
    }
    Ok(out)
}
