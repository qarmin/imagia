use crate::{Error, Result, prelude::*};

const BLOCK: [(u32, u32); 4] = [(0, 0), (1, 0), (0, 1), (1, 1)];

/// Halves tightly packed straight 8-bit RGBA of `width` x `height` in both directions (sides rounded up), one level of a mipmap chain: every pixel is the mean of a 2x2 block, the colours weighted by alpha (averaged premultiplied, then straight again, so transparent pixels do not darken the edges of a picture) and rounded to the nearest level; an odd last column or row is repeated.
pub fn halve_rgba8(width: u32, height: u32, pixels: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    if width == 0 || height == 0 || pixels.len() as u64 != u64::from(width) * u64::from(height) * 4 {
        return Err(Error::InvalidArgument(format!(
            "{} bytes are no {width}x{height} RGBA8 picture",
            pixels.len()
        )));
    }
    let (half_width, half_height) = (width.div_ceil(2), height.div_ceil(2));
    let rgba = pixels.as_chunks::<4>().0;
    let pixel =
        |x: u32, y: u32| rgba[y.min(height - 1) as usize * width as usize + x.min(width - 1) as usize].map(u32::from);
    let mut out = Vec::with_capacity(half_width as usize * half_height as usize * 4);
    for y in 0..half_height {
        for x in 0..half_width {
            let mut sums = [0_u32; 4];
            for (dx, dy) in BLOCK {
                let [r, g, b, a] = pixel(x * 2 + dx, y * 2 + dy);
                for (sum, weighted) in sums.iter_mut().zip([r * a, g * a, b * a, a]) {
                    *sum += weighted;
                }
            }
            let [r, g, b, alpha] = sums;
            for sum in [r, g, b] {
                out.push((sum + alpha / 2).checked_div(alpha).unwrap_or(0) as u8);
            }
            out.push(((alpha + 2) / 4) as u8);
        }
    }
    Ok((half_width, half_height, out))
}
