//! Nikon NEF/NRW: a TIFF with the sensor data in a CFA sub-directory, uncompressed or compressed (`34713`). The
//! compressed stream codes every sample like lossless JPEG (a prefix code for the bit length of the difference, then
//! that many bits, negative values offset as in T.81) against the sample two columns to the left, or for the first two
//! columns against the last value of that column and row parity, starting from four predictors stored in the maker
//! note tag `0x96`; the decoded values index the curve of the same tag. Nothing of this is published: the layout of
//! `0x96` comes from hex analysis of sample files and the prefix codes were recovered by matching the bit stream of
//! sample files against `LibRaw`'s decoded output (`docs/FORMATS.md`). Codes of categories never seen in a sample are
//! assumed to continue the canonical order and are listed in `docs/TODO.md` as unverified. From the split row of `0x96` on,
//! 12-bit lossy files switch to a second code whose large categories drop low bits of the difference.

use super::{
    RawMosaic,
    bayer::{self, BLUE, Bayer, GREEN, RED},
    corrupt, dng, samples,
    tiff::{Ifd, Tiff, first_uint, floats, uints, words},
    unsupported,
};
use crate::{Result, codecs::DecodeOptions};

const PHOTOMETRIC_CFA: u64 = 32803;
const NIKON_COMPRESSED: u64 = 34713;
const MAKER_NOTE: u16 = 37500;
const LINEARIZATION: u16 = 0x96;
const WB_RB_LEVELS: u16 = 0x0C;
const BLACK_LEVEL: u16 = 0x3D;
/// Coolpix NRW data block: `NRW 0104` at byte 0 and a 16-bit black level at byte 32 (P950, P1000, P1100).
const NRW_DATA: u16 = 0x14;
const NRW_BLACK_AT: usize = 0x20;
const COOLPIX_PLAIN_BLACK: f64 = 200.0;
const NEF_COMPRESSION: u16 = 0x93;

/// Code lengths 1 to 16 with the categories of each length in code order (canonical prefix code).
type CodeTable = [&'static [u8]; 16];

const LOSSY_12: CodeTable = [
    &[],
    &[5],
    &[4, 3, 6, 2, 7],
    &[1],
    &[0],
    &[8],
    &[9],
    &[11],
    &[10, 12],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
];

/// Lossy 12-bit rows from the split row of `0x96` on; categories from 6 up carry `quantised_shift` fewer bits.
const LOSSY_12_SPLIT: CodeTable = [
    &[],
    &[9],
    &[10, 8, 7, 6, 5],
    &[4],
    &[3],
    &[2],
    &[1],
    &[0],
    &[11, 12],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
];

/// Low bits of the difference dropped by the split table: the decoder puts back the half step `1 << (shift - 1)`.
fn quantised_shift(category: u32) -> u32 {
    category.saturating_sub(5).min(3)
}

const LOSSY_14: CodeTable = [
    &[],
    &[5],
    &[6, 4, 7, 8],
    &[3, 9, 2],
    &[1],
    &[0],
    &[10],
    &[11],
    &[12],
    &[13, 14],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
];

const LOSSLESS_12: CodeTable = [
    &[],
    &[5],
    &[4, 6, 3, 7],
    &[2, 8],
    &[1, 9, 0],
    &[10],
    &[11, 12],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
];

const LOSSLESS_14: CodeTable = [
    &[],
    &[7],
    &[6, 8, 5, 9],
    &[4, 10],
    &[3, 11],
    &[12, 2, 0],
    &[1],
    &[13, 14],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
    &[],
];

struct Decoder {
    /// (category, code length) for every `MAX_BITS`-bit prefix.
    lookup: Vec<(u8, u8)>,
}

const MAX_BITS: u32 = 16;

impl Decoder {
    fn new(table: &CodeTable) -> Self {
        let mut lookup = vec![(0_u8, 0_u8); 1 << MAX_BITS];
        let mut code = 0_u32;
        for (i, symbols) in table.iter().enumerate() {
            let len = i as u32 + 1;
            for &s in *symbols {
                let shift = MAX_BITS - len;
                let start = (code << shift) as usize;
                for slot in &mut lookup[start..start + (1 << shift)] {
                    *slot = (s, len as u8);
                }
                code += 1;
            }
            code <<= 1;
        }
        Self { lookup }
    }
}

/// Most significant bit first reader without byte stuffing; reads past the end as zeros.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    acc: u64,
    count: u32,
}

impl Bits<'_> {
    #[inline]
    fn peek(&mut self, n: u32) -> u32 {
        while self.count < n {
            let byte = self.data.get(self.at).copied().unwrap_or(0);
            self.at += 1;
            self.acc = (self.acc << 8) | u64::from(byte);
            self.count += 8;
        }
        ((self.acc >> (self.count - n)) & ((1 << n) - 1)) as u32
    }

    #[inline]
    fn consume(&mut self, n: u32) {
        self.count -= n;
        self.acc &= (1 << self.count) - 1;
    }
}

struct Linearization {
    predictors: [[i32; 2]; 2],
    curve: Vec<u16>,
    lossless: bool,
    split_row: Option<usize>,
}

fn linearization(data: &[u8], little: bool, bits: u8) -> Result<Linearization> {
    let word = |at: usize| -> Option<u16> {
        let b = [*data.get(at)?, *data.get(at + 1)?];
        Some(if little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    };
    let version = *data.first().ok_or_else(|| corrupt("empty NEF linearization tag"))?;
    let p: Vec<i32> = (0..4)
        .map(|i| word(2 + 2 * i).map(i32::from))
        .collect::<Option<_>>()
        .ok_or_else(|| corrupt("short NEF linearization tag").with_kind(crate::ErrorKind::Truncated))?;
    let max = 1_usize << bits;
    let curve_end = 12 + 2 * usize::from(word(10).unwrap_or(0));
    let split = if curve_end <= 562 { word(562).unwrap_or(0) } else { 0 };
    let split_row = (version == 0x44 && split != 0).then_some(usize::from(split));
    if split_row.is_some() && bits != 12 {
        return Err(unsupported(format!(
            "{bits}-bit NEF with a second code table from row {split}"
        )));
    }
    let points: Vec<u16> = match (version, word(10)) {
        (0x44, Some(n)) if (2..=1025).contains(&n) => (0..usize::from(n))
            .map(|i| word(12 + 2 * i))
            .collect::<Option<_>>()
            .ok_or_else(|| corrupt("short NEF curve").with_kind(crate::ErrorKind::Truncated))?,
        _ => Vec::new(),
    };
    let curve = if points.len() >= 2 {
        let step = if data.get(1) == Some(&0x40) {
            4
        } else if data.get(1) == Some(&0x10) {
            1
        } else {
            max / (points.len() - 1)
        };
        (0..=(points.len() - 1) * step.max(1))
            .map(|i| {
                let (a, r) = (i / step.max(1), i % step.max(1));
                match (points.get(a), points.get(a + 1)) {
                    (Some(&x), Some(&y)) => {
                        (i64::from(x) + (i64::from(y) - i64::from(x)) * r as i64 / step.max(1) as i64) as u16
                    }
                    (Some(&x), None) => x,
                    _ => points[points.len() - 1],
                }
            })
            .collect()
    } else {
        (0..max).map(|i| i as u16).collect()
    };
    Ok(Linearization {
        predictors: [[p[0], p[1]], [p[2], p[3]]],
        curve,
        lossless: version == 0x46,
        split_row,
    })
}

/// With `partial`, a damaged stream ends the decoding and the rows from there on stay zero.
fn decompress(
    data: &[u8],
    width: usize,
    height: usize,
    bits: u8,
    lin: &Linearization,
    partial: bool,
) -> Result<Vec<u16>> {
    let table = match (bits, lin.lossless) {
        (12, false) => &LOSSY_12,
        (14, false) => &LOSSY_14,
        (12, true) => &LOSSLESS_12,
        (14, true) => &LOSSLESS_14,
        (b, lossless) => {
            return Err(unsupported(format!(
                "NEF {} compression with {b} bits",
                if lossless { "lossless" } else { "lossy" }
            )));
        }
    };
    let mut decoder = Decoder::new(table);
    let mut quantised = false;
    let last = lin.curve.len() - 1;
    let mut reader = Bits {
        data,
        at: 0,
        acc: 0,
        count: 0,
    };
    let mut vertical = lin.predictors;
    let mut out = vec![0_u16; width * height];
    let mut row_values = vec![0_i32; width];
    for (y, row) in out.chunks_exact_mut(width).enumerate() {
        if lin.split_row == Some(y) {
            decoder = Decoder::new(&LOSSY_12_SPLIT);
            quantised = true;
        }
        for x in 0..width {
            let (category, len) = decoder.lookup[reader.peek(MAX_BITS) as usize];
            if len == 0 {
                if partial {
                    return Ok(out);
                }
                return Err(corrupt("invalid NEF prefix code"));
            }
            reader.consume(u32::from(len));
            let s = u32::from(category);
            let shift = if quantised { quantised_shift(s) } else { 0 };
            let n = s - shift;
            let diff = if s == 0 {
                0
            } else {
                let v = reader.peek(n) as i32;
                reader.consume(n);
                let coarse = if v < 1 << (n - 1) { v - (1 << n) + 1 } else { v };
                if shift == 0 {
                    coarse
                } else {
                    let half = 1 << (shift - 1);
                    if coarse < 0 {
                        (coarse << shift) - half
                    } else {
                        (coarse << shift) + half
                    }
                }
            };
            let value = if x < 2 {
                let p = &mut vertical[y & 1][x];
                *p = p.wrapping_add(diff);
                *p
            } else {
                row_values[x - 2].wrapping_add(diff)
            };
            row_values[x] = value;
            row[x] = lin.curve[value.clamp(0, last as i32) as usize];
        }
        if reader.at > data.len() + 8 {
            if partial {
                return Ok(out);
            }
            return Err(corrupt("NEF stream ends early").with_kind(crate::ErrorKind::Truncated));
        }
    }
    Ok(out)
}

/// One 16-bit word per sample in the byte order of the file, over all strips.
fn sixteen_bit_words(
    tiff: &Tiff<'_>,
    offsets: &[u64],
    counts: &[u64],
    width: usize,
    height: usize,
) -> Result<Vec<u16>> {
    let mut out = Vec::with_capacity(width * height);
    for (&offset, &len) in offsets.iter().zip(counts) {
        let data = usize::try_from(offset)
            .ok()
            .zip(usize::try_from(len).ok())
            .and_then(|(o, l)| tiff.data.get(o..o.checked_add(l)?))
            .ok_or_else(|| corrupt("strip outside the file").with_kind(crate::ErrorKind::Truncated))?;
        out.extend(data.as_chunks::<2>().0.iter().map(|c| {
            if tiff.little {
                u16::from_le_bytes(*c)
            } else {
                u16::from_be_bytes(*c)
            }
        }));
    }
    if out.len() < width * height {
        return Err(corrupt("NEF strips shorter than the image").with_kind(crate::ErrorKind::Truncated));
    }
    out.truncate(width * height);
    Ok(out)
}

/// Packed samples of little-endian files: most significant bit first inside 32-bit little-endian words.
/// Coolpix E8800: one strip of 12-bit samples most significant bit first, the even rows first and then the odd rows.
/// Told apart from the 32-bit word packing by a smoother first row and by its first two stored rows holding the same
/// colours per column.
fn interlaced_msb12(
    tiff: &Tiff<'_>,
    offsets: &[u64],
    counts: &[u64],
    width: usize,
    height: usize,
    bits: u8,
) -> Option<Vec<u16>> {
    let stride = width * 3 / 2;
    let (&[offset], &[len]) = (offsets, counts) else {
        return None;
    };
    if bits != 12 || !width.is_multiple_of(2) || len != (stride * height) as u64 {
        return None;
    }
    let data = tiff.data.get(usize::try_from(offset).ok()?..)?.get(..stride * height)?;
    let roughness = |row: &[u16]| -> u64 { row.windows(3).map(|w| u64::from(w[0].abs_diff(w[2]))).sum() };
    let mut plain = Vec::with_capacity(width);
    samples::unpack(&data[..stride], 12, false, width, &mut plain).ok()?;
    let swapped: Vec<u8> = data[..stride]
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|w| u32::from_le_bytes(*w).to_be_bytes())
        .collect();
    let mut in_words = Vec::with_capacity(width);
    samples::unpack(&swapped, 12, false, width.min(swapped.len() * 2 / 3), &mut in_words).ok()?;
    if roughness(&plain) >= roughness(&in_words)
        || !super::olympus::same_colour_rows([&data[..stride], &data[stride..2 * stride]], width)
    {
        return None;
    }
    let even_rows = height.div_ceil(2);
    let mut out = Vec::with_capacity(width * height);
    for y in 0..height {
        let stored = if y % 2 == 0 { y / 2 } else { even_rows + y / 2 };
        samples::unpack(
            &data[stored * stride..(stored + 1) * stride],
            12,
            false,
            width,
            &mut out,
        )
        .ok()?;
    }
    Some(out)
}

fn packed_in_little_words(
    tiff: &Tiff<'_>,
    offsets: &[u64],
    counts: &[u64],
    width: usize,
    height: usize,
    bits: u8,
) -> Result<Vec<u16>> {
    let mut data = Vec::new();
    for (&offset, &len) in offsets.iter().zip(counts) {
        let strip = usize::try_from(offset)
            .ok()
            .zip(usize::try_from(len).ok())
            .and_then(|(o, l)| tiff.data.get(o..o.checked_add(l)?))
            .ok_or_else(|| corrupt("strip outside the file").with_kind(crate::ErrorKind::Truncated))?;
        data.extend_from_slice(strip);
    }
    let stride = (width * usize::from(bits)).div_ceil(8);
    if data.len() < stride * height {
        return Err(corrupt("NEF strips shorter than the image").with_kind(crate::ErrorKind::Truncated));
    }
    for word in data.as_chunks_mut::<4>().0 {
        word.reverse();
    }
    let mut out = Vec::with_capacity(width * height);
    samples::unpack(&data[..stride * height], bits, false, width * height, &mut out)?;
    Ok(out)
}

fn raw_ifd<'i>(tiff: &Tiff<'_>, ifds: &'i [Ifd]) -> Option<&'i Ifd> {
    ifds.iter()
        .filter(|i| first_uint(tiff, i, 262) == Some(PHOTOMETRIC_CFA))
        .max_by_key(|i| first_uint(tiff, i, 256).unwrap_or(0) * first_uint(tiff, i, 257).unwrap_or(0))
}

/// The TIFF structure embedded in the maker note after the `Nikon\0` header.
fn maker_note<'a>(tiff: &Tiff<'a>, ifds: &[Ifd]) -> Option<Tiff<'a>> {
    let entry = ifds.iter().find_map(|i| i.get(MAKER_NOTE))?;
    let note = tiff.bytes(entry);
    if !note.starts_with(b"Nikon\0") {
        return None;
    }
    let start = entry.value_offset() + 10;
    Tiff::parse(tiff.data.get(start..)?).ok()
}

pub(super) fn decode(tiff: &Tiff<'_>, options: &DecodeOptions) -> Result<RawMosaic> {
    let ifd0 = tiff.first_ifd()?;
    let ifds = tiff.all_ifds()?;
    let raw = raw_ifd(tiff, &ifds).ok_or_else(|| unsupported("NEF without a CFA directory"))?;
    let dimension = |tag| {
        first_uint(tiff, raw, tag)
            .and_then(|v| usize::try_from(v).ok())
            .filter(|&v| v > 0 && v <= 65535)
    };
    let (Some(width), Some(height)) = (dimension(256), dimension(257)) else {
        return Err(corrupt("image size"));
    };
    options.limits.check(width as u32, height as u32, 1, 2)?;
    let bits = first_uint(tiff, raw, 258).map_or(12, |b| b.clamp(8, 16) as u8);
    let note = maker_note(tiff, &ifds);
    let note_ifd = note.as_ref().and_then(|n| n.first_ifd().ok());
    if let (Some(n), Some(i)) = (&note, &note_ifd)
        && first_uint(n, i, NEF_COMPRESSION) == Some(8)
    {
        return Err(unsupported("NEF small raw (YCbCr) is not decoded yet"));
    }
    let mut stored_width = width;
    let table = note
        .as_ref()
        .zip(note_ifd.as_ref())
        .and_then(|(n, i)| i.get(LINEARIZATION).map(|e| (n.bytes(e), n.little)));
    let mut compression = first_uint(tiff, raw, 259);
    let mut disguised = false;
    if compression == Some(NIKON_COMPRESSED) && table.is_none() {
        let (offsets, counts) = (uints(tiff, raw, 273), uints(tiff, raw, 279));
        let d100 = (width.div_ceil(10) * 16 * height) as u64;
        if let (&[_], &[len]) = (offsets.as_slice(), counts.as_slice())
            && len != d100
            && len >= ((width * height * 3).div_ceil(2)) as u64
        {
            disguised = true;
            compression = Some(1);
        }
    }
    let samples = match compression {
        Some(NIKON_COMPRESSED) => {
            let offsets = uints(tiff, raw, 273);
            let counts = uints(tiff, raw, 279);
            match table {
                None => {
                    // D100: plain 12-bit rows, ten samples in 15 bytes and a padding byte, under the compressed tag.
                    let padded = width.div_ceil(10) * 16;
                    let (&[offset], &[len]) = (offsets.as_slice(), counts.as_slice()) else {
                        return Err(unsupported("NEF marked compressed without its linearization tag"));
                    };
                    if bits != 12 || len != (padded * height) as u64 {
                        return Err(unsupported("NEF marked compressed without its linearization tag"));
                    }
                    let offset = usize::try_from(offset).map_err(|_| corrupt("strip offset"))?;
                    let data = tiff
                        .data
                        .get(offset..offset + padded * height)
                        .ok_or_else(|| corrupt("strip outside the file").with_kind(crate::ErrorKind::Truncated))?;
                    stored_width = width.div_ceil(10) * 10;
                    let mut out = Vec::with_capacity(stored_width * height);
                    for group in data.as_chunks::<16>().0 {
                        samples::unpack(&group[..15], 12, false, 10, &mut out)?;
                    }
                    out
                }
                Some((table, little)) => {
                    let lin = linearization(table, little, bits)?;
                    let (&[offset], &[len]) = (offsets.as_slice(), counts.as_slice()) else {
                        return Err(unsupported("compressed NEF in several strips"));
                    };
                    let offset = usize::try_from(offset).map_err(|_| corrupt("strip offset"))?;
                    let len = usize::try_from(len).map_err(|_| corrupt("strip length"))?;
                    let data = offset
                        .checked_add(len)
                        .map(|end| if options.partial { end.min(tiff.data.len()) } else { end })
                        .and_then(|end| tiff.data.get(offset..end))
                        .ok_or_else(|| corrupt("strip outside the file").with_kind(crate::ErrorKind::Truncated))?;
                    if width * height > len.saturating_mul(4) {
                        return Err(corrupt("NEF stream too short for its size").with_kind(crate::ErrorKind::Truncated));
                    }
                    decompress(data, width, height, bits, &lin, options.partial)?
                }
            }
        }
        Some(1) if disguised => {
            // Coolpix NRW (P330, P340, P7700, P7800): rows under the compressed tag, 16-bit big-endian words
            // holding 12-bit values shifted left by 4 (LibRaw leaves the shift in the P7700 and P7800), or packed 12-bit values most
            // significant bit first.
            let (offsets, counts) = (uints(tiff, raw, 273), uints(tiff, raw, 279));
            let (offset, len) = (
                usize::try_from(offsets[0]).unwrap_or(0),
                usize::try_from(counts[0]).unwrap_or(0),
            );
            let data = offset
                .checked_add(len)
                .and_then(|end| tiff.data.get(offset..end))
                .ok_or_else(|| corrupt("strip outside the file").with_kind(crate::ErrorKind::Truncated))?;
            if len >= width * height * 2 {
                data.as_chunks::<2>()
                    .0
                    .iter()
                    .take(width * height)
                    .map(|c| u16::from_be_bytes(*c) >> 4)
                    .collect()
            } else {
                let mut out = Vec::with_capacity(width * height);
                samples::unpack(data, 12, false, width * height, &mut out)?;
                out
            }
        }
        Some(1) => {
            let offsets = uints(tiff, raw, 273);
            let counts = uints(tiff, raw, 279);
            let whole_words = counts.iter().sum::<u64>() >= (width * height * 2) as u64;
            if whole_words && bits > 8 && offsets.len() == counts.len() {
                sixteen_bit_words(tiff, &offsets, &counts, width, height)?
            } else if let Some(rows) = interlaced_msb12(tiff, &offsets, &counts, width, height, bits) {
                rows
            } else if tiff.little && bits < 16 && offsets.len() == counts.len() {
                packed_in_little_words(tiff, &offsets, &counts, width, height, bits)?
            } else {
                dng::read_cfa_image(tiff, raw, width, height, bits, options)?
            }
        }
        c => return Err(unsupported(format!("NEF compression {c:?}"))),
    };

    let (make, model, orientation) = bayer::identity(tiff, &ifd0);
    let pattern = bayer::tiff_pattern(tiff, raw).unwrap_or([RED, GREEN, GREEN, BLUE]);
    let (black, wb) = match (&note, &note_ifd) {
        (Some(n), Some(i)) => {
            let black = match words(n, i, BLACK_LEVEL).as_slice() {
                [a, b, c, d, ..] => {
                    let scale = f64::from(1_u32 << 14u8.saturating_sub(bits).min(6));
                    bayer::black_by_colour(pattern, [*a, *b, *c, *d].map(|v| f64::from(v) / scale))
                }
                _ => match i.get(NRW_DATA).map(|e| n.bytes(e)) {
                    Some(block) if block.starts_with(b"NRW 0104") && block.len() >= NRW_BLACK_AT + 2 => {
                        let raw = [block[NRW_BLACK_AT], block[NRW_BLACK_AT + 1]];
                        [f64::from(if n.little {
                            u16::from_le_bytes(raw)
                        } else {
                            u16::from_be_bytes(raw)
                        }); 4]
                    }
                    _ => [0.0; 4],
                },
            };
            let wb = match floats(n, i, WB_RB_LEVELS).as_slice() {
                [r, b, ..] if *r > 0.0 && *b > 0.0 => Some([*r, 1.0, *b]),
                _ => None,
            };
            (black, wb)
        }
        _ => ([0.0; 4], None),
    };
    // No tag says so: LibRaw's black level of the four Coolpix NRW that store plain rows (12-bit scale).
    let black = if disguised && black.iter().all(|&v| v == 0.0) {
        [COOLPIX_PLAIN_BLACK; 4]
    } else {
        black
    };
    let max = f64::from((1_u32 << bits) - 1);
    let white = bayer::saturation(&samples, stored_width, [0, 0, height as u32, width as u32], max);
    Bayer {
        make,
        model,
        width: stored_width,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_codes_follow_the_table() {
        let decoder = Decoder::new(&LOSSY_12);
        let code = |bits: &str| {
            let v = u32::from_str_radix(bits, 2).unwrap() << (MAX_BITS - bits.len() as u32);
            decoder.lookup[v as usize]
        };
        assert_eq!(code("00"), (5, 2));
        assert_eq!(code("010"), (4, 3));
        assert_eq!(code("101"), (2, 3));
        assert_eq!(code("1110"), (1, 4));
        assert_eq!(code("11110"), (0, 5));
        assert_eq!(code("111110"), (8, 6));
    }

    #[test]
    fn split_table_drops_low_bits_of_large_differences() {
        let bits = [
            "11110".repeat(4),
            "101".to_owned() + "10100",
            "100".to_owned() + "01101",
            "11111110".to_owned(),
            "111110".to_owned() + "11",
        ]
        .concat();
        let mut data: Vec<u8> = bits
            .as_bytes()
            .chunks(8)
            .map(|c| {
                c.iter()
                    .enumerate()
                    .fold(0, |b, (i, &v)| b | (u8::from(v == b'1') << (7 - i)))
            })
            .collect();
        data.extend([0; 8]);
        let lin = Linearization {
            predictors: [[1000; 2]; 2],
            curve: (0..4096).collect(),
            lossless: false,
            split_row: Some(1),
        };
        let out = decompress(&data, 4, 2, 12, &lin, false).unwrap();
        assert_eq!(out, [1000, 1000, 1000, 1000, 1041, 926, 1041, 929]);
    }
}
