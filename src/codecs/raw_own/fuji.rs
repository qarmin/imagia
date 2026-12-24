//! Fujifilm RAF: a big-endian header (`FUJIFILMCCD-RAW`, offsets at byte 84 to the JPEG preview, the tag directory and
//! the sensor data), a directory of (tag, size, value) records and the sensor section. Newer files hold a little TIFF in
//! the sensor section whose `0xF000` directory gives the size (`0xF001`, `0xF002`), bits (`0xF003`), data offset and
//! length (`0xF007`, `0xF008`; 16-bit words, or 12-bit samples packed least significant bits first, or 14-bit samples
//! most significant bit first in little-endian 32-bit words, by the length), black levels (`0xF00A`) and the as-shot white balance in green, red, blue order
//! (`0xF00E`); older files put 16-bit samples (big or little-endian, the order that keeps them within 14 bits) at the
//! start of the section and their size in record `0x0100`. The colour filter pattern is record `0x0131` read backwards
//! (6x6 for X-Trans); files without it whose record `0x0121` differs from the raw size are `SuperCCD` sensors sized by it (`superccd.rs`), those with a
//! non-zero `0x0122` (`SuperCCD` SR) are refused. Crop origin and size are records `0x0110` and `0x0111`. Derived from
//! hex analysis of sample files; checked against `LibRaw` output. The compressed variants are not decoded.

use super::{
    Cfa, RawMosaic, SensorLayout, corrupt, samples, superccd,
    tiff::{Tiff, first_uint, uints},
    unsupported,
};
use crate::{Result, codecs::DecodeOptions};

const RAW_SIZE: u16 = 0x0100;
const CROP_ORIGIN: u16 = 0x0110;
const CROP_SIZE: u16 = 0x0111;
const SUPER_CCD_SIZE: u16 = 0x0121;
const SUPER_CCD_SR: u16 = 0x0122;
const PATTERN: u16 = 0x0131;
const OLD_WB: u16 = 0x2FF0;

fn be32(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(crate::slices::part(b, at, 4)?.try_into().ok()?) as usize)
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
    let count = width * height;
    let data = section
        .get(offset..offset.saturating_add(len).min(section.len()))
        .ok_or_else(|| corrupt("RAF data outside the file").with_kind(crate::ErrorKind::Truncated))?;
    let mut samples = Vec::with_capacity(count);
    match bits {
        _ if len >= count * 2 => {
            let data = data
                .get(..count * 2)
                .ok_or_else(|| corrupt("RAF data outside the file").with_kind(crate::ErrorKind::Truncated))?;
            samples.extend(data.as_chunks::<2>().0.iter().map(|c| {
                if tiff.little {
                    u16::from_le_bytes(*c)
                } else {
                    u16::from_be_bytes(*c)
                }
            }));
        }
        12 if len >= count * 3 / 2 => samples::unpack_low_first(data, count, &mut samples),
        14 if len >= count * 7 / 4 => {
            let swapped: Vec<u8> = data
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|w| [w[3], w[2], w[1], w[0]])
                .collect();
            samples::unpack(&swapped, 14, false, count, &mut samples)?;
        }
        _ => return Err(unsupported("Fujifilm compressed RAF is not decoded yet")),
    }
    if samples.len() != count {
        return Err(corrupt("RAF data outside the file").with_kind(crate::ErrorKind::Truncated));
    }
    let black = uints(&tiff, &ifd, 0xF00A).iter().map(|&v| v as f64).collect();
    let wb = match uints(&tiff, &ifd, 0xF00E).as_slice() {
        [g, r, b, ..] if *g > 0 && *r > 0 && *b > 0 => Some([*r as f64, *g as f64, *b as f64]),
        _ => None,
    };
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
    let above_14_bits = |read: fn([u8; 2]) -> u16| {
        data.as_chunks::<2>()
            .0
            .iter()
            .step_by(7)
            .filter(|&&c| read(c) > 0x3FFF)
            .count()
    };
    let read: fn([u8; 2]) -> u16 = if above_14_bits(u16::from_le_bytes) < above_14_bits(u16::from_be_bytes) {
        u16::from_le_bytes
    } else {
        u16::from_be_bytes
    };
    Ok(Section {
        width,
        height,
        bits: 14,
        samples: data.as_chunks::<2>().0.iter().map(|&c| read(c)).collect(),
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
    let offset = |at| be32(bytes, at).ok_or_else(|| corrupt("short RAF header").with_kind(crate::ErrorKind::BadHeader));
    let (dir_at, dir_len, data_at, data_len) = (offset(92)?, offset(96)?, offset(100)?, offset(104)?);
    let recs = records(bytes, dir_at, dir_len);
    let record = |tag: u16| recs.iter().find(|(t, _)| *t == tag).map(|(_, v)| *v);
    let section = bytes
        .get(data_at..data_at.saturating_add(data_len).min(bytes.len()))
        .ok_or_else(|| corrupt("RAF sensor section outside the file").with_kind(crate::ErrorKind::Truncated))?;
    let mut s = if section.starts_with(b"II*\0") || section.starts_with(b"MM\0*") {
        tiff_section(section, options)?
    } else {
        plain_section(section, record(RAW_SIZE).and_then(be16_pair), options)?
    };
    let pattern = match record(PATTERN) {
        Some(p) if p.len() == 36 && p.iter().all(|&c| c <= 2) => Some(p.iter().rev().copied().collect::<Vec<u8>>()),
        _ => None,
    };
    let super_ccd = match (&pattern, record(SUPER_CCD_SIZE).and_then(be16_pair)) {
        (None, Some(size)) if record(RAW_SIZE).and_then(be16_pair) != Some(size) => {
            superccd::layout(size.0, size.1, s.width as u32, s.height as u32)
        }
        _ => None,
    };
    let full = [0, 0, s.height as u32, s.width as u32];
    let mut phase_unknown = false;
    let (cfa, layout, active_area) = match (pattern, super_ccd) {
        (Some(pattern), _) => {
            let (rows, cols, pattern) = if (0..36).all(|i| pattern[i] == pattern[(i / 6 % 2) * 6 + i % 2]) {
                (2, 2, vec![pattern[0], pattern[1], pattern[6], pattern[7]])
            } else {
                (6, 6, pattern)
            };
            (Cfa { rows, cols, pattern }, SensorLayout::Rectangular, full)
        }
        (None, Some(_)) if record(SUPER_CCD_SR).is_some_and(|v| v.iter().any(|&b| b != 0)) => {
            return Err(unsupported("Fujifilm SuperCCD SR (two photodiodes per site)"));
        }
        (None, Some((interleaved, active))) => (
            superccd::stored_cfa(interleaved),
            SensorLayout::Diagonal { interleaved },
            active,
        ),
        (None, None) => {
            phase_unknown = true;
            (bayer_by_green_sites(&s), SensorLayout::Rectangular, full)
        }
    };
    let max = f64::from((1_u32 << s.bits) - 1);
    let (black_repeat, black) = match s.black.len() {
        36 => ([6, 6], core::mem::take(&mut s.black)),
        4 => ([2, 2], core::mem::take(&mut s.black)),
        1 => ([1, 1], core::mem::take(&mut s.black)),
        _ => ([1, 1], vec![0.0]),
    };
    let [top, left, bottom, right] = active_area;
    let crop = match (
        record(CROP_ORIGIN).and_then(be16_pair),
        record(CROP_SIZE).and_then(be16_pair),
    ) {
        (Some((top, left)), Some((h, w)))
            if w > 0 && h > 0 && (left + w) as usize <= s.width && (top + h) as usize <= s.height =>
        {
            [left, top, w, h]
        }
        _ => [0, 0, right - left, bottom - top],
    };
    let crop = match layout {
        SensorLayout::Rectangular => crop,
        SensorLayout::Diagonal { .. } => [0, 0, right - left, bottom - top],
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
    let mut mosaic = RawMosaic {
        make: make.to_owned(),
        model,
        width: s.width as u32,
        height: s.height as u32,
        planes: 1,
        bits: s.bits,
        samples: s.samples,
        cfa: Some(cfa),
        active_area,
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
        previews: super::mosaic::Previews::default(),
        layout,
        opcode_list1: Vec::new(),
        opcode_list2: Vec::new(),
        opcode_list3: Vec::new(),
        orientation: 1,
        default_scale: [1.0, 1.0],
    };
    if phase_unknown {
        choose_red_and_blue(&mut mosaic, preview(bytes), options.limits)?;
    }
    Ok(mosaic)
}

/// A Bayer pattern whose green sites are the checkerboard class with the smaller difference to the diagonal neighbour
/// (green next to green, against red next to blue); red and blue are told apart later by [`choose_red_and_blue`].
fn bayer_by_green_sites(s: &Section) -> Cfa {
    let (w, h) = (s.width, s.height);
    let mut sums = [0_u64; 2];
    for y in (h / 4..3 * h / 4).step_by(3) {
        for x in (w / 4..3 * w / 4).step_by(3) {
            let (a, b) = (s.samples[y * w + x], s.samples[(y + 1) * w + x + 1]);
            sums[(x + y) % 2] += u64::from(a.abs_diff(b));
        }
    }
    let pattern = if sums[0] <= sums[1] {
        vec![1, 0, 2, 1]
    } else {
        vec![0, 1, 1, 2]
    };
    Cfa {
        rows: 2,
        cols: 2,
        pattern,
    }
}

/// Swaps red and blue when that brings the sensor colours closer to the embedded JPEG's.
fn choose_red_and_blue(mosaic: &mut RawMosaic, jpeg: Option<&[u8]>, limits: crate::Limits) -> Result<()> {
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let jpeg = jpeg.ok_or_else(|| unsupported("RAF without a colour pattern record or a preview"))?;
    let error = |m: &RawMosaic| {
        super::preview_fit::colour_error(m, jpeg, &identity, limits)
            .ok_or_else(|| unsupported("RAF without a colour pattern record: the preview does not match"))
    };
    let as_guessed = error(mosaic)?;
    let Some(cfa) = mosaic.cfa.as_mut() else {
        return Ok(());
    };
    let guessed = cfa.pattern.clone();
    cfa.pattern = guessed.iter().map(|&c| 2 - c).collect();
    if error(mosaic)? > as_guessed
        && let Some(cfa) = mosaic.cfa.as_mut()
    {
        cfa.pattern = guessed;
    }
    Ok(())
}
