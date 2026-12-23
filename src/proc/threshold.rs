use super::Gray;
use crate::{ColorType, Image, Result};

/// What [`threshold`] writes for the pixels above and at or below the level (`OpenCV`'s threshold types).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThresholdType {
    /// Maximum above the level, 0 otherwise.
    Binary,
    /// 0 above the level, maximum otherwise.
    BinaryInverse,
    /// The level above it, the value unchanged otherwise.
    Truncate,
    /// The value above the level, 0 otherwise.
    ToZero,
    /// 0 above the level, the value otherwise.
    ToZeroInverse,
}

/// Thresholds the luminance of `image` at `level` into a gray image of the same bit depth.
pub fn threshold(image: &Image, level: u16, kind: ThresholdType) -> Result<Image> {
    threshold_parallel(image, level, kind, 1)
}

/// [`threshold`] with the rows spread over `threads` threads (same result).
pub fn threshold_parallel(image: &Image, level: u16, kind: ThresholdType, threads: usize) -> Result<Image> {
    let gray = Gray::of(image);
    let max = gray.max;
    let rows: Vec<&[u16]> = gray.data.chunks_exact(gray.w.max(1)).collect();
    let data = crate::threading::map_parallel(&rows, threads, |row| {
        row.iter()
            .map(|&v| match (kind, v > level) {
                (ThresholdType::Binary, true) | (ThresholdType::BinaryInverse, false) => max,
                (ThresholdType::Truncate, true) => level,
                (ThresholdType::ToZero, true) | (ThresholdType::Truncate | ThresholdType::ToZeroInverse, false) => v,
                (ThresholdType::Binary | ThresholdType::ToZero, false)
                | (ThresholdType::BinaryInverse | ThresholdType::ToZeroInverse, true) => 0,
            })
            .collect::<Vec<u16>>()
    })
    .concat();
    Image::from_samples(gray.w as u32, gray.h as u32, image.bits(), ColorType::Gray, data)
}

/// The level that maximises the sum of the entropies of the two histogram classes (Kapur, Sahoo and Wong).
pub fn kapur_level(image: &Image) -> u16 {
    let gray = Gray::of(image);
    let mut hist = vec![0_u64; usize::from(gray.max) + 1];
    for &v in &gray.data {
        hist[usize::from(v)] += 1;
    }
    let total = gray.data.len() as f64;
    let p: Vec<f64> = hist.iter().map(|&n| n as f64 / total).collect();
    let term = |q: f64| if q > 0.0 { -q * q.ln() } else { 0.0 };
    let term_sum: f64 = p.iter().map(|&q| term(q)).sum();
    // the entropy of a class of probability `mass` from the sum of its terms, without going through the class again
    let entropy = |terms: f64, mass: f64| terms / mass + mass.ln();
    let (mut best, mut level) = (f64::NEG_INFINITY, 0_usize);
    let (mut mass_low, mut terms_low) = (0.0_f64, 0.0_f64);
    for (t, &q) in p.iter().enumerate().take(p.len().saturating_sub(1)) {
        mass_low += q;
        terms_low += term(q);
        let mass_high = 1.0 - mass_low;
        if mass_low <= 0.0 || mass_high <= f64::EPSILON {
            continue;
        }
        let sum = entropy(terms_low, mass_low) + entropy(term_sum - terms_low, mass_high);
        if sum > best {
            best = sum;
            level = t;
        }
    }
    level as u16
}

/// Remaps the luminance of `image` so that its cumulative histogram follows that of `target` (histogram matching),
/// returning a gray image of the bit depth of `image`.
pub fn match_histogram(image: &Image, target: &Image) -> Result<Image> {
    match_histogram_parallel(image, target, 1)
}

/// [`match_histogram`] with the rows spread over `threads` threads (same result).
pub fn match_histogram_parallel(image: &Image, target: &Image, threads: usize) -> Result<Image> {
    let gray = Gray::of(image);
    let reference = Gray::of(target);
    let cdf = |g: &Gray| -> Vec<f64> {
        let mut hist = vec![0_u64; usize::from(g.max) + 1];
        for &v in &g.data {
            hist[usize::from(v)] += 1;
        }
        let total = g.data.len().max(1) as f64;
        let mut run = 0_u64;
        hist.iter()
            .map(|&n| {
                run += n;
                run as f64 / total
            })
            .collect()
    };
    let (source_cdf, target_cdf) = (cdf(&gray), cdf(&reference));
    let max = f64::from(gray.max);
    let lut: Vec<u16> = source_cdf
        .iter()
        .map(|&c| {
            let index = target_cdf.partition_point(|&t| t < c).min(target_cdf.len() - 1);
            (index as f64 / f64::from(reference.max) * max).round() as u16
        })
        .collect();
    let rows: Vec<&[u16]> = gray.data.chunks_exact(gray.w.max(1)).collect();
    let data = crate::threading::map_parallel(&rows, threads, |row| {
        row.iter().map(|&v| lut[usize::from(v)]).collect::<Vec<u16>>()
    })
    .concat();
    Image::from_samples(gray.w as u32, gray.h as u32, image.bits(), ColorType::Gray, data)
}
