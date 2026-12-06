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
        match special_mode(word) {
            Some(Special::T) => return t_mode(word, opaque),
            Some(Special::H) => return h_mode(word, opaque),
            Some(Special::Planar) => return planar(word),
            None => {}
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Special {
    T,
    H,
    Planar,
}

/// The ETC2 mode a differential block selects by an out of range base plus delta (red: T, green: H, blue: planar).
fn special_mode(word: u64) -> Option<Special> {
    let base = |shift: u32| bits(word, 63 - shift, 5);
    let delta = |shift: u32| {
        let d = bits(word, 63 - shift - 5, 3);
        if d >= 4 { d - 8 } else { d }
    };
    let out_of_range = |shift: u32| !(0..32).contains(&(base(shift) + delta(shift)));
    if out_of_range(0) {
        Some(Special::T)
    } else if out_of_range(8) {
        Some(Special::H)
    } else if out_of_range(16) {
        Some(Special::Planar)
    } else {
        None
    }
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

/// ETC1 individual blocks (flip 0, a 4-bit base colour per half block) of 8-bit RGB samples, row-major block order; with
/// `etc2` each block may instead use the ETC2 T, H or planar mode when that has a smaller error.
pub(super) fn encode_etc1_blocks(samples: &[u8], w: usize, h: usize, etc2: bool) -> Vec<u8> {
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
            out.extend_from_slice(&if etc2 {
                encode_etc2_block(&pixels)
            } else {
                encode_etc1_block(&pixels)
            });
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
            out.extend_from_slice(&encode_etc2_block(&colour));
        }
    }
    out
}

fn put(word: &mut u64, high: u32, count: u32, value: i32) {
    let mask = (1u64 << count) - 1;
    *word = (*word & !(mask << (high + 1 - count))) | ((value as u64 & mask) << (high + 1 - count));
}

/// Sets the bits that carry no data in `mode` so that the block selects it (bit 33 is the opaque bit of punch-through
/// blocks, always 1 otherwise); `None` when no setting does.
fn select_mode(word: u64, free: &[u32], mode: Special, opaque: bool) -> Option<u64> {
    (0..1u32 << free.len()).find_map(|combo| {
        let mut candidate = (word & !(1 << 33)) | u64::from(opaque) << 33;
        for (i, &bit) in free.iter().enumerate() {
            candidate = (candidate & !(1 << bit)) | u64::from(combo >> i & 1) << bit;
        }
        (special_mode(candidate) == Some(mode)).then_some(candidate)
    })
}

/// Squared error of a decoded block; a pixel decoded with the wrong transparency costs more than any colour error.
fn block_error(block: [u8; 8], pixels: &[[u8; 3]; 16], transparent: &[bool; 16], kind: Colour) -> i64 {
    colour_block(block, kind)
        .iter()
        .zip(pixels)
        .zip(transparent)
        .map(|((d, p), &t)| {
            if t != (d[3] == 0) {
                1 << 40
            } else if t {
                0
            } else {
                (0..3).map(|c| (i64::from(d[c]) - i64::from(p[c])).pow(2)).sum::<i64>()
            }
        })
        .sum()
}

/// The nearest palette entry; with `skip_two` (blocks with transparent pixels) index 2 is the transparent code.
fn nearest(palette: &[[i32; 3]; 4], pixel: [u8; 3], skip_two: bool) -> (i64, u64) {
    let mut best = (i64::MAX, 0);
    for (i, colour) in palette.iter().enumerate() {
        if skip_two && i == 2 {
            continue;
        }
        let cost: i64 = (0..3)
            .map(|c| (i64::from(clamp(colour[c])) - i64::from(pixel[c])).pow(2))
            .sum();
        if cost < best.0 {
            best = (cost, i as u64);
        }
    }
    best
}

fn assign(palette: &[[i32; 3]; 4], pixels: &[[u8; 3]; 16], transparent: &[bool; 16]) -> (i64, u64) {
    let skip_two = transparent.contains(&true);
    let mut error = 0;
    let mut indices = 0u64;
    for (y, row) in pixels.chunks(4).enumerate() {
        for (x, pixel) in row.iter().enumerate() {
            let (cost, i) = if transparent[y * 4 + x] {
                (0, 2)
            } else {
                nearest(palette, *pixel, skip_two)
            };
            error += cost;
            let k = x * 4 + y;
            indices |= ((i >> 1) << (16 + k)) | ((i & 1) << k);
        }
    }
    (error, indices)
}

fn quant4(v: f64) -> i32 {
    ((v * 15.0 / 255.0).round() as i32).clamp(0, 15)
}

/// Two cluster centres of the pixels (2-means from the farthest pair).
fn two_means(pixels: &[[u8; 3]; 16]) -> [[f64; 3]; 2] {
    let dist = |a: &[f64; 3], b: &[f64; 3]| (0..3).map(|c| (a[c] - b[c]).powi(2)).sum::<f64>();
    let float = |p: &[u8; 3]| p.map(f64::from);
    let mut centres = [float(&pixels[0]), float(&pixels[0])];
    let mut far = 0.0;
    for a in pixels {
        for b in pixels {
            let d = dist(&float(a), &float(b));
            if d > far {
                far = d;
                centres = [float(a), float(b)];
            }
        }
    }
    for _ in 0..4 {
        let mut sums = [[0.0; 3]; 2];
        let mut counts = [0.0; 2];
        for p in pixels {
            let p = float(p);
            let k = usize::from(dist(&p, &centres[1]) < dist(&p, &centres[0]));
            counts[k] += 1.0;
            for c in 0..3 {
                sums[k][c] += p[c];
            }
        }
        for k in 0..2 {
            if counts[k] > 0.0 {
                centres[k] = sums[k].map(|v| v / counts[k]);
            }
        }
    }
    centres
}

fn encode_t_block(
    pixels: &[[u8; 3]; 16],
    transparent: &[bool; 16],
    c1: [i32; 3],
    c2: [i32; 3],
) -> Option<(i64, [u8; 8])> {
    let (e1, e2) = (c1.map(expand4), c2.map(expand4));
    let mut best: Option<(i64, [u8; 8])> = None;
    for (j, &d) in DISTANCES.iter().enumerate() {
        let (error, indices) = assign(&[e1, e2.map(|v| v + d), e2, e2.map(|v| v - d)], pixels, transparent);
        if best.is_some_and(|b| b.0 <= error) {
            continue;
        }
        let mut word = indices;
        put(&mut word, 60, 2, c1[0] >> 2);
        put(&mut word, 57, 2, c1[0] & 3);
        put(&mut word, 55, 4, c1[1]);
        put(&mut word, 51, 4, c1[2]);
        put(&mut word, 47, 4, c2[0]);
        put(&mut word, 43, 4, c2[1]);
        put(&mut word, 39, 4, c2[2]);
        put(&mut word, 35, 2, j as i32 >> 1);
        put(&mut word, 32, 1, j as i32 & 1);
        if let Some(word) = select_mode(word, &[63, 62, 61, 58], Special::T, !transparent.contains(&true)) {
            best = Some((error, word.to_be_bytes()));
        }
    }
    best
}

fn encode_h_block(
    pixels: &[[u8; 3]; 16],
    transparent: &[bool; 16],
    c1: [i32; 3],
    c2: [i32; 3],
) -> Option<(i64, [u8; 8])> {
    let key = |c: &[i32; 3]| (c[0] << 8) | (c[1] << 4) | c[2];
    let order = i32::from(key(&c1) >= key(&c2));
    let (e1, e2) = (c1.map(expand4), c2.map(expand4));
    let mut best: Option<(i64, [u8; 8])> = None;
    for (j, &d) in DISTANCES.iter().enumerate() {
        if j as i32 & 1 != order {
            continue;
        }
        let (error, indices) = assign(
            &[
                e1.map(|v| v + d),
                e1.map(|v| v - d),
                e2.map(|v| v + d),
                e2.map(|v| v - d),
            ],
            pixels,
            transparent,
        );
        if best.is_some_and(|b| b.0 <= error) {
            continue;
        }
        let mut word = indices;
        put(&mut word, 62, 4, c1[0]);
        put(&mut word, 58, 3, c1[1] >> 1);
        put(&mut word, 52, 1, c1[1] & 1);
        put(&mut word, 51, 1, c1[2] >> 3);
        put(&mut word, 49, 3, c1[2] & 7);
        put(&mut word, 46, 4, c2[0]);
        put(&mut word, 42, 4, c2[1]);
        put(&mut word, 38, 4, c2[2]);
        put(&mut word, 34, 1, j as i32 >> 2);
        put(&mut word, 32, 1, (j as i32 >> 1) & 1);
        if let Some(word) = select_mode(word, &[63, 55, 54, 53, 50], Special::H, !transparent.contains(&true)) {
            best = Some((error, word.to_be_bytes()));
        }
    }
    best
}

fn encode_planar_block(pixels: &[[u8; 3]; 16]) -> Option<(i64, [u8; 8])> {
    let (mut o, mut h, mut v) = ([0; 3], [0; 3], [0; 3]);
    for c in 0..3 {
        let (mut sum, mut sx, mut sy) = (0.0, 0.0, 0.0);
        for (i, p) in pixels.iter().enumerate() {
            let value = f64::from(p[c]);
            sum += value;
            sx += (i % 4) as f64 * value - 1.5 * value;
            sy += (i / 4) as f64 * value - 1.5 * value;
        }
        let (bx, by) = (sx / 20.0, sy / 20.0);
        let origin = sum / 16.0 - 1.5 * bx - 1.5 * by;
        let quant = |value: f64, max: f64| (value.clamp(0.0, 255.0) * max / 255.0).round() as i32;
        let max = if c == 1 { 127.0 } else { 63.0 };
        o[c] = quant(origin, max);
        h[c] = quant(origin + 4.0 * bx, max);
        v[c] = quant(origin + 4.0 * by, max);
    }
    let mut word = 0u64;
    put(&mut word, 62, 6, o[0]);
    put(&mut word, 56, 1, o[1] >> 6);
    put(&mut word, 54, 6, o[1] & 63);
    put(&mut word, 48, 1, o[2] >> 5);
    put(&mut word, 44, 2, (o[2] >> 3) & 3);
    put(&mut word, 41, 3, o[2] & 7);
    put(&mut word, 38, 5, h[0] >> 1);
    put(&mut word, 32, 1, h[0] & 1);
    put(&mut word, 31, 7, h[1]);
    put(&mut word, 24, 6, h[2]);
    put(&mut word, 18, 6, v[0]);
    put(&mut word, 12, 7, v[1]);
    put(&mut word, 5, 6, v[2]);
    let word = select_mode(word, &[63, 55, 47, 46, 45, 42], Special::Planar, true)?;
    let block = word.to_be_bytes();
    Some((block_error(block, pixels, &[false; 16], Colour::Etc2), block))
}

/// The best of the ETC1 individual block and the ETC2 T, H and planar modes by squared error.
fn encode_etc2_block(pixels: &[[u8; 3]; 16]) -> [u8; 8] {
    let none = [false; 16];
    let plain = encode_etc1_block(pixels);
    let mut best = (block_error(plain, pixels, &none, Colour::Etc2), plain);
    let mut consider = |candidate: Option<(i64, [u8; 8])>| {
        if let Some(c) = candidate.filter(|c| c.0 < best.0) {
            best = c;
        }
    };
    consider(encode_planar_block(pixels));
    let centres = two_means(pixels);
    let [a, b] = centres.map(|c| c.map(quant4));
    consider(encode_h_block(pixels, &none, a, b));
    consider(encode_t_block(pixels, &none, a, b));
    consider(encode_t_block(pixels, &none, b, a));
    best.1
}

/// A differential ETC1 block (5-bit base colours, deltas of -4 to 3) with the given flip, valid for punch-through alpha:
/// the opaque bit is set when no pixel is transparent, otherwise transparent pixels get index 2 and the others 0, 1, 3.
fn encode_differential_block(pixels: &[[u8; 3]; 16], transparent: &[bool; 16], flip: bool) -> (i64, [u8; 8]) {
    let has_transparent = transparent.contains(&true);
    let cell = |sub: usize, i: usize| {
        let (a, b) = (sub * 2 + i / 4, i % 4);
        if flip { (b, a) } else { (a, b) }
    };
    let mut bases = [[0i32; 3]; 2];
    for (sub, base) in bases.iter_mut().enumerate() {
        let opaque: Vec<[u8; 3]> = (0..8)
            .map(|i| cell(sub, i))
            .filter(|&(x, y)| !transparent[y * 4 + x])
            .map(|(x, y)| pixels[y * 4 + x])
            .collect();
        if opaque.is_empty() {
            continue;
        }
        for c in 0..3 {
            let mean = opaque.iter().map(|p| f64::from(p[c])).sum::<f64>() / opaque.len() as f64;
            base[c] = (mean * 31.0 / 255.0).round() as i32;
        }
    }
    let mut deltas = [0i32; 3];
    for c in 0..3 {
        deltas[c] = (bases[1][c] - bases[0][c]).clamp(-4, 3);
        bases[1][c] = bases[0][c] + deltas[c];
    }
    let expanded = bases.map(|b| b.map(expand5));
    let mut best = (i64::MAX, 0usize, 0usize, 0u32);
    let mut table_picks = [(i64::MAX, 0usize, 0u32); 2];
    for (sub, pick) in table_picks.iter_mut().enumerate() {
        for (table, modifiers) in ETC1_MODIFIERS.iter().enumerate() {
            let mut error = 0i64;
            let mut indices = 0u32;
            for i in 0..8 {
                let (x, y) = cell(sub, i);
                let k = x * 4 + y;
                let (cost, index) = if transparent[y * 4 + x] {
                    (0, 2)
                } else {
                    (0..4usize)
                        .filter(|&index| !(has_transparent && index == 2))
                        .map(|index| {
                            let modifier = if has_transparent && index == 0 {
                                0
                            } else {
                                modifiers[index]
                            };
                            let cost: i64 = (0..3)
                                .map(|c| {
                                    (i64::from(clamp(expanded[sub][c] + modifier)) - i64::from(pixels[y * 4 + x][c]))
                                        .pow(2)
                                })
                                .sum();
                            (cost, index)
                        })
                        .min_by_key(|&(cost, _)| cost)
                        .unwrap_or((0, 0))
                };
                error += cost;
                indices |= (((index as u32) >> 1) << (16 + k)) | ((index as u32 & 1) << k);
            }
            if error < pick.0 {
                *pick = (error, table, indices);
            }
        }
    }
    best.0 = table_picks[0].0 + table_picks[1].0;
    best.1 = table_picks[0].1;
    best.2 = table_picks[1].1;
    best.3 = table_picks[0].2 | table_picks[1].2;
    let mut out = [0u8; 8];
    for c in 0..3 {
        out[c] = ((bases[0][c] as u8) << 3) | (deltas[c] as u8 & 7);
    }
    out[3] = ((best.1 as u8) << 5) | ((best.2 as u8) << 2) | (u8::from(!has_transparent) << 1) | u8::from(flip);
    out[4..].copy_from_slice(&best.3.to_be_bytes());
    (block_error(out, pixels, transparent, Colour::Etc2PunchThrough), out)
}

/// The best punch-through block (differential, T, H, and planar when nothing is transparent) by squared error.
fn encode_etc2_a1_block(pixels: &[[u8; 3]; 16], transparent: &[bool; 16]) -> [u8; 8] {
    let mut best = encode_differential_block(pixels, transparent, false);
    let mut consider = |candidate: Option<(i64, [u8; 8])>| {
        if let Some(c) = candidate.filter(|c| c.0 < best.0) {
            best = c;
        }
    };
    consider(Some(encode_differential_block(pixels, transparent, true)));
    if !transparent.contains(&true) {
        consider(encode_planar_block(pixels));
    }
    if let Some(first) = transparent.iter().position(|&t| !t) {
        let filled: [[u8; 3]; 16] = std::array::from_fn(|i| if transparent[i] { pixels[first] } else { pixels[i] });
        let [a, b] = two_means(&filled).map(|c| c.map(quant4));
        let kind = |candidate: Option<(i64, [u8; 8])>| {
            candidate.map(|(_, block)| (block_error(block, pixels, transparent, Colour::Etc2PunchThrough), block))
        };
        consider(kind(encode_h_block(&filled, transparent, a, b)));
        consider(kind(encode_t_block(&filled, transparent, a, b)));
        consider(kind(encode_t_block(&filled, transparent, b, a)));
    }
    best.1
}

/// ETC2 punch-through blocks (8 bytes) of 8-bit RGBA samples, row-major block order; alpha below 128 is transparent.
pub(super) fn encode_etc2_a1_blocks(samples: &[u8], w: usize, h: usize) -> Vec<u8> {
    let (blocks_x, blocks_y) = (w.div_ceil(4), h.div_ceil(4));
    let mut out = Vec::with_capacity(blocks_x * blocks_y * 8);
    for by in 0..blocks_y {
        for bx in 0..blocks_x {
            let mut colour = [[0u8; 3]; 16];
            let mut transparent = [false; 16];
            for y in 0..4 {
                for x in 0..4 {
                    let at = ((by * 4 + y).min(h - 1) * w + (bx * 4 + x).min(w - 1)) * 4;
                    colour[y * 4 + x].copy_from_slice(&samples[at..at + 3]);
                    transparent[y * 4 + x] = samples[at + 3] < 128;
                }
            }
            out.extend_from_slice(&encode_etc2_a1_block(&colour, &transparent));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode_of(block: [u8; 8]) -> Option<Special> {
        let word = u64::from_be_bytes(block);
        (word >> 33 & 1 == 1).then(|| special_mode(word)).flatten()
    }

    #[test]
    fn planar_blocks_follow_a_colour_ramp() {
        let pixels: [[u8; 3]; 16] = std::array::from_fn(|i| {
            [
                (20 + (i % 4) * 30) as u8,
                (200 - (i / 4) * 40) as u8,
                (60 + i * 6) as u8,
            ]
        });
        let (error, block) = encode_planar_block(&pixels).unwrap();
        assert_eq!(mode_of(block), Some(Special::Planar));
        assert!(error < 16 * 3 * 16, "error {error}");
        assert!(block_error(encode_etc1_block(&pixels), &pixels, &[false; 16], Colour::Etc2) > error);
        assert_eq!(encode_etc2_block(&pixels), block);
    }

    #[test]
    fn t_and_h_blocks_follow_two_colour_pixels() {
        let (a, b) = ([240u8, 20, 30], [20u8, 30, 220]);
        let pixels: [[u8; 3]; 16] = std::array::from_fn(|i| if (i * 7 + i / 3) % 5 < 2 { a } else { b });
        let [ca, cb] = [a, b].map(|c| c.map(|v| quant4(f64::from(v))));
        let (t_error, t) = encode_t_block(&pixels, &[false; 16], ca, cb).unwrap();
        let (h_error, h) = encode_h_block(&pixels, &[false; 16], ca, cb).unwrap();
        assert_eq!(mode_of(t), Some(Special::T));
        assert_eq!(mode_of(h), Some(Special::H));
        assert!(h_error < 16 * 3 * 64, "H error {h_error}");
        assert!(t_error < block_error(encode_etc1_block(&pixels), &pixels, &[false; 16], Colour::Etc2) * 4);
        let best = encode_etc2_block(&pixels);
        assert!(block_error(best, &pixels, &[false; 16], Colour::Etc2) <= h_error.min(t_error));
        assert!(
            block_error(best, &pixels, &[false; 16], Colour::Etc2)
                < block_error(encode_etc1_block(&pixels), &pixels, &[false; 16], Colour::Etc2)
        );
    }

    #[test]
    fn punch_through_blocks_keep_the_transparent_pixels() {
        let mut transparent = [false; 16];
        let pixels: [[u8; 3]; 16] = std::array::from_fn(|i| {
            transparent[i] = i % 5 == 0;
            if i % 3 == 0 { [200, 30, 40] } else { [20, 180, 90] }
        });
        let block = encode_etc2_a1_block(&pixels, &transparent);
        assert_eq!(block[3] & 2, 0, "opaque bit clear");
        for (d, &t) in colour_block(block, Colour::Etc2PunchThrough).iter().zip(&transparent) {
            assert_eq!(d[3] == 0, t);
        }
        let opaque = [false; 16];
        let block = encode_etc2_a1_block(&pixels, &opaque);
        assert_ne!(block[3] & 2, 0, "opaque bit set");
        assert!(
            colour_block(block, Colour::Etc2PunchThrough)
                .iter()
                .all(|d| d[3] == 255)
        );
        assert!(block_error(block, &pixels, &opaque, Colour::Etc2PunchThrough) < 16 * 3 * 40 * 40);
    }
}
