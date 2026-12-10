//! ETC1, ETC2 and EAC block decoding (Khronos Data Format Specification, sections on ETC1/ETC2/EAC; OpenGL ES 3.0
//! annex C). Blocks are 4x4 pixels; pixel indices run down the columns (`x * 4 + y`).

pub(super) const ETC1_MODIFIERS: [[i32; 4]; 8] = [
    [2, 8, -2, -8],
    [5, 17, -5, -17],
    [9, 29, -9, -29],
    [13, 42, -13, -42],
    [18, 60, -18, -60],
    [24, 80, -24, -80],
    [33, 106, -33, -106],
    [47, 183, -47, -183],
];
const DISTANCES: [i32; 8] = [3, 6, 11, 16, 23, 32, 41, 64];
const EAC_MODIFIERS: [[i32; 8]; 16] = [
    [-3, -6, -9, -15, 2, 5, 8, 14],
    [-3, -7, -10, -13, 2, 6, 9, 12],
    [-2, -5, -8, -13, 1, 4, 7, 12],
    [-2, -4, -6, -13, 1, 3, 5, 12],
    [-3, -6, -8, -12, 2, 5, 7, 11],
    [-3, -7, -9, -11, 2, 6, 8, 10],
    [-4, -7, -8, -11, 3, 6, 7, 10],
    [-3, -5, -8, -11, 2, 4, 7, 10],
    [-2, -6, -8, -10, 1, 5, 7, 9],
    [-2, -5, -8, -10, 1, 4, 7, 9],
    [-2, -4, -8, -10, 1, 3, 7, 9],
    [-2, -5, -7, -10, 1, 4, 6, 9],
    [-3, -4, -7, -10, 2, 3, 6, 9],
    [-1, -2, -3, -10, 0, 1, 2, 9],
    [-4, -6, -8, -9, 3, 5, 7, 8],
    [-3, -5, -7, -9, 2, 4, 6, 8],
];

/// How the colour part of a block is read: ETC1 (out of range differential bases are clamped), ETC2 (they select the
/// T, H and planar modes) or ETC2 with punch-through alpha (the differential bit is the opaque bit).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Colour {
    Etc1,
    Etc2,
    Etc2PunchThrough,
}

fn clamp(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

fn bits(word: u64, high: u32, count: u32) -> i32 {
    ((word >> (high + 1 - count)) & ((1 << count) - 1)) as i32
}

fn expand4(v: i32) -> i32 {
    v * 17
}

fn expand5(v: i32) -> i32 {
    (v << 3) | (v >> 2)
}

fn expand6(v: i32) -> i32 {
    (v << 2) | (v >> 4)
}

fn expand7(v: i32) -> i32 {
    (v << 1) | (v >> 6)
}

/// The 2-bit pixel index of pixel `k` (`x * 4 + y`): most significant bit in the upper half of the low word.
fn index(word: u64, k: usize) -> usize {
    ((((word >> (16 + k)) & 1) << 1) | ((word >> k) & 1)) as usize
}

/// Decodes the colour part of a block into RGBA (alpha 255 unless a punch-through pixel is transparent).
pub(super) fn colour_block(block: [u8; 8], kind: Colour) -> [[u8; 4]; 16] {
    let word = u64::from_be_bytes(block);
    let diff_bit = block[3] & 2 != 0;
    let opaque = kind != Colour::Etc2PunchThrough || diff_bit;
    let differential = diff_bit || kind == Colour::Etc2PunchThrough;
    if differential && kind != Colour::Etc1 {
        let base = |shift: u32| bits(word, 63 - shift, 5);
        let delta = |shift: u32| {
            let d = bits(word, 63 - shift - 5, 3);
            if d >= 4 { d - 8 } else { d }
        };
        let (r, g, b) = (base(0) + delta(0), base(8) + delta(8), base(16) + delta(16));
        if !(0..32).contains(&r) {
            return t_mode(word, opaque);
        }
        if !(0..32).contains(&g) {
            return h_mode(word, opaque);
        }
        if !(0..32).contains(&b) {
            return planar(word);
        }
    }
    let flip = block[3] & 1 != 0;
    let tables = [usize::from(block[3] >> 5), usize::from((block[3] >> 2) & 7)];
    let mut bases = [[0i32; 3]; 2];
    for (channel, &byte) in block[..3].iter().enumerate() {
        let byte = i32::from(byte);
        if differential {
            let first = byte >> 3;
            let delta = byte & 7;
            let second = (first + if delta >= 4 { delta - 8 } else { delta }).clamp(0, 31);
            bases[0][channel] = expand5(first);
            bases[1][channel] = expand5(second);
        } else {
            bases[0][channel] = expand4(byte >> 4);
            bases[1][channel] = expand4(byte & 15);
        }
    }
    let mut out = [[0u8; 4]; 16];
    for x in 0..4 {
        for y in 0..4 {
            let k = x * 4 + y;
            let i = index(word, k);
            let sub = usize::from(if flip { y >= 2 } else { x >= 2 });
            let pixel = &mut out[y * 4 + x];
            if !opaque && i == 2 {
                *pixel = [0; 4];
                continue;
            }
            let modifier = if !opaque && i == 0 {
                0
            } else {
                ETC1_MODIFIERS[tables[sub]][i]
            };
            for c in 0..3 {
                pixel[c] = clamp(bases[sub][c] + modifier);
            }
            pixel[3] = 255;
        }
    }
    out
}

fn paint(word: u64, colours: [[i32; 3]; 4], opaque: bool) -> [[u8; 4]; 16] {
    let mut out = [[0u8; 4]; 16];
    for x in 0..4 {
        for y in 0..4 {
            let i = index(word, x * 4 + y);
            out[y * 4 + x] = if !opaque && i == 2 {
                [0; 4]
            } else {
                let c = colours[i];
                [clamp(c[0]), clamp(c[1]), clamp(c[2]), 255]
            };
        }
    }
    out
}

fn t_mode(word: u64, opaque: bool) -> [[u8; 4]; 16] {
    let r1 = (bits(word, 60, 2) << 2) | bits(word, 57, 2);
    let c1 = [r1, bits(word, 55, 4), bits(word, 51, 4)].map(expand4);
    let c2 = [bits(word, 47, 4), bits(word, 43, 4), bits(word, 39, 4)].map(expand4);
    let d = DISTANCES[((bits(word, 35, 2) << 1) | bits(word, 32, 1)) as usize];
    let plus = c2.map(|v| v + d);
    let minus = c2.map(|v| v - d);
    paint(word, [c1, plus, c2, minus], opaque)
}

fn h_mode(word: u64, opaque: bool) -> [[u8; 4]; 16] {
    let r1 = bits(word, 62, 4);
    let g1 = (bits(word, 58, 3) << 1) | bits(word, 52, 1);
    let b1 = (bits(word, 51, 1) << 3) | bits(word, 49, 3);
    let (r2, g2, b2) = (bits(word, 46, 4), bits(word, 42, 4), bits(word, 38, 4));
    let order = i32::from((r1 << 8) | (g1 << 4) | b1 >= (r2 << 8) | (g2 << 4) | b2);
    let d = DISTANCES[((bits(word, 34, 1) << 2) | (bits(word, 32, 1) << 1) | order) as usize];
    let c1 = [r1, g1, b1].map(expand4);
    let c2 = [r2, g2, b2].map(expand4);
    paint(
        word,
        [
            c1.map(|v| v + d),
            c1.map(|v| v - d),
            c2.map(|v| v + d),
            c2.map(|v| v - d),
        ],
        opaque,
    )
}

fn planar(word: u64) -> [[u8; 4]; 16] {
    let ro = expand6(bits(word, 62, 6));
    let go = expand7((bits(word, 56, 1) << 6) | bits(word, 54, 6));
    let bo = expand6((bits(word, 48, 1) << 5) | (bits(word, 44, 2) << 3) | bits(word, 41, 3));
    let rh = expand6((bits(word, 38, 5) << 1) | bits(word, 32, 1));
    let gh = expand7(bits(word, 31, 7));
    let bh = expand6(bits(word, 24, 6));
    let rv = expand6(bits(word, 18, 6));
    let gv = expand7(bits(word, 12, 7));
    let bv = expand6(bits(word, 5, 6));
    let mut out = [[0u8; 4]; 16];
    for y in 0..4_i32 {
        for x in 0..4_i32 {
            let at = |o: i32, h: i32, v: i32| clamp((x * (h - o) + y * (v - o) + 4 * o + 2) >> 2);
            out[(y * 4 + x) as usize] = [at(ro, rh, rv), at(go, gh, gv), at(bo, bh, bv), 255];
        }
    }
    out
}

/// The 3-bit index of pixel `k` (`x * 4 + y`) of an EAC block.
fn eac_index(word: u64, k: usize) -> usize {
    ((word >> (45 - 3 * k)) & 7) as usize
}

/// An EAC alpha block (ETC2 RGBA) as 8-bit values in row-major order.
pub(super) fn eac_alpha(block: [u8; 8]) -> [u8; 16] {
    let word = u64::from_be_bytes(block);
    let base = i32::from(block[0]);
    let multiplier = i32::from(block[1] >> 4);
    let table = &EAC_MODIFIERS[usize::from(block[1] & 15)];
    let mut out = [0u8; 16];
    for x in 0..4 {
        for y in 0..4 {
            out[y * 4 + x] = clamp(base + table[eac_index(word, x * 4 + y)] * multiplier);
        }
    }
    out
}

/// An unsigned EAC R11 block as 11-bit values in row-major order.
pub(super) fn eac_r11(block: [u8; 8]) -> [u16; 16] {
    let word = u64::from_be_bytes(block);
    let base = i32::from(block[0]) * 8 + 4;
    let multiplier = i32::from(block[1] >> 4);
    let table = &EAC_MODIFIERS[usize::from(block[1] & 15)];
    let mut out = [0u16; 16];
    for x in 0..4 {
        for y in 0..4 {
            let m = table[eac_index(word, x * 4 + y)];
            let step = if multiplier == 0 { m } else { m * multiplier * 8 };
            out[y * 4 + x] = (base + step).clamp(0, 2047) as u16;
        }
    }
    out
}

/// A signed EAC R11 block as values in -1023..=1023 in row-major order (base -128 counts as -127).
#[cfg(feature = "ktx")]
pub(super) fn eac_r11_signed(block: [u8; 8]) -> [i16; 16] {
    let word = u64::from_be_bytes(block);
    let base = i32::from((block[0] as i8).max(-127)) * 8;
    let multiplier = i32::from(block[1] >> 4);
    let table = &EAC_MODIFIERS[usize::from(block[1] & 15)];
    let mut out = [0i16; 16];
    for x in 0..4 {
        for y in 0..4 {
            let m = table[eac_index(word, x * 4 + y)];
            let step = if multiplier == 0 { m } else { m * multiplier * 8 };
            out[y * 4 + x] = (base + step).clamp(-1023, 1023) as i16;
        }
    }
    out
}

fn encode_etc1_block(pixels: &[[u8; 3]; 16]) -> [u8; 8] {
    let mut out = [0u8; 8];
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
        for (table, modifiers) in ETC1_MODIFIERS.iter().enumerate() {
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

/// ETC1 individual blocks (flip 0, a 4-bit base colour per half block) of 8-bit RGB samples, row-major block order.
pub(super) fn encode_etc1_blocks(samples: &[u8], w: usize, h: usize) -> Vec<u8> {
    let (blocks_x, blocks_y) = (w.div_ceil(4), h.div_ceil(4));
    let mut out = Vec::with_capacity(blocks_x * blocks_y * 8);
    for by in 0..blocks_y {
        for bx in 0..blocks_x {
            let mut pixels = [[0u8; 3]; 16];
            for y in 0..4 {
                for x in 0..4 {
                    let at = ((by * 4 + y).min(h - 1) * w + (bx * 4 + x).min(w - 1)) * 3;
                    pixels[y * 4 + x].copy_from_slice(&samples[at..at + 3]);
                }
            }
            out.extend_from_slice(&encode_etc1_block(&pixels));
        }
    }
    out
}

/// One EAC alpha block for 16 values in row-major order: the table, multiplier and base with the smallest squared error.
fn encode_eac_alpha_block(values: &[u8; 16]) -> [u8; 8] {
    let (low, high) = values
        .iter()
        .fold((255i32, 0i32), |(l, h), &v| (l.min(i32::from(v)), h.max(i32::from(v))));
    let mid = i32::midpoint(low, high);
    let mut best = (i64::MAX, 0u8, 0u8, 0u8, [0u8; 16]);
    for (table, modifiers) in EAC_MODIFIERS.iter().enumerate() {
        let span = modifiers[7] - modifiers[0];
        let centre = i32::midpoint(modifiers[7], modifiers[0]);
        let wanted = ((high - low) + span / 2) / span;
        for multiplier in (wanted - 1).max(1)..=(wanted + 1).min(15) {
            for shift in -2..=2 {
                let base = (mid - centre * multiplier + shift).clamp(0, 255);
                let mut error = 0i64;
                let mut picks = [0u8; 16];
                for (pixel, &value) in values.iter().enumerate() {
                    let (cost, index) = modifiers
                        .iter()
                        .enumerate()
                        .map(|(i, m)| {
                            let d = i64::from(clamp(base + m * multiplier)) - i64::from(value);
                            (d * d, i)
                        })
                        .min()
                        .unwrap_or((0, 0));
                    error += cost;
                    picks[pixel] = index as u8;
                }
                if error < best.0 {
                    best = (error, table as u8, multiplier as u8, base as u8, picks);
                }
            }
        }
    }
    let (_, table, multiplier, base, picks) = best;
    let mut word = u64::from(base) << 56 | u64::from(multiplier) << 52 | u64::from(table) << 48;
    for x in 0..4 {
        for y in 0..4 {
            word |= u64::from(picks[y * 4 + x]) << (45 - 3 * (x * 4 + y));
        }
    }
    word.to_be_bytes()
}

/// One EAC R11 block for 16 values in row-major order: 0..=2047 or, when `signed`, -1023..=1023.
fn encode_eac_r11_block(values: &[i16; 16], signed: bool) -> [u8; 8] {
    let (floor, ceiling, offset, base_range) = if signed {
        (-1023, 1023, 0, -127..=127)
    } else {
        (0, 2047, 4, 0..=255)
    };
    let (low, high) = values.iter().fold((ceiling, floor), |(l, h), &v| {
        (l.min(i32::from(v)), h.max(i32::from(v)))
    });
    let mid = i32::midpoint(low, high);
    let mut best = (i64::MAX, 0u8, 0u8, 0u8, [0u8; 16]);
    for (table, modifiers) in EAC_MODIFIERS.iter().enumerate() {
        let span = modifiers[7] - modifiers[0];
        let centre = i32::midpoint(modifiers[7], modifiers[0]);
        for multiplier in 0..16i32 {
            let factor = if multiplier == 0 { 1 } else { multiplier * 8 };
            if (high - low) > span * factor * 2 + 16 || (high - low) * 2 + 16 < span * factor {
                continue;
            }
            let ideal = (mid - centre * factor - offset).div_euclid(8);
            for shift in -2..=2 {
                let base = (ideal + shift).clamp(*base_range.start(), *base_range.end());
                let level = base * 8 + offset;
                let mut error = 0i64;
                let mut picks = [0u8; 16];
                for (pixel, &value) in values.iter().enumerate() {
                    let (cost, index) = modifiers
                        .iter()
                        .enumerate()
                        .map(|(i, m)| {
                            let d = i64::from((level + m * factor).clamp(floor, ceiling)) - i64::from(value);
                            (d * d, i)
                        })
                        .min()
                        .unwrap_or((0, 0));
                    error += cost;
                    picks[pixel] = index as u8;
                }
                if error < best.0 {
                    best = (error, table as u8, multiplier as u8, base as u8, picks);
                }
            }
        }
    }
    let (_, table, multiplier, base, picks) = best;
    let mut word = u64::from(base) << 56 | u64::from(multiplier) << 52 | u64::from(table) << 48;
    for x in 0..4 {
        for y in 0..4 {
            word |= u64::from(picks[y * 4 + x]) << (45 - 3 * (x * 4 + y));
        }
    }
    word.to_be_bytes()
}

/// EAC R11 blocks (8 bytes) or RG11 blocks (16 bytes) of the first `channels` of interleaved 8-bit samples, widened to 11 bits (or spread over -1023..=1023 when `signed`).
pub(super) fn encode_eac_blocks(
    samples: &[u8],
    (w, h): (usize, usize),
    stride: usize,
    channels: usize,
    signed: bool,
) -> Vec<u8> {
    let (blocks_x, blocks_y) = (w.div_ceil(4), h.div_ceil(4));
    let mut out = Vec::with_capacity(blocks_x * blocks_y * 8 * channels);
    for by in 0..blocks_y {
        for bx in 0..blocks_x {
            for channel in 0..channels {
                let mut values = [0i16; 16];
                for y in 0..4 {
                    for x in 0..4 {
                        let at = ((by * 4 + y).min(h - 1) * w + (bx * 4 + x).min(w - 1)) * stride + channel;
                        let v = i32::from(samples[at]);
                        values[y * 4 + x] = if signed {
                            ((v * 2046 + 127) / 255 - 1023) as i16
                        } else {
                            (v << 3 | v >> 5) as i16
                        };
                    }
                }
                out.extend_from_slice(&encode_eac_r11_block(&values, signed));
            }
        }
    }
    out
}

/// ETC2 RGBA blocks (an EAC alpha block, then an ETC1 colour block, 16 bytes) of 8-bit RGBA samples, row-major block order.
pub(super) fn encode_etc2_rgba_blocks(samples: &[u8], w: usize, h: usize) -> Vec<u8> {
    let (blocks_x, blocks_y) = (w.div_ceil(4), h.div_ceil(4));
    let mut out = Vec::with_capacity(blocks_x * blocks_y * 16);
    for by in 0..blocks_y {
        for bx in 0..blocks_x {
            let mut colour = [[0u8; 3]; 16];
            let mut alpha = [0u8; 16];
            for y in 0..4 {
                for x in 0..4 {
                    let at = ((by * 4 + y).min(h - 1) * w + (bx * 4 + x).min(w - 1)) * 4;
                    colour[y * 4 + x].copy_from_slice(&samples[at..at + 3]);
                    alpha[y * 4 + x] = samples[at + 3];
                }
            }
            out.extend_from_slice(&encode_eac_alpha_block(&alpha));
            out.extend_from_slice(&encode_etc1_block(&colour));
        }
    }
    out
}
