use super::{Gray, mask_image};
use crate::{Error, Image, Result};

/// The level (in the image's own sample range) that splits the luminance histogram with the largest variance between
/// the two classes (Otsu's method).
pub fn otsu_level(image: &Image) -> u16 {
    let gray = Gray::of(image);
    let mut hist = vec![0_u64; usize::from(gray.max) + 1];
    for &v in &gray.data {
        hist[usize::from(v)] += 1;
    }
    let total = gray.data.len() as f64;
    let sum_all: f64 = hist.iter().enumerate().map(|(i, &n)| i as f64 * n as f64).sum();
    let (mut weight_b, mut sum_b, mut best, mut level) = (0.0_f64, 0.0_f64, -1.0_f64, 0_usize);
    for (i, &n) in hist.iter().enumerate() {
        weight_b += n as f64;
        if weight_b == 0.0 {
            continue;
        }
        let weight_f = total - weight_b;
        if weight_f == 0.0 {
            break;
        }
        sum_b += i as f64 * n as f64;
        let (mean_b, mean_f) = (sum_b / weight_b, (sum_all - sum_b) / weight_f);
        let between = weight_b * weight_f * (mean_b - mean_f).powi(2);
        if between > best {
            best = between;
            level = i;
        }
    }
    level as u16
}

/// Mask of the pixels whose luminance is above `level` (in the image's own sample range).
pub fn threshold_value(image: &Image, level: u16) -> Result<Image> {
    let gray = Gray::of(image);
    mask_image(gray.w, gray.h, gray.data.iter().map(|&v| v > level))
}

/// [`threshold_value`] at the [`otsu_level`].
pub fn threshold_otsu(image: &Image) -> Result<Image> {
    threshold_value(image, otsu_level(image))
}

/// Mask of the pixels brighter than the mean of the `(2 * radius + 1)` square around them minus `delta`, which copes
/// with uneven lighting.
pub fn adaptive_threshold(image: &Image, radius: usize, delta: i32) -> Result<Image> {
    if radius == 0 {
        return Err(Error::InvalidArgument("adaptive_threshold: radius 0".into()));
    }
    let gray = Gray::of(image);
    let integral = super::IntegralImage::of_gray(&gray);
    let (w, h) = (gray.w, gray.h);
    let on = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| {
        let (x0, y0) = (x.saturating_sub(radius), y.saturating_sub(radius));
        let (x1, y1) = ((x + radius + 1).min(w), (y + radius + 1).min(h));
        let area = ((x1 - x0) * (y1 - y0)) as f64;
        let mean = integral.sum(x0, y0, x1 - x0, y1 - y0) as f64 / area;
        f64::from(gray.at(x, y)) > mean - f64::from(delta)
    });
    mask_image(w, h, on)
}
