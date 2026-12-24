use super::{Gray, mask_image};
use crate::{ColorType, Error, Image, Result};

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
    threshold_value_parallel(image, level, 1)
}

/// [`threshold_value`] with the rows spread over `threads` threads (same result).
pub fn threshold_value_parallel(image: &Image, level: u16, threads: usize) -> Result<Image> {
    let gray = Gray::of(image);
    let rows: Vec<&[u16]> = gray.data.chunks_exact(gray.w.max(1)).collect();
    let data = crate::threading::map_parallel(&rows, threads, |row| {
        row.iter()
            .map(|&v| if v > level { u8::MAX } else { 0 })
            .collect::<Vec<u8>>()
    })
    .concat();
    Image::from_u8(gray.w as u32, gray.h as u32, ColorType::Gray, data)
}

/// [`threshold_value`] at the [`otsu_level`].
pub fn threshold_otsu(image: &Image) -> Result<Image> {
    threshold_otsu_parallel(image, 1)
}

/// [`threshold_otsu`] with the thresholding spread over `threads` threads (same result).
pub fn threshold_otsu_parallel(image: &Image, threads: usize) -> Result<Image> {
    threshold_value_parallel(image, otsu_level(image), threads)
}

/// Mask of the pixels brighter than the mean of the `(2 * radius + 1)` square around them minus `delta`, which copes
/// with uneven lighting.
pub fn adaptive_threshold(image: &Image, radius: usize, delta: i32) -> Result<Image> {
    adaptive_threshold_parallel(image, radius, delta, 1)
}

/// [`adaptive_threshold`] with the rows spread over `threads` threads (same result).
pub fn adaptive_threshold_parallel(image: &Image, radius: usize, delta: i32, threads: usize) -> Result<Image> {
    if radius == 0 {
        return Err(Error::InvalidArgument("adaptive_threshold: radius 0".into()));
    }
    let gray = Gray::of(image);
    let integral = super::IntegralImage::of_gray(&gray);
    let (w, h) = (gray.w, gray.h);
    let rows: Vec<usize> = (0..h).collect();
    let on_rows: Vec<Vec<bool>> = crate::threading::map_parallel(&rows, threads, |&y| {
        let (y0, y1) = (y.saturating_sub(radius), y.saturating_add(radius).min(h - 1) + 1);
        (0..w)
            .map(|x| {
                let (x0, x1) = (x.saturating_sub(radius), x.saturating_add(radius).min(w - 1) + 1);
                let area = ((x1 - x0) * (y1 - y0)) as f64;
                let mean = integral.sum(x0, y0, x1 - x0, y1 - y0) as f64 / area;
                f64::from(gray.at(x, y)) > mean - f64::from(delta)
            })
            .collect()
    });
    mask_image(w, h, on_rows.into_iter().flatten())
}
