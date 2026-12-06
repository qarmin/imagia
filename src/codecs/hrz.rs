//! HRZ slow-scan television images: always 256x240, RGB, one byte per sample holding 6 bits. No header, so detection is
//! by the exact file size.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "hrz";
pub(crate) const WIDTH: usize = 256;
pub(crate) const HEIGHT: usize = 240;
pub(crate) const SIZE: usize = WIDTH * HEIGHT * 3;

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if bytes.len() != SIZE {
        return Err(Error::corrupt(
            CODEC,
            format!("{} bytes instead of {SIZE}", bytes.len()),
        ));
    }
    options.limits.check(WIDTH as u32, HEIGHT as u32, 3, 1)?;
    // 6-bit values are shifted, not scaled, as ImageMagick does (63 becomes 252)
    let data = bytes.iter().map(|&v| (v & 63) << 2).collect();
    Image::from_u8(WIDTH as u32, HEIGHT as u32, ColorType::Rgb, data)
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let Pixels::U8(_) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "more than 8 bits per sample"));
    };
    if image.bits() != 8 || image.width() as usize != WIDTH || image.height() as usize != HEIGHT {
        return Err(Error::unsupported(CODEC, "only 256x240 images with 8-bit samples"));
    }
    let rgb = image.to_color(ColorType::Rgb);
    Ok(rgb.as_u8().unwrap_or_default().iter().map(|&v| v >> 2).collect())
}
