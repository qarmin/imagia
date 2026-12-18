//! Pentax PEF: a TIFF whose first directory holds the sensor data, uncompressed or compressed (`65535`). The
//! compressed stream codes every sample like lossless JPEG with the prefix code stored in the maker note tag `0x0220`:
//! after a 14-byte header one 16-bit code per category (left aligned in 12 bits) and then one byte per category with
//! the code length. Prediction is from the sample two columns to the left, the first two columns from the last value of
//! that column and row parity (starting at zero). Levels: `BlackPoint` (`0x0200`), `WhiteLevel` (`0x007E`) and the
//! white balance `WhitePoint` (`0x0201`) of the maker note; the colour pattern is the EXIF `CFAPattern`. Derived from
//! hex analysis of sample files with the `ExifTool` Pentax tag table and checked against `LibRaw` output.

use super::{
    RawMosaic,
    bayer::{self, Bayer, Pattern},
    corrupt, dng,
    tiff::{Ifd, Tiff, first_uint, uints},
    unsupported,
};
use crate::{Result, codecs::DecodeOptions};

const MAKER_NOTE: u16 = 37500;
const EXIF_CFA_PATTERN: u16 = 0xA302;
const HUFFMAN: u16 = 0x0220;
const BLACK_POINT: u16 = 0x0200;
const WHITE_POINT: u16 = 0x0201;
const WHITE_LEVEL: u16 = 0x007E;
const CODE_BITS: u32 = 16;

/// The maker note as a TIFF view plus its first directory. `PENTAX \0` notes count offsets from the note start,
/// `AOC\0` notes from the start of the file.
fn maker_note<'a>(tiff: &Tiff<'a>, ifds: &[Ifd]) -> Option<(Tiff<'a>, Ifd)> {
    let entry = ifds.iter().find_map(|i| i.get(MAKER_NOTE))?;
    let at = entry.value_offset();
    let note = tiff.bytes(entry);
    let (base, order_at, ifd_at) = if note.starts_with(b"PENTAX \0") {
        (at, 8, 10)
    } else if note.starts_with(b"AOC\0") {
        (0, 4, at + 6)
    } else {
        return None;
    };
    let little = note.get(order_at..order_at + 2)? == b"II";
    let view = Tiff::with_order(tiff.data.get(base..)?, little);
    let ifd = view.ifd_at(ifd_at as u64).ok()?;
    Some((view, ifd))
}

/// (category, code length) for every 16-bit prefix.
fn code_table(table: &[u8], little: bool) -> Result<Vec<(u8, u8)>> {
    let count = table.len().saturating_sub(14) / 3;
    if !(1..=17).contains(&count) {
        return Err(corrupt("PEF Huffman table size"));
    }
    let mut lookup = vec![(0_u8, 0_u8); 1 << CODE_BITS];
    for category in 0..count {
        let c = [table[14 + 2 * category], table[15 + 2 * category]];
        let code = u32::from(if little {
            u16::from_le_bytes(c)
        } else {
            u16::from_be_bytes(c)
        });
        let len = u32::from(table[14 + 2 * count + category]);
        if !(1..=12).contains(&len) {
            return Err(corrupt("PEF code length"));
        }
        let prefix = (code & 0xFFF) >> (12 - len);
        let shift = CODE_BITS - len;
        let start = (prefix << shift) as usize;
        for slot in &mut lookup[start..start + (1 << shift)] {
            *slot = (category as u8, len as u8);
        }
    }
    Ok(lookup)
}

/// With `partial`, a damaged stream ends the decoding and the rest stays zero.
fn decompress(data: &[u8], width: usize, height: usize, lookup: &[(u8, u8)], partial: bool) -> Result<Vec<u16>> {
    let (mut acc, mut count, mut at) = (0_u64, 0_u32, 0_usize);
    let mut peek = |n: u32, acc: &mut u64, count: &mut u32| {
        while *count < n {
            *acc = (*acc << 8) | u64::from(data.get(at).copied().unwrap_or(0));
            at += 1;
            *count += 8;
        }
        ((*acc >> (*count - n)) & ((1 << n) - 1)) as u32
    };
    let mut vertical = [[0_i32; 2]; 2];
    let mut out = vec![0_u16; width * height];
    let mut values = vec![0_i32; width];
    for (y, row) in out.chunks_exact_mut(width).enumerate() {
        for x in 0..width {
            let (category, len) = lookup[peek(CODE_BITS, &mut acc, &mut count) as usize];
            if len == 0 {
                if partial {
                    return Ok(out);
                }
                return Err(corrupt("invalid PEF prefix code"));
            }
            count -= u32::from(len);
            acc &= (1 << count) - 1;
            let s = u32::from(category);
            let diff = if s == 0 {
                0
            } else {
                let v = peek(s, &mut acc, &mut count) as i32;
                count -= s;
                acc &= (1 << count) - 1;
                if v < 1 << (s - 1) { v - (1 << s) + 1 } else { v }
            };
            let value = if x < 2 {
                let p = &mut vertical[y & 1][x];
                *p = p.wrapping_add(diff);
                *p
            } else {
                values[x - 2].wrapping_add(diff)
            };
            values[x] = value;
            row[x] = value.clamp(0, 65535) as u16;
        }
    }
    Ok(out)
}

pub(super) fn decode(tiff: &Tiff<'_>, options: &DecodeOptions) -> Result<RawMosaic> {
    let ifd0 = tiff.first_ifd()?;
    let ifds = tiff.all_ifds()?;
    let dimension = |tag| {
        first_uint(tiff, &ifd0, tag)
            .and_then(|v| usize::try_from(v).ok())
            .filter(|&v| v > 0 && v <= 65535)
    };
    let (Some(width), Some(height)) = (dimension(256), dimension(257)) else {
        return Err(corrupt("image size"));
    };
    options.limits.check(width as u32, height as u32, 1, 2)?;
    let bits = first_uint(tiff, &ifd0, 258).map_or(12, |b| b.clamp(8, 16) as u8);
    let note = maker_note(tiff, &ifds);
    let samples = match first_uint(tiff, &ifd0, 259) {
        Some(65535) => {
            let (view, note_ifd) = note
                .as_ref()
                .ok_or_else(|| corrupt("compressed PEF without a maker note"))?;
            let table = note_ifd
                .get(HUFFMAN)
                .map(|e| view.bytes(e))
                .ok_or_else(|| corrupt("compressed PEF without its Huffman table"))?;
            let lookup = code_table(table, view.little)?;
            let offsets = uints(tiff, &ifd0, 273);
            let counts = uints(tiff, &ifd0, 279);
            let (&[offset], &[len]) = (offsets.as_slice(), counts.as_slice()) else {
                return Err(unsupported("compressed PEF in several strips"));
            };
            let offset = usize::try_from(offset).map_err(|_| corrupt("strip offset"))?;
            let len = usize::try_from(len).map_err(|_| corrupt("strip length"))?;
            let data = offset
                .checked_add(len)
                .map(|end| if options.partial { end.min(tiff.data.len()) } else { end })
                .and_then(|end| tiff.data.get(offset..end))
                .ok_or_else(|| corrupt("strip outside the file").with_kind(crate::ErrorKind::Truncated))?;
            if width * height > len.saturating_mul(8) {
                return Err(corrupt("PEF stream too short for its size").with_kind(crate::ErrorKind::Truncated));
            }
            decompress(data, width, height, &lookup, options.partial)?
        }
        Some(1) => {
            // *ist D: a stated 12 bits but 16-bit words.
            let words = uints(tiff, &ifd0, 279).iter().sum::<u64>() >= (width * height * 2) as u64;
            dng::read_cfa_image(tiff, &ifd0, width, height, if words { 16 } else { bits }, options)?
        }
        // K100D: PackBits by the tag, plain packed 12-bit rows by size.
        Some(32773) if bits == 12 && uints(tiff, &ifd0, 279).iter().sum::<u64>() == (width * height * 3 / 2) as u64 => {
            let offset = first_uint(tiff, &ifd0, 273)
                .and_then(|o| usize::try_from(o).ok())
                .unwrap_or(usize::MAX);
            let data = tiff
                .data
                .get(offset..offset.saturating_add(width * height * 3 / 2))
                .ok_or_else(|| corrupt("PEF strip outside the file").with_kind(crate::ErrorKind::Truncated))?;
            let mut out = Vec::with_capacity(width * height);
            super::samples::unpack(data, 12, false, width * height, &mut out)?;
            out
        }
        c => return Err(unsupported(format!("PEF compression {c:?}"))),
    };
    let (make, model, orientation) = bayer::identity(tiff, &ifd0);
    let pattern: Pattern = ifds
        .iter()
        .find_map(|i| i.get(EXIF_CFA_PATTERN))
        .and_then(|e| {
            let b = tiff.bytes(e);
            let p: Pattern = b.get(b.len().checked_sub(4)?..)?.try_into().ok()?;
            let rgb = p.iter().all(|&c| c <= 2) && p.iter().filter(|&&c| c == 1).count() == 2;
            rgb.then_some(p)
        })
        .unwrap_or([0, 1, 1, 2]);
    let max = f64::from((1_u32 << bits) - 1);
    let (black, white, wb) = match &note {
        Some((view, i)) => {
            let black = match uints(view, i, BLACK_POINT).as_slice() {
                [a, b, c, d] => bayer::black_by_colour(pattern, [*a, *b, *c, *d].map(|v| v as f64)),
                _ => [0.0; 4],
            };
            let white = first_uint(view, i, WHITE_LEVEL)
                .map(|w| w as f64)
                .filter(|&w| w > 0.0 && w <= max)
                .unwrap_or_else(|| bayer::saturation(&samples, width, [0, 0, height as u32, width as u32], max));
            let wb = match uints(view, i, WHITE_POINT).as_slice() {
                [r, g1, g2, b] if *r > 0 && *b > 0 && g1 + g2 > 0 => {
                    Some([*r as f64, (g1 + g2) as f64 / 2.0, *b as f64])
                }
                _ => None,
            };
            (black, white, wb)
        }
        None => ([0.0; 4], max, None),
    };
    Bayer {
        make,
        model,
        width,
        height,
        bits,
        samples,
        pattern,
        active: [0, 0, height as u32, width as u32],
        crop: None,
        black,
        white,
        wb,
        orientation,
    }
    .into_mosaic()
}
