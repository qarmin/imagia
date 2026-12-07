//! Fujifilm RAF: a big-endian header (`FUJIFILMCCD-RAW`, offsets at byte 84 to the JPEG preview, the tag directory and
//! the sensor data), a directory of (tag, size, value) records and the sensor section. Newer files hold a little TIFF in
//! the sensor section whose `0xF000` directory gives the size (`0xF001`, `0xF002`), bits (`0xF003`), data offset and
//! length (`0xF007`, `0xF008`), black levels (`0xF00A`) and the as-shot white balance in green, red, blue order
//! (`0xF00E`); older files put 16-bit big-endian samples at the start of the section and their size in record
//! `0x0100`. The colour filter pattern is record `0x0131` read backwards (6x6 for X-Trans), crop origin and size are
//! records `0x0110` and `0x0111`. Derived from hex analysis of sample files; checked against LibRaw output. The
//! compressed variants are not decoded.

use super::tiff::{Tiff, first_uint, uints};
use super::{Cfa, RawMosaic, corrupt, samples, unsupported};
use crate::Result;
use crate::codecs::DecodeOptions;

const RAW_SIZE: u16 = 0x0100;
const CROP_ORIGIN: u16 = 0x0110;
const CROP_SIZE: u16 = 0x0111;
const PATTERN: u16 = 0x0131;
const BAYER_LAYOUT: u16 = 0x0130;
/// Plain sections are 14-bit; the S200EXR stores little-endian words, the others big-endian, told apart by which order
/// leaves fewer samples above 14 bits.
const MAX_14_BIT: u16 = 16383;
const ROUGH_DISTANCE: u64 = 400;
const OLD_WB: u16 = 0x2FF0;

fn be32(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}

fn be16_pair(v: &[u8]) -> Option<(u32, u32)> {
    match v {
        [a, b, c, d] => Some((
            u32::from(u16::from_be_bytes([*a, *b])),
            u32::from(u16::from_be_bytes([*c, *d])),
        )),
        _ => None,
    }
}

/// The records of the header directory as (tag, value) pairs.
fn records(bytes: &[u8], at: usize, len: usize) -> Vec<(u16, &[u8])> {
    let Some(dir) = bytes.get(at..at.saturating_add(len)) else {
        return Vec::new();
    };
    let count = be32(dir, 0).unwrap_or(0);
    let mut out = Vec::new();
    let mut p = 4;
    for _ in 0..count.min(4096) {
        let Some(head) = dir.get(p..p + 4) else { break };
        let tag = u16::from_be_bytes([head[0], head[1]]);
        let size = usize::from(u16::from_be_bytes([head[2], head[3]]));
        let Some(value) = dir.get(p + 4..p + 4 + size) else {
            break;
        };
        out.push((tag, value));
        p += 4 + size;
    }
    out
}

struct Section {
    width: usize,
    height: usize,
    bits: u8,
    samples: Vec<u16>,
    black: Vec<f64>,
    wb: Option<[f64; 3]>,
}

/// The S1, SL1000 and HS10 have the same length as packed data but hold something else: next to the packed samples of the
/// other bodies (mean distance to the same colour two columns left 14 to 90) theirs come out at over 1100.
fn is_rough(samples: &[u16], width: usize, height: usize) -> bool {
    let start = height / 2 * width;
    let rows = &samples[start..(start + 128 * width).min(samples.len())];
    let total: u64 = rows.windows(3).map(|w| u64::from(w[0].abs_diff(w[2]))).sum();
    total > rows.len() as u64 * ROUGH_DISTANCE
}

fn tiff_section(section: &[u8], options: &DecodeOptions) -> Result<Section> {
    let tiff = Tiff::parse(section)?;
    let ifd0 = tiff.first_ifd()?;
    let sub = ifd0
        .get(0xF000)
        .and_then(|e| tiff.uints(e).first().copied())
        .ok_or_else(|| corrupt("RAF sensor section without its directory"))?;
    let ifd = tiff.ifd_at(sub)?;
    let value = |tag| first_uint(&tiff, &ifd, tag).and_then(|v| usize::try_from(v).ok());
    let (Some(width), Some(height)) = (value(0xF001), value(0xF002)) else {
        return Err(corrupt("RAF sensor size"));
    };
    if width == 0 || height == 0 || width > 65535 || height > 65535 {
        return Err(corrupt("RAF sensor size"));
    }
    options.limits.check(width as u32, height as u32, 1, 2)?;
    let bits = value(0xF003).unwrap_or(14).clamp(8, 16) as u8;
    let offset = value(0xF007).ok_or_else(|| corrupt("RAF data offset"))?;
    let len = value(0xF008).ok_or_else(|| corrupt("RAF data length"))?;
    let black = uints(&tiff, &ifd, 0xF00A).iter().map(|&v| v as f64).collect();
    let wb = match uints(&tiff, &ifd, 0xF00E).as_slice() {
        [g, r, b, ..] if *g > 0 && *r > 0 && *b > 0 => Some([*r as f64, *g as f64, *b as f64]),
        _ => None,
    };
    let packed = (width * height * 3).div_ceil(2);
    if bits == 12 && (packed..width * height * 2).contains(&len) {
        let data = offset
            .checked_add(packed)
            .and_then(|end| section.get(offset..end))
            .ok_or_else(|| corrupt("RAF data outside the file"))?;
        let mut samples = Vec::with_capacity(width * height);
        samples::unpack_low_first(data, width * height, &mut samples);
        if is_rough(&samples, width, height) {
            return Err(unsupported("Fujifilm compressed RAF is not decoded yet"));
        }
        return Ok(Section {
            width,
            height,
            bits,
            samples,
            black,
            wb,
        });
    }
    if len < width * height * 2 {
        return Err(unsupported("Fujifilm compressed RAF is not decoded yet"));
    }
    let data = offset
        .checked_add(width * height * 2)
        .and_then(|end| section.get(offset..end))
        .ok_or_else(|| corrupt("RAF data outside the file"))?;
    let samples = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| {
            if tiff.little {
                u16::from_le_bytes(*c)
            } else {
                u16::from_be_bytes(*c)
            }
        })
        .collect();
    Ok(Section {
        width,
        height,
        bits,
        samples,
        black,
        wb,
    })
}

fn plain_section(section: &[u8], size: Option<(u32, u32)>, options: &DecodeOptions) -> Result<Section> {
    let (height, width) = size.ok_or_else(|| corrupt("RAF without a raw size record"))?;
    let (width, height) = (width as usize, height as usize);
    if width == 0 || height == 0 {
        return Err(corrupt("RAF sensor size"));
    }
    options.limits.check(width as u32, height as u32, 1, 2)?;
    let data = section
        .get(..width * height * 2)
        .ok_or_else(|| unsupported("Fujifilm RAF with packed or compressed data"))?;
    let words = data.as_chunks::<2>().0;
    let above = |order: fn([u8; 2]) -> u16| words.iter().step_by(7).filter(|&&c| order(c) > MAX_14_BIT).count();
    let word = if above(u16::from_le_bytes) < above(u16::from_be_bytes) {
        u16::from_le_bytes
    } else {
        u16::from_be_bytes
    };
    Ok(Section {
        width,
        height,
        bits: 14,
        samples: data.as_chunks::<2>().0.iter().map(|c| word(*c)).collect(),
        black: Vec::new(),
        wb: None,
    })
}

/// The JPEG rendering the header points at (offset and length at bytes 84 and 88). Its own EXIF holds the orientation,
/// which the JPEG decoder does not apply here, so the picture is returned as stored.
pub(super) fn preview(bytes: &[u8]) -> Option<&[u8]> {
    let (at, len) = (be32(bytes, 84)?, be32(bytes, 88)?);
    bytes
        .get(at..at.checked_add(len)?)
        .filter(|j| j.starts_with(&[0xFF, 0xD8]))
}

pub(super) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<RawMosaic> {
    let offset = |at| be32(bytes, at).ok_or_else(|| corrupt("short RAF header"));
    let (dir_at, dir_len, data_at, data_len) = (offset(92)?, offset(96)?, offset(100)?, offset(104)?);
    let recs = records(bytes, dir_at, dir_len);
    let record = |tag: u16| recs.iter().find(|(t, _)| *t == tag).map(|(_, v)| *v);
    let section = bytes
        .get(data_at..data_at.saturating_add(data_len).min(bytes.len()))
        .ok_or_else(|| corrupt("RAF sensor section outside the file"))?;
    let mut s = if section.starts_with(b"II*\0") || section.starts_with(b"MM\0*") {
        tiff_section(section, options)?
    } else {
        plain_section(section, record(RAW_SIZE).and_then(be16_pair), options)?
    };
    let (rows, cols, pattern) = match (record(PATTERN), record(BAYER_LAYOUT)) {
        (Some(p), _) if p.len() == 36 && p.iter().all(|&c| c <= 2) => {
            let pattern: Vec<u8> = p.iter().rev().copied().collect();
            if (0..36).all(|i| pattern[i] == pattern[(i / 6 % 2) * 6 + i % 2]) {
                (2, 2, vec![pattern[0], pattern[1], pattern[6], pattern[7]])
            } else {
                (6, 6, pattern)
            }
        }
        (None, Some(&[a, b, c, d])) if [a, b, c, d].iter().all(|v| (8..=11).contains(v)) => {
            (2, 2, [a, b, c, d].map(|v| [2, 1, 0, 1][usize::from(v - 8)]).to_vec())
        }
        _ => return Err(unsupported("RAF without a colour pattern record")),
    };
    let max = f64::from((1_u32 << s.bits) - 1);
    let (black_repeat, black) = match s.black.len() {
        36 => ([6, 6], std::mem::take(&mut s.black)),
        4 => ([2, 2], std::mem::take(&mut s.black)),
        1 => ([1, 1], std::mem::take(&mut s.black)),
        _ => ([1, 1], vec![0.0]),
    };
    let crop = match (
        record(CROP_ORIGIN).and_then(be16_pair),
        record(CROP_SIZE).and_then(be16_pair),
    ) {
        (Some((top, left)), Some((h, w)))
            if w > 0 && h > 0 && (left + w) as usize <= s.width && (top + h) as usize <= s.height =>
        {
            [left, top, w, h]
        }
        _ => [0, 0, s.width as u32, s.height as u32],
    };
    let wb = s.wb.or_else(|| match record(OLD_WB) {
        Some(v) if v.len() >= 8 => {
            let w = |i: usize| f64::from(u16::from_be_bytes([v[2 * i], v[2 * i + 1]]));
            Some([w(1), w(0), w(3)])
        }
        _ => None,
    });
    let as_shot_neutral = match wb {
        Some([r, g, b]) if r > 0.0 && g > 0.0 && b > 0.0 => vec![g / r, 1.0, g / b],
        _ => Vec::new(),
    };
    let (model, make) = (String::from_utf8_lossy(bytes.get(28..60).unwrap_or(&[])), "Fujifilm");
    let model = model.trim_end_matches('\0').trim().to_owned();
    if s.samples.len() != s.width * s.height {
        return Err(corrupt("RAF sample count"));
    }
    Ok(RawMosaic {
        make: make.to_owned(),
        model,
        width: s.width as u32,
        height: s.height as u32,
        planes: 1,
        bits: s.bits,
        samples: s.samples,
        cfa: Some(Cfa { rows, cols, pattern }),
        active_area: [0, 0, s.height as u32, s.width as u32],
        crop,
        black_repeat,
        black,
        black_delta_h: Vec::new(),
        black_delta_v: Vec::new(),
        white: vec![max],
        calibrations: Vec::new(),
        analog_balance: Vec::new(),
        as_shot_neutral,
        as_shot_white_xy: None,
        preview_matrix: None,
        opcode_list2: Vec::new(),
        opcode_list3: Vec::new(),
        orientation: 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooth_samples_are_packed_data_and_noise_is_not() {
        let smooth: Vec<u16> = (0..64 * 256).map(|i| 1000 + (i % 7) as u16 * 10).collect();
        assert!(!is_rough(&smooth, 64, 256));
        let noise: Vec<u16> = (0..64 * 256_u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 20) as u16 & 0xFFF).collect();
        assert!(is_rough(&noise, 64, 256));
    }
}
