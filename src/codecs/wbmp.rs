//! Wireless bitmap (WBMP type 0): 1-bit, 1 = white. Has no magic number, so detection checks that the file size
//! matches the header exactly.

use super::DecodeOptions;
use crate::format::wbmp_header;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "wbmp";

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let (w, h, at) = wbmp_header(bytes).ok_or_else(|| Error::corrupt(CODEC, "missing header"))?;
    options.limits.check(w as u32, h as u32, 1, 1)?;
    let stride = w.div_ceil(8);
    let rows = bytes
        .get(at..at + stride * h)
        .ok_or_else(|| Error::corrupt(CODEC, "truncated data"))?;
    let out = rows
        .chunks_exact(stride)
        .flat_map(|r| (0..w).map(move |x| (r[x / 8] >> (7 - x % 8)) & 1))
        .collect();
    Image::new(w as u32, h as u32, 1, ColorType::Gray, Pixels::U8(out))
}

fn put_multibyte(out: &mut Vec<u8>, v: usize) {
    let groups: Vec<u8> = (0..4)
        .rev()
        .map(|i| ((v >> (7 * i)) & 0x7F) as u8)
        .skip_while(|&g| g == 0)
        .collect();
    let groups = if groups.is_empty() { vec![0] } else { groups };
    let last = groups.len() - 1;
    out.extend(
        groups
            .iter()
            .enumerate()
            .map(|(i, &g)| if i < last { g | 0x80 } else { g }),
    );
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let (ColorType::Gray, 1, Pixels::U8(samples)) = (image.color(), image.bits(), image.pixels()) else {
        return Err(Error::unsupported(CODEC, "only 1-bit gray"));
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w >= 1 << 28 || h >= 1 << 28 {
        return Err(Error::unsupported(CODEC, "side too large"));
    }
    let mut out = vec![0, 0];
    put_multibyte(&mut out, w);
    put_multibyte(&mut out, h);
    for row in samples.chunks_exact(w) {
        out.extend(
            row.chunks(8)
                .map(|c| c.iter().enumerate().fold(0u8, |a, (i, &v)| a | (v << (7 - i)))),
        );
    }
    Ok(out)
}
