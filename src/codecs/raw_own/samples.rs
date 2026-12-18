//! Decoding of one strip or tile of raw samples: uncompressed (packed 8 to 16 bits), lossless JPEG, Deflate with the
//! horizontal predictors, and lossy JPEG for 8-bit `LinearRaw`. The result is `width * height * samples_per_pixel`
//! values in row order.

use super::{CODEC, corrupt, unsupported};
use crate::{Result, Scale, codecs::DecodeOptions};

#[derive(Debug, Clone, Copy)]
pub(super) struct Format {
    pub compression: u16,
    pub bits: u8,
    pub spp: usize,
    pub predictor: u16,
    pub little: bool,
    /// `SampleFormat` 3: IEEE floating point (16, 24 or 32 bits); otherwise unsigned integers.
    pub float: bool,
    /// Factor that maps samples of more than 16 bits and floating point ones into `0..=65535`.
    pub scale: f64,
}

/// 12-bit samples packed least significant bits first: two samples in three bytes, the first in byte 0 and the low
/// nibble of byte 1.
pub(super) fn unpack_low_first(raw: &[u8], count: usize, out: &mut Vec<u16>) {
    for &[a, b, c] in raw.as_chunks::<3>().0.iter().take(count.div_ceil(2)) {
        out.push((u16::from(b & 0x0F) << 8) | u16::from(a));
        out.push((u16::from(c) << 4) | u16::from(b >> 4));
    }
    out.truncate(count);
}

/// Unpacks `count` samples of `bits` bits (8..=16), most significant bit first, 16-bit values in file byte order.
pub(super) fn unpack(raw: &[u8], bits: u8, little: bool, count: usize, out: &mut Vec<u16>) -> Result<()> {
    let start = out.len();
    match bits {
        8 => out.extend(raw.iter().take(count).map(|&b| u16::from(b))),
        16 => out.extend(raw.as_chunks::<2>().0.iter().take(count).map(|c| {
            if little {
                u16::from_le_bytes([c[0], c[1]])
            } else {
                u16::from_be_bytes([c[0], c[1]])
            }
        })),
        12 if raw.len() >= (count * 3).div_ceil(2) => {
            let (pairs, _) = raw.as_chunks::<3>();
            for &[a, b, c] in pairs.iter().take(count / 2) {
                out.push((u16::from(a) << 4) | u16::from(b >> 4));
                out.push((u16::from(b & 0x0F) << 8) | u16::from(c));
            }
            if count % 2 == 1 {
                let at = count / 2 * 3;
                out.push((u16::from(raw[at]) << 4) | u16::from(raw[at + 1] >> 4));
            }
        }
        9..=15 => {
            let (mut acc, mut have) = (0_u32, 0_u32);
            let mask = (1_u32 << bits) - 1;
            let mut bytes = raw.iter();
            for _ in 0..count {
                while have < u32::from(bits) {
                    let Some(&b) = bytes.next() else {
                        return Err(corrupt("sample data too short").with_kind(crate::ErrorKind::Truncated));
                    };
                    acc = (acc << 8) | u32::from(b);
                    have += 8;
                }
                have -= u32::from(bits);
                out.push(((acc >> have) & mask) as u16);
                acc &= (1 << have) - 1;
            }
        }
        _ => return Err(unsupported(format!("{bits} bits per sample"))),
    }
    if out.len() - start < count {
        return Err(corrupt("sample data too short").with_kind(crate::ErrorKind::Truncated));
    }
    Ok(())
}

fn uncompressed(raw: &[u8], width: usize, height: usize, f: &Format, partial: bool) -> Result<Vec<u16>> {
    let row_samples = width * f.spp;
    let stride = (row_samples * usize::from(f.bits)).div_ceil(8);
    let padded;
    let raw = if raw.len() >= stride * height {
        raw
    } else if partial {
        padded = [raw, &vec![0; stride * height - raw.len()]].concat();
        &padded
    } else {
        return Err(corrupt("strip shorter than its rows").with_kind(crate::ErrorKind::Truncated));
    };
    let mut out = Vec::with_capacity(row_samples * height);
    for y in 0..height {
        let row = raw
            .get(y * stride..(y + 1) * stride)
            .ok_or_else(|| corrupt("strip shorter than its rows").with_kind(crate::ErrorKind::Truncated))?;
        unpack(row, f.bits, f.little, row_samples, &mut out)?;
    }
    Ok(out)
}

/// Marker, width, height and component count of the first frame header of a JPEG stream.
pub(super) fn frame_header(raw: &[u8]) -> Option<(u8, usize, usize, usize)> {
    let mut at = 2;
    loop {
        let &[0xFF, marker] = raw.get(at..at + 2)? else {
            return None;
        };
        if matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            let body = raw.get(at + 4..at + 10)?;
            let height = usize::from(u16::from_be_bytes([body[1], body[2]]));
            let width = usize::from(u16::from_be_bytes([body[3], body[4]]));
            return Some((marker, width, height, usize::from(body[5])));
        }
        if matches!(marker, 0xD9 | 0xDA) {
            return None;
        }
        let len = usize::from(u16::from_be_bytes([*raw.get(at + 2)?, *raw.get(at + 3)?]));
        at += 2 + len;
    }
}

fn lossless_jpeg(raw: &[u8], width: usize, height: usize, f: &Format) -> Result<Vec<u16>> {
    let (_, fw, fh, fc) =
        frame_header(raw).ok_or_else(|| corrupt("no JPEG frame header").with_kind(crate::ErrorKind::BadHeader))?;
    if fw * fh * fc != width * height * f.spp {
        return Err(corrupt(format!(
            "JPEG {fw}x{fh}x{fc} does not hold {width}x{height}x{} samples",
            f.spp
        )));
    }
    let frame = crate::codecs::jpeg_lossless::decode_frame(raw)?;
    let components = frame.planes.len();
    let (fw, fh) = (frame.width as usize, frame.height as usize);
    if fw * fh * components != width * height * f.spp {
        return Err(corrupt(format!(
            "JPEG {fw}x{fh}x{components} does not hold {width}x{height}x{} samples",
            f.spp
        )));
    }
    if frame.precision != f.bits && !(f.bits > 8 && frame.precision > 8) {
        return Err(corrupt("JPEG precision differs from BitsPerSample"));
    }
    Ok(interleave(&frame.planes, fw, fh, width, f.spp))
}

/// The JPEG planes as tile samples: one component after the other in row order (DNG), or, for four components in a
/// frame of half the tile's width and height, each JPEG pixel as a 2x2 block of top left, top right, bottom left and
/// bottom right samples (Sony lossless ARW).
fn interleave(planes: &[Vec<u16>], fw: usize, fh: usize, width: usize, spp: usize) -> Vec<u16> {
    let components = planes.len();
    let mut out = vec![0_u16; fw * fh * components];
    if components == 4 && spp == 1 && fw * 2 == width {
        for (c, plane) in planes.iter().enumerate() {
            let (dx, dy) = (c % 2, c / 2);
            for (i, &v) in plane.iter().enumerate() {
                out[(i / fw * 2 + dy) * width + i % fw * 2 + dx] = v;
            }
        }
        return out;
    }
    for (c, plane) in planes.iter().enumerate() {
        for (i, &v) in plane.iter().enumerate() {
            out[i * components + c] = v;
        }
    }
    out
}

fn deflate(raw: &[u8], width: usize, height: usize, f: &Format) -> Result<Vec<u16>> {
    if !matches!(f.bits, 8 | 16) {
        return Err(unsupported(format!("Deflate with {} bits per sample", f.bits)));
    }
    let row_samples = width * f.spp;
    let size = row_samples * height * usize::from(f.bits / 8);
    let inflated =
        miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(raw, size).map_err(|_| corrupt("bad Deflate data"))?;
    if inflated.len() < size {
        return Err(corrupt("Deflate data too short").with_kind(crate::ErrorKind::Truncated));
    }
    let step = match f.predictor {
        1 => 0,
        2 => f.spp,
        34892 => 2 * f.spp,
        34893 => 4 * f.spp,
        p => return Err(unsupported(format!("predictor {p}"))),
    };
    let mut out = Vec::with_capacity(row_samples * height);
    for row in inflated[..size].chunks_exact(row_samples * usize::from(f.bits / 8)) {
        let start = out.len();
        unpack(row, f.bits, f.little, row_samples, &mut out)?;
        if step > 0 {
            let modulus = if f.bits == 8 { 0xFF } else { 0xFFFF };
            for i in step..row_samples {
                out[start + i] = out[start + i].wrapping_add(out[start + i - step]) & modulus;
            }
        }
    }
    Ok(out)
}

fn half_to_f64(h: u32) -> f64 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let (exp, mant) = ((h >> 10) & 31, f64::from(h & 0x3FF));
    match exp {
        0 => sign * mant * 2f64.powi(-24),
        31 if mant == 0.0 => sign * f64::INFINITY,
        31 => f64::NAN,
        _ => sign * (1.0 + mant / 1024.0) * 2f64.powi(exp as i32 - 15),
    }
}

/// A 24-bit float of DNG: one sign bit, seven exponent bits (bias 63) and sixteen mantissa bits.
fn fp24_to_f64(v: u32) -> f64 {
    let sign = if v & 0x80_0000 != 0 { -1.0 } else { 1.0 };
    let (exp, mant) = ((v >> 16) & 0x7F, f64::from(v & 0xFFFF));
    match exp {
        0 => 0.0,
        127 if mant == 0.0 => sign * f64::INFINITY,
        127 => f64::NAN,
        _ => sign * (1.0 + mant / 65536.0) * 2f64.powi(exp as i32 - 63),
    }
}

fn sample_to_u16(raw: u32, f: &Format) -> u16 {
    let value = match (f.float, f.bits) {
        (true, 16) => half_to_f64(raw),
        (true, 24) => fp24_to_f64(raw),
        (true, _) => f64::from(f32::from_bits(raw)),
        (false, _) => f64::from(raw),
    };
    (value * f.scale).round().clamp(0.0, 65535.0) as u16
}

/// Undoes the floating point predictor of one row: horizontal byte differences, then the byte planes (most significant
/// first) put back together into big-endian samples.
fn undo_float_predictor(row: &mut [u8], bytes: usize, step: usize) -> Vec<u32> {
    for i in step..row.len() {
        row[i] = row[i].wrapping_add(row[i - step]);
    }
    let count = row.len() / bytes;
    (0..count)
        .map(|i| (0..bytes).fold(0_u32, |acc, k| (acc << 8) | u32::from(row[k * count + i])))
        .collect()
}

/// Samples of 17 to 32 bits and floating point ones (Deflate or uncompressed), scaled into 16 bits.
fn wide(raw: &[u8], width: usize, height: usize, f: &Format, partial: bool) -> Result<Vec<u16>> {
    if !matches!(f.bits, 16 | 24 | 32) {
        return Err(unsupported(format!("{} bits per sample", f.bits)));
    }
    let bytes = usize::from(f.bits / 8);
    let row_samples = width * f.spp;
    let size = row_samples * height * bytes;
    let inflated;
    let data: &[u8] = match f.compression {
        1 => raw,
        8 => {
            inflated = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(raw, size)
                .map_err(|_| corrupt("bad Deflate data"))?;
            &inflated
        }
        c => return Err(unsupported(format!("compression {c} with {} bit samples", f.bits))),
    };
    let padded;
    let data = if data.len() >= size {
        data
    } else if partial {
        padded = [data, &vec![0; size - data.len()]].concat();
        &padded
    } else {
        return Err(corrupt("sample data too short").with_kind(crate::ErrorKind::Truncated));
    };
    let (floating, factor) = match f.predictor {
        1 => (false, 0),
        2 => (false, 1),
        34892 => (false, 2),
        34893 => (false, 4),
        3 => (true, 1),
        34894 => (true, 2),
        34895 => (true, 4),
        p => return Err(unsupported(format!("predictor {p}"))),
    };
    if (floating && f.compression != 8) || (factor > 0 && !floating && f.float) {
        return Err(unsupported(format!("predictor {} for these samples", f.predictor)));
    }
    let mask = if f.bits == 32 { u32::MAX } else { (1 << f.bits) - 1 };
    let mut out = Vec::with_capacity(row_samples * height);
    for row in data[..size].chunks_exact(row_samples * bytes) {
        let samples: Vec<u32> = if floating {
            undo_float_predictor(&mut row.to_vec(), bytes, factor * f.spp)
        } else {
            let mut v: Vec<u32> = row
                .chunks_exact(bytes)
                .map(|b| {
                    let mut be = [0_u8; 4];
                    be[4 - bytes..].copy_from_slice(b);
                    if f.little {
                        be[4 - bytes..].reverse();
                    }
                    u32::from_be_bytes(be)
                })
                .collect();
            let step = factor * f.spp;
            if step > 0 {
                for i in step..v.len() {
                    v[i] = v[i].wrapping_add(v[i - step]) & mask;
                }
            }
            v
        };
        out.extend(samples.into_iter().map(|v| sample_to_u16(v, f)));
    }
    Ok(out)
}

fn lossy_jpeg(raw: &[u8], width: usize, height: usize, f: &Format, options: &DecodeOptions) -> Result<Vec<u16>> {
    let jpeg_options = DecodeOptions {
        scale: Scale::Full,
        threads: 1,
        partial: false,
        strict: false,
        ..*options
    };
    let (image, _) = crate::codecs::jpeg::decode(raw, &jpeg_options)?;
    let samples = image.samples_u16();
    if samples.len() != width * height * f.spp {
        return Err(corrupt("lossy JPEG does not hold the tile's samples"));
    }
    Ok(samples)
}

/// DNG 1.7 JPEG XL tiles (allowed for linear raw, not CFA data), decoded by the own JPEG XL decoder of the `jxl`
/// feature.
#[cfg(feature = "jxl")]
fn jpeg_xl(raw: &[u8], width: usize, height: usize, f: &Format, options: &DecodeOptions) -> Result<Vec<u16>> {
    let jxl_options = DecodeOptions {
        scale: Scale::Full,
        threads: 1,
        ..*options
    };
    let image = crate::codecs::jxl::decode(raw, &jxl_options)?;
    if image.width() as usize != width || image.height() as usize != height || image.channels() != f.spp {
        return Err(corrupt("JPEG XL tile does not hold the tile's samples"));
    }
    Ok(image.samples_u16())
}

#[cfg(not(feature = "jxl"))]
fn jpeg_xl(_: &[u8], _: usize, _: usize, _: &Format, _: &DecodeOptions) -> Result<Vec<u16>> {
    Err(unsupported("JPEG XL compressed DNG needs the jxl feature"))
}

/// Decodes one chunk of `width * height` pixels.
pub(super) fn decode_chunk(
    raw: &[u8],
    width: usize,
    height: usize,
    f: &Format,
    options: &DecodeOptions,
) -> Result<Vec<u16>> {
    let samples = match f.compression {
        _ if f.float || f.bits > 16 => wide(raw, width, height, f, options.partial)?,
        1 => uncompressed(raw, width, height, f, options.partial)?,
        7 | 99 if frame_header(raw).is_some_and(|h| h.0 == 0xC3) => lossless_jpeg(raw, width, height, f)?,
        7 | 34892 => lossy_jpeg(raw, width, height, f, options)?,
        8 => deflate(raw, width, height, f)?,
        52546 => jpeg_xl(raw, width, height, f, options)?,
        c => return Err(unsupported(format!("compression {c} in {CODEC}"))),
    };
    if samples.len() != width * height * f.spp {
        return Err(corrupt("chunk sample count"));
    }
    Ok(samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_twelve_bit_samples_are_read_most_significant_first() {
        let mut out = Vec::new();
        unpack(&[0xAB, 0xCD, 0xEF], 12, true, 2, &mut out).unwrap();
        assert_eq!(out, [0xABC, 0xDEF]);
    }

    #[test]
    fn packed_ten_bit_samples_cross_byte_boundaries() {
        let mut out = Vec::new();
        unpack(
            &[0b1010_1010, 0b1011_1111, 0b1100_0000, 0b0001_0000, 0b0000_0000],
            10,
            true,
            4,
            &mut out,
        )
        .unwrap();
        assert_eq!(out, [0b10_1010_1010, 0b11_1111_1100, 0b00_0000_0100, 0]);
    }

    #[test]
    fn sixteen_bit_samples_follow_the_file_byte_order() {
        let (mut little, mut big) = (Vec::new(), Vec::new());
        unpack(&[1, 2, 3, 4], 16, true, 2, &mut little).unwrap();
        unpack(&[1, 2, 3, 4], 16, false, 2, &mut big).unwrap();
        assert_eq!(little, [0x0201, 0x0403]);
        assert_eq!(big, [0x0102, 0x0304]);
    }

    #[test]
    fn four_components_in_a_half_size_frame_are_two_by_two_blocks() {
        let planes: Vec<Vec<u16>> = (0..4).map(|c| vec![c, 10 + c]).collect();
        assert_eq!(interleave(&planes, 2, 1, 4, 1), [0, 1, 10, 11, 2, 3, 12, 13]);
        let planes: Vec<Vec<u16>> = (0..3).map(|c| vec![c, 10 + c]).collect();
        assert_eq!(interleave(&planes, 2, 1, 6, 1), [0, 1, 2, 10, 11, 12]);
    }

    #[test]
    fn short_data_is_an_error_not_a_panic() {
        let mut out = Vec::new();
        assert!(unpack(&[1], 12, true, 4, &mut out).is_err());
        let f = Format {
            compression: 1,
            bits: 12,
            spp: 1,
            predictor: 1,
            little: true,
            float: false,
            scale: 1.0,
        };
        decode_chunk(&[0; 5], 4, 4, &f, &DecodeOptions::default()).unwrap_err();
    }
}

#[cfg(test)]
mod low_first_tests {
    use super::unpack_low_first;

    #[test]
    fn low_first_packing_puts_the_low_nibble_of_the_middle_byte_in_the_first_sample() {
        let mut out = Vec::new();
        unpack_low_first(&[0x34, 0xA2, 0x56, 0x01, 0xB0, 0x00], 3, &mut out);
        assert_eq!(out, [0x234, 0x56A, 0x001]);
    }
}
