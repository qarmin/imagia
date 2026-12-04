//! Exact palette extraction for the encoders that write colour tables.

use std::collections::HashMap;

use crate::{ColorType, Image};

/// Palette index per pixel and the palette in first-seen order, for an 8-bit gray or RGB image (alpha is dropped)
/// with at most `limit` (up to 256) colours; `None` when there are more or the samples are not 8 bits.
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
