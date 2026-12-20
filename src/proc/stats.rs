use super::{Gray, filters::invalid};
use crate::{Image, Result};

const SPLITMIX_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
const SPLITMIX_MUL_A: u64 = 0xBF58_476D_1CE4_E5B9;
const SPLITMIX_MUL_B: u64 = 0x94D0_49BB_1331_11EB;
const UNIT_BITS: u32 = 53;

struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(SPLITMIX_GAMMA);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(SPLITMIX_MUL_A);
        z = (z ^ (z >> 27)).wrapping_mul(SPLITMIX_MUL_B);
        z ^ (z >> 31)
    }

    /// Uniform in (0, 1].
    fn unit(&mut self) -> f64 {
        ((self.next_u64() >> (64 - UNIT_BITS)) as f64 + 1.0) / (1u64 << UNIT_BITS) as f64
    }

    fn gaussian(&mut self) -> f64 {
        (-2.0 * self.unit().ln()).sqrt() * (core::f64::consts::TAU * self.unit()).cos()
    }
}

fn colour_channels(image: &Image) -> usize {
    if image.color().has_alpha() {
        image.channels() - 1
    } else {
        image.channels()
    }
}

/// Per channel running sums of [`Image::histogram`]: entry `v` counts the samples up to and including `v`.
pub fn cumulative_histogram(image: &Image) -> Vec<Vec<u64>> {
    let mut histogram = image.histogram();
    for channel in &mut histogram {
        let mut total = 0;
        for count in channel.iter_mut() {
            total += *count;
            *count = total;
        }
    }
    histogram
}

/// The smallest luminance value that at least `percent` (0 to 100) of the pixels do not exceed.
pub fn percentile(image: &Image, percent: f32) -> Result<u16> {
    if !(0.0..=100.0).contains(&percent) {
        return Err(invalid("percentile: needs 0 <= percent <= 100"));
    }
    let gray = Gray::of(image);
    let mut counts = vec![0u64; usize::from(gray.max) + 1];
    for &v in &gray.data {
        counts[usize::from(v)] += 1;
    }
    let needed = (f64::from(percent) / 100.0 * gray.data.len() as f64).ceil() as u64;
    let mut total = 0;
    for (value, count) in counts.iter().enumerate() {
        total += count;
        if total >= needed {
            return Ok(value as u16);
        }
    }
    Ok(gray.max)
}

/// Maps `lower..=upper` linearly onto the whole range of every colour channel, values outside are clamped; alpha is
/// kept.
pub fn stretch_contrast(image: &Image, lower: u16, upper: u16) -> Result<Image> {
    stretch_contrast_parallel(image, lower, upper, 1)
}

/// [`stretch_contrast`] with the rows spread over up to `threads` threads (0 means all CPUs, 1 spawns nothing).
pub fn stretch_contrast_parallel(image: &Image, lower: u16, upper: u16, threads: usize) -> Result<Image> {
    if lower >= upper || upper > image.max_value() {
        return Err(invalid(
            "stretch_contrast: needs lower < upper <= the maximum sample value",
        ));
    }
    let (c, keep, max) = (image.channels(), colour_channels(image), f32::from(image.max_value()));
    let span = f32::from(upper - lower);
    let samples = image.samples_u16();
    let rows: Vec<&[u16]> = samples.chunks_exact((image.width() as usize * c).max(1)).collect();
    let out_rows = crate::threading::map_parallel(&rows, threads, |row| {
        let mut out = row.to_vec();
        for px in out.chunks_exact_mut(c) {
            for v in &mut px[..keep] {
                let t = (f32::from(v.saturating_sub(lower)) / span).min(1.0);
                *v = (t * max).round() as u16;
            }
        }
        out
    });
    Image::from_samples(
        image.width(),
        image.height(),
        image.bits(),
        image.color(),
        out_rows.concat(),
    )
}

pub(super) fn same_shape(a: &Image, b: &Image) -> Result<()> {
    if (a.width(), a.height(), a.color(), a.bits()) != (b.width(), b.height(), b.color(), b.bits()) {
        return Err(invalid("the images differ in size, colour type or bit depth"));
    }
    Ok(())
}

/// A pixel that differs between two images, with both values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PixelDiff {
    pub x: u32,
    pub y: u32,
    pub left: Vec<u16>,
    pub right: Vec<u16>,
}

/// The pixels where `a` and `b` (same size, colour type and bit depth) differ, in row order.
pub fn pixel_diffs(a: &Image, b: &Image) -> Result<Vec<PixelDiff>> {
    same_shape(a, b)?;
    let (c, w) = (a.channels(), a.width() as usize);
    let (left, right) = (a.samples_u16(), b.samples_u16());
    Ok(left
        .chunks_exact(c)
        .zip(right.chunks_exact(c))
        .enumerate()
        .filter(|(_, (p, q))| p != q)
        .map(|(i, (p, q))| PixelDiff {
            x: (i % w) as u32,
            y: (i / w) as u32,
            left: p.to_vec(),
            right: q.to_vec(),
        })
        .collect())
}

fn mean_squared_error(a: &Image, b: &Image) -> Result<f64> {
    same_shape(a, b)?;
    let (x, y) = (a.samples_u16(), b.samples_u16());
    let sum: f64 = x
        .iter()
        .zip(&y)
        .map(|(&p, &q)| {
            let d = f64::from(p) - f64::from(q);
            d * d
        })
        .sum();
    Ok(sum / x.len().max(1) as f64)
}

/// Root mean squared error over all samples, in sample units; the images must have the same shape.
pub fn rmse(a: &Image, b: &Image) -> Result<f64> {
    mean_squared_error(a, b).map(f64::sqrt)
}

/// Peak signal to noise ratio in dB against the maximum sample value (infinite for equal images).
pub fn psnr(a: &Image, b: &Image) -> Result<f64> {
    let mse = mean_squared_error(a, b)?;
    let max = f64::from(a.max_value());
    Ok(10.0 * (max * max / mse).log10())
}

/// Adds Gaussian noise of standard deviation `stddev` (sample units) around `mean` to every colour channel; the
/// same `seed` gives the same noise.
pub fn gaussian_noise(image: &Image, mean: f64, stddev: f64, seed: u64) -> Result<Image> {
    if stddev < 0.0 || stddev.is_nan() {
        return Err(invalid("gaussian_noise: stddev must not be negative"));
    }
    let (c, keep, max) = (image.channels(), colour_channels(image), f64::from(image.max_value()));
    let mut rng = Rng(seed);
    let mut samples = image.samples_u16();
    for px in samples.chunks_exact_mut(c) {
        for v in &mut px[..keep] {
            *v = (f64::from(*v) + mean + stddev * rng.gaussian()).round().clamp(0.0, max) as u16;
        }
    }
    Image::from_samples(image.width(), image.height(), image.bits(), image.color(), samples)
}

/// Sets a fraction `rate` (0 to 1) of the pixels to black or white, half each; the same `seed` gives the same noise.
pub fn salt_and_pepper_noise(image: &Image, rate: f64, seed: u64) -> Result<Image> {
    if !(0.0..=1.0).contains(&rate) {
        return Err(invalid("salt_and_pepper_noise: needs 0 <= rate <= 1"));
    }
    let (c, keep, max) = (image.channels(), colour_channels(image), image.max_value());
    let mut rng = Rng(seed);
    let mut samples = image.samples_u16();
    for px in samples.chunks_exact_mut(c) {
        if rng.unit() <= rate {
            let value = if rng.unit() <= 0.5 { 0 } else { max };
            px[..keep].fill(value);
        }
    }
    Image::from_samples(image.width(), image.height(), image.bits(), image.color(), samples)
}
