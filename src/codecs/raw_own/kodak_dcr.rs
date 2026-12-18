//! Kodak DCR compression `65000` (DCS Pro 14N, 14nx, SLR/c, SLR/n, DCS760C): every row of the CFA directory is cut
//! into blocks of up to 256 samples. A block is a bit length per sample (4 bits each, low nibble first, padded to a
//! whole byte) followed by the samples' bits, read from the least significant bit of 16-bit big-endian words; the next
//! block starts at the following 4-byte boundary of the strip. The first two samples of a block are plain values, the
//! others are differences to the sample two to the left in T.81 form (a value below half its range is negative). The
//! decoded values index the curve of tag `0x090D` of the Kodak directory (`0x8290`). Found from hex dumps (the block
//! chain ends exactly at the strip length; tag `0xFDE9` lists one offset per block) and by matching `LibRaw`'s decoded
//! samples through the inverse of that curve.

use super::{
    RawMosaic,
    bayer::{self, Bayer, GREEN, RED},
    corrupt,
    tiff::{Ifd, Tiff, first_uint, floats, uints, words},
    unsupported,
};
use crate::{Result, codecs::DecodeOptions};

const PHOTOMETRIC_CFA: u64 = 32803;
const COMPRESSION: u64 = 65000;
const KODAK_IFD: u16 = 0x8290;
const CURVE: u16 = 0x090D;
const SENSOR_AREA: [u16; 4] = [0x03EB, 0x03EC, 0x03ED, 0x03EE];
const WHITE_BALANCE: u16 = 0x03FC;
/// `WB_RGBLevels` of daylight, tungsten, fluorescent, flash, custom and auto; `WHITE_BALANCE` picks one.
const WB_LEVELS: u16 = 0x0848;
const BLOCK: usize = 256;

fn raw_ifd<'i>(tiff: &Tiff<'_>, ifds: &'i [Ifd]) -> Option<&'i Ifd> {
    ifds.iter()
        .filter(|i| first_uint(tiff, i, 262) == Some(PHOTOMETRIC_CFA) && first_uint(tiff, i, 259) == Some(COMPRESSION))
        .max_by_key(|i| first_uint(tiff, i, 256).unwrap_or(0) * first_uint(tiff, i, 257).unwrap_or(0))
}

pub(super) fn is_dcr(tiff: &Tiff<'_>) -> bool {
    tiff.all_ifds().is_ok_and(|ifds| raw_ifd(tiff, &ifds).is_some())
}

fn kodak_ifd(tiff: &Tiff<'_>, ifds: &[Ifd]) -> Option<Ifd> {
    let offset = ifds.iter().find_map(|i| first_uint(tiff, i, KODAK_IFD))?;
    tiff.ifd_at(offset).ok()
}

/// The sensor image inside the stored rows (`SensorLeftBorder`, `SensorTopBorder`, `SensorImageWidth`,
/// `SensorImageHeight`) as x, y, width, height.
fn sensor_crop(tiff: &Tiff<'_>, kodak: &Ifd, width: usize, height: usize) -> Option<[u32; 4]> {
    let [x, y, w, h] = SENSOR_AREA.map(|tag| first_uint(tiff, kodak, tag).and_then(|v| u32::try_from(v).ok()));
    let crop = [x?, y?, w?, h?];
    (crop[2] > 0 && crop[3] > 0 && crop[0] + crop[2] <= width as u32 && crop[1] + crop[3] <= height as u32)
        .then_some(crop)
}

/// Least significant bit first over 16-bit big-endian words; reads past the end as zeros.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    acc: u64,
    count: u32,
}

impl Bits<'_> {
    fn take(&mut self, n: u32) -> u32 {
        while self.count < n {
            let word = [self.data.get(self.at), self.data.get(self.at + 1)].map(|b| b.copied().unwrap_or(0));
            self.acc |= u64::from(u16::from_be_bytes(word)) << self.count;
            self.at += 2;
            self.count += 16;
        }
        let v = (self.acc & ((1 << n) - 1)) as u32;
        self.acc >>= n;
        self.count -= n;
        v
    }
}

/// Byte offset of every row in the strip, from the block headers alone.
fn row_starts(data: &[u8], width: usize, height: usize) -> Result<Vec<usize>> {
    let mut starts = Vec::with_capacity(height);
    let mut at = 0_usize;
    for _ in 0..height {
        starts.push(at);
        for n in (0..width).step_by(BLOCK).map(|x| BLOCK.min(width - x)) {
            let header = data
                .get(at..at + n.div_ceil(2))
                .ok_or_else(|| corrupt("DCR block outside the strip"))?;
            let bits: usize = header
                .iter()
                .map(|&b| usize::from(b & 15) + usize::from(b >> 4))
                .sum::<usize>()
                - if n % 2 == 1 { usize::from(header[n / 2] >> 4) } else { 0 };
            at = (at + n.div_ceil(2) + bits.div_ceil(8)).next_multiple_of(4);
        }
    }
    if at > data.len() {
        return Err(corrupt("DCR blocks run past the strip"));
    }
    Ok(starts)
}

fn decode_row(data: &[u8], mut at: usize, curve: &[u16], row: &mut [u16]) {
    let last = curve.len() - 1;
    let width = row.len();
    let mut lengths = [0_u8; BLOCK];
    for x0 in (0..width).step_by(BLOCK) {
        let n = BLOCK.min(width - x0);
        let header = &data[at..at + n.div_ceil(2)];
        for (i, len) in lengths[..n].iter_mut().enumerate() {
            *len = if i % 2 == 0 {
                header[i / 2] & 15
            } else {
                header[i / 2] >> 4
            };
        }
        at += n.div_ceil(2);
        let mut bits = Bits {
            data,
            at,
            acc: 0,
            count: 0,
        };
        let mut values = [0_i32; BLOCK];
        let mut total = 0_usize;
        for i in 0..n {
            let len = u32::from(lengths[i]);
            total += len as usize;
            let raw = if len == 0 { 0 } else { bits.take(len) as i32 };
            values[i] = if i < 2 {
                raw
            } else {
                let diff = if len > 0 && raw < 1 << (len - 1) {
                    raw - (1 << len) + 1
                } else {
                    raw
                };
                values[i - 2].wrapping_add(diff)
            };
            row[x0 + i] = curve[values[i].clamp(0, last as i32) as usize];
        }
        at = (at + total.div_ceil(8)).next_multiple_of(4);
    }
}

/// Multipliers of the as-shot setting: the green level over the red and blue levels.
fn white_balance(tiff: &Tiff<'_>, kodak: &Ifd) -> Option<[f64; 3]> {
    let setting = u16::try_from(first_uint(tiff, kodak, WHITE_BALANCE)?)
        .ok()
        .filter(|&s| s <= 5)?;
    let levels = floats(tiff, kodak, WB_LEVELS + setting);
    let &[r, g, b] = levels.as_slice() else { return None };
    (r > 0.0 && g > 0.0 && b > 0.0).then(|| [g / r, 1.0, g / b])
}

pub(super) fn decode(tiff: &Tiff<'_>, options: &DecodeOptions) -> Result<RawMosaic> {
    let ifds = tiff.all_ifds()?;
    let raw = raw_ifd(tiff, &ifds).ok_or_else(|| unsupported("Kodak DCR without a compressed CFA directory"))?;
    let dimension = |tag| {
        first_uint(tiff, raw, tag)
            .and_then(|v| usize::try_from(v).ok())
            .filter(|&v| v > 0 && v <= 65535)
    };
    let (Some(width), Some(height)) = (dimension(256), dimension(257)) else {
        return Err(corrupt("image size"));
    };
    options.limits.check(width as u32, height as u32, 1, 2)?;
    let kodak = kodak_ifd(tiff, &ifds);
    let curve = kodak
        .as_ref()
        .map(|k| words(tiff, k, CURVE))
        .filter(|c| c.len() >= 2)
        .ok_or_else(|| unsupported("Kodak DCR without its curve (0x090D)"))?;
    let (&[offset], &[count]) = (uints(tiff, raw, 273).as_slice(), uints(tiff, raw, 279).as_slice()) else {
        return Err(unsupported("Kodak DCR in several strips"));
    };
    let data = usize::try_from(offset)
        .ok()
        .zip(usize::try_from(count).ok())
        .and_then(|(o, c)| tiff.data.get(o..o.checked_add(c)?))
        .ok_or_else(|| corrupt("strip outside the file").with_kind(crate::ErrorKind::Truncated))?;
    let starts = row_starts(data, width, height)?;
    let mut samples = vec![0_u16; width * height];
    crate::threading::for_each_chunk_mut(&mut samples, width * 64, options.threads, |band, rows| {
        for (i, row) in rows.chunks_exact_mut(width).enumerate() {
            decode_row(data, starts[band * 64 + i], &curve, row);
        }
    });
    let (make, model, orientation) = bayer::identity(tiff, &tiff.first_ifd()?);
    let white = f64::from(curve.iter().copied().max().unwrap_or(u16::MAX));
    Bayer {
        make,
        model,
        width,
        height,
        bits: (u32::BITS - (white as u32).leading_zeros()).max(8) as u8,
        samples,
        pattern: bayer::tiff_pattern(tiff, raw).unwrap_or([GREEN, RED, bayer::BLUE, GREEN]),
        active: [0, 0, height as u32, width as u32],
        crop: kodak.as_ref().and_then(|k| sensor_crop(tiff, k, width, height)),
        black: [0.0; 4],
        white,
        wb: kodak.as_ref().and_then(|k| white_balance(tiff, k)),
        orientation,
    }
    .into_mosaic()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One block of `values` with the given lengths: nibbles low first, fields from the low bit of big-endian words.
    fn block(lengths: &[u8], fields: &[u32]) -> Vec<u8> {
        let mut out: Vec<u8> = lengths
            .chunks(2)
            .map(|p| p[0] | p.get(1).map_or(0, |h| h << 4))
            .collect();
        let mut words = [0_u16; 8];
        let mut bit = 0;
        for (&len, &field) in lengths.iter().zip(fields) {
            for k in 0..u32::from(len) {
                words[bit / 16] |= (((field >> k) & 1) as u16) << (bit % 16);
                bit += 1;
            }
        }
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
        out.extend(&bytes[..bit.div_ceil(8)]);
        out.resize(out.len().next_multiple_of(4), 0);
        out
    }

    #[test]
    fn blocks_hold_two_values_then_differences_two_to_the_left() {
        let row = block(&[10, 10, 2, 4, 0], &[700, 650, 2, 5, 0]);
        let data = [row.clone(), row].concat();
        let curve: Vec<u16> = (0..1024).map(|v| v * 3).collect();
        let starts = row_starts(&data, 5, 2).unwrap();
        assert_eq!(starts, [0, data.len() / 2]);
        let mut out = [0_u16; 5];
        decode_row(&data, starts[1], &curve, &mut out);
        assert_eq!(out, [700, 650, 702, 640, 702].map(|v| v * 3));
    }
}
