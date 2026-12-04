//! Animated images: every frame composed onto the full canvas, with its display time.

use crate::codecs::DecodeOptions;
use crate::{Format, Image, Result};

/// One frame of an animation, already composed onto the full canvas (so all frames have the size of the image); the
/// pages of a multi-page TIFF are frames of their own sizes with a delay of 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub image: Image,
    /// Display time in milliseconds; 0 for still images.
    pub delay_ms: u32,
}

#[cfg(any(feature = "png", feature = "webp"))]
pub(crate) fn check_total(frames: usize, frame_bytes: u64, options: &DecodeOptions) -> Result<()> {
    let total = frames as u64 * frame_bytes;
    if total > options.limits.max_bytes {
        return Err(crate::Error::LimitExceeded {
            what: "animation bytes",
            value: total,
            limit: options.limits.max_bytes,
        });
    }
    Ok(())
}

pub(crate) fn decode_frames(format: Format, bytes: &[u8], options: &DecodeOptions) -> Result<Vec<Frame>> {
    match format {
        #[cfg(feature = "gif")]
        Format::Gif => crate::codecs::gif_frames(bytes, options),
        #[cfg(feature = "png")]
        Format::Png => crate::codecs::png_frames(bytes, options),
        #[cfg(feature = "webp")]
        Format::Webp => crate::codecs::webp_frames(bytes, options),
        #[cfg(feature = "pcx")]
        Format::Dcx => Ok(crate::codecs::dcx_pages(bytes, options)?
            .into_iter()
            .map(|image| Frame { image, delay_ms: 0 })
            .collect()),
        #[cfg(feature = "tiff")]
        Format::Tiff => Ok(crate::codecs::tiff_pages(bytes, options)?
            .into_iter()
            .map(|image| Frame { image, delay_ms: 0 })
            .collect()),
        _ => {
            let (image, _) = crate::codecs::decode(format, bytes, options)?;
            Ok(vec![Frame { image, delay_ms: 0 }])
        }
    }
}

/// Encodes an animation; `loops` is the repeat count of a GIF (0 = forever). GIF, PNG (APNG) and WebP have animated encoders, TIFF and DCX write one page per frame (any sizes, delays are dropped).
pub fn encode_frames(frames: &[Frame], how: crate::Encode, loops: u16) -> Result<Vec<u8>> {
    match how {
        #[cfg(feature = "gif")]
        crate::Encode::Gif => crate::codecs::gif_encode_frames(frames, loops),
        #[cfg(feature = "png")]
        crate::Encode::Png => crate::codecs::png_encode_frames(frames, loops),
        #[cfg(feature = "webp")]
        crate::Encode::Webp => crate::codecs::webp_encode_frames(frames, loops, None),
        #[cfg(feature = "webp")]
        crate::Encode::WebpLossy { quality } => crate::codecs::webp_encode_frames(frames, loops, Some(quality)),
        #[cfg(feature = "pcx")]
        crate::Encode::Dcx => crate::codecs::dcx_encode_pages(&frames.iter().map(|f| &f.image).collect::<Vec<_>>()),
        #[cfg(feature = "tiff")]
        crate::Encode::Tiff | crate::Encode::TiffWith { .. } => {
            let compression = match how {
                crate::Encode::TiffWith { compression } => compression,
                _ => crate::TiffCompression::Deflate,
            };
            let images: Vec<&Image> = frames.iter().map(|f| &f.image).collect();
            crate::codecs::tiff_encode_pages(&images, compression)
        }
        _ => {
            let _ = (frames, loops);
            Err(crate::Error::unsupported(
                "animation",
                "no animated encoder for this format",
            ))
        }
    }
}
