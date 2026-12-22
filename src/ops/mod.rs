//! Operations on decoded images, for every bit depth and colour type, and the `_rgba8` ones on borrowed 8-bit RGBA buffers.

mod adjust;
mod alpha;
mod blend;
mod box_blur;
mod compose;
mod convert;
mod filter;
#[cfg(feature = "resize")]
mod filters;
mod float;
mod float_adjust;
mod float_filter;
mod halve;
mod pixels;
pub use pixels::Luma;
#[cfg(feature = "resize")]
mod resize;
mod tone;
mod transform;

pub use alpha::{is_opaque_rgba8, premultiply_rgba8, unpremultiply_rgba8};
pub use convert::{Window, auto_window, to_8bit, window};
pub use halve::halve_rgba8;
#[cfg(feature = "resize")]
pub use resize::Filter;
pub use tone::ToneMap;
pub use transform::{Orientation, orient_u8};

use crate::{Image, Pixels};

/// Averages `factor` x `factor` blocks (edge blocks average what they have): output `ceil(side / factor)`.
pub fn downscale_box(image: &Image, factor: u32) -> Image {
    if factor <= 1 {
        return image.clone();
    }
    let (w, h, c) = (image.width() as usize, image.height() as usize, image.channels());
    let f = factor as usize;
    let (ow, oh) = (w.div_ceil(f), h.div_ceil(f));
    let pixels = match image.pixels() {
        Pixels::U8(v) => Pixels::U8(box_means_of(v, (w, h, c), f, |sum| sum as u8)),
        Pixels::U16(v) => Pixels::U16(box_means_of(v, (w, h, c), f, |sum| sum as u16)),
    };
    Image::new(ow as u32, oh as u32, image.bits(), image.color(), pixels).unwrap_or_else(|_| image.clone())
}

fn add_row<T: Copy + Into<u32>>(columns: &mut [u32], row: &[T]) {
    for (s, &v) in columns.iter_mut().zip(row) {
        *s += v.into();
    }
}

/// The rounded mean of every `f` x `f` block of interleaved samples, the blocks of the right and bottom edges cut
/// to the picture. The rows of a block are summed first (contiguous, so vectorised), then each block's columns.
fn box_means_of<T: Copy + Into<u32>>(
    samples: &[T],
    (w, h, c): (usize, usize, usize),
    f: usize,
    narrow: impl Fn(u64) -> T,
) -> Vec<T> {
    match c {
        1 => box_means::<T, 1>(samples, (w, h), f, narrow),
        2 => box_means::<T, 2>(samples, (w, h), f, narrow),
        3 => box_means::<T, 3>(samples, (w, h), f, narrow),
        _ => box_means::<T, 4>(samples, (w, h), f, narrow),
    }
}

fn box_means<T: Copy + Into<u32>, const C: usize>(
    samples: &[T],
    (w, h): (usize, usize),
    f: usize,
    narrow: impl Fn(u64) -> T,
) -> Vec<T> {
    let (ow, oh) = (w.div_ceil(f), h.div_ceil(f));
    // f rows of samples up to 65535 stay below 2^32 for any f a picture can have
    let mut columns = vec![0_u32; w * C];
    let mut out = Vec::with_capacity(ow * oh * C);
    for oy in 0..oh {
        columns.fill(0);
        let rows = oy * f..((oy + 1) * f).min(h);
        let block_rows = rows.len() as u64;
        for y in rows {
            add_row(&mut columns, &samples[y * w * C..(y + 1) * w * C]);
        }
        for block in columns.chunks(f * C) {
            let (pixels, _) = block.as_chunks::<C>();
            let mut sum = [0_u64; C];
            for pixel in pixels {
                for (s, &v) in sum.iter_mut().zip(pixel) {
                    *s += u64::from(v);
                }
            }
            let n = pixels.len() as u64 * block_rows;
            out.extend(sum.iter().map(|&s| narrow((s + n / 2) / n)));
        }
    }
    out
}

/// Resamples to `width` x `height` by area (box filter; bilinear without the `resize` feature), for scales that are not a whole divisor.
pub(crate) fn downscale_area(image: &Image, width: u32, height: u32) -> crate::Result<Image> {
    #[cfg(feature = "resize")]
    return image.resize(width, height, Filter::Box);
    #[cfg(not(feature = "resize"))]
    return image.resize_bilinear(width, height);
}
