//! Sony ARW: a TIFF with the sensor data in a CFA sub-directory. Compression `32767` is either 16-bit little-endian
//! samples or, when the strip holds one byte per pixel, the lossy block code ("cRAW"): every row is cut into groups of
//! 32 pixels, each group into two 128-bit little-endian blocks for its even and odd pixels; a block holds an 11-bit
//! maximum and minimum, their 4-bit positions and fourteen 7-bit offsets above the minimum, scaled up by the smallest
//! power of two that lets 7 bits cover the block's range. The 11-bit values go through a tone curve rebuilt from the
//! four knots of `0x7010` (slopes 1, 2, 4, 8 and 16 on a 12-bit axis). Compression 7 is lossless JPEG tiles as in DNG.
//! Levels and white balance come from the unencrypted `0x7310` and `0x7313` tags of newer files. Derived from sample
//! files and the ExifTool Sony tag tables; the block layout and curve were checked against LibRaw output.

use super::bayer::{self, Bayer, GREEN, RED};
use super::tiff::{Ifd, Tiff, first_uint, uints, words};
use super::{RawMosaic, corrupt, dng, sony_arw1, unsupported};
use crate::Result;
use crate::codecs::DecodeOptions;

const PHOTOMETRIC_CFA: u64 = 32803;
const CURVE: u16 = 0x7010;
const BLACK: u16 = 0x7310;
const WB_RGGB: u16 = 0x7313;
const WB_GRBG: u16 = 0x7303;
const WHITE: u16 = 50717;
const ARW1_EXTRA_ROWS: usize = 8;

/// The 4096-entry curve from 12-bit positions to sample values.
fn tone_curve(knots: &[u16]) -> Vec<u16> {
    let mut points = [0_usize, 0, 0, 0, 0, 4095];
    for (p, &k) in points[1..5].iter_mut().zip(knots) {
        *p = usize::from(k >> 2) & 0xFFF;
    }
    let mut curve = vec![0_u16; 4096];
    let mut value = 0_u32;
    for segment in 0..5 {
        let (from, to) = (points[segment], points[segment + 1]);
        for slot in curve.iter_mut().take(to + 1).skip(from + 1) {
            value += 1 << segment;
            *slot = value.min(65535) as u16;
        }
    }
    curve
}

fn craw(data: &[u8], width: usize, height: usize, curve: &[u16]) -> Result<Vec<u16>> {
    if !width.is_multiple_of(32) {
        return Err(unsupported("Sony compressed raw width not a multiple of 32"));
    }
    if data.len() < width * height {
        return Err(corrupt("Sony compressed raw shorter than its rows"));
    }
    let mut out = vec![0_u16; width * height];
    for (row_in, row_out) in data.chunks_exact(width).zip(out.chunks_exact_mut(width)) {
        for (group, pixels) in row_in.as_chunks::<32>().0.iter().zip(row_out.as_chunks_mut::<32>().0) {
            for half in 0..2 {
                let block: [u8; 16] = group[half * 16..half * 16 + 16].try_into().unwrap_or([0; 16]);
                let bits = u128::from_le_bytes(block);
                let max = (bits & 0x7FF) as u32;
                let min = ((bits >> 11) & 0x7FF) as u32;
                let at_max = ((bits >> 22) & 15) as usize;
                let at_min = ((bits >> 26) & 15) as usize;
                let mut shift = 0;
                while shift < 4 && (0x80_u32 << shift) <= max.saturating_sub(min) {
                    shift += 1;
                }
                let mut next = 30;
                for i in 0..16 {
                    let v = if i == at_max {
                        max
                    } else if i == at_min {
                        min
                    } else {
                        // a block naming the same position for maximum and minimum has one offset too few
                        let q = bits.checked_shr(next).map_or(0, |b| (b & 0x7F) as u32);
                        next += 7;
                        ((q << shift) + min).min(0x7FF)
                    };
                    pixels[half + 2 * i] = curve[(v as usize) << 1];
                }
            }
        }
    }
    Ok(out)
}

fn raw_ifd<'i>(tiff: &Tiff<'_>, ifds: &'i [Ifd]) -> Option<&'i Ifd> {
    ifds.iter()
        .filter(|i| first_uint(tiff, i, 262) == Some(PHOTOMETRIC_CFA))
        .max_by_key(|i| first_uint(tiff, i, 256).unwrap_or(0) * first_uint(tiff, i, 257).unwrap_or(0))
}

pub(super) fn decode(tiff: &Tiff<'_>, options: &DecodeOptions) -> Result<RawMosaic> {
    let ifd0 = tiff.first_ifd()?;
    let ifds = tiff.all_ifds()?;
    let raw = raw_ifd(tiff, &ifds).ok_or_else(|| unsupported("Sony raw without a CFA directory (old ARW or SR2)"))?;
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
    let compression = first_uint(tiff, raw, 259).unwrap_or(1);
    let mut height = height;
    let samples = match compression {
        32767 => {
            let offsets = uints(tiff, raw, 273);
            let counts = uints(tiff, raw, 279);
            let (&[offset], &[len]) = (offsets.as_slice(), counts.as_slice()) else {
                return Err(unsupported("Sony raw in several strips"));
            };
            let offset = usize::try_from(offset).map_err(|_| corrupt("strip offset"))?;
            let len = usize::try_from(len).map_err(|_| corrupt("strip length"))?;
            let data = offset
                .checked_add(len)
                .and_then(|end| tiff.data.get(offset..end))
                .ok_or_else(|| corrupt("strip outside the file"))?;
            let pixels = width * height;
            if len >= pixels * 2 {
                data.as_chunks::<2>().0[..pixels]
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .collect()
            } else if len >= pixels && width.is_multiple_of(32) {
                let curve = tone_curve(&words(tiff, raw, CURVE));
                craw(data, width, height, &curve)?
            } else {
                height += ARW1_EXTRA_ROWS;
                options.limits.check(width as u32, height as u32, 1, 2)?;
                sony_arw1::decode(data, width, height)?
            }
        }
        1 | 7 => dng::read_cfa_image(tiff, raw, width, height, bits, options)?,
        c => return Err(unsupported(format!("Sony compression {c}"))),
    };

    let (make, model, orientation) = bayer::identity(tiff, &ifd0);
    let sensor_pattern = bayer::tiff_pattern(tiff, raw).unwrap_or([RED, GREEN, GREEN, bayer::BLUE]);
    let crop = {
        let origin = uints(tiff, raw, 50719);
        let size = uints(tiff, raw, 50720);
        match (origin.as_slice(), size.as_slice()) {
            ([x, y], [w, h]) => Some([*x as u32, *y as u32, *w as u32, *h as u32]),
            _ => None,
        }
    };
    let active = [0, 0, height as u32, width as u32];
    let pattern = sensor_pattern;
    let black = match words(tiff, raw, BLACK).as_slice() {
        [a, b, c, d, ..] => bayer::black_by_colour(pattern, [*a, *b, *c, *d].map(f64::from)),
        _ => [0.0; 4],
    };
    let max = f64::from((1_u32 << bits) - 1);
    let white = first_uint(tiff, raw, WHITE).map_or_else(
        || bayer::saturation(&samples, width, [0, 0, height as u32, width as u32], max),
        |w| w as f64,
    );
    let wb = match (
        words(tiff, raw, WB_RGGB).as_slice(),
        words(tiff, raw, WB_GRBG).as_slice(),
    ) {
        ([r, g, _, b, ..], _) | (_, [g, r, b, _, ..]) => Some([*r, *g, *b].map(|v| f64::from(v as i16))),
        _ => None,
    };
    Bayer {
        make,
        model,
        width,
        height,
        bits,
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

    #[test]
    fn the_curve_doubles_its_slope_at_every_knot() {
        let curve = tone_curve(&[8000, 10400, 12900, 14100]);
        assert_eq!(curve[2000], 2000);
        assert_eq!(curve[2014], 2028);
        assert_eq!(curve[2602], 3208);
        assert_eq!(curve[4030], 16180);
    }

    #[test]
    fn a_block_with_one_position_for_maximum_and_minimum_does_not_panic() {
        let bits: u128 = 1000 | (900 << 11) | (4 << 22) | (4 << 26) | (u128::MAX << 30);
        let mut row = [0_u8; 32];
        row[..16].copy_from_slice(&bits.to_le_bytes());
        let identity: Vec<u16> = (0..4096).collect();
        craw(&row, 32, 1, &identity).unwrap();
    }

    #[test]
    fn a_block_puts_maximum_and_minimum_at_their_positions() {
        let mut bits: u128 = 1000 | (900 << 11) | (3 << 22) | (5 << 26);
        for k in 0..14 {
            bits |= (k as u128) << (30 + 7 * k);
        }
        let mut row = [0_u8; 32];
        row[..16].copy_from_slice(&bits.to_le_bytes());
        row[16..].copy_from_slice(&bits.to_le_bytes());
        let identity: Vec<u16> = (0..4096).collect();
        let out = craw(&row, 32, 1, &identity).unwrap();
        assert_eq!(out[6], 2000);
        assert_eq!(out[10], 1800);
        assert_eq!(out[0], 1800);
        assert_eq!(out[2], 1802);
        assert_eq!(out[1], 1800);
    }
}
