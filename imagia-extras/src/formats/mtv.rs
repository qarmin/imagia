//! MTV ray tracer images: an ASCII "width height" line, then RGB bytes. No magic number, so detection checks that the
//! file size matches the header exactly.

use imagia::{ColorType, Image, Pixels, Result};

use crate::{
    Options,
    detect::mtv_header,
    support::{corrupt, unsupported},
};

const CODEC: &str = "mtv";

pub fn decode(bytes: &[u8], options: &Options) -> Result<Image> {
    let (w, h, start) = mtv_header(bytes).ok_or_else(|| corrupt(CODEC, "missing header"))?;
    options.limits.check(w as u32, h as u32, 3, 1)?;
    let data = bytes
        .get(start..start + w * h * 3)
        .ok_or_else(|| corrupt(CODEC, "truncated data"))?;
    Image::from_u8(w as u32, h as u32, ColorType::Rgb, data.to_vec())
}

pub fn encode(image: &Image) -> Result<Vec<u8>> {
    let Pixels::U8(_) = image.pixels() else {
        return Err(unsupported(CODEC, "more than 8 bits per sample"));
    };
    if image.bits() != 8 {
        return Err(unsupported(CODEC, format!("{}-bit samples", image.bits())));
    }
    let rgb = image.to_color(ColorType::Rgb);
    let mut out = format!("{} {}\n", image.width(), image.height()).into_bytes();
    out.extend_from_slice(rgb.as_u8().unwrap_or_default());
    Ok(out)
}
