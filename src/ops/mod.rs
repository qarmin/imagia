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
    let samples = image.samples_u16();
    let mut sums = vec![0_u32; ow * c];
    let mut counts = vec![0_u32; ow];
    let mut out = Vec::with_capacity(ow * oh * c);
    for oy in 0..oh {
        sums.fill(0);
        counts.fill(0);
        for y in oy * f..((oy + 1) * f).min(h) {
            let row = &samples[y * w * c..(y + 1) * w * c];
            for x in 0..w {
                let ox = x / f;
                counts[ox] += 1;
                for k in 0..c {
                    sums[ox * c + k] += u32::from(row[x * c + k]);
                }
            }
        }
        for ox in 0..ow {
            let n = counts[ox];
            for k in 0..c {
                out.push(((sums[ox * c + k] + n / 2) / n) as u16);
            }
        }
    }
    rebuild(image, ow as u32, oh as u32, out)
}

/// Resamples to `width` x `height` by area (box filter; bilinear without the `resize` feature), for scales that are not a whole divisor.
pub(crate) fn downscale_area(image: &Image, width: u32, height: u32) -> crate::Result<Image> {
    #[cfg(feature = "resize")]
    return image.resize(width, height, Filter::Box);
    #[cfg(not(feature = "resize"))]
    return image.resize_bilinear(width, height);
}

/// Same bit depth and colour type as `like`, new size and samples (already in range).
pub(crate) fn rebuild(like: &Image, width: u32, height: u32, samples: Vec<u16>) -> Image {
    let pixels = match like.pixels() {
        Pixels::U8(_) => Pixels::U8(samples.into_iter().map(|s| s as u8).collect()),
        Pixels::U16(_) => Pixels::U16(samples),
    };
    Image::new(width, height, like.bits(), like.color(), pixels).unwrap_or_else(|_| like.clone())
}
