//! Operations on decoded images, for every bit depth and colour type, and the `_rgba8` ones on borrowed 8-bit RGBA buffers.

use crate::prelude::*;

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
    let f = (factor as usize).min(w.max(h));
    let (ow, oh) = (w.div_ceil(f), h.div_ceil(f));
    let pixels = match image.pixels() {
        Pixels::U8(v) => Pixels::U8(box_means(v, (w, h, c), f)),
        Pixels::U16(v) => Pixels::U16(box_means(v, (w, h, c), f)),
    };
    Image::new(ow as u32, oh as u32, image.bits(), image.color(), pixels).unwrap_or_else(|_| image.clone())
}

#[cfg(feature = "resize")]
fn sample_count(width: u32, height: u32, per_pixel: usize) -> crate::Result<usize> {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(per_pixel))
        .filter(|&n| isize::try_from(n).is_ok())
        .ok_or_else(|| crate::Error::InvalidArgument("target size overflows".into()))
}

fn box_means<T: BoxSample>(samples: &[T], (w, h, c): (usize, usize, usize), f: usize) -> Vec<T> {
    let mut boxed = BoxRows::new((w, h, c), f);
    for row in samples.chunks_exact((w * c).max(1)) {
        boxed.push(row);
    }
    boxed.finish()
}

/// A sample type [`BoxRows`] averages.
pub(crate) trait BoxSample: Copy + Into<u32> {
    /// A mean, already in range.
    fn narrow(mean: u64) -> Self;
}

impl BoxSample for u8 {
    fn narrow(mean: u64) -> Self {
        mean as Self
    }
}

impl BoxSample for u16 {
    fn narrow(mean: u64) -> Self {
        mean as Self
    }
}

/// Rows of interleaved samples (`c` per pixel) averaged in `f` x `f` blocks as they arrive, so a decoder can shrink
/// without keeping the picture; the blocks of the right and bottom edges are cut to the picture. The rows of a block
/// are summed first (contiguous, so vectorised), then each block's columns.
pub(crate) struct BoxRows<T> {
    // f rows of samples up to 65535 stay below 2^32 for any f a picture can have
    columns: Vec<u32>,
    out: Vec<T>,
    channels: usize,
    factor: usize,
    rows: usize,
}

impl<T: BoxSample> BoxRows<T> {
    pub(crate) fn new((w, h, c): (usize, usize, usize), factor: usize) -> Self {
        Self {
            columns: vec![0; w * c],
            out: Vec::with_capacity(w.div_ceil(factor) * h.div_ceil(factor) * c),
            channels: c,
            factor,
            rows: 0,
        }
    }

    pub(crate) fn push(&mut self, row: &[T]) {
        let columns = self.columns.iter_mut().zip(row);
        if self.rows == 0 {
            columns.for_each(|(s, &v)| *s = v.into());
        } else {
            columns.for_each(|(s, &v)| *s += v.into());
        }
        self.rows += 1;
        if self.rows == self.factor {
            self.emit();
        }
    }

    pub(crate) fn finish(mut self) -> Vec<T> {
        if self.rows > 0 {
            self.emit();
        }
        self.out
    }

    fn emit(&mut self) {
        let (columns, f, rows, out) = (&self.columns, self.factor, self.rows, &mut self.out);
        // a block of up to 256 x 256 samples of 65535 still sums below 2^32
        if f <= NARROW_SUM_MAX_FACTOR {
            match self.channels {
                1 => emit_blocks::<T, u32, 1>(columns, f, rows, out),
                2 => emit_blocks::<T, u32, 2>(columns, f, rows, out),
                3 => emit_blocks::<T, u32, 3>(columns, f, rows, out),
                _ => emit_blocks::<T, u32, 4>(columns, f, rows, out),
            }
        } else {
            match self.channels {
                1 => emit_blocks::<T, u64, 1>(columns, f, rows, out),
                2 => emit_blocks::<T, u64, 2>(columns, f, rows, out),
                3 => emit_blocks::<T, u64, 3>(columns, f, rows, out),
                _ => emit_blocks::<T, u64, 4>(columns, f, rows, out),
            }
        }
        self.rows = 0;
    }
}

const NARROW_SUM_MAX_FACTOR: usize = 256;

fn emit_blocks<T, A, const C: usize>(columns: &[u32], f: usize, block_rows: usize, out: &mut Vec<T>)
where
    T: BoxSample,
    A: Copy + Default + From<u32> + Into<u64> + core::ops::AddAssign,
{
    for block in columns.chunks(f * C) {
        let (pixels, _) = block.as_chunks::<C>();
        let mut sum = [A::default(); C];
        for pixel in pixels {
            for (s, &v) in sum.iter_mut().zip(pixel) {
                *s += A::from(v);
            }
        }
        let n = (pixels.len() * block_rows) as u64;
        out.extend(sum.iter().map(|&s| T::narrow((s.into() + n / 2) / n)));
    }
}

/// Resamples to `width` x `height` by area (box filter; bilinear without the `resize` feature), for scales that are not a whole divisor.
pub(crate) fn downscale_area(image: &Image, width: u32, height: u32) -> crate::Result<Image> {
    #[cfg(feature = "resize")]
    return image.resize(width, height, Filter::Box);
    #[cfg(not(feature = "resize"))]
    return image.resize_bilinear(width, height);
}
