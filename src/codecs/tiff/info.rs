use super::ifd::Ifd;
use crate::{Format, Info, prelude::*};

const TAG_WIDTH: u16 = 256;
const TAG_HEIGHT: u16 = 257;
const TAG_BITS: u16 = 258;
const TAG_COMPRESSION: u16 = 259;
const TAG_PHOTOMETRIC: u16 = 262;
const TAG_SAMPLES: u16 = 277;
const TAG_COLOR_MAP: u16 = 320;
const TAG_EXTRA_SAMPLES: u16 = 338;
const TAG_SAMPLE_FORMAT: u16 = 339;

const WHITE_IS_ZERO: u64 = 0;
const BLACK_IS_ZERO: u64 = 1;
const RGB: u64 = 2;
const PALETTE: u64 = 3;
const YCBCR: u64 = 6;

const UNSIGNED: u64 = 1;
const SIGNED: u64 = 2;
const FLOAT: u64 = 3;

/// Compressions whose samples go through the common gather step; the JPEG ones and `SGILog` have their own paths.
const fn plain_compression(compression: u64) -> bool {
    !matches!(compression, 6 | 7 | 34676 | 34677)
}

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

/// What `decode` gives for the first directory, read from its tags alone; `None` for the layouts whose output only
/// the decode itself settles (JPEG and `SGILog` compression, CMYK and `CIELab`, unusual depths), which then decode.
pub(crate) fn info(bytes: &[u8]) -> Option<Info> {
    let ifd = Ifd::parse_with(bytes, None, false).ok()?;
    let side = |tag| ifd.int(tag).and_then(|v| u32::try_from(v).ok()).filter(|&v| v > 0);
    let (width, height) = (side(TAG_WIDTH)?, side(TAG_HEIGHT)?);
    let spp = usize::try_from(ifd.int_or(TAG_SAMPLES, 1))
        .ok()
        .filter(|&s| (1..=MAX_SAMPLES).contains(&s))?;
    let bits_list = ifd.ints(TAG_BITS).unwrap_or_else(|| vec![1]);
    let bits = *bits_list.first()?;
    if bits_list.iter().any(|&b| b != bits) || !plain_compression(ifd.int_or(TAG_COMPRESSION, 1)) {
        return None;
    }
    let bits = output_bits(bits, ifd.int_or(TAG_SAMPLE_FORMAT, UNSIGNED))?;
    let (bits, channels) = match ifd.int_or(TAG_PHOTOMETRIC, BLACK_IS_ZERO) {
        WHITE_IS_ZERO | BLACK_IS_ZERO => (bits, kept_channels(1, spp, &ifd)?),
        RGB => (bits, kept_channels(3, spp, &ifd)?),
        YCBCR if spp == 3 && matches!(bits, 8 | 16) => (bits, 3),
        PALETTE if spp == 1 => {
            let map = ifd.ints(TAG_COLOR_MAP)?;
            if map.len() < 3 {
                return None;
            }
            (PALETTE_BITS, if gray_palette(&map) { 1 } else { 3 })
        }
        _ => return None,
    };
    Some(Info {
        format: Format::Tiff,
        width,
        height,
        bits,
        channels,
    })
}
