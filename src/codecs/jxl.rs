//! JPEG XL lossless: zune-jpegxl encodes (fast modular, size close to libjxl effort 1), jxl-oxide decodes
//! (lossy files too). jxl-encoder is not used: jxl-oxide cannot read its effort 3+ output.

use std::io::Cursor;

use zune_core::bit_depth::BitDepth;
use zune_core::colorspace::ColorSpace;
use zune_core::options::EncoderOptions;

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "jxl";

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    // zune-jpegxl drops the alpha of 16-bit gray-alpha images (reads back as 0), so those go in as RGBA
    if image.color() == ColorType::GrayAlpha && image.bits() > 8 {
        return encode(&image.to_color(ColorType::Rgba));
    }
    let space = match image.color() {
        ColorType::Gray => ColorSpace::Luma,
        ColorType::GrayAlpha => ColorSpace::LumaA,
        ColorType::Rgb => ColorSpace::RGB,
        ColorType::Rgba => ColorSpace::RGBA,
    };
    // 9-16 bit images go in as 16-bit: the stream keeps the values, a reader gets them back unscaled.
    let (depth, data) = match image.pixels() {
        crate::Pixels::U8(v) => (BitDepth::Eight, v.clone()),
        crate::Pixels::U16(v) => (BitDepth::Sixteen, v.iter().flat_map(|s| s.to_ne_bytes()).collect()),
    };
    let options = EncoderOptions::new(image.width() as usize, image.height() as usize, space, depth).set_num_threads(1);
    let mut out = Vec::new();
    zune_jpegxl::JxlSimpleEncoder::new(&data, options)
        .encode(&mut out)
        .map_err(|e| Error::unsupported(CODEC, format!("{e:?}")))?;
    Ok(out)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let image = jxl_oxide::JxlImage::builder()
        .pool(jxl_oxide::JxlThreadPool::none())
        .read(Cursor::new(bytes))
        .map_err(|e| Error::corrupt(CODEC, e))?;
    let (w, h) = (image.width(), image.height());
    let bits = image.image_header().metadata.bit_depth.bits_per_sample();
    let render = image.render_frame(0).map_err(|e| Error::corrupt(CODEC, e))?;
    let mut stream = render.stream();
    let color = match stream.channels() {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        _ => ColorType::Rgba,
    };
    options.limits.check(w, h, color.channels(), 2)?;
    let mut buf = vec![0_u16; w as usize * h as usize * color.channels()];
    let written = stream.write_to_buffer(&mut buf);
    if written != buf.len() {
        return Err(Error::corrupt(CODEC, format!("{written} of {} samples", buf.len())));
    }
    // jxl-oxide hands out full-range 16-bit samples; map them back to the stream's bit depth.
    let bits = bits.clamp(1, 16) as u8;
    let max = u32::from(crate::max_value(bits));
    let samples = buf
        .into_iter()
        .map(|v| ((u32::from(v) * max + 32767) / 65535) as u16)
        .collect();
    Image::from_samples(w, h, bits, color, samples)
}
