use super::{JPEG, ifd::Ifd};
use crate::{Format, Info, prelude::*};

const TAG_WIDTH: u16 = 256;
const TAG_HEIGHT: u16 = 257;
const TAG_BITS: u16 = 258;
const TAG_COMPRESSION: u16 = 259;
const TAG_PHOTOMETRIC: u16 = 262;
const TAG_SAMPLES: u16 = 277;
const TAG_PLANAR: u16 = 284;
const TAG_COLOR_MAP: u16 = 320;
const TAG_EXTRA_SAMPLES: u16 = 338;
const TAG_SAMPLE_FORMAT: u16 = 339;

const WHITE_IS_ZERO: u64 = 0;
const BLACK_IS_ZERO: u64 = 1;
const RGB: u64 = 2;
const PALETTE: u64 = 3;
const CMYK: u64 = 5;
const YCBCR: u64 = 6;
const CIELAB: u64 = 8;
const LOG_L: u64 = 32844;
const LOG_LUV: u64 = 32845;

const UNSIGNED: u64 = 1;
const SIGNED: u64 = 2;
const FLOAT: u64 = 3;

const OLD_JPEG: u64 = 6;
const SGILOG: u64 = 34676;
const SGILOG24: u64 = 34677;
const PLANAR_SEPARATE: u64 = 2;
const UNASSOCIATED_ALPHA: u64 = 2;

const MAX_SAMPLES: usize = 16;
const OUTPUT_BITS_ABOVE_16: u8 = 16;
const PALETTE_BITS: u8 = 8;

fn output_bits(bits: u64, format: u64) -> Option<u8> {
    match format {
        FLOAT if matches!(bits, 16 | 32 | 64) => Some(OUTPUT_BITS_ABOVE_16),
        UNSIGNED | SIGNED if (1..=16).contains(&bits) => u8::try_from(bits).ok(),
        UNSIGNED | SIGNED if matches!(bits, 24 | 32 | 64) => Some(OUTPUT_BITS_ABOVE_16),
        _ => None,
    }
}

fn has_alpha(ifd: &Ifd) -> bool {
    ifd.ints(TAG_EXTRA_SAMPLES)
        .and_then(|extra| extra.first().copied())
        .is_some_and(|extra| extra == 1 || extra == 2)
}

/// Colour samples and whether an alpha is kept, as `finish` strips the extra samples beyond one alpha.
fn kept_channels(base: usize, spp: usize, ifd: &Ifd) -> Option<usize> {
    match spp.checked_sub(base)? {
        0 | 1 => Some(spp),
        _ => Some(base + usize::from(has_alpha(ifd))),
    }
}

fn gray_palette(map: &[u64]) -> bool {
    let n = map.len() / 3;
    (0..n).all(|i| map[i] == map[n + i] && map[i] == map[2 * n + i])
}

/// Bits and channels of an old-style JPEG picture: those of its one stream, or of the baseline chunks it is cut into.
#[cfg(feature = "jpeg")]
fn old_jpeg_layout(ifd: &Ifd, bytes: &[u8], size: (u32, u32), spp: usize) -> Option<(u8, usize)> {
    let Some(stream) = super::old_jpeg_stream(ifd, bytes) else {
        return matches!(spp, 1 | 3).then_some((8, spp));
    };
    let info = crate::codecs::info(Format::Jpeg, stream.ok()?).ok()?;
    ((info.width, info.height) == size).then_some((info.bits, info.channels))
}

#[cfg(not(feature = "jpeg"))]
fn old_jpeg_layout(_: &Ifd, _: &[u8], _: (u32, u32), _: usize) -> Option<(u8, usize)> {
    None
}

/// Channels of the pictures `SGILog` compression holds, which come out as clamped 16-bit samples.
fn sgilog_channels(ifd: &Ifd, compression: u64, spp: usize) -> Option<usize> {
    if ifd.int_or(TAG_PLANAR, 1) == PLANAR_SEPARATE {
        return None;
    }
    match (compression, ifd.int_or(TAG_PHOTOMETRIC, BLACK_IS_ZERO), spp) {
        (SGILOG, LOG_L, 1) => Some(1),
        (SGILOG | SGILOG24, LOG_LUV, 3) => Some(3),
        _ => None,
    }
}

/// What `decode` gives for the first directory, read from its tags alone (and the header of an old-style JPEG stream);
/// `None` for the layouts it refuses, which then decode for the error.
pub(crate) fn info(bytes: &[u8]) -> Option<Info> {
    let ifd = Ifd::parse_with(bytes, None, false).ok()?;
    let side = |tag| ifd.int(tag).and_then(|v| u32::try_from(v).ok()).filter(|&v| v > 0);
    let (width, height) = (side(TAG_WIDTH)?, side(TAG_HEIGHT)?);
    let spp = usize::try_from(ifd.int_or(TAG_SAMPLES, 1))
        .ok()
        .filter(|&s| (1..=MAX_SAMPLES).contains(&s))?;
    let bits_list = ifd.ints(TAG_BITS).unwrap_or_else(|| vec![1]);
    let bits = *bits_list.first()?;
    if bits_list.iter().any(|&b| b != bits) {
        return None;
    }
    let compression = ifd.int_or(TAG_COMPRESSION, 1);
    let of_size = |(bits, channels)| Info {
        format: Format::Tiff,
        width,
        height,
        bits,
        channels,
    };
    match compression {
        OLD_JPEG => return old_jpeg_layout(&ifd, bytes, (width, height), spp).map(of_size),
        SGILOG | SGILOG24 => {
            return sgilog_channels(&ifd, compression, spp).map(|channels| of_size((OUTPUT_BITS_ABOVE_16, channels)));
        }
        JPEG if bits != 8 || cfg!(not(feature = "jpeg")) => return None,
        _ => {}
    }
    let bits = output_bits(bits, ifd.int_or(TAG_SAMPLE_FORMAT, UNSIGNED))?;
    let photometric = match ifd.int_or(TAG_PHOTOMETRIC, BLACK_IS_ZERO) {
        // the JPEG decoder gives RGB
        YCBCR if compression == JPEG && ifd.int_or(TAG_PLANAR, 1) != PLANAR_SEPARATE => RGB,
        photometric => photometric,
    };
    let layout = match photometric {
        WHITE_IS_ZERO | BLACK_IS_ZERO => (bits, kept_channels(1, spp, &ifd)?),
        RGB => (bits, kept_channels(3, spp, &ifd)?),
        YCBCR | CIELAB if spp == 3 && matches!(bits, 8 | 16) => (bits, 3),
        CMYK if spp == 4 => (bits, 3),
        CMYK if spp == 5 => (
            bits,
            3 + usize::from(
                ifd.ints(TAG_EXTRA_SAMPLES)
                    .is_some_and(|extra| extra.first() == Some(&UNASSOCIATED_ALPHA)),
            ),
        ),
        PALETTE if spp == 1 => {
            let map = ifd.ints(TAG_COLOR_MAP)?;
            if map.len() < 3 {
                return None;
            }
            (PALETTE_BITS, if gray_palette(&map) { 1 } else { 3 })
        }
        _ => return None,
    };
    Some(of_size(layout))
}
