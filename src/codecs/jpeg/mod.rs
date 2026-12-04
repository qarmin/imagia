//! Lossy JPEG decoding: the own decoder (`jpeg_dec`, libjpeg-turbo's pixels) for Huffman sequential and progressive
//! streams, `wide` (clear, slow, any sampling, arithmetic, 12-bit, CMYK and YCCK converted to RGB) for the rest, with
//! scaled output by box averaging. Encoding is `jpeg_enc`.

mod arith;
mod arith_enc;
pub(crate) mod dec;
pub(crate) mod enc;
pub(crate) mod enc12;
mod prog;
#[cfg(target_arch = "x86_64")]
mod simd_x86;
pub mod transform;
mod wide;

use super::DecodeOptions;
use crate::{Error, Image, Result};

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<(Image, bool)> {
    match dec::decode(bytes, options.scale, &options.limits) {
        Ok(image) => return Ok((image, true)),
        Err(Error::Unsupported { .. }) => {}
        Err(e) => return Err(e),
    }
    let image = wide::decode(bytes, &options.limits)?;
    Ok((box_scale(image, options.scale.factor() as usize)?, false))
}

/// Unconverted component planes at full size, for containers that carry the colour matrix themselves.
pub(crate) fn decode_planes(bytes: &[u8], limits: &crate::Limits) -> Result<(usize, usize, Vec<Vec<u8>>)> {
    wide::decode_planes(bytes, limits)
}

/// Average of `factor` x `factor` pixel boxes, `ceil(side / factor)` per side like libjpeg's scaled decoding.
fn box_scale(image: Image, factor: usize) -> Result<Image> {
    if factor == 1 {
        return Ok(image);
    }
    let (w, h, ch) = (image.width() as usize, image.height() as usize, image.channels());
    let (ow, oh) = (w.div_ceil(factor), h.div_ceil(factor));
    let samples = image.samples_u16();
    let mut out = Vec::with_capacity(ow * oh * ch);
    for oy in 0..oh {
        for ox in 0..ow {
            for c in 0..ch {
                let (mut sum, mut n) = (0u32, 0u32);
                for y in oy * factor..((oy + 1) * factor).min(h) {
                    for x in ox * factor..((ox + 1) * factor).min(w) {
                        sum += u32::from(samples[(y * w + x) * ch + c]);
                        n += 1;
                    }
                }
                out.push(((sum + n / 2) / n) as u16);
            }
        }
    }
    Image::from_samples(ow as u32, oh as u32, image.bits(), image.color(), out)
}
