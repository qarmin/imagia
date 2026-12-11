//! Lossy JPEG decoding: the own decoder (`jpeg_dec`, libjpeg-turbo's pixels) for Huffman sequential and progressive
//! streams, `wide` (clear, slow, any sampling, arithmetic, 12-bit, CMYK and YCCK converted to RGB) for the rest, with
//! scaled output by a reduced IDCT. Encoding is `jpeg_enc`.

mod arith;
mod arith_enc;
pub(crate) mod dec;
pub(crate) mod enc;
pub(crate) mod enc12;
pub(crate) mod enc_cmyk;
mod hierarchical;
mod prog;
#[cfg(target_arch = "x86_64")]
mod simd_x86;
pub mod transform;
mod wide;

use super::DecodeOptions;
use crate::{Error, Image, Result};

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<(Image, bool)> {
    if super::jpeg_hierarchy::is_hierarchical(bytes) {
        return Ok((hierarchical::decode(bytes, &options.limits)?, false));
    }
    match dec::decode_with(
        bytes,
        options.scale,
        &options.limits,
        options.partial,
        options.threads,
        None,
    ) {
        Ok(image) => return Ok((image, true)),
        Err(e @ Error::Corrupt { .. }) if options.partial && options.size_hint.is_some() => {
            if let Some(image) = decode_without_frame(bytes, options) {
                return Ok((image, true));
            }
            return Err(e);
        }
        Err(Error::Unsupported { .. }) => {}
        Err(e) => return Err(e),
    }
    if is_arithmetic(bytes) {
        let fast = wide::coefficients_with_transform(bytes, &options.limits).and_then(|(coefficients, adobe)| {
            dec::decode_coefficients(coefficients, adobe, options.scale, &options.limits)
        });
        match fast {
            Ok(image) => return Ok((image, true)),
            Err(Error::Unsupported { .. }) => {}
            Err(e) => return Err(e),
        }
    }
    let image = wide::decode(bytes, &options.limits, options.scale.factor() as usize)?;
    Ok((image, true))
}

/// The sampling that decodes the whole stream without an error wins, 4:2:0 with its damage is the fallback.
fn decode_without_frame(bytes: &[u8], options: &DecodeOptions) -> Option<Image> {
    let (width, height) = options.size_hint?;
    let assumed = |sampling| dec::Assumed {
        width: width as usize,
        height: height as usize,
        sampling,
    };
    let run = |partial, sampling| {
        dec::decode_with(
            bytes,
            options.scale,
            &options.limits,
            partial,
            options.threads,
            Some(assumed(sampling)),
        )
        .ok()
    };
    [(2, 2), (1, 1), (2, 1)]
        .into_iter()
        .find_map(|sampling| run(false, sampling))
        .or_else(|| run(true, (2, 2)))
}

/// Unconverted component planes at full size, for containers that carry the colour matrix themselves.
#[cfg(feature = "heif")]
pub(crate) fn decode_planes(bytes: &[u8], limits: &crate::Limits) -> Result<(usize, usize, Vec<Vec<u8>>)> {
    wide::decode_planes(bytes, limits)
}

/// A cheap scan for an arithmetic SOF marker; a false hit only costs a failed fast attempt.
fn is_arithmetic(bytes: &[u8]) -> bool {
    bytes.windows(2).any(|m| m[0] == 0xFF && matches!(m[1], 0xC9..=0xCB))
}

/// Ink amounts of a four-component 8-bit JPEG (CMYK or YCCK) without the conversion to RGB.
pub(crate) fn decode_cmyk(bytes: &[u8], limits: &crate::Limits) -> Result<(usize, usize, Vec<u8>)> {
    wide::decode_cmyk(bytes, limits)
}

/// `decode_cmyk` for 8 and 12-bit streams: width, height, precision and the ink amounts.
pub(crate) fn decode_cmyk16(bytes: &[u8], limits: &crate::Limits) -> Result<(usize, usize, u32, Vec<u16>)> {
    wide::decode_cmyk16(bytes, limits)
}
