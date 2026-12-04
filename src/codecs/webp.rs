//! WebP through image-webp: decodes lossy and lossless (first frame), encodes lossless (VP8L).

use std::io::Cursor;

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "webp";

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes)).map_err(|e| Error::corrupt(CODEC, e))?;
    decoder.set_memory_limit(usize::try_from(options.limits.max_bytes).unwrap_or(usize::MAX));
    let (w, h) = decoder.dimensions();
    options.limits.check(w, h, 4, 1)?;
    let color = if decoder.has_alpha() {
        ColorType::Rgba
    } else {
        ColorType::Rgb
    };
    let mut buf = vec![
        0;
        decoder
            .output_buffer_size()
            .ok_or_else(|| Error::corrupt(CODEC, "output size"))?
    ];
    decoder.read_image(&mut buf).map_err(|e| Error::corrupt(CODEC, e))?;
    Image::from_u8(w, h, color, buf)
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let data = image
        .as_u8()
        .filter(|_| image.bits() == 8)
        .ok_or_else(|| Error::unsupported(CODEC, "WebP takes 8-bit images"))?;
    let color = match image.color() {
        ColorType::Gray => image_webp::ColorType::L8,
        ColorType::GrayAlpha => image_webp::ColorType::La8,
        ColorType::Rgb => image_webp::ColorType::Rgb8,
        ColorType::Rgba => image_webp::ColorType::Rgba8,
    };
    let mut out = Vec::new();
    image_webp::WebPEncoder::new(&mut out)
        .encode(data, image.width(), image.height(), color)
        .map_err(|e| Error::unsupported(CODEC, e))?;
    Ok(out)
}
