//! AVIF decoding through imagia-avif (pure Rust, AV1 by a vendored rav1d). 8-bit RGB(A) output.

use crate::{Error, Image, Result, codecs::DecodeOptions};

const CODEC: &str = "avif";

pub(crate) fn limits(options: &DecodeOptions) -> crate::codecs::avif::Limits {
    crate::codecs::avif::Limits {
        max_pixels: options.limits.max_pixels,
        max_threads: options.threads,
        partial: options.partial,
        ..Default::default()
    }
}

/// rav1d threads only when the caller asked for more than one explicitly: 0 (all CPUs) would spawn a pool even for
/// small pictures that decode in a millisecond.
fn av1_threads(options: &DecodeOptions) -> u32 {
    u32::try_from(options.threads).unwrap_or(u32::MAX).max(1)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let limits = limits(options);
    let backend = crate::codecs::avif::Av1Backend {
        max_pixels: u32::try_from(limits.max_pixels).unwrap_or(u32::MAX),
        threads: av1_threads(options),
    };
    let decoder = crate::codecs::avif::Decoder::new(bytes, backend, limits).map_err(|e| Error::corrupt(CODEC, e))?;
    let info = decoder.info().map_err(|e| Error::corrupt(CODEC, e))?;
    options.limits.check(info.width, info.height, 4, 1)?;
    if info.bit_depth.is_some_and(|d| d > 8)
        && let Ok(wide) = decoder.decode_primary_16()
    {
        crate::codecs::strict::declared_size(options, CODEC, (info.width, info.height), (wide.width, wide.height))?;
        return crate::codecs::heif::rgba16_to_image(
            wide.width,
            wide.height,
            wide.data,
            info.has_alpha,
            info.monochrome,
        );
    }
    let rgba = decoder.decode_primary().map_err(|e| Error::corrupt(CODEC, e))?;
    crate::codecs::strict::declared_size(options, CODEC, (info.width, info.height), (rgba.width, rgba.height))?;
    from_rgba(rgba.width, rgba.height, rgba.data, info.has_alpha, info.monochrome)
}

/// Size and layout from the item properties, the same as [`decode`] gives.
pub(crate) fn info(bytes: &[u8]) -> Option<crate::Info> {
    let options = DecodeOptions::default();
    let backend = crate::codecs::avif::Av1Backend {
        max_pixels: u32::MAX,
        threads: av1_threads(&options),
    };
    let decoder = crate::codecs::avif::Decoder::new(bytes, backend, limits(&options)).ok()?;
    crate::codecs::heif::header_info(crate::Format::Avif, &decoder)
}

pub(crate) fn from_rgba(width: u32, height: u32, data: Vec<u8>, alpha: bool, mono: bool) -> Result<Image> {
    crate::codecs::heif::rgba8_to_image(width, height, data, alpha, mono)
}

/// The `tmap` gain map of an AVIF file: base picture, gain map picture and ISO 21496-1 parameters.
pub(crate) fn decode_gain_map(bytes: &[u8], options: &DecodeOptions) -> Result<crate::GainMapImage> {
    let limits = limits(options);
    let backend = crate::codecs::avif::Av1Backend {
        max_pixels: u32::try_from(limits.max_pixels).unwrap_or(u32::MAX),
        threads: av1_threads(options),
    };
    let decoder = crate::codecs::avif::Decoder::new(bytes, backend, limits).map_err(|e| Error::corrupt(CODEC, e))?;
    let (base, gain, payload) = decoder
        .decode_gain_map()
        .map_err(|e| Error::corrupt(CODEC, e))?
        .ok_or_else(|| Error::unsupported(CODEC, "no tmap gain map item"))?;
    let alpha = decoder.info().map_err(|e| Error::corrupt(CODEC, e))?.has_alpha;
    for side in [&base, &gain] {
        options.limits.check(side.width, side.height, 4, 1)?;
    }
    Ok(crate::GainMapImage {
        base: from_rgba(base.width, base.height, base.data, alpha, false)?,
        gain_map: from_rgba(gain.width, gain.height, gain.data, false, false)?,
        metadata: crate::GainMapMetadata::from_iso21496(&payload)?,
    })
}

/// The frames of an AVIF image sequence, see [`crate::codecs::heif::frames`].
pub(crate) fn for_each_frame(
    bytes: &[u8],
    options: &DecodeOptions,
    start: &mut dyn FnMut(usize, u64) -> Result<()>,
    emit: &mut dyn FnMut(Result<crate::Frame>) -> bool,
) -> Result<()> {
    let limits = limits(options);
    let backend = crate::codecs::avif::Av1Backend {
        max_pixels: u32::try_from(limits.max_pixels).unwrap_or(u32::MAX),
        threads: av1_threads(options),
    };
    let decoder = crate::codecs::avif::Decoder::new(bytes, backend, limits).map_err(|e| Error::corrupt(CODEC, e))?;
    crate::codecs::heif::frames::for_each(CODEC, &decoder, options, &|| decode(bytes, options), start, emit)
}
