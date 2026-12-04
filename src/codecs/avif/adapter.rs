//! AVIF decoding through imgalifier-avif (pure Rust, AV1 by a vendored rav1d). 8-bit RGB(A) output.

use crate::codecs::DecodeOptions;
use crate::{Error, Image, Result};

const CODEC: &str = "avif";

pub(crate) fn limits(options: &DecodeOptions) -> crate::codecs::avif::Limits {
    crate::codecs::avif::Limits {
        max_pixels: options.limits.max_pixels,
        max_threads: 1,
        ..Default::default()
    }
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let limits = limits(options);
    let backend = crate::codecs::avif::Av1Backend {
        max_pixels: u32::try_from(limits.max_pixels).unwrap_or(u32::MAX),
        ..Default::default()
    };
    let decoder = crate::codecs::avif::Decoder::new(bytes, backend, limits).map_err(|e| Error::corrupt(CODEC, e))?;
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
    from_rgba(rgba.width, rgba.height, rgba.data, info.has_alpha, info.monochrome)
}

pub(crate) fn from_rgba(width: u32, height: u32, data: Vec<u8>, alpha: bool, mono: bool) -> Result<Image> {
    crate::codecs::heif::rgba8_to_image(width, height, data, alpha, mono)
}
