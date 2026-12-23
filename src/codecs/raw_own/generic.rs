//! TIFF based raw files that store the sensor data as plain strips or tiles in a CFA directory (Mamiya MEF, Hasselblad
//! 3FR, Epson ERF, Leaf MOS and unknown makers): uncompressed samples (one 16-bit word each in file byte order, or
//! packed most significant bit first), Epson's packing with a padding byte after every 15 bytes (`32769`), and lossless
//! JPEG (`7`). Levels and pattern come from the DNG and TIFF/EP tags when present. Derived from sample files.

use super::{
    Maker, RawMosaic,
    bayer::{self, BLUE, Bayer, GREEN, RED},
    corrupt, dng, olympus, samples,
    tiff::{Ifd, Tiff, first_uint, floats, uints},
    unsupported,
};
use crate::{Result, codecs::DecodeOptions};

const PHOTOMETRIC_CFA: u64 = 32803;
const EPSON_PACKED: u64 = 32769;
const EPSON_BLACK_LEVEL: u16 = 0x0401;
const LEAF_LOSSLESS_JPEG: u64 = 99;
/// Samsung's codes; their directories claim three samples per pixel.
const SAMSUNG: [u64; 4] = [32769, 32770, 32772, 32773];

/// The CFA directory, or else (Leaf MOS) a single-sample directory coded as lossless JPEG (`99`).
fn raw_ifd<'i>(tiff: &Tiff<'_>, ifds: &'i [Ifd]) -> Option<&'i Ifd> {
    let area = |i: &&Ifd| first_uint(tiff, i, 256).unwrap_or(0) * first_uint(tiff, i, 257).unwrap_or(0);
    ifds.iter()
        .filter(|i| first_uint(tiff, i, 262) == Some(PHOTOMETRIC_CFA))
        .max_by_key(area)
        .or_else(|| {
            ifds.iter()
                .filter(|i| match first_uint(tiff, i, 259) {
                    Some(LEAF_LOSSLESS_JPEG) => first_uint(tiff, i, 277).unwrap_or(1) == 1,
                    Some(c) => SAMSUNG.contains(&c),
                    None => false,
                })
                .max_by_key(area)
        })
}

/// Whether the file has a directory this decoder can read as sensor data; a TIFF whose `Make` is a raw maker's but
/// that has none (a scanner of the same company) is a plain picture.
#[cfg(feature = "tiff")]
pub(super) fn has_raw_directory(tiff: &Tiff<'_>) -> bool {
    tiff.all_ifds().is_ok_and(|ifds| raw_ifd(tiff, &ifds).is_some())
}

/// The bytes of all strips one after the other.
fn strip_bytes(tiff: &Tiff<'_>, ifd: &Ifd) -> Result<Vec<u8>> {
    let offsets = uints(tiff, ifd, 273);
    let counts = uints(tiff, ifd, 279);
    if offsets.is_empty() || offsets.len() != counts.len() {
        return Err(corrupt("strip offsets and byte counts"));
    }
    let mut data = Vec::new();
    for (&offset, &len) in offsets.iter().zip(&counts) {
        let strip = usize::try_from(offset)
            .ok()
            .zip(usize::try_from(len).ok())
            .and_then(|(o, l)| tiff.data.get(o..o.checked_add(l)?))
            .ok_or_else(|| corrupt("strip outside the file").with_kind(crate::ErrorKind::Truncated))?;
        data.extend_from_slice(strip);
    }
    Ok(data)
}

/// Mean absolute step between samples two apart over the first rows: the wrong bit order of packed samples is noisy.
fn roughness(samples: &[u16]) -> u64 {
    let head = &samples[..samples.len().min(1 << 16)];
    head.windows(3).map(|w| u64::from(w[0].abs_diff(w[2]))).sum()
}

pub(super) fn decode(tiff: &Tiff<'_>, maker: Maker, options: &DecodeOptions) -> Result<RawMosaic> {
    let ifd0 = tiff.first_ifd()?;
    let ifds = tiff.all_ifds()?;
    let raw = raw_ifd(tiff, &ifds).ok_or_else(|| unsupported("TIFF raw without a CFA directory"))?;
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
    let pixels = width * height;
    let compression = first_uint(tiff, raw, 259).unwrap_or(1);
    let total: u64 = uints(tiff, raw, 279).iter().sum();
    let samples = match (maker, compression) {
        (Maker::SamsungSrw, 32769) if total >= (pixels * 2) as u64 => {
            let data = strip_bytes(tiff, raw)?;
            let mask = u16::MAX >> (16 - u32::from(bits));
            data.as_chunks::<2>().0[..pixels]
                .iter()
                .map(|c| u16::from_le_bytes(*c) & mask)
                .collect()
        }
        (Maker::SamsungSrw, 32770 | 32773) if bits == 12 && total >= (pixels * 3 / 2) as u64 => {
            let data = strip_bytes(tiff, raw)?;
            let mut out = Vec::with_capacity(pixels);
            samples::unpack(&data, 12, false, pixels, &mut out)?;
            let mut low_first = Vec::with_capacity(pixels);
            samples::unpack_low_first(&data, pixels, &mut low_first);
            if roughness(&low_first) < roughness(&out) {
                low_first
            } else {
                out
            }
        }
        (Maker::SamsungSrw, c) => return Err(unsupported(format!("Samsung compressed SRW ({c})"))),
        (_, 1) => {
            let total: u64 = uints(tiff, raw, 279).iter().sum();
            if bits > 8 && total >= (pixels * 2) as u64 {
                let data = strip_bytes(tiff, raw)?;
                data.as_chunks::<2>().0[..pixels]
                    .iter()
                    .map(|c| {
                        if tiff.little {
                            u16::from_le_bytes(*c)
                        } else {
                            u16::from_be_bytes(*c)
                        }
                    })
                    .collect()
            } else {
                dng::read_cfa_image(tiff, raw, width, height, bits, options)?
            }
        }
        (_, EPSON_PACKED) => {
            if bits != 12 {
                return Err(unsupported(format!("Epson packing with {bits} bits")));
            }
            let data = strip_bytes(tiff, raw)?;
            let stride = data.len() / height;
            let used = width * 3 / 2;
            let mut out = Vec::with_capacity(pixels);
            for row in data.chunks_exact(stride.max(1)).take(height) {
                let packed: Vec<u8> = row
                    .chunks(16)
                    .flat_map(|c| c.iter().take(15).copied())
                    .take(used)
                    .collect();
                samples::unpack(&packed, 12, false, width, &mut out)?;
            }
            if out.len() != pixels {
                return Err(corrupt("Epson raw data too short").with_kind(crate::ErrorKind::Truncated));
            }
            out
        }
        (_, 7 | LEAF_LOSSLESS_JPEG) => dng::read_cfa_image(tiff, raw, width, height, bits, options)?,
        (_, c) => return Err(unsupported(format!("raw compression {c}"))),
    };
    let (samples, offset) = match maker {
        Maker::Hasselblad3fr => lift_negatives(samples, first_uint(tiff, raw, 50717)),
        _ => (samples, 0.0),
    };
    let (make, model, orientation) = bayer::identity(tiff, &ifd0);
    let pattern = bayer::tiff_pattern(tiff, raw).unwrap_or([RED, GREEN, GREEN, BLUE]);
    let black = match floats(tiff, raw, 50714).as_slice() {
        [b] => [*b; 4],
        [a, b, c, d] => [*a, *b, *c, *d],
        _ if maker == Maker::EpsonErf => epson_black(tiff).unwrap_or([0.0; 4]),
        _ => [0.0; 4],
    }
    .map(|b| b + offset);
    // Samsung EX2F states 12 bits but fills 16-bit words (LibRaw shifts them down by one).
    let stated_max = (1_u32 << bits) - 1;
    let bits = if samples.iter().any(|&v| u32::from(v) > stated_max) {
        16
    } else {
        bits
    };
    let max = f64::from((1_u32 << bits) - 1);
    let white = match floats(tiff, raw, 50717).first() {
        Some(&w) => w + offset,
        None => bayer::saturation(&samples, width, [0, 0, height as u32, width as u32], max),
    };
    let mut mosaic = Bayer {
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
        wb: None,
        orientation,
    }
    .into_mosaic()?;
    let colour = dng::colour_tags(tiff, raw, &ifd0, 3);
    mosaic.calibrations = colour.calibrations;
    mosaic.analog_balance = colour.analog_balance;
    mosaic.as_shot_neutral = colour.as_shot_neutral;
    mosaic.as_shot_white_xy = colour.as_shot_white_xy;
    if let ([ox, oy], [sw, sh]) = (floats(tiff, raw, 50719).as_slice(), floats(tiff, raw, 50720).as_slice())
        && *ox >= 0.0
        && *oy >= 0.0
        && *sw >= 1.0
        && *sh >= 1.0
        && ox + sw <= width as f64
        && oy + sh <= height as f64
    {
        mosaic.crop = [*ox as u32, *oy as u32, *sw as u32, *sh as u32];
    }
    Ok(mosaic)
}

/// Maker note tag `0x0401`: black level per position of the 2x2 pattern in row order.
fn epson_black(tiff: &Tiff<'_>) -> Option<[f64; 4]> {
    let note = olympus::MakerNote::find(tiff)?;
    let levels: [u64; 4] = note.uints(EPSON_BLACK_LEVEL).try_into().ok()?;
    Some(levels.map(|v| v as f64))
}

/// Files with a white level below `0x8000` (H4D) keep slightly negative samples near black as wrapped 16-bit values;
/// when no sample lies in `0xC000..0xFF00` but some in the top 256 values, all are lifted by 256 (returned as the
/// level offset). Files whose highlights fill the whole upper half (CFV) are left alone.
fn lift_negatives(mut samples: Vec<u16>, white: Option<u64>) -> (Vec<u16>, f64) {
    const OFFSET: u16 = 256;
    if white.is_none_or(|w| w >= 0x8000) {
        return (samples, 0.0);
    }
    let wrapped = |v: u16| v >= OFFSET.wrapping_neg();
    let highlights = |v: u16| (0xC000..OFFSET.wrapping_neg()).contains(&v);
    if !samples.iter().any(|&v| wrapped(v)) || samples.iter().any(|&v| highlights(v)) {
        return (samples, 0.0);
    }
    for v in &mut samples {
        *v = v.wrapping_add(OFFSET);
    }
    (samples, f64::from(OFFSET))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negatives_are_lifted_only_below_half_range() {
        let (lifted, offset) = lift_negatives(vec![0xFFFA, 10, 0x7FFF], Some(0x7FFF));
        assert_eq!((lifted, offset), (vec![250, 266, 0x80FF], 256.0));
        let (kept, offset) = lift_negatives(vec![0xFFFA, 10], Some(0xFFFF));
        assert_eq!((kept, offset), (vec![0xFFFA, 10], 0.0));
        let (bright, offset) = lift_negatives(vec![0xFFFA, 0xD000], Some(0x7FFF));
        assert_eq!((bright, offset), (vec![0xFFFA, 0xD000], 0.0));
    }
}
