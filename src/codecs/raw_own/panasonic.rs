//! Panasonic RW2: a TIFF-like file (magic `0x55`) whose first directory holds the Panasonic raw tags (`ExifTool`
//! "`PanasonicRaw`" table): sensor size `0x0002`/`0x0003`, borders `0x0004`..`0x0007`, `CFAPattern` `0x0009`,
//! `BitsPerSample` `0x000A`, black levels `0x001C`..`0x001E`, white balance `0x0024`..`0x0026`, crop `0x002F`..`0x0032`,
//! `RawFormat` `0x002D` and the data offset `0x0118`.
//!
//! `RawFormat` 4 with 12 bits stores 14 samples in every 16 bytes, `RawFormat` 5 with 14 bits nine plain samples
//! (least significant bits first), `RawFormat` 6 (12 and 14 bits) 14 or 11 coded samples in every 16 bytes (`decode_v6`), `RawFormat` 8 (12, 14 and 16 bits) two
//! Huffman coded stripes (`panasonic_v8.rs`). The data is cut into 0x4000-byte chunks whose bytes
//! are rotated: a chunk's stream starts at its byte 0x1FF8 and wraps around to its byte 0. Each 16-byte block of that
//! stream is a 128-bit little-endian number read from the most significant bit down: 14 values of 8 bits for alternating
//! even and odd columns, a 2-bit scale code before the 3rd, 6th, 9th and 12th. Each value updates the last sample of the
//! same column parity (both start at 0 in every block). While that sample is 0, the 8 bits are the top of a 12-bit
//! literal whose low 4 bits follow (for the first 12 values a zero byte keeps 0 and has no low bits, the last two always
//! have them, which fills the block to 128 bits); this also codes the first two samples.
//! Otherwise code 0..2 scales by 1, 2 or 4, code 3 by 16; a zero value keeps the sample; else the sample minus 128
//! times the scale plus value times the scale, where a negative difference or code 3 keeps only the low bits below the
//! scale of the old sample. The blocks run through the whole raster in row order. Derived from hex
//! analysis of sample files, checked against `LibRaw` output.

use super::{
    RawMosaic,
    bayer::{BLUE, Bayer, GREEN, Pattern, RED, black_by_colour, identity, saturation},
    corrupt,
    tiff::{Ifd, Tiff, first_uint},
    unsupported,
};
use crate::{Result, codecs::DecodeOptions};

const SENSOR_WIDTH: u16 = 0x0002;
const SENSOR_HEIGHT: u16 = 0x0003;
const BORDERS: [u16; 4] = [0x0004, 0x0005, 0x0006, 0x0007];
const CFA_PATTERN: u16 = 0x0009;
const BITS: u16 = 0x000A;
const WHITE_GREEN: u16 = 0x000F;
const BLACK_RGB: [u16; 3] = [0x001C, 0x001D, 0x001E];
const WB_RGB: [u16; 3] = [0x0024, 0x0025, 0x0026];
const RAW_FORMAT: u16 = 0x002D;
const CROP: [u16; 4] = [0x002F, 0x0030, 0x0031, 0x0032];
const DATA_OFFSET: u16 = 0x0118;

const CHUNK: usize = 0x4000;
const CHUNK_ROTATION: usize = 0x1FF8;
const BLOCK_BYTES: usize = 16;
/// For `RawFormat` 4 `LibRaw`'s black level is the stated one plus 15 on all 14 sample files (also where the stated level
/// is 0), and the darkest samples of dark scenes sit above that; the other formats state the full level.
const BLACK_MARGIN: f64 = 15.0;
const V6_OFFSET: u32 = 15;

fn tag(tiff: &Tiff<'_>, ifd: &Ifd, tag: u16) -> Option<u64> {
    first_uint(tiff, ifd, tag)
}

fn pattern(code: u64) -> Option<Pattern> {
    Some(match code {
        1 => [RED, GREEN, GREEN, BLUE],
        2 => [GREEN, RED, BLUE, GREEN],
        3 => [GREEN, BLUE, RED, GREEN],
        4 => [BLUE, GREEN, GREEN, RED],
        _ => return None,
    })
}

fn decode_delta12(block: &[u8; BLOCK_BYTES], out: &mut [u16]) {
    let bits = u128::from_le_bytes(*block);
    let mut left = 128_u32;
    let mut take = |n: u32| {
        let value = if n <= left {
            (bits >> (left - n)) & ((1 << n) - 1)
        } else {
            (bits & ((1 << left) - 1)) << (n - left)
        };
        left = left.saturating_sub(n);
        value as u32
    };
    let mut last = [0_u32; 2];
    let mut code = 0;
    for (i, slot) in out.iter_mut().enumerate().take(14) {
        if i % 3 == 2 {
            code = take(2);
        }
        let shift = if code == 3 { 4 } else { code };
        let value = take(8);
        let previous = &mut last[i % 2];
        if *previous == 0 {
            if value != 0 || i >= 12 {
                *previous = (value << 4) | take(4);
            }
        } else if value != 0 {
            let low = *previous & ((1 << shift) - 1);
            let base = match previous.checked_sub(128 << shift) {
                Some(b) if code != 3 => b,
                _ => low,
            };
            *previous = base + (value << shift);
        }
        *slot = (*previous).min(65535) as u16;
    }
}

/// `RawFormat` 6: a block is a 128-bit little-endian number read from the least significant bit. It starts with `SKIP`
/// unused bits, then `GROUPS` groups of three `FIELD`-bit values (the lowest bits of a group) followed by a 2-bit scale
/// code, then the first odd and first even sample as literals of `FIELD + 4` bits (12 bits with 8-bit fields: 14
/// samples per block, 14 bits with 10-bit fields: 11 samples). The groups from the highest down and the three values of
/// a group from the highest down give the samples 2 upwards in order, each from the sample two before it: scale 3
/// stores the value times 16 as the sample, scales 0 to 2 (factor 1, 2, 4) add `(value - 2^(FIELD - 1)) * factor` to
/// that sample, which is raised to `2^(FIELD - 1) * factor` first. Every sample is 15 above the value `LibRaw` outputs.
fn decode_v6<const FIELD: u32, const GROUPS: u32, const SKIP: u32>(block: &[u8; BLOCK_BYTES], out: &mut [u16]) {
    let bits = u128::from_le_bytes(*block);
    let stride = 3 * FIELD + 2;
    let literal_bits = FIELD + 4;
    let literal = |at: u32| ((bits >> at) & ((1 << literal_bits) - 1)) as u32;
    let mut level = [0_u32; 14];
    level[1] = literal(SKIP + GROUPS * stride);
    level[0] = literal(SKIP + GROUPS * stride + literal_bits);
    for step in 0..GROUPS * 3 {
        let group = GROUPS - 1 - step / 3;
        let at = SKIP + group * stride;
        let value = ((bits >> (at + FIELD * (2 - step % 3))) & ((1 << FIELD) - 1)) as u32;
        let code = ((bits >> (at + 3 * FIELD)) & 3) as u32;
        let centre = 1_u32 << (FIELD - 1);
        level[step as usize + 2] = if code == 3 {
            value << 4
        } else {
            level[step as usize].max(centre << code) + (value << code) - (centre << code)
        };
    }
    for (slot, &v) in out.iter_mut().zip(&level) {
        *slot = v.saturating_sub(V6_OFFSET).min(65535) as u16;
    }
}

/// Nine 14-bit samples in the low 126 bits of a block, least significant first (`RawFormat` 5).
fn decode_plain14(block: &[u8; BLOCK_BYTES], out: &mut [u16]) {
    let bits = u128::from_le_bytes(*block);
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = ((bits >> (14 * i)) & 0x3FFF) as u16;
    }
}

/// Runs `block` over the 16-byte blocks of the rotated chunks, `per_block` samples each. With `partial`, missing data
/// leaves the rest zero.
fn decode_blocks(
    data: &[u8],
    pixels: usize,
    per_block: usize,
    partial: bool,
    block: fn(&[u8; BLOCK_BYTES], &mut [u16]),
) -> Result<Vec<u16>> {
    let blocks = pixels.div_ceil(per_block);
    if data.len() < blocks * BLOCK_BYTES && !partial {
        return Err(corrupt("RW2 data too short").with_kind(crate::ErrorKind::Truncated));
    }
    let mut samples = vec![0_u16; blocks * per_block];
    let mut chunk = vec![0_u8; CHUNK];
    let mut out = samples.chunks_exact_mut(per_block);
    'chunks: for source in data.chunks(CHUNK) {
        chunk.fill(0);
        chunk[..source.len()].copy_from_slice(source);
        chunk.rotate_left(CHUNK_ROTATION);
        for bytes in chunk.as_chunks::<BLOCK_BYTES>().0 {
            let Some(dest) = out.next() else { break 'chunks };
            block(bytes, dest);
        }
    }
    samples.truncate(pixels);
    Ok(samples)
}

/// Like `decode_blocks`, for data stored without the chunk rotation.
fn decode_linear_blocks(
    data: &[u8],
    pixels: usize,
    per_block: usize,
    partial: bool,
    block: fn(&[u8; BLOCK_BYTES], &mut [u16]),
) -> Result<Vec<u16>> {
    let blocks = pixels.div_ceil(per_block);
    if data.len() < blocks * BLOCK_BYTES && !partial {
        return Err(corrupt("RW2 data too short").with_kind(crate::ErrorKind::Truncated));
    }
    let mut samples = vec![0_u16; blocks * per_block];
    for (bytes, dest) in data
        .as_chunks::<BLOCK_BYTES>()
        .0
        .iter()
        .zip(samples.chunks_exact_mut(per_block))
    {
        block(bytes, dest);
    }
    samples.truncate(pixels);
    Ok(samples)
}

pub(super) fn decode(tiff: &Tiff<'_>, options: &DecodeOptions) -> Result<RawMosaic> {
    let ifd = tiff.first_ifd()?;
    let size = |t| {
        tag(tiff, &ifd, t)
            .and_then(|v| usize::try_from(v).ok())
            .filter(|&v| v > 0 && v <= 65535)
    };
    let (Some(width), Some(height)) = (size(SENSOR_WIDTH), size(SENSOR_HEIGHT)) else {
        return Err(corrupt("RW2 sensor size"));
    };
    options.limits.check(width as u32, height as u32, 1, 2)?;
    let bits = tag(tiff, &ifd, BITS).unwrap_or(12);
    let format = tag(tiff, &ifd, RAW_FORMAT).unwrap_or(0);
    let offset = tag(tiff, &ifd, DATA_OFFSET)
        .and_then(|o| usize::try_from(o).ok())
        .filter(|&o| o < tiff.data.len())
        .ok_or_else(|| corrupt("RW2 data offset"))?;
    let data = &tiff.data[offset..];
    let samples = match (format, bits) {
        (4, 12) => decode_blocks(data, width * height, 14, options.partial, decode_delta12)?,
        (6, 12) => decode_linear_blocks(data, width * height, 14, options.partial, decode_v6::<8, 4, 0>)?,
        (6, 14) => decode_linear_blocks(data, width * height, 11, options.partial, decode_v6::<10, 3, 4>)?,
        (8, 12 | 14 | 16) => super::panasonic_v8::decode(tiff, &ifd, width, height, options.partial)?,
        (5, 14) => decode_blocks(data, width * height, 9, options.partial, decode_plain14)?,
        _ => return Err(unsupported(format!("Panasonic RawFormat {format} with {bits} bits"))),
    };

    let [top, left, bottom, right] = BORDERS.map(|t| tag(tiff, &ifd, t).unwrap_or(0) as u32);
    let active = if top < bottom && left < right && bottom as usize <= height && right as usize <= width {
        [top, left, bottom, right]
    } else {
        [0, 0, height as u32, width as u32]
    };
    let crop = match CROP.map(|t| tag(tiff, &ifd, t).map(|v| v as u32)) {
        [Some(ct), Some(cl), Some(cb), Some(cr)] if ct >= active[0] && cl >= active[1] && cb > ct && cr > cl => {
            Some([cl - active[1], ct - active[0], cr - cl, cb - ct])
        }
        _ => None,
    };
    let stored_pattern = tag(tiff, &ifd, CFA_PATTERN)
        .and_then(pattern)
        .ok_or_else(|| unsupported("RW2 colour pattern"))?;
    let [dy, dx] = [active[0], active[1]].map(|v| v as usize % 2);
    let pattern: Pattern = core::array::from_fn(|i| stored_pattern[((i / 2 + dy) % 2) * 2 + (i % 2 + dx) % 2]);
    let black = match BLACK_RGB.map(|t| tag(tiff, &ifd, t)) {
        [Some(r), Some(g), Some(b)] => {
            let margin = if format == 4 { BLACK_MARGIN } else { 0.0 };
            black_by_colour(pattern, [r, g, g, b].map(|v| v as f64 + margin))
        }
        _ => [0.0; 4],
    };
    let lowered = if format == 6 { f64::from(V6_OFFSET) } else { 0.0 };
    let max = f64::from((1_u32 << bits) - 1) - lowered;
    let white = tag(tiff, &ifd, WHITE_GREEN)
        .map(|w| w as f64 - lowered)
        .filter(|&w| w > black[0] && w <= max)
        .unwrap_or_else(|| saturation(&samples, width, active, max));
    let wb = match WB_RGB.map(|t| tag(tiff, &ifd, t)) {
        [Some(r), Some(g), Some(b)] if r > 0 && g > 0 && b > 0 => Some([r as f64, g as f64, b as f64]),
        _ => None,
    };
    let (make, model, orientation) = identity(tiff, &ifd);
    Bayer {
        make,
        model,
        width,
        height,
        bits: bits as u8,
        samples,
        pattern,
        active,
        crop,
        black,
        white,
        wb,
        orientation,
    }
    .into_mosaic()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(fields: &[(u32, u32)]) -> [u8; BLOCK_BYTES] {
        let mut bits = 0_u128;
        let mut used = 0;
        for &(value, width) in fields {
            used += width;
            bits |= u128::from(value) << (128 - used);
        }
        assert_eq!(used, 128);
        bits.to_le_bytes()
    }

    #[test]
    fn block_values_update_the_same_parity() {
        let mut fields = vec![(1000, 12), (200, 12)];
        fields.extend([(0, 2), (130, 8), (120, 8), (128, 8)]);
        fields.extend([(1, 2), (0, 8), (100, 8), (129, 8)]);
        fields.extend([(3, 2), (10, 8), (1, 8), (2, 8)]);
        fields.extend([(2, 2), (129, 8), (127, 8), (130, 8)]);
        let mut out = [0_u16; 14];
        decode_delta12(&encode(&fields), &mut out);
        assert_eq!(
            out,
            [1000, 200, 1002, 192, 1002, 192, 946, 258, 162, 18, 34, 518, 510, 526]
        );
    }

    #[test]
    fn zero_samples_switch_to_literals() {
        let mut fields = vec![(0, 8), (4, 8), (6, 4)];
        fields.extend([(0, 2), (0, 8), (130, 8), (0x10, 8), (5, 4)]);
        for _ in 0..3 {
            fields.extend([(0, 2), (128, 8), (129, 8), (128, 8)]);
        }
        let mut out = [0_u16; 14];
        decode_delta12(&encode(&fields), &mut out);
        assert_eq!(out, [0, 70, 0, 130, 261, 130, 262, 130, 262, 131, 262, 131, 263, 131]);
    }

    #[test]
    fn v6_block_chains_deltas_and_floors_the_prediction() {
        let mut bits = (600_u128 + 15) << 116 | (1200_u128 + 15) << 104;
        for group in 0..4 {
            bits |= 0x80_8080 << (group * 26);
        }
        bits &= !(0xFF_FFFF_u128 << (3 * 26));
        bits |= (0x85 << 16 | 0x7D << 8 | 0x81) << (3 * 26);
        bits |= 2_u128 << (2 * 26 + 24);
        bits &= !(0xFF_u128 << (2 * 26));
        bits |= 60 << (2 * 26);
        let mut out = [0_u16; 14];
        decode_v6::<8, 4, 0>(&bits.to_le_bytes(), &mut out);
        assert_eq!(&out[..5], &[600, 1200, 605, 1197, 606]);
        assert_eq!(out[7], 925);
    }
}
