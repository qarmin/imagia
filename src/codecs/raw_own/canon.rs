//! Canon CR2: a TIFF whose fourth directory holds the sensor data as one lossless JPEG (T.81 process 14) stream, cut
//! into vertical slices (`0xC640`: count minus one, slice width, last slice width). The maker note (a plain IFD) gives
//! the sensor borders (`SensorInfo`, `0x00E0`) and the colour data block (`0x4001`) with the as-shot white balance and,
//! for newer bodies, black and white levels. Layout from Laurent Clévy's "Inside the Canon RAW format version 2" and
//! the `ExifTool` Canon tag tables; values checked against sample files.

use super::{
    RawMosaic,
    bayer::{self, Bayer, Pattern},
    corrupt,
    samples::frame_header,
    tiff::{Ifd, Tiff, uints, words},
};
use crate::{Result, codecs::DecodeOptions};

const MAKER_NOTE: u16 = 37500;
const SENSOR_INFO: u16 = 0x00E0;
pub(super) const COLOR_DATA: u16 = 0x4001;
const SLICES: u16 = 0xC640;

/// Strip offset and length of a directory with a single strip.
fn single_strip<'a>(tiff: &Tiff<'a>, ifd: &Ifd) -> Option<&'a [u8]> {
    let offsets = uints(tiff, ifd, 273);
    let counts = uints(tiff, ifd, 279);
    let (&[offset], &[len]) = (offsets.as_slice(), counts.as_slice()) else {
        return None;
    };
    let offset = usize::try_from(offset).ok()?;
    tiff.data.get(offset..offset.checked_add(usize::try_from(len).ok()?)?)
}

/// The directory holding the lossless JPEG sensor stream, with the stream.
fn raw_ifd<'a, 'i>(tiff: &Tiff<'a>, ifds: &'i [Ifd]) -> Option<(&'i Ifd, &'a [u8])> {
    ifds.iter()
        .filter_map(|ifd| {
            let data = single_strip(tiff, ifd)?;
            let (marker, w, h, c) = frame_header(data)?;
            (marker == 0xC3).then_some((w * h * c, ifd, data))
        })
        .max_by_key(|&(n, ..)| n)
        .map(|(_, ifd, data)| (ifd, data))
}

/// Component sampling factors of the frame header, to reject the YCbCr sRAW and mRAW variants.
fn subsampled(data: &[u8]) -> bool {
    let mut at = 2;
    while let Some(&[0xFF, marker, hi, lo]) = data.get(at..at + 4) {
        let len = usize::from(u16::from_be_bytes([hi, lo]));
        if marker == 0xC3 {
            let count = usize::from(data.get(at + 9).copied().unwrap_or(0));
            return (0..count).any(|c| data.get(at + 11 + 3 * c).is_some_and(|&s| s != 0x11));
        }
        at += 2 + len;
    }
    false
}

struct ColorData {
    wb: Option<[f64; 3]>,
    /// Black per colour (red, green, green, blue) and specular white, when the version has them.
    levels: Option<([f64; 4], f64)>,
}

/// Index of `WB_RGGBLevelsAsShot` and candidate (black, white) indices per colour data layout, from the `ExifTool`
/// `ColorData1` to `ColorData8` tables.
fn layout(version: i16, count: usize) -> (Option<usize>, &'static [(usize, usize)]) {
    match (count, version) {
        (582, _) => (Some(25), &[]),
        (653, _) => (Some(34), &[]),
        (_, 1) => (Some(63), &[(196, 0)]),
        (_, 2..=9) => (Some(63), &[(692, 697), (715, 720), (719, 724)]),
        (_, -4 | -3) => (Some(71), &[(264, 662), (333, 1386)]),
        (_, 10 | 11) => (Some(63), &[(479, 484), (504, 509), (728, 733)]),
        (_, 12..=15) => (Some(63), &[(556, 561), (778, 783)]),
        (_, 16..=19) => (Some(71), &[]),
        (_, 32 | 33) => (Some(85), &[]),
        (_, 34 | 48 | 64..=67) => (Some(105), &[]),
        _ => (None, &[]),
    }
}

fn color_data(words: &[u16], bits: u8, measured: Option<f64>) -> ColorData {
    let Some(&first) = words.first() else {
        return ColorData { wb: None, levels: None };
    };
    let (wb_at, candidates) = layout(first as i16, words.len());
    let wb = wb_at.and_then(|i| words.get(i..i + 4)).and_then(|l| {
        let [r, g1, g2, b] = [l[0], l[1], l[2], l[3]].map(|v| f64::from(v as i16));
        (r > 0.0 && g1 > 0.0 && g2 > 0.0 && b > 0.0).then(|| [r, f64::midpoint(g1, g2), b])
    });
    let max = f64::from((1_u32 << bits) - 1);
    let levels = candidates.iter().find_map(|&(black_at, white_at)| {
        let black: [f64; 4] = words
            .get(black_at..black_at + 4)?
            .iter()
            .map(|&v| f64::from(v))
            .collect::<Vec<_>>()
            .try_into()
            .ok()?;
        let (low, high) = black
            .iter()
            .fold((f64::MAX, 0.0_f64), |(l, h), &v| (l.min(v), h.max(v)));
        let mean = black.iter().sum::<f64>() / 4.0;
        let plausible = low >= 1.0 && high < max / 4.0 && high - low <= 64.0;
        let agrees = measured.is_none_or(|m| (m - mean).abs() <= 16.0);
        if !(plausible && agrees) {
            return None;
        }
        let white = (white_at != 0)
            .then(|| words.get(white_at).map(|&v| f64::from(v)))
            .flatten()
            .filter(|&w| w > high * 2.0 && w <= max)
            .unwrap_or(max);
        Some((black, white))
    });
    ColorData { wb, levels }
}

pub(super) fn decode(tiff: &Tiff<'_>, options: &DecodeOptions) -> Result<RawMosaic> {
    let ifd0 = tiff.first_ifd()?;
    let ifds = tiff.all_ifds()?;
    let (raw, stream) = raw_ifd(tiff, &ifds).ok_or_else(|| corrupt("no lossless JPEG sensor data"))?;
    let (_, fw, fh, fc) =
        frame_header(stream).ok_or_else(|| corrupt("no JPEG frame header").with_kind(crate::ErrorKind::BadHeader))?;
    if subsampled(stream) {
        options.limits.check(fw as u32, fh as u32, 3, 2)?;
        let version = ifds
            .iter()
            .find_map(|i| i.get(MAKER_NOTE))
            .and_then(|e| tiff.ifd_at(e.value_offset() as u64).ok())
            .and_then(|note| words(tiff, &note, COLOR_DATA).first().map(|&v| v as i16));
        let legacy = version.is_some_and(|v| (4..=9).contains(&v));
        return super::canon_sraw::decode(tiff, &ifd0, raw, stream, legacy, options);
    }
    let total = fw * fh * fc;
    let slices: Vec<usize> = match uints(tiff, raw, SLICES).as_slice() {
        [n, w, last] if *w > 0 && *last > 0 && *n < 64 => {
            let mut list = vec![*w as usize; *n as usize];
            list.push(*last as usize);
            list
        }
        _ => vec![fw * fc],
    };
    let width: usize = slices.iter().sum();
    if width == 0 || total == 0 || !total.is_multiple_of(width) {
        return Err(corrupt("CR2 slices do not divide the JPEG frame"));
    }
    let height = total / width;
    options.limits.check(width as u32, height as u32, 1, 2)?;
    if total > stream.len().saturating_mul(8) {
        return Err(corrupt("JPEG frame larger than its data"));
    }
    let frame = crate::codecs::jpeg_lossless::decode_frame(stream)?;
    let bits = frame.precision;
    let components = frame.planes.len();
    if frame.width as usize * frame.height as usize * components != total {
        return Err(corrupt("JPEG frame size"));
    }
    let mut samples = vec![0_u16; total];
    {
        let mut stream_at = 0_usize;
        let mut x0 = 0_usize;
        let sample = |k: usize| frame.planes[k % components][k / components];
        for &sw in &slices {
            for y in 0..height {
                let row = &mut samples[y * width + x0..y * width + x0 + sw];
                for (i, v) in row.iter_mut().enumerate() {
                    *v = sample(stream_at + i);
                }
                stream_at += sw;
            }
            x0 += sw;
        }
    }

    let (make, model, orientation) = bayer::identity(tiff, &ifd0);
    let maker_note = ifds
        .iter()
        .find_map(|i| i.get(MAKER_NOTE))
        .and_then(|e| tiff.ifd_at(e.value_offset() as u64).ok());
    let note = maker_note.as_ref().map(|n| (tiff, n));
    let finish = finish(note, note, &samples, width, height, bits, None);
    Bayer {
        make,
        model,
        width,
        height,
        bits,
        samples,
        pattern: finish.pattern,
        active: finish.active,
        crop: None,
        black: finish.black,
        white: finish.white,
        wb: finish.wb,
        orientation,
    }
    .into_mosaic()
}

/// What the Canon maker note and the masked sensor borders give for a decoded sensor dump.
pub(super) struct Finish {
    pub active: [u32; 4],
    pub pattern: Pattern,
    pub black: [f64; 4],
    pub white: f64,
    pub wb: Option<[f64; 3]>,
}

/// Active area from `SensorInfo` of `note`, black from the masked borders (else `ColorData`), white and as-shot white
/// balance from `ColorData` of `colour_note`; `pattern_at_origin` is the 2x2 pattern at the top-left sample of the stored image when the file
/// states it, else the pattern is found from the picture.
pub(super) fn finish(
    note: Option<(&Tiff<'_>, &Ifd)>,
    colour_note: Option<(&Tiff<'_>, &Ifd)>,
    samples: &[u16],
    width: usize,
    height: usize,
    bits: u8,
    pattern_at_origin: Option<Pattern>,
) -> Finish {
    let sensor = note.map(|(t, n)| words(t, n, SENSOR_INFO)).unwrap_or_default();
    let active = match sensor.get(5..9) {
        Some(&[left, top, right, bottom])
            if left < right && top < bottom && usize::from(right) < width && usize::from(bottom) < height =>
        {
            [
                u32::from(top),
                u32::from(left),
                u32::from(bottom) + 1,
                u32::from(right) + 1,
            ]
        }
        _ => [0, 0, height as u32, width as u32],
    };
    let [top, left, bottom, right] = active.map(|v| v as usize);
    let masked = if left >= 8 {
        bayer::masked_black(samples, width, [top, left / 4, bottom, left / 2], (left, top))
    } else if top >= 8 {
        bayer::masked_black(samples, width, [top / 4, left, top / 2, right], (left, top))
    } else {
        None
    };
    let measured_mean = masked.map(|m| m.iter().sum::<f64>() / 4.0);
    let colour = colour_note.map_or(ColorData { wb: None, levels: None }, |(t, n)| {
        color_data(&words(t, n, COLOR_DATA), bits, measured_mean)
    });
    let max = f64::from((1_u32 << bits) - 1);
    let pattern: Pattern = match pattern_at_origin {
        Some(p) => core::array::from_fn(|i| p[((i / 2 + top) % 2) * 2 + (i % 2 + left) % 2]),
        None => bayer::pattern_red_in_even_columns(bayer::greens_on_main_diagonal(samples, width, active), active[1]),
    };
    let black = match (masked, colour.levels) {
        (Some(m), _) => m,
        (None, Some((rggb, _))) => bayer::black_by_colour(pattern, rggb),
        (None, None) => [0.0; 4],
    };
    let white = colour
        .levels
        .map_or_else(|| bayer::saturation(samples, width, active, max), |(_, w)| w);
    Finish {
        active,
        pattern,
        black,
        white,
        wb: colour.wb,
    }
}
