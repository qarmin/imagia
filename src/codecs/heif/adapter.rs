//! HEIF/HEIC decoding through imagia-heif (pure Rust, its own HEVC still-picture decoder). 8-bit RGB(A) output.

use crate::{Error, Image, Result, codecs::DecodeOptions};

const CODEC: &str = "heif";

fn decoder<'a>(
    bytes: &'a [u8],
    options: &DecodeOptions,
) -> Result<crate::codecs::heif::Decoder<'a, crate::codecs::heif::hevc::HevcBackend>> {
    let limits = crate::codecs::heif::Limits {
        max_pixels: options.limits.max_pixels,
        max_threads: options.threads,
        partial: options.partial,
        ..Default::default()
    };
    let backend = crate::codecs::heif::hevc::HevcBackend {
        verify_hash: options.strict,
        threads: options.threads,
        max_pixels: options.limits.max_pixels,
    };
    crate::codecs::heif::Decoder::new(bytes, backend, limits).map_err(|e| Error::corrupt(CODEC, e))
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let decoder = decoder(bytes, options)?;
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
    crate::codecs::heif::rgba8_to_image(rgba.width, rgba.height, rgba.data, info.has_alpha, info.monochrome)
}

/// Size and layout from the item properties, the same as [`decode`] gives.
pub(crate) fn info(bytes: &[u8]) -> Option<crate::Info> {
    let backend = crate::codecs::heif::hevc::HevcBackend::default();
    let decoder = crate::codecs::heif::Decoder::new(bytes, backend, crate::codecs::heif::Limits::default()).ok()?;
    crate::codecs::heif::header_info(crate::Format::Heif, &decoder)
}

/// The `tmap` gain map of a HEIC file: base picture, gain map picture and ISO 21496-1 parameters.
pub(crate) fn decode_gain_map(bytes: &[u8], options: &DecodeOptions) -> Result<crate::GainMapImage> {
    let decoder = decoder(bytes, options)?;
    let (base, gain, payload) = decoder
        .decode_gain_map()
        .map_err(|e| Error::corrupt(CODEC, e))?
        .ok_or_else(|| Error::unsupported(CODEC, "no tmap gain map item"))?;
    let alpha = decoder.info().map_err(|e| Error::corrupt(CODEC, e))?.has_alpha;
    for side in [&base, &gain] {
        options.limits.check(side.width, side.height, 4, 1)?;
    }
    Ok(crate::GainMapImage {
        base: crate::codecs::heif::rgba8_to_image(base.width, base.height, base.data, alpha, false)?,
        gain_map: crate::codecs::heif::rgba8_to_image(gain.width, gain.height, gain.data, false, false)?,
        metadata: crate::GainMapMetadata::from_iso21496(&payload)?,
    })
}

/// The frames of a HEIF image sequence, see [`crate::codecs::heif::frames`].
pub(crate) fn for_each_frame(
    bytes: &[u8],
    options: &DecodeOptions,
    start: &mut dyn FnMut(usize, u64) -> Result<()>,
    emit: &mut dyn FnMut(Result<crate::Frame>) -> bool,
) -> Result<()> {
    let decoder = decoder(bytes, options)?;
    crate::codecs::heif::frames::for_each(CODEC, &decoder, options, &|| decode(bytes, options), start, emit)
}
