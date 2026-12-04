//! Camera raw (DNG and the formats rawler knows) developed with rawler's default pipeline (demosaic,
//! white balance, colour calibration, sRGB) to 16-bit RGB.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "raw";

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let source = rawler::rawsource::RawSource::new_from_slice(bytes);
    let raw =
        rawler::decode(&source, &rawler::decoders::RawDecodeParams::default()).map_err(|e| Error::corrupt(CODEC, e))?;
    options.limits.check(raw.width as u32, raw.height as u32, 3, 2)?;
    let developed = rawler::imgop::develop::RawDevelop::default()
        .develop_intermediate(&raw)
        .map_err(|e| Error::corrupt(CODEC, e))?;
    let image = developed
        .to_dynamic_image()
        .ok_or_else(|| Error::corrupt(CODEC, "develop produced no image"))?;
    let (w, h) = (image.width(), image.height());
    match image {
        image::DynamicImage::ImageLuma16(b) => Image::from_u16(w, h, 16, ColorType::Gray, b.into_raw()),
        image::DynamicImage::ImageRgb16(b) => Image::from_u16(w, h, 16, ColorType::Rgb, b.into_raw()),
        image::DynamicImage::ImageRgba16(b) => Image::from_u16(w, h, 16, ColorType::Rgba, b.into_raw()),
        other => Err(Error::unsupported(CODEC, format!("developed as {:?}", other.color()))),
    }
}
