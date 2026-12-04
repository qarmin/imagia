//! Lossy JPEG decoding: the own decoder (`jpeg_dec`, libjpeg-turbo's pixels) for Huffman sequential and progressive
//! streams, zune-jpeg (also libjpeg-turbo-compatible, with reduced-size IDCT) for arithmetic, 12-bit, CMYK and
//! unusual sampling. Encoding is `jpeg_enc`.

mod arith;
mod arith_enc;
pub(crate) mod dec;
pub(crate) mod enc;
pub(crate) mod enc12;
mod prog;
#[cfg(target_arch = "x86_64")]
mod simd_x86;
mod wide;

use zune_core::colorspace::ColorSpace;
use zune_core::options::{DecoderOptions, JpegScale};

use super::{DecodeOptions, jpeg_family_info};
use crate::{ColorType, Error, Format, Image, Result, Scale};

const CODEC: &str = "jpeg";

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<(Image, bool)> {
    match dec::decode(bytes, options.scale, &options.limits) {
        Ok(image) => return Ok((image, true)),
        Err(Error::Unsupported { .. }) => {}
        Err(e) => return Err(e),
    }
    let info = jpeg_family_info(Format::Jpeg, bytes)?;
    if info.bits > 8 {
        match wide::decode(bytes, &options.limits) {
            Ok(image) => return Ok((image, false)),
            Err(Error::Unsupported { .. }) => {}
            Err(e) => return Err(e),
        }
    }
    options.limits.check(info.width, info.height, info.channels.min(3), 1)?;
    let gray = info.channels == 1;
    let mut zune = DecoderOptions::default()
        .jpeg_set_out_colorspace(if gray { ColorSpace::Luma } else { ColorSpace::RGB })
        .set_max_width(options.limits.max_side as usize)
        .set_max_height(options.limits.max_side as usize);
    let scale = match options.scale {
        Scale::Full => None,
        Scale::Half => Some(JpegScale::Half),
        Scale::Quarter => Some(JpegScale::Quarter),
        Scale::Eighth => Some(JpegScale::Eighth),
    };
    zune = zune.jpeg_set_scale(scale);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(std::io::Cursor::new(bytes), zune);
    let pixels = match decoder.decode() {
        Ok(pixels) => pixels,
        Err(e) => {
            return match wide::decode(bytes, &options.limits) {
                Ok(image) => Ok((image, false)),
                Err(Error::Unsupported { .. }) => Err(Error::corrupt(CODEC, format!("{e:?}"))),
                Err(other) => Err(other),
            };
        }
    };
    let (w, h) = decoder
        .output_dimensions()
        .ok_or_else(|| Error::corrupt(CODEC, "no dimensions"))?;
    let color = if gray { ColorType::Gray } else { ColorType::Rgb };
    let image = Image::from_u8(w as u32, h as u32, color, pixels)?;
    Ok((image, true))
}
