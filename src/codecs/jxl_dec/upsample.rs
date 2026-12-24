//! Frame upsampling by 2, 4 or 8 with the 5x5 kernels of the image header (ported from `jxl-render` 0.12.4, MIT/Apache).

use super::{
    headers::CustomTransformData,
    upsample_tables::{UP2, UP4, UP8},
};
use crate::{prelude::*, threading::map_parallel};

const PAD: usize = 2;

/// Kernel set for one factor: the header weights if present, else the defaults.
fn weights_for(t: &CustomTransformData, k: usize) -> &[f32] {
    match k {
        2 => t.up2_weights.as_deref().unwrap_or(&UP2),
        4 => t.up4_weights.as_deref().unwrap_or(&UP4),
        _ => t.up8_weights.as_deref().unwrap_or(&UP8),
    }
}

/// Upsamples `plane` (`width` x `height`) by `factor` (1, 2, 4 or 8); returns the new plane and its size.
pub(crate) fn upsample(
    plane: &[f32],
    width: usize,
    height: usize,
    factor: u32,
    transform: &CustomTransformData,
    threads: usize,
) -> (Vec<f32>, usize, usize) {
    let mut cur = plane.to_vec();
    let (mut w, mut h) = (width, height);
    let mut remaining = factor.max(1);
    while remaining > 1 {
        let k = if remaining.is_multiple_of(8) {
            8
        } else {
            remaining as usize
        };
        cur = upsample_once(&cur, w, h, k, weights_for(transform, k), threads);
        w *= k;
        h *= k;
        remaining /= k as u32;
    }
    (cur, w, h)
}

fn mirror(i: isize, n: usize) -> usize {
    let n = n as isize;
    let mut i = i;
    if i < 0 {
        i = -i - 1;
    }
    if i >= n {
        i = 2 * n - i - 1;
    }
    i.clamp(0, n - 1) as usize
}

/// One pass by `k` in {2, 4, 8}; `weights` holds the upper triangle of the (5k/2) x (5k/2) symmetric kernel matrix.
fn upsample_once(src: &[f32], w: usize, h: usize, k: usize, weights: &[f32], threads: usize) -> Vec<f32> {
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let pw = w + 2 * PAD;
    let ph = h + 2 * PAD;
    let mut padded = vec![0.0f32; pw * ph];
    for y in 0..ph {
        let sy = mirror(y as isize - PAD as isize, h);
        for x in 0..pw {
            let sx = mirror(x as isize - PAD as isize, w);
            padded[y * pw + x] = src[sy * w + sx];
        }
    }

    let mat_n = k / 2;
    let mut quarter = vec![[0.0f32; 25]; mat_n * mat_n];
    let mut idx = 0;
    for y in 0..5 * mat_n {
        for x in y..5 * mat_n {
            let value = weights[idx];
            idx += 1;
            quarter[(y / 5) * mat_n + x / 5][(y % 5) * 5 + x % 5] = value;
            quarter[(x / 5) * mat_n + y / 5][(x % 5) * 5 + y % 5] = value;
        }
    }

    let out_w = w * k;
    let rows: Vec<usize> = (0..h * k).collect();
    let rendered = map_parallel(&rows, threads, |&y| {
        let ref_y = y / k;
        let mat_y = (y % k).min(k - y % k - 1);
        let flip_v = y % k >= mat_n;
        let mut row = Vec::with_capacity(out_w);
        for x in 0..out_w {
            let ref_x = x / k;
            let mat_x = (x % k).min(k - x % k - 1);
            let flip_h = x % k >= mat_n;
            let kernel = &quarter[mat_y * mat_n + mat_x];
            let mut sum = 0.0f32;
            let mut min = f32::INFINITY;
            let mut max = f32::NEG_INFINITY;
            for iy in 0..5 {
                let ky = if flip_v { 4 - iy } else { iy };
                for ix in 0..5 {
                    let kx = if flip_h { 4 - ix } else { ix };
                    let sample = padded[(ref_y + iy) * pw + ref_x + ix];
                    sum += kernel[ky * 5 + kx] * sample;
                    min = min.min(sample);
                    max = max.max(sample);
                }
            }
            row.push(if min.is_finite() && max.is_finite() {
                sum.clamp(min, max)
            } else {
                f32::NAN
            });
        }
        row
    });
    rendered.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codecs::jxl_dec::headers::{DEFAULT_OPSIN_BIASES, DEFAULT_OPSIN_INVERSE_MATRIX, DEFAULT_QUANT_BIASES};

    fn default_transform() -> CustomTransformData {
        CustomTransformData {
            inverse_matrix: DEFAULT_OPSIN_INVERSE_MATRIX,
            opsin_biases: DEFAULT_OPSIN_BIASES,
            quant_biases: DEFAULT_QUANT_BIASES,
            up2_weights: None,
            up4_weights: None,
            up8_weights: None,
        }
    }

    #[test]
    fn default_kernels_sum_to_one() {
        for (k, table) in [(2usize, &UP2[..]), (4, &UP4[..]), (8, &UP8[..])] {
            let mat_n = k / 2;
            let mut quarter = vec![[0.0f32; 25]; mat_n * mat_n];
            let mut idx = 0;
            for y in 0..5 * mat_n {
                for x in y..5 * mat_n {
                    quarter[(y / 5) * mat_n + x / 5][(y % 5) * 5 + x % 5] = table[idx];
                    quarter[(x / 5) * mat_n + y / 5][(x % 5) * 5 + y % 5] = table[idx];
                    idx += 1;
                }
            }
            for kernel in &quarter {
                let sum: f32 = kernel.iter().sum();
                assert!((sum - 1.0).abs() < 1e-3, "k={k} sum={sum}");
            }
        }
    }

    #[test]
    fn flat_plane_stays_flat() {
        let plane = vec![0.25f32; 6 * 5];
        for factor in [2u32, 4, 8] {
            let (out, w, h) = upsample(&plane, 6, 5, factor, &default_transform(), 1);
            assert_eq!((w, h), (6 * factor as usize, 5 * factor as usize));
            assert_eq!(out.len(), w * h);
            assert!(out.iter().all(|v| (v - 0.25).abs() < 1e-3));
        }
    }

    #[test]
    fn threads_do_not_change_output() {
        let plane: Vec<f32> = (0..7 * 9).map(|i| (i % 5) as f32 * 0.1).collect();
        let a = upsample(&plane, 7, 9, 4, &default_transform(), 1);
        let b = upsample(&plane, 7, 9, 4, &default_transform(), 3);
        assert_eq!(a, b);
    }

    #[test]
    fn output_stays_within_input_range() {
        let plane: Vec<f32> = (0..8 * 8).map(|i| if i % 3 == 0 { 1.0 } else { 0.0 }).collect();
        let (out, _, _) = upsample(&plane, 8, 8, 2, &default_transform(), 1);
        assert!(out.iter().all(|&v| (0.0..=1.0).contains(&v)));
    }
}
