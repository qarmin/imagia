//! Running-sum box blur on float samples: cost independent of the radius, edges clamped.

use crate::{Image, Result, prelude::*};

const BOX_PASSES: usize = 3;

fn horizontal(source: &[f32], w: usize, c: usize, radius: usize) -> Vec<f32> {
    let scale = 1.0 / (2 * radius + 1) as f32;
    let mut out = vec![0f32; source.len()];
    for (row, out_row) in source.chunks_exact(w * c).zip(out.chunks_exact_mut(w * c)) {
        let at = |x: isize| (x.clamp(0, w as isize - 1) as usize) * c;
        for k in 0..c {
            let mut sum = 0f32;
            for x in -(radius as isize)..=radius as isize {
                sum += row[at(x) + k];
            }
            for x in 0..w {
                out_row[x * c + k] = sum * scale;
                sum += row[at((x + radius + 1) as isize) + k] - row[at(x as isize - radius as isize) + k];
            }
        }
    }
    out
}

fn vertical(source: &[f32], w: usize, h: usize, c: usize, radius: usize) -> Vec<f32> {
    let stride = w * c;
    let scale = 1.0 / (2 * radius + 1) as f32;
    let row = |y: isize| {
        let y = y.clamp(0, h as isize - 1) as usize;
        &source[y * stride..(y + 1) * stride]
    };
    let mut sum = vec![0f32; stride];
    for y in -(radius as isize)..=radius as isize {
        for (s, &v) in sum.iter_mut().zip(row(y)) {
            *s += v;
        }
    }
    let mut out = vec![0f32; source.len()];
    for y in 0..h {
        for (o, &s) in out[y * stride..(y + 1) * stride].iter_mut().zip(&sum) {
            *o = s * scale;
        }
        let entering = row((y + radius + 1) as isize);
        let leaving = row(y as isize - radius as isize);
        for ((s, &add), &sub) in sum.iter_mut().zip(entering).zip(leaving) {
            *s += add - sub;
        }
    }
    out
}

pub(crate) fn box_planes(source: &[f32], w: usize, h: usize, c: usize, radius: usize) -> Vec<f32> {
    if radius == 0 {
        return source.to_vec();
    }
    vertical(&horizontal(source, w, c, radius), w, h, c, radius)
}

/// Box radii of three successive passes whose combined variance approximates a Gaussian of `sigma`.
fn box_radii(sigma: f32) -> [usize; BOX_PASSES] {
    let n = BOX_PASSES as f32;
    let ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
    let mut lower = ideal.floor() as usize;
    if lower.is_multiple_of(2) {
        lower -= 1;
    }
    let upper = lower + 2;
    let l = lower as f32;
    let split = ((12.0 * sigma * sigma - n * l * l - 4.0 * n * l - 3.0 * n) / (-4.0 * l - 4.0)).round();
    core::array::from_fn(|i| if (i as f32) < split { lower / 2 } else { upper / 2 })
}

impl Image {
    pub(super) fn blur_planes(&self, apply: impl FnOnce(&[f32]) -> Result<Vec<f32>>) -> Result<Self> {
        let max = f32::from(self.max_value());
        let c = self.channels();
        let samples = self.samples_u16();
        let source: Vec<f32> = samples.iter().map(|&v| f32::from(v)).collect();
        let blurred = apply(&source)?;
        let mut out: Vec<u16> = blurred.iter().map(|v| v.round().clamp(0.0, max) as u16).collect();
        if self.color().has_alpha() {
            for (o, original) in out.chunks_exact_mut(c).zip(samples.chunks_exact(c)) {
                o[c - 1] = original[c - 1];
            }
        }
        Self::from_samples(self.width(), self.height(), self.bits(), self.color(), out)
    }

    /// Fast approximation of [`Image::gaussian_blur`] by three box blurs (running sums, time independent of `sigma`).
    /// Differs from the exact kernel by a few levels at most; the alpha channel is left as it is.
    pub fn fast_blur(&self, sigma: f32) -> Result<Self> {
        if sigma <= 0.0 || sigma.is_nan() {
            return Err(crate::Error::InvalidArgument("sigma must be positive".into()));
        }
        let (w, h, c) = (self.width() as usize, self.height() as usize, self.channels());
        self.blur_planes(|source| {
            Ok(box_radii(sigma)
                .into_iter()
                .fold(source.to_vec(), |planes, radius| box_planes(&planes, w, h, c, radius)))
        })
    }
}
