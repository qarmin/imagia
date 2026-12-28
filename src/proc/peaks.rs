use super::Gray;
use crate::{ColorType, Error, Image, Result};

/// A local maximum of the luminance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Peak {
    pub x: u32,
    pub y: u32,
    pub value: u16,
}

/// Whether (`x`, `y`) holds the maximum of the `(2 * radius + 1)` square around it. On a plateau only the first pixel
/// in scan order counts, so every plateau yields one peak.
fn is_peak(gray: &Gray, x: usize, y: usize, radius: usize) -> bool {
    let v = gray.at(x, y);
    let (x0, x1) = (x.saturating_sub(radius), x.saturating_add(radius).min(gray.w - 1));
    let (y0, y1) = (y.saturating_sub(radius), y.saturating_add(radius).min(gray.h - 1));
    (y0..=y1).all(|ny| {
        (x0..=x1).all(|nx| {
            let n = gray.at(nx, ny);
            let earlier = (ny, nx) < (y, x);
            if earlier { n < v } else { n <= v }
        })
    })
}

/// The pixels that are the maximum of their `(2 * radius + 1)` square neighbourhood and not zero, in scan order.
pub fn local_maxima(image: &Image, radius: usize) -> Vec<Peak> {
    let gray = Gray::of(image);
    let mut peaks = Vec::new();
    for y in 0..gray.h {
        for x in 0..gray.w {
            let value = gray.at(x, y);
            if value != 0 && is_peak(&gray, x, y, radius) {
                peaks.push(Peak {
                    x: x as u32,
                    y: y as u32,
                    value,
                });
            }
        }
    }
    peaks
}

/// A gray copy of the luminance where every pixel that is not the maximum of its `(2 * radius + 1)` square
/// neighbourhood is set to zero (non-maximum suppression, as after Canny gradients or corner scores).
pub fn suppress_non_maximum(image: &Image, radius: usize) -> Result<Image> {
    let gray = Gray::of(image);
    if gray.w == 0 || gray.h == 0 {
        return Err(Error::InvalidArgument("empty image".into()));
    }
    let samples = (0..gray.h)
        .flat_map(|y| (0..gray.w).map(move |x| (x, y)))
        .map(|(x, y)| if is_peak(&gray, x, y, radius) { gray.at(x, y) } else { 0 })
        .collect();
    Image::from_samples(image.width(), image.height(), image.bits(), ColorType::Gray, samples)
}
