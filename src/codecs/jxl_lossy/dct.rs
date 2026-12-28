//! Forward transforms of the encoder: square DCTs, and products with a matrix for the other transforms of one block. They work on whole rows, compiled for the baseline and for AVX2 without FMA, so the results are the same.

use core::f32::consts::FRAC_1_SQRT_2;

use crate::codecs::jxl_dec::vardct::transform::twiddles;

const MAX_SIDE: usize = 32;
pub(super) const BLOCK: usize = 64;

macro_rules! define_kernels {
    ($module:ident $(, #[$attr:meta])*) => {
        mod $module {
            use super::*;

            /// The transpose of the inverse DCT of every column of `x`, without the division by its length. `scratch` has at least twice as many rows.
            $(#[$attr])*
            #[allow(unused_unsafe)]
            unsafe fn columns<const LANES: usize>(x: &mut [[f32; LANES]], scratch: &mut [[f32; LANES]]) {
                let n = x.len();
                if n == 1 {
                    return;
                }
                let half = n / 2;
                let (parts, rest) = scratch.split_at_mut(n);
                let (even, odd) = parts.split_at_mut(half);
                for (i, &weight) in twiddles(n).iter().enumerate() {
                    for l in 0..LANES {
                        let (a, b) = (x[i][l], x[n - 1 - i][l]);
                        even[i][l] = a + b;
                        odd[i][l] = (a - b) * weight;
                    }
                }
                // SAFETY: the callee needs the same target features as the caller.
                unsafe {
                    columns(even, rest);
                    columns(odd, rest);
                }
                for i in 0..half {
                    x[2 * i] = even[i];
                    let scale = if i == 0 { 1.0 } else { FRAC_1_SQRT_2 };
                    for l in 0..LANES {
                        let next = if i + 1 < half { odd[i + 1][l] * FRAC_1_SQRT_2 } else { 0.0 };
                        x[2 * i + 1][l] = odd[i][l] * scale + next;
                    }
                }
            }

            $(#[$attr])*
            #[allow(unused_unsafe)]
            pub(super) unsafe fn square<const N: usize>(block: &mut [[f32; N]]) {
                let mut scratch = [[0f32; N]; 2 * MAX_SIDE];
                for _ in 0..2 {
                    // SAFETY: the callee needs the same target features as the caller.
                    unsafe { columns(block, &mut scratch) };
                    for y in 0..N {
                        for x in 0..y {
                            (block[y][x], block[x][y]) = (block[x][y], block[y][x]);
                        }
                    }
                }
                let scale = 1.0 / (N * N) as f32;
                for v in block.as_flattened_mut() {
                    *v *= scale;
                }
            }

            $(#[$attr])*
            pub(super) unsafe fn product(input: &[f32; BLOCK], matrix: &[[f32; BLOCK]; BLOCK]) -> [f32; BLOCK] {
                let mut out = [0f32; BLOCK];
                for (&v, row) in input.iter().zip(matrix) {
                    for l in 0..BLOCK {
                        out[l] += v * row[l];
                    }
                }
                out
            }
        }
    };
}

define_kernels!(baseline);
#[cfg(target_arch = "x86_64")]
define_kernels!(avx2, #[target_feature(enable = "avx2")]);

fn square<const N: usize>(block: &mut [f32]) {
    let rows = block.as_chunks_mut::<N>().0;
    #[cfg(target_arch = "x86_64")]
    if crate::cpu::cpu_has!("avx2") {
        // SAFETY: AVX2 was detected on this CPU.
        unsafe { avx2::square(rows) };
        return;
    }
    // SAFETY: the baseline variant has no requirements.
    unsafe { baseline::square(rows) };
}

/// In-place forward DCT of a square block of 8, 16 or 32 samples a side, the inverse of the decoder's `idct_2d`.
pub(super) fn forward_dct(block: &mut [f32], side: usize) {
    match side {
        8 => square::<8>(block),
        16 => square::<16>(block),
        _ => square::<MAX_SIDE>(block),
    }
}

/// `input` as a row vector times `matrix`.
pub(super) fn product(input: &[f32; BLOCK], matrix: &[[f32; BLOCK]; BLOCK]) -> [f32; BLOCK] {
    #[cfg(target_arch = "x86_64")]
    if crate::cpu::cpu_has!("avx2") {
        // SAFETY: AVX2 was detected on this CPU.
        return unsafe { avx2::product(input, matrix) };
    }
    // SAFETY: the baseline variant has no requirements.
    unsafe { baseline::product(input, matrix) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{codecs::jxl_dec::vardct::transform::idct_2d, prelude::*};

    #[test]
    fn the_inverse_dct_of_the_decoder_gives_the_samples_back() {
        for side in [8usize, 16, 32] {
            let samples: Vec<f32> = (0..side * side).map(|i| ((i * 7919) % 1000) as f32 / 1000.0).collect();
            let mut block = samples.clone();
            forward_dct(&mut block, side);
            let mean = samples.iter().sum::<f32>() / (side * side) as f32;
            assert!(
                (block[0] - mean).abs() < 1e-5,
                "{side}: {} for the mean {mean}",
                block[0]
            );
            idct_2d(&mut block, side, side, side);
            for (a, b) in samples.iter().zip(&block) {
                assert!((a - b).abs() < 1e-5, "{side}: {a} {b}");
            }
        }
    }
}
