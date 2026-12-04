//! HEIF/HEIC decoding through imgalifier-heif (pure Rust, its own HEVC still-picture decoder). 8-bit RGB(A) output.

use crate::codecs::DecodeOptions;
use crate::{Error, Image, Result};

const CODEC: &str = "heif";

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let limits = crate::codecs::heif::Limits {
        max_pixels: options.limits.max_pixels,
        max_threads: 1,
        ..Default::default()
    };
    let decoder = crate::codecs::heif::Decoder::new(bytes, crate::codecs::heif::hevc::HevcBackend::default(), limits)
        .map_err(|e| Error::corrupt(CODEC, e))?;
    let info = decoder.info().map_err(|e| Error::corrupt(CODEC, e))?;
    options.limits.check(info.width, info.height, 4, 1)?;
    if info.bit_depth.is_some_and(|d| d > 8)
        && let Ok(wide) = decoder.decode_primary_16()
    {
        return crate::codecs::heif::rgba16_to_image(
            wide.width,
            wide.height,
            wide.data,
            info.has_alpha,
            info.monochrome,
        );
    }
    let rgba = decoder.decode_primary().map_err(|e| Error::corrupt(CODEC, e))?;
    crate::codecs::heif::rgba8_to_image(rgba.width, rgba.height, rgba.data, info.has_alpha, info.monochrome)
}
