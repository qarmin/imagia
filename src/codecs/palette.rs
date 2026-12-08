//! Palette helpers for the encoders that write colour tables.

#[cfg(any(feature = "bmp", feature = "tga", feature = "gem", feature = "pcx", feature = "tim"))]
use std::collections::HashMap;

#[cfg(any(feature = "bmp", feature = "tga", feature = "gem", feature = "pcx", feature = "tim"))]
use crate::{ColorType, Image};

/// Palette index per pixel and the palette in first-seen order, for an 8-bit gray or RGB image (alpha is dropped)
/// with at most `limit` (up to 256) colours; `None` when there are more or the samples are not 8 bits.
#[cfg(any(feature = "bmp", feature = "tga", feature = "gem", feature = "pcx", feature = "tim"))]
pub(super) fn exact(image: &Image, limit: usize) -> Option<(Vec<u8>, Vec<[u8; 3]>)> {
    let flat = image.to_color(ColorType::Rgb);
    let mut seen: HashMap<[u8; 3], u8> = HashMap::new();
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut indices = Vec::with_capacity(image.pixel_count());
    for p in flat.as_u8()?.as_chunks::<3>().0 {
        let index = match seen.get(p) {
            Some(&index) => index,
            None => {
                if palette.len() >= limit.min(256) {
                    return None;
                }
                let index = palette.len() as u8;
                seen.insert(*p, index);
                palette.push(*p);
                index
            }
        };
        indices.push(index);
    }
    Some((indices, palette))
}

/// Monochrome hardware (and RECOIL) shows a clear bit as white whatever the palette says, so the brighter of the
/// (at most two) ST palette words takes index 0.
#[cfg(any(feature = "degas", feature = "neochrome"))]
pub(crate) fn mono_bright_first(palette: &mut Vec<u16>, pixels: &mut [usize]) {
    let luma = |word: u16| (word >> 8 & 7) * 3 + (word >> 4 & 7) * 6 + (word & 7);
    let Some(&first) = palette.first() else {
        return;
    };
    if luma(palette.get(1).copied().unwrap_or(0x777)) > luma(first) {
        if palette.len() == 1 {
            palette.push(0x777);
        }
        palette.swap(0, 1);
        for i in pixels.iter_mut() {
            *i ^= 1;
        }
    }
}
