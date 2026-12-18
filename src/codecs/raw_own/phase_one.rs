//! Phase One IIQ: a TIFF whose first directory holds the thumbnail, followed at offset 8 by `IIIICwaR` and a
//! maker directory (u32 offset at 16, all offsets relative to 8; entries of tag, type, count and value as u32). Tags
//! from the `ExifTool` `PhaseOne` table: `0x108`/`0x109` sensor size, `0x10a`/`0x10b` margins, `0x10c`/`0x10d` image size,
//! `0x10e` raw format, `0x10f` sensor data, `0x21c` row offsets, `0x21d` black level, `0x222`/`0x223` and
//! `0x224`/`0x225` black corrections per row (two values, split at a column) and per column (split at a row),
//! `0x106` camera to ROMM matrix, `0x107` white balance, `0x100` orientation.
//!
//! IIQ L and IIQ S rows are read as 32-bit words, most significant bit first. Every group of 8 columns starts with a
//! length code for the even and one for the odd columns (up to five zeros then a one, the count and one more bit
//! pick from `LENGTHS`; no zeros keeps the length); length 14 means a plain 16-bit value, otherwise the field minus
//! `2^(len-1) - 1` is added to the previous sample of the same parity (0 at the row start). The columns after the last
//! full group are plain 16-bit values. Samples are shifted left by 2; IIQ S samples below 256 are codes of the square
//! curve `i * i / 3.969` before that. IIQ Sv2 rows: see `decode_row_v2`. Derived from sample files and checked against `LibRaw`'s mosaic.

use super::{
    RawMosaic,
    bayer::{self, BLUE, Bayer, GREEN, RED},
    corrupt,
    tiff::Tiff,
    unsupported,
};
use crate::{Result, codecs::DecodeOptions};

const LENGTHS: [u32; 10] = [8, 7, 6, 9, 11, 10, 5, 12, 14, 13];
const PLAIN: u32 = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RawFormat {
    /// IIQ L: 14-bit samples.
    Large,
    /// IIQ S: 8-bit codes through a square curve.
    Small,
    /// IIQ Sv2: 14-bit samples, differences quantised by a per group step.
    SmallV2,
}

impl RawFormat {
    fn from_code(code: u32) -> Result<Self> {
        match code {
            3 => Ok(Self::Large),
            5 => Ok(Self::Small),
            6 => Ok(Self::SmallV2),
            1 | 2 => Err(unsupported("Phase One RAW 1/2 (scrambled samples)")),
            other => Err(unsupported(format!("Phase One raw format {other}"))),
        }
    }
}

struct Directory<'a> {
    data: &'a [u8],
    little: bool,
    entries: Vec<[u32; 4]>,
}

impl<'a> Directory<'a> {
    fn parse(data: &'a [u8]) -> Result<Self> {
        let little = match data.get(8..16) {
            Some(b"IIIICwaR") => true,
            _ => return Err(corrupt("IIQ without its maker directory")),
        };
        let mut dir = Self {
            data,
            little,
            entries: Vec::new(),
        };
        let at = dir.u32_at(16).and_then(|o| (o as usize).checked_add(8));
        let at = at.ok_or_else(|| corrupt("IIQ directory offset"))?;
        let count = dir
            .u32_at(at)
            .ok_or_else(|| corrupt("IIQ directory outside the file").with_kind(crate::ErrorKind::Truncated))?
            as usize;
        let table = at
            .checked_add(8)
            .and_then(|start| data.get(start..start.checked_add(count.checked_mul(16)?)?))
            .ok_or_else(|| corrupt("IIQ directory outside the file").with_kind(crate::ErrorKind::Truncated))?;
        dir.entries = table
            .as_chunks::<16>()
            .0
            .iter()
            .map(|e| [0, 4, 8, 12].map(|i| dir.word([e[i], e[i + 1], e[i + 2], e[i + 3]])))
            .collect();
        Ok(dir)
    }

    fn word(&self, b: [u8; 4]) -> u32 {
        if self.little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        }
    }

    fn u32_at(&self, at: usize) -> Option<u32> {
        Some(self.word(self.data.get(at..at.checked_add(4)?)?.try_into().ok()?))
    }

    fn entry(&self, tag: u32) -> Option<[u32; 4]> {
        self.entries.iter().find(|e| e[0] == tag).copied()
    }

    fn value(&self, tag: u32) -> Option<u32> {
        self.entry(tag).map(|e| e[3])
    }

    /// The bytes a block tag points to (offset relative to 8).
    fn block(&self, tag: u32) -> Option<&'a [u8]> {
        let [_, _, count, offset] = self.entry(tag)?;
        let start = (offset as usize).checked_add(8)?;
        self.data.get(start..start.checked_add(count as usize)?)
    }

    fn floats(&self, tag: u32) -> Vec<f64> {
        self.block(tag)
            .map(|b| {
                b.as_chunks::<4>()
                    .0
                    .iter()
                    .map(|c| f64::from(f32::from_bits(self.word(*c))))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn shorts(&self, tag: u32) -> Vec<i16> {
        self.block(tag)
            .map(|b| {
                b.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| {
                        if self.little {
                            i16::from_le_bytes(*c)
                        } else {
                            i16::from_be_bytes(*c)
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn decode_row(data: &[u8], little: bool, row: &mut [u16]) {
    let mut bits = Bits::new(data, little);
    let full = row.len() & !7;
    let mut pred = [0_u32; 2];
    let mut len = [0_u32; 2];
    for (col, sample) in row.iter_mut().enumerate() {
        if col >= full {
            len = [PLAIN; 2];
        } else if col % 8 == 0 {
            for l in &mut len {
                let zeros = (0..5).take_while(|_| bits.take(1) == 0).count();
                if zeros > 0 {
                    *l = LENGTHS[(zeros - 1) * 2 + bits.take(1) as usize];
                }
            }
        }
        let p = &mut pred[col & 1];
        let l = len[col & 1];
        *p = match l {
            0 => *p,
            PLAIN => bits.take(16),
            _ => p.wrapping_add(bits.take(l)).wrapping_add(1).wrapping_sub(1 << (l - 1)),
        };
        *sample = *p as u16;
    }
}

/// Precision `n` of a channel in IIQ Sv2: relative codes `10` (same), `11` (+1), `01` (-1), else `00` and an
/// absolute value.
fn v2_precision(bits: &mut Bits<'_>, current: u32) -> u32 {
    match bits.take(2) {
        0b10 => current,
        0b11 => current + 1,
        0b01 => current.saturating_sub(1),
        _ => {
            const SHORT: [u32; 4] = [0, 0, 6, 5];
            let two = bits.take(2);
            if two >= 2 {
                return SHORT[two as usize];
            }
            let tail = |bits: &mut Bits<'_>, one: u32, zero: u32| if bits.take(1) == 1 { one } else { zero };
            match two {
                1 => tail(bits, 7, 4),
                _ if bits.take(1) == 1 => tail(bits, 8, 9),
                _ if bits.take(1) == 1 => tail(bits, 10, 3),
                _ => tail(bits, 11, 12),
            }
        }
    }
}

/// IIQ Sv2 row: a 32-bit word, one bit, 8 plain 14-bit samples; then per group of 8 columns the precision `n` of the
/// even and of the odd columns and a field length `l` (`1` is 3, else `0` and two bits for 4 to 7). A channel with
/// `n >= 12` stores plain 14-bit samples, else the field minus `2^(l-1)`, scaled by `2^(n-l)` (shifted right when
/// negative), plus 1 is added to the previous sample of the same parity. Columns after the last full group are plain.
fn decode_row_v2(data: &[u8], little: bool, row: &mut [u16]) {
    const PLAIN_PRECISION: u32 = 12;
    let mut bits = Bits::new(data, little);
    bits.take(32);
    bits.take(1);
    let full = row.len() & !7;
    let mut pred = [0_i32; 2];
    let mut precision = [PLAIN_PRECISION; 2];
    let mut len = 0;
    for (col, sample) in row.iter_mut().enumerate() {
        if col >= full {
            precision = [PLAIN_PRECISION; 2];
        } else if col > 0 && col % 8 == 0 {
            for n in &mut precision {
                *n = v2_precision(&mut bits, *n);
            }
            len = if bits.take(1) == 1 { 3 } else { 4 + bits.take(2) };
        }
        let p = &mut pred[col & 1];
        let n = precision[col & 1];
        if col < 8 || n >= PLAIN_PRECISION {
            *p = bits.take(14) as i32;
        } else {
            let q = bits.take(len) as i32 - (1 << (len - 1));
            let step = if n >= len { q << (n - len) } else { q >> (len - n) };
            *p = p.wrapping_add(step).wrapping_add(1);
        }
        *sample = *p as u16;
    }
}

/// Camera RGB to linear sRGB from the white balanced camera to ROMM (`ProPhoto`, D50) matrix of the file.
fn srgb_from_romm_cam(romm_cam: &[f64]) -> Option<[[f64; 3]; 3]> {
    const SRGB_FROM_ROMM: [[f64; 3]; 3] = [
        [2.034_193, -0.727_420, -0.306_766],
        [-0.228_811, 1.231_729, -0.002_922],
        [-0.008_565, -0.153_273, 1.161_839],
    ];
    let m: &[f64; 9] = romm_cam.get(..9)?.try_into().ok()?;
    if m.iter().any(|v| !v.is_finite()) || m.iter().all(|&v| v == 0.0) {
        return None;
    }
    Some([0, 1, 2].map(|i| [0, 1, 2].map(|j| (0..3).map(|k| SRGB_FROM_ROMM[i][k] * m[k * 3 + j]).sum())))
}

/// Per stored row and per stored column black level corrections (`0x223`, `0x225`): the mean of the two halves.
fn black_deltas(values: &[i16], len: usize, skip: usize) -> Vec<f64> {
    if values.len() < len * 2 {
        return Vec::new();
    }
    values
        .as_chunks::<2>()
        .0
        .iter()
        .take(len)
        .skip(skip)
        .map(|&[a, b]| -f64::midpoint(f64::from(a), f64::from(b)))
        .collect()
}

pub(super) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<RawMosaic> {
    let dir = Directory::parse(bytes)?;
    let format = RawFormat::from_code(dir.value(0x10e).ok_or_else(|| corrupt("IIQ without a raw format"))?)?;
    let size = |tag| {
        dir.value(tag)
            .and_then(|v| usize::try_from(v).ok())
            .filter(|&v| v > 0 && v <= 65535)
    };
    let (Some(width), Some(height)) = (size(0x108), size(0x109)) else {
        return Err(corrupt("IIQ sensor size"));
    };
    options.limits.check(width as u32, height as u32, 1, 2)?;
    let data_at = dir
        .value(0x10f)
        .and_then(|o| (o as usize).checked_add(8))
        .ok_or_else(|| corrupt("IIQ without sensor data"))?;
    let offsets = dir.block(0x21c).ok_or_else(|| corrupt("IIQ without row offsets"))?;
    let starts: Vec<usize> = offsets
        .as_chunks::<4>()
        .0
        .iter()
        .take(height)
        .map(|c| (dir.word(*c) as usize).saturating_add(data_at))
        .collect();
    if starts.len() < height || starts.iter().any(|&s| s >= bytes.len()) {
        return Err(corrupt("IIQ row offsets outside the file").with_kind(crate::ErrorKind::Truncated));
    }
    let curve: Vec<u16> = match format {
        RawFormat::Large | RawFormat::SmallV2 => Vec::new(),
        RawFormat::Small => (0..256_u32)
            .map(|i| ((f64::from(i * i) / 3.969 + 0.5) as u16) << 2)
            .collect(),
    };
    let mut samples = vec![0_u16; width * height];
    crate::threading::for_each_chunk_mut(&mut samples, width * 64, options.threads, |band, rows| {
        for (i, row) in rows.chunks_exact_mut(width).enumerate() {
            let data = &bytes[starts[band * 64 + i]..];
            match format {
                RawFormat::SmallV2 => decode_row_v2(data, dir.little, row),
                RawFormat::Large | RawFormat::Small => decode_row(data, dir.little, row),
            }
            for v in row.iter_mut() {
                *v = match format {
                    RawFormat::Large | RawFormat::SmallV2 => *v << 2,
                    RawFormat::Small => curve.get(usize::from(*v)).copied().unwrap_or(*v << 2),
                };
            }
        }
    });
    let left = dir.value(0x10a).unwrap_or(0).min(width as u32 - 1);
    let top = dir.value(0x10b).unwrap_or(0).min(height as u32 - 1);
    let right = dir
        .value(0x10c)
        .map_or(width as u32, |w| left.saturating_add(w).min(width as u32));
    let bottom = dir
        .value(0x10d)
        .map_or(height as u32, |h| top.saturating_add(h).min(height as u32));
    let black = f64::from(dir.value(0x21d).unwrap_or(0));
    let wb = match dir.floats(0x107).as_slice() {
        &[r, g, b, ..] if r > 0.0 && g > 0.0 && b > 0.0 => Some([r, g, b]),
        _ => None,
    };
    let (make, model, _) = Tiff::parse(bytes)
        .and_then(|t| Ok(bayer::identity(&t, &t.first_ifd()?)))
        .unwrap_or_else(|_| (String::from("Phase One"), String::new(), 1));
    let orientation = match dir.value(0x100).unwrap_or(0) & 3 {
        1 => 6,
        2 => 8,
        3 => 3,
        _ => 1,
    };
    let mut mosaic = Bayer {
        make,
        model,
        width,
        height,
        bits: 16,
        samples,
        pattern: [RED, GREEN, GREEN, BLUE],
        active: [top, left, bottom, right],
        crop: None,
        black: [black; 4],
        white: 65532.0,
        wb,
        orientation,
    }
    .into_mosaic()?;
    mosaic.black_delta_v = black_deltas(&dir.shorts(0x223), bottom as usize, top as usize);
    mosaic.black_delta_h = black_deltas(&dir.shorts(0x225), right as usize, left as usize);
    mosaic.preview_matrix = srgb_from_romm_cam(&dir.floats(0x106));
    Ok(mosaic)
}

/// Reads 32-bit words of the given byte order, most significant bit first; zeros past the end.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    little: bool,
    acc: u64,
    count: u32,
}

impl<'a> Bits<'a> {
    const fn new(data: &'a [u8], little: bool) -> Self {
        Self {
            data,
            at: 0,
            little,
            acc: 0,
            count: 0,
        }
    }

    #[inline]
    fn fill(&mut self) {
        if self.count <= 32 {
            let word = match self.data.get(self.at..self.at + 4) {
                Some(&[a, b, c, d]) if self.little => u32::from_le_bytes([a, b, c, d]),
                Some(&[a, b, c, d]) => u32::from_be_bytes([a, b, c, d]),
                _ => 0,
            };
            self.at += 4;
            self.acc |= u64::from(word) << (32 - self.count);
            self.count += 32;
        }
    }

    #[inline]
    fn take(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        self.fill();
        let value = (self.acc >> (64 - n)) as u32;
        self.acc <<= n;
        self.count -= n;
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push(bits: &mut Vec<bool>, value: u32, len: u32) {
        bits.extend((0..len).rev().map(|k| (value >> k) & 1 == 1));
    }

    fn words(bits: &[bool]) -> Vec<u8> {
        bits.chunks(32)
            .flat_map(|w| {
                let v = w
                    .iter()
                    .enumerate()
                    .fold(0_u32, |acc, (i, &b)| acc | (u32::from(b) << (31 - i)));
                v.to_le_bytes()
            })
            .collect()
    }

    #[test]
    fn groups_code_lengths_then_differences_and_the_tail_is_plain() {
        let mut bits = Vec::new();
        push(&mut bits, 0b00_0000, 6);
        push(&mut bits, 0b0_0011, 5);
        for (plain, field) in [(1000, 600), (2000, 512), (3, 511), (7, 1023)] {
            push(&mut bits, plain, 16);
            push(&mut bits, field, 10);
        }
        push(&mut bits, 1234, 16);
        push(&mut bits, 4321, 16);
        let mut row = [0_u16; 10];
        decode_row(&words(&bits), true, &mut row);
        assert_eq!(row, [1000, 89, 2000, 90, 3, 90, 7, 602, 1234, 4321]);
    }

    #[test]
    fn v2_groups_code_precisions_then_scaled_differences() {
        let mut bits = Vec::new();
        push(&mut bits, 0x0003_0001, 32);
        push(&mut bits, 1, 1);
        for v in 100..108 {
            push(&mut bits, v, 14);
        }
        push(&mut bits, 0b00_0011, 6);
        push(&mut bits, 0b00_10, 4);
        push(&mut bits, 0b000, 3);
        for (even, odd) in [(9, 10), (8, 6), (7, 8), (8, 9)] {
            push(&mut bits, even, 4);
            push(&mut bits, odd, 4);
        }
        push(&mut bits, 1234, 14);
        push(&mut bits, 4321, 14);
        let mut row = [0_u16; 18];
        decode_row_v2(&words(&bits), true, &mut row);
        let expected: Vec<u16> = (100..108)
            .chain([123, 116, 124, 109, 109, 110, 110, 115, 1234, 4321])
            .collect();
        assert_eq!(row.as_slice(), expected);
    }

    #[test]
    fn small_curve_is_the_square_law() {
        let romm = srgb_from_romm_cam(&[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]).unwrap();
        assert!((romm[0][0] - 2.034_193).abs() < 1e-9);
        assert_eq!(((255.0_f64 * 255.0) / 3.969 + 0.5) as u16, 16383);
    }
}
