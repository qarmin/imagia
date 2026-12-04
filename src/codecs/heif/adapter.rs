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
    let rgba = decoder.decode_primary().map_err(|e| Error::corrupt(CODEC, e))?;
    let alpha = info.has_alpha;
    if alpha {
        Image::from_u8(rgba.width, rgba.height, crate::ColorType::Rgba, rgba.data)
    } else {
        let rgb = rgba
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect();
        Image::from_u8(rgba.width, rgba.height, crate::ColorType::Rgb, rgb)
    }
}
