//! Lossy JPEG decoding: the own decoder (`jpeg_dec`, libjpeg-turbo's pixels) for Huffman sequential and progressive
//! streams, `wide` (clear, slow, any sampling, arithmetic, 12-bit, CMYK and YCCK converted to RGB) for the rest, with
//! scaled output by a reduced IDCT. Encoding is `jpeg_enc`.

use crate::prelude::*;

mod arith;
mod arith_enc;
pub(crate) mod components;
pub(crate) mod dec;
pub(crate) mod enc;
pub(crate) mod enc12;
pub(crate) mod enc_cmyk;
mod exif_patch;
mod hierarchical;
mod idct_small;
mod prog;
#[cfg(target_arch = "x86_64")]
mod simd_x86;
pub mod transform;
mod trellis;
mod wide;

use super::DecodeOptions;
use crate::{Error, Format, Image, Info, Result, Subsampling, YuvLayout, YuvPlane};

const CODEC: &str = "jpeg";

impl DecodeOptions {
    fn damage(&self) -> dec::Damage {
        dec::Damage::new(self.partial, self.strict)
    }
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<(Image, bool)> {
    if super::jpeg_hierarchy::is_hierarchical(bytes) {
        return Ok((hierarchical::decode(bytes, &options.limits, options.partial)?, false));
    }
    match dec::decode_with(
        bytes,
        options.scale,
        &options.limits,
        options.damage(),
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
        match arithmetic(bytes, options, dec::Target::Pixels) {
            Ok(decoded) => return Ok((decoded.into_image(), true)),
            Err(Error::Unsupported { .. }) => {}
            Err(e) => return Err(e),
        }
    }
    let image = wide::decode(
        bytes,
        &options.limits,
        options.scale.numerator() as usize,
        options.partial,
    )?;
    Ok((image, true))
}

fn arithmetic(bytes: &[u8], options: &DecodeOptions, target: dec::Target) -> Result<dec::Decoded> {
    arithmetic_scaled(bytes, options.scale, &options.limits, target, options.partial)
}

fn arithmetic_scaled(
    bytes: &[u8],
    scale: crate::Scale,
    limits: &crate::Limits,
    target: dec::Target,
    partial: bool,
) -> Result<dec::Decoded> {
    wide::coefficients_with_transform(bytes, limits, partial, scale.numerator() as usize)
        .and_then(|(coefficients, adobe)| dec::decode_coefficients(coefficients, adobe, scale, limits, target))
}

/// The own decoder's gray or RGB pixels written into `buffer` (its allocation is reused); `None` when the stream
/// needs one of the other decoders, then `buffer` may be left empty.
pub(crate) fn decode_into(bytes: &[u8], options: &DecodeOptions, buffer: &mut Vec<u8>) -> Result<Option<Info>> {
    decode_target_into(bytes, options, dec::Target::Pixels, buffer)
}

/// [`decode_into`] with opaque RGBA pixels.
pub(crate) fn decode_rgba_into(bytes: &[u8], options: &DecodeOptions, buffer: &mut Vec<u8>) -> Result<Option<Info>> {
    decode_target_into(bytes, options, dec::Target::Rgba, buffer)
}

fn decode_target_into(
    bytes: &[u8],
    options: &DecodeOptions,
    target: dec::Target,
    buffer: &mut Vec<u8>,
) -> Result<Option<Info>> {
    if super::jpeg_hierarchy::is_hierarchical(bytes) {
        return Ok(None);
    }
    let decoded = dec::decode_into(
        bytes,
        options.scale,
        &options.limits,
        options.damage(),
        options.threads,
        None,
        target,
        core::mem::take(buffer),
    );
    match decoded {
        Ok(decoded) => {
            *buffer = decoded.data;
            Ok(Some(Info {
                format: Format::Jpeg,
                width: decoded.width as u32,
                height: decoded.height as u32,
                bits: 8,
                channels: match (decoded.rgba, decoded.gray) {
                    (true, _) => 4,
                    (false, true) => 1,
                    (false, false) => 3,
                },
            }))
        }
        Err(Error::Unsupported { .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// YCbCr (or gray) planes in the sampling of the file, written into `buffer` (its allocation is reused).
pub(crate) fn decode_yuv(bytes: &[u8], options: &DecodeOptions, buffer: &mut Vec<u8>) -> Result<YuvLayout> {
    if super::jpeg_hierarchy::is_hierarchical(bytes) {
        return Err(Error::unsupported(CODEC, "YCbCr planes of a hierarchical JPEG"));
    }
    let decoded = match dec::decode_into(
        bytes,
        options.scale,
        &options.limits,
        options.damage(),
        options.threads,
        None,
        dec::Target::Planes,
        core::mem::take(buffer),
    ) {
        Err(Error::Unsupported { .. }) if is_arithmetic(bytes) => arithmetic(bytes, options, dec::Target::Planes),
        other => other,
    }?;
    let subsampling = match (decoded.gray, decoded.chroma_factors) {
        (true, _) => None,
        (false, (1, 1)) => Some(Subsampling::S444),
        (false, (2, 1)) => Some(Subsampling::S422),
        (false, (2, 2)) => Some(Subsampling::S420),
        (false, (h, v)) => {
            return Err(Error::unsupported(CODEC, format!("chroma sampled {h}x{v}")));
        }
    };
    let planes = decoded
        .planes
        .iter()
        .map(|p| YuvPlane {
            offset: p.offset,
            width: p.width as u32,
            height: p.height as u32,
        })
        .collect();
    *buffer = decoded.data;
    Ok(YuvLayout {
        width: decoded.width as u32,
        height: decoded.height as u32,
        subsampling,
        planes,
    })
}

/// The sampling that decodes the whole stream without an error wins, 4:2:0 with its damage is the fallback.
fn decode_without_frame(bytes: &[u8], options: &DecodeOptions) -> Option<Image> {
    let (width, height) = options.size_hint?;
    let assumed = |sampling| dec::Assumed {
        width: width as usize,
        height: height as usize,
        sampling,
    };
    let run = |damage, sampling| {
        dec::decode_with(
            bytes,
            options.scale,
            &options.limits,
            damage,
            options.threads,
            Some(assumed(sampling)),
        )
        .ok()
    };
    [(2, 2), (1, 1), (2, 1)]
        .into_iter()
        .find_map(|sampling| run(dec::Damage::Tolerate, sampling))
        .or_else(|| run(dec::Damage::Keep, (2, 2)))
}

/// Unconverted component planes at full size, for containers that carry the colour matrix themselves.
#[cfg(all(feature = "jpeg", any(feature = "heif", feature = "avif")))]
pub(crate) fn decode_planes(bytes: &[u8], limits: &crate::Limits) -> Result<(usize, usize, Vec<Vec<u8>>)> {
    wide::decode_planes(bytes, limits)
}

/// A cheap scan for an arithmetic SOF marker; a false hit only costs a failed fast attempt.
fn is_arithmetic(bytes: &[u8]) -> bool {
    bytes.windows(2).any(|m| m[0] == 0xFF && matches!(m[1], 0xC9..=0xCB))
}

/// Ink amounts of a four-component 8-bit JPEG (CMYK or YCCK) without the conversion to RGB.
pub(crate) fn decode_cmyk(bytes: &[u8], limits: &crate::Limits) -> Result<(usize, usize, Vec<u8>)> {
    match own_samples(bytes, limits, false, dec::Target::Cmyk) {
        Err(Error::Unsupported { .. }) => wide::decode_cmyk(bytes, limits),
        other => other,
    }
}

/// The four components of an 8-bit stream interleaved as stored, without colour conversion or inversion.
#[cfg(feature = "tiff")]
pub(crate) fn decode_stored_inks(
    bytes: &[u8],
    limits: &crate::Limits,
    partial: bool,
) -> Result<(usize, usize, Vec<u8>)> {
    own_samples(bytes, limits, partial, dec::Target::CmykStored)
}

/// The samples of a stream as the own decoder reads them, in the form `target` asks for.
pub(super) fn own_samples(
    bytes: &[u8],
    limits: &crate::Limits,
    partial: bool,
    target: dec::Target,
) -> Result<(usize, usize, Vec<u8>)> {
    own_samples_scaled(bytes, crate::Scale::Full, limits, partial, target)
}

/// 8-bit ink amounts of a CMYK or YCCK JPEG at `scale` (the reduced IDCT, as for RGB): width, height and samples.
pub(crate) fn decode_cmyk_scaled(
    bytes: &[u8],
    scale: crate::Scale,
    limits: &crate::Limits,
    partial: bool,
) -> Result<(usize, usize, Vec<u8>)> {
    own_samples_scaled(bytes, scale, limits, partial, dec::Target::Cmyk)
}

fn own_samples_scaled(
    bytes: &[u8],
    scale: crate::Scale,
    limits: &crate::Limits,
    partial: bool,
    target: dec::Target,
) -> Result<(usize, usize, Vec<u8>)> {
    let damage = dec::Damage::new(partial, false);
    let huffman = dec::decode_into(bytes, scale, limits, damage, 1, None, target, Vec::new());
    let decoded = match huffman {
        Err(Error::Unsupported { .. }) if is_arithmetic(bytes) => {
            arithmetic_scaled(bytes, scale, limits, target, partial)
        }
        other => other,
    }?;
    Ok((decoded.width, decoded.height, decoded.data))
}

/// `decode_cmyk` for 8 and 12-bit streams: width, height, precision and the ink amounts.
pub(crate) fn decode_cmyk16(
    bytes: &[u8],
    limits: &crate::Limits,
    partial: bool,
) -> Result<(usize, usize, u32, Vec<u16>)> {
    match own_samples(bytes, limits, partial, dec::Target::Cmyk) {
        Ok((w, h, inks)) => Ok((w, h, 8, inks.into_iter().map(u16::from).collect())),
        Err(Error::Unsupported { .. }) => wide::decode_cmyk16(bytes, limits, partial),
        Err(e) => Err(e),
    }
}
