//! Nokia over-the-air bitmap: `00 width height 01` (one-byte sides, so at most 255x255) and 1-bit rows, 1 = black. No
//! magic number, so detection checks that the file size matches the header exactly.

use super::DecodeOptions;
use crate::format::otb_header;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "otb";

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let (w, h) = otb_header(bytes).ok_or_else(|| Error::corrupt(CODEC, "missing header"))?;
    options.limits.check(w as u32, h as u32, 1, 1)?;
    let stride = w.div_ceil(8);
    let out = bytes[4..]
        .chunks_exact(stride)
        .flat_map(|r| (0..w).map(move |x| 1 - ((r[x / 8] >> (7 - x % 8)) & 1)))
        .collect();
    Image::new(w as u32, h as u32, 1, ColorType::Gray, Pixels::U8(out))
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let (ColorType::Gray, 1, Pixels::U8(samples)) = (image.color(), image.bits(), image.pixels()) else {
        return Err(Error::unsupported(CODEC, "only 1-bit gray"));
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w > 255 || h > 255 {
        return Err(Error::unsupported(CODEC, "sides above 255"));
    }
    let mut out = vec![0, w as u8, h as u8, 1];
    for row in samples.chunks_exact(w) {
        out.extend(
            row.chunks(8)
                .map(|c| c.iter().enumerate().fold(0u8, |a, (i, &v)| a | ((1 - v) << (7 - i)))),
        );
    }
    Ok(out)
}
