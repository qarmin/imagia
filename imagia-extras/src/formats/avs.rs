//! AVS X images (`ImageMagick`'s .avs): width and height as big-endian u32, then ARGB bytes. Always RGBA. Has no magic
//! number, so detection checks that the file size matches the header exactly.

use imagia::{ColorType, Image, Pixels, Result};

use crate::{
    Options,
    detect::avs_header,
    support::{corrupt, unsupported},
};

const CODEC: &str = "avs";

pub fn decode(bytes: &[u8], options: &Options) -> Result<Image> {
    let (w, h) = avs_header(bytes).ok_or_else(|| corrupt(CODEC, "missing header"))?;
    options.limits.check(w as u32, h as u32, 4, 1)?;
    let data = bytes
        .get(8..8 + w * h * 4)
        .ok_or_else(|| corrupt(CODEC, "truncated data"))?;
    let out = data
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[1], p[2], p[3], p[0]])
        .collect();
    Image::from_u8(w as u32, h as u32, ColorType::Rgba, out)
}

pub fn encode(image: &Image) -> Result<Vec<u8>> {
    let Pixels::U8(samples) = image.pixels() else {
        return Err(unsupported(CODEC, "more than 8 bits per sample"));
    };
    if image.bits() != 8 {
        return Err(unsupported(CODEC, format!("{}-bit samples", image.bits())));
    }
    let mut out = Vec::with_capacity(8 + image.pixel_count() * 4);
    out.extend_from_slice(&image.width().to_be_bytes());
    out.extend_from_slice(&image.height().to_be_bytes());
    for p in samples.chunks_exact(image.channels()) {
        out.extend_from_slice(&match image.color() {
            ColorType::Gray => [255, p[0], p[0], p[0]],
            ColorType::GrayAlpha => [p[1], p[0], p[0], p[0]],
            ColorType::Rgb => [255, p[0], p[1], p[2]],
            ColorType::Rgba => [p[3], p[0], p[1], p[2]],
            ColorType::Cmyk => return Err(unsupported(CODEC, "CMYK images")),
        });
    }
    Ok(out)
}
