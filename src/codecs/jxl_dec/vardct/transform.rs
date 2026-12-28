//! `VarDCT` block transforms: the DCT family, DCT2/4/4x8/Hornuss/AFV variants and the LF (LLF) coefficients of large blocks.
//!
//! The 1D inverse DCT of size `n` is `out[i] = sum_k m[i][k] * c[k]` with `m[i][0] = 1` and `m[i][k] = sqrt(2) cos(pi (2i + 1) k / (2n))`; the forward one is its transpose divided by `n`. Written as plain matrix products first, a fast recursive version can replace `idct_1d` later.

use core::cell::RefCell;

use crate::{prelude::*, sync::OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TransformType {
    Dct8,
    Hornuss,
    Dct2,
    Dct4,
    Dct16,
    Dct32,
    Dct16x8,
    Dct8x16,
    Dct32x8,
    Dct8x32,
    Dct32x16,
    Dct16x32,
    Dct4x8,
    Dct8x4,
    Afv0,
    Afv1,
    Afv2,
    Afv3,
    Dct64,
    Dct64x32,
    Dct32x64,
    Dct128,
    Dct128x64,
    Dct64x128,
    Dct256,
    Dct256x128,
    Dct128x256,
}

const ALL: [TransformType; 27] = {
    use TransformType::{
        Afv0, Afv1, Afv2, Afv3, Dct2, Dct4, Dct4x8, Dct8, Dct8x4, Dct8x16, Dct8x32, Dct16, Dct16x8, Dct16x32, Dct32,
        Dct32x8, Dct32x16, Dct32x64, Dct64, Dct64x32, Dct64x128, Dct128, Dct128x64, Dct128x256, Dct256, Dct256x128,
        Hornuss,
    };
    [
        Dct8, Hornuss, Dct2, Dct4, Dct16, Dct32, Dct16x8, Dct8x16, Dct32x8, Dct8x32, Dct32x16, Dct16x32, Dct4x8,
        Dct8x4, Afv0, Afv1, Afv2, Afv3, Dct64, Dct64x32, Dct32x64, Dct128, Dct128x64, Dct64x128, Dct256, Dct256x128,
        Dct128x256,
    ]
};

impl TransformType {
    pub(crate) fn from_u32(v: u32) -> Option<Self> {
        ALL.get(v as usize).copied()
    }

    /// Size in 8x8 blocks as (width, height).
    pub(crate) fn size_in_blocks(self) -> (usize, usize) {
        use TransformType::{
            Afv0, Afv1, Afv2, Afv3, Dct2, Dct4, Dct4x8, Dct8, Dct8x4, Dct8x16, Dct8x32, Dct16, Dct16x8, Dct16x32,
            Dct32, Dct32x8, Dct32x16, Dct32x64, Dct64, Dct64x32, Dct64x128, Dct128, Dct128x64, Dct128x256, Dct256,
            Dct256x128, Hornuss,
        };
        match self {
            Dct8 | Hornuss | Dct2 | Dct4 | Dct4x8 | Dct8x4 | Afv0 | Afv1 | Afv2 | Afv3 => (1, 1),
            Dct16 => (2, 2),
            Dct32 => (4, 4),
            Dct16x8 => (1, 2),
            Dct8x16 => (2, 1),
            Dct32x8 => (1, 4),
            Dct8x32 => (4, 1),
            Dct32x16 => (2, 4),
            Dct16x32 => (4, 2),
            Dct64 => (8, 8),
            Dct64x32 => (4, 8),
            Dct32x64 => (8, 4),
            Dct128 => (16, 16),
            Dct128x64 => (8, 16),
            Dct64x128 => (16, 8),
            Dct256 => (32, 32),
            Dct256x128 => (16, 32),
            Dct128x256 => (32, 16),
        }
    }

    /// The value of the transform in the `DctSelect` image.
    pub(crate) fn type_id(self) -> i32 {
        ALL.iter().position(|&k| k == self).unwrap_or(0) as i32
    }

    /// Index into the 17 dequantisation matrix sets (shared by a transform and its transpose).
    pub(crate) fn dequant_index(self) -> usize {
        use TransformType::{
            Afv0, Afv1, Afv2, Afv3, Dct2, Dct4, Dct4x8, Dct8, Dct8x4, Dct8x16, Dct8x32, Dct16, Dct16x8, Dct16x32,
            Dct32, Dct32x8, Dct32x16, Dct32x64, Dct64, Dct64x32, Dct64x128, Dct128, Dct128x64, Dct128x256, Dct256,
            Dct256x128, Hornuss,
        };
        match self {
            Dct8 => 0,
            Hornuss => 1,
            Dct2 => 2,
            Dct4 => 3,
            Dct16 => 4,
            Dct32 => 5,
            Dct16x8 | Dct8x16 => 6,
            Dct32x8 | Dct8x32 => 7,
            Dct32x16 | Dct16x32 => 8,
            Dct4x8 | Dct8x4 => 9,
            Afv0 | Afv1 | Afv2 | Afv3 => 10,
            Dct64 => 11,
            Dct64x32 | Dct32x64 => 12,
            Dct128 => 13,
            Dct128x64 | Dct64x128 => 14,
            Dct256 => 15,
            Dct256x128 | Dct128x256 => 16,
        }
    }

    /// Size (width, height) in samples of the dequantisation matrix, the larger side first for rectangular transforms.
    pub(crate) fn dequant_matrix_size(self) -> (usize, usize) {
        use TransformType::{
            Afv0, Afv1, Afv2, Afv3, Dct2, Dct4, Dct4x8, Dct8, Dct8x4, Dct8x16, Dct8x32, Dct16, Dct16x8, Dct16x32,
            Dct32, Dct32x8, Dct32x16, Dct32x64, Dct64, Dct64x32, Dct64x128, Dct128, Dct128x64, Dct128x256, Dct256,
            Dct256x128, Hornuss,
        };
        match self {
            Dct8 | Hornuss | Dct2 | Dct4 | Dct4x8 | Dct8x4 | Afv0 | Afv1 | Afv2 | Afv3 => (8, 8),
            Dct16 => (16, 16),
            Dct32 => (32, 32),
            Dct16x8 | Dct8x16 => (16, 8),
            Dct32x8 | Dct8x32 => (32, 8),
            Dct32x16 | Dct16x32 => (32, 16),
            Dct64 => (64, 64),
            Dct64x32 | Dct32x64 => (64, 32),
            Dct128 => (128, 128),
            Dct128x64 | Dct64x128 => (128, 64),
            Dct256 => (256, 256),
            Dct256x128 | Dct128x256 => (256, 128),
        }
    }

    /// Order (coefficient scan) class: transforms of the same class share one natural coefficient order.
    pub(crate) fn order_id(self) -> usize {
        use TransformType::{
            Afv0, Afv1, Afv2, Afv3, Dct2, Dct4, Dct4x8, Dct8, Dct8x4, Dct8x16, Dct8x32, Dct16, Dct16x8, Dct16x32,
            Dct32, Dct32x8, Dct32x16, Dct32x64, Dct64, Dct64x32, Dct64x128, Dct128, Dct128x64, Dct128x256, Dct256,
            Dct256x128, Hornuss,
        };
        match self {
            Dct8 => 0,
            Hornuss | Dct2 | Dct4 | Dct4x8 | Dct8x4 | Afv0 | Afv1 | Afv2 | Afv3 => 1,
            Dct16 => 2,
            Dct32 => 3,
            Dct16x8 | Dct8x16 => 4,
            Dct32x8 | Dct8x32 => 5,
            Dct32x16 | Dct16x32 => 6,
            Dct64 => 7,
            Dct64x32 | Dct32x64 => 8,
            Dct128 => 9,
            Dct128x64 | Dct64x128 => 10,
            Dct256 => 11,
            Dct256x128 | Dct128x256 => 12,
        }
    }

    /// Whether coefficients of a block are stored transposed (tall or square DCTs of 16 and more).
    pub(crate) fn need_transpose(self) -> bool {
        use TransformType::{Afv0, Afv1, Afv2, Afv3, Dct2, Dct4, Dct4x8, Dct8x4, Hornuss};
        if matches!(
            self,
            Hornuss | Dct2 | Dct4 | Dct4x8 | Dct8x4 | Afv0 | Afv1 | Afv2 | Afv3
        ) {
            return false;
        }
        let (w, h) = self.size_in_blocks();
        h >= w
    }

    /// Whether the block is one 8x8 block whose only LF value is its DC (no larger DCT).
    fn has_single_dc(self) -> bool {
        use TransformType::{Afv0, Afv1, Afv2, Afv3, Dct2, Dct4, Dct4x8, Dct8, Dct8x4, Hornuss};
        matches!(
            self,
            Dct8 | Hornuss | Dct2 | Dct4 | Dct4x8 | Dct8x4 | Afv0 | Afv1 | Afv2 | Afv3
        )
    }
}

const CACHE_SLOTS: usize = 9;
#[allow(clippy::declare_interior_mutable_const)]
const EMPTY: OnceLock<Vec<f32>> = OnceLock::new();
static MATRICES: [OnceLock<Vec<f32>>; CACHE_SLOTS] = [EMPTY; CACHE_SLOTS];

/// Row-major `n x n` matrix `m[i * n + k]` of the inverse DCT of size `n` (a power of two up to 256).
fn matrix(n: usize) -> &'static [f32] {
    debug_assert!(n.is_power_of_two() && n <= 256);
    MATRICES[n.trailing_zeros() as usize].get_or_init(|| {
        let mut m = vec![0f32; n * n];
        for i in 0..n {
            for k in 0..n {
                let scale = if k == 0 { 1.0 } else { core::f64::consts::SQRT_2 };
                let angle = core::f64::consts::PI * ((2 * i + 1) * k) as f64 / (2 * n) as f64;
                m[i * n + k] = (scale * angle.cos()) as f32;
            }
        }
        m
    })
}

const TWIDDLE_SLOTS: usize = 9;
#[allow(clippy::declare_interior_mutable_const)]
const EMPTY_TWIDDLES: OnceLock<Vec<f32>> = OnceLock::new();
static TWIDDLES: [OnceLock<Vec<f32>>; TWIDDLE_SLOTS] = [EMPTY_TWIDDLES; TWIDDLE_SLOTS];

/// `1 / (sqrt(2) cos(pi (2i + 1) / (2n)))` for `i < n / 2`, the weights that turn the odd half of an inverse DCT of size `n` into one of size `n / 2`.
pub(crate) fn twiddles(n: usize) -> &'static [f32] {
    TWIDDLES[n.trailing_zeros() as usize].get_or_init(|| {
        (0..n / 2)
            .map(|i| {
                (1.0 / (core::f64::consts::SQRT_2
                    * (core::f64::consts::PI * (2 * i + 1) as f64 / (2 * n) as f64).cos())) as f32
            })
            .collect()
    })
}

/// Inverse DCT of power-of-two size by even/odd splitting down to size 8, where the matrix product is faster; `scratch` needs `4 * n` floats.
fn idct_1d(input: &[f32], out: &mut [f32], scratch: &mut [f32]) {
    let n = input.len();
    debug_assert!(n.is_power_of_two() && n <= 256);
    if n <= 8 {
        let m = matrix(n);
        for (i, o) in out.iter_mut().enumerate() {
            *o = m[i * n..(i + 1) * n].iter().zip(input).map(|(a, b)| a * b).sum();
        }
        return;
    }
    let h = n / 2;
    let (even, rest) = scratch.split_at_mut(h);
    let (odd, rest) = rest.split_at_mut(h);
    let (even_out, rest) = rest.split_at_mut(h);
    let (odd_out, rest) = rest.split_at_mut(h);
    for j in 0..h {
        even[j] = input[2 * j];
    }
    odd[0] = input[1];
    for j in 1..h {
        odd[j] = (input[2 * j + 1] + input[2 * j - 1]) * core::f32::consts::FRAC_1_SQRT_2;
    }
    idct_1d(even, even_out, rest);
    idct_1d(odd, odd_out, rest);
    let weights = twiddles(n);
    for i in 0..h {
        let o = odd_out[i] * weights[i];
        out[i] = even_out[i] + o;
        out[n - 1 - i] = even_out[i] - o;
    }
}

#[cfg(test)]
fn idct_1d_matrix(input: &[f32], out: &mut [f32]) {
    let n = input.len();
    let m = matrix(n);
    for (i, o) in out.iter_mut().enumerate() {
        *o = m[i * n..(i + 1) * n].iter().zip(input).map(|(a, b)| a * b).sum();
    }
}

fn fdct_1d(input: &[f32], out: &mut [f32], _scratch: &mut [f32]) {
    let n = input.len();
    let m = matrix(n);
    let inv = 1.0 / n as f32;
    for (k, o) in out.iter_mut().enumerate() {
        let mut acc = 0f32;
        for (i, v) in input.iter().enumerate() {
            acc += m[i * n + k] * v;
        }
        *o = acc * inv;
    }
}

fn separable(buf: &mut [f32], stride: usize, w: usize, h: usize, one_d: fn(&[f32], &mut [f32], &mut [f32])) {
    let mut line = vec![0f32; w.max(h)];
    let mut out = vec![0f32; w.max(h)];
    let mut scratch = vec![0f32; 4 * w.max(h)];
    for y in 0..h {
        let row = &mut buf[y * stride..y * stride + w];
        one_d(row, &mut out[..w], &mut scratch);
        row.copy_from_slice(&out[..w]);
    }
    for x in 0..w {
        for y in 0..h {
            line[y] = buf[y * stride + x];
        }
        one_d(&line[..h], &mut out[..h], &mut scratch);
        for y in 0..h {
            buf[y * stride + x] = out[y];
        }
    }
}

/// `idct_1d` applied to `lanes` independent signals at once: element `k` of every signal is the contiguous run `input[k * lanes..(k + 1) * lanes]`, so the inner loops vectorise.
/// `scratch` needs `4 * n * lanes` floats. Defined twice: for the baseline and for AVX2 with FMA contraction off (same results).
macro_rules! define_idct_lanes {
    ($name:ident $(, #[$attr:meta])*) => {
        $(#[$attr])*
        #[allow(unused_unsafe)]
        unsafe fn $name(input: &[f32], out: &mut [f32], scratch: &mut [f32], n: usize, lanes: usize) {
    if n <= 8 {
        let m = matrix(n);
        for i in 0..n {
            let target = &mut out[i * lanes..(i + 1) * lanes];
            target.fill(0.0);
            for k in 0..n {
                let weight = m[i * n + k];
                for (o, &x) in target.iter_mut().zip(&input[k * lanes..(k + 1) * lanes]) {
                    *o += weight * x;
                }
            }
        }
        return;
    }
    let h = n / 2;
    let half = h * lanes;
    let (even, rest) = scratch.split_at_mut(half);
    let (odd, rest) = rest.split_at_mut(half);
    let (even_out, rest) = rest.split_at_mut(half);
    let (odd_out, rest) = rest.split_at_mut(half);
    for j in 0..h {
        even[j * lanes..(j + 1) * lanes].copy_from_slice(&input[2 * j * lanes..(2 * j + 1) * lanes]);
    }
    odd[..lanes].copy_from_slice(&input[lanes..2 * lanes]);
    for j in 1..h {
        for l in 0..lanes {
            odd[j * lanes + l] = (input[(2 * j + 1) * lanes + l] + input[(2 * j - 1) * lanes + l]) * core::f32::consts::FRAC_1_SQRT_2;
        }
    }
    // SAFETY: the recursive call needs the same target features as the caller, which the caller already has.
    unsafe { $name(even, even_out, rest, h, lanes) };
    // SAFETY: as above.
    unsafe { $name(odd, odd_out, rest, h, lanes) };
    let weights = twiddles(n);
    for i in 0..h {
        for l in 0..lanes {
            let o = odd_out[i * lanes + l] * weights[i];
            let e = even_out[i * lanes + l];
            out[i * lanes + l] = e + o;
            out[(n - 1 - i) * lanes + l] = e - o;
        }
    }
        }
    };
}

define_idct_lanes!(idct_lanes_baseline);
#[cfg(target_arch = "x86_64")]
define_idct_lanes!(idct_lanes_avx2, #[target_feature(enable = "avx2")]);

fn idct_lanes(input: &[f32], out: &mut [f32], scratch: &mut [f32], n: usize, lanes: usize) {
    #[cfg(target_arch = "x86_64")]
    if crate::cpu::cpu_has!("avx2") {
        // SAFETY: AVX2 was detected on this CPU.
        unsafe { idct_lanes_avx2(input, out, scratch, n, lanes) };
        return;
    }
    // SAFETY: the baseline variant has no requirements.
    unsafe { idct_lanes_baseline(input, out, scratch, n, lanes) };
}

/// `dst[c * dst_stride + r] = src[r * src_stride + c]` for `r < rows`, `c < cols`, in 8 by 8 tiles when the shape allows.
fn transpose(src: &[f32], src_stride: usize, rows: usize, cols: usize, dst: &mut [f32], dst_stride: usize) {
    if !rows.is_multiple_of(8) || !cols.is_multiple_of(8) {
        for r in 0..rows {
            for c in 0..cols {
                dst[c * dst_stride + r] = src[r * src_stride + c];
            }
        }
        return;
    }
    for r0 in (0..rows).step_by(8) {
        for c0 in (0..cols).step_by(8) {
            let mut tile = [[0f32; 8]; 8];
            for (i, row) in tile.iter_mut().enumerate() {
                row.copy_from_slice(&src[(r0 + i) * src_stride + c0..][..8]);
            }
            for j in 0..8 {
                let out = &mut dst[(c0 + j) * dst_stride + r0..][..8];
                for (i, o) in out.iter_mut().enumerate() {
                    *o = tile[i][j];
                }
            }
        }
    }
}

/// In-place 2D inverse DCT of the `w` by `h` region at the top-left of `buf`.
pub(crate) fn idct_2d(buf: &mut [f32], stride: usize, w: usize, h: usize) {
    if !(w.is_power_of_two() && h.is_power_of_two() && w <= 256 && h <= 256) {
        separable(buf, stride, w, h, idct_1d);
        return;
    }
    crate::sync::local_static! {
        static BUFFERS: RefCell<[Vec<f32>; 3]> = RefCell::new([Vec::new(), Vec::new(), Vec::new()]);
    }
    BUFFERS.with(|buffers| {
        let [a, b, scratch] = &mut *buffers.borrow_mut();
        a.resize(w * h, 0.0);
        b.resize(w * h, 0.0);
        scratch.resize(4 * w.max(h) * w.max(h), 0.0);
        transpose(buf, stride, h, w, a, h);
        idct_lanes(a, b, scratch, w, h);
        transpose(b, h, w, h, a, w);
        idct_lanes(a, b, scratch, h, w);
        for y in 0..h {
            buf[y * stride..y * stride + w].copy_from_slice(&b[y * w..(y + 1) * w]);
        }
    });
}

/// In-place 2D forward DCT (the exact inverse of `idct_2d`).
pub(crate) fn fdct_2d(buf: &mut [f32], stride: usize, w: usize, h: usize) {
    separable(buf, stride, w, h, fdct_1d);
}

#[allow(clippy::excessive_precision)]
const SCALE_F: [f32; 32] = [
    1.0000000000000000,
    0.9996047255830407,
    0.9984194528776054,
    0.9964458326264695,
    0.9936866130906366,
    0.9901456355893141,
    0.9858278282666936,
    0.9807391980963174,
    0.9748868211368796,
    0.9682788310563117,
    0.9609244059440204,
    0.9528337534340876,
    0.9440180941651672,
    0.9344896436056892,
    0.9242615922757944,
    0.9133480844001980,
    0.9017641950288744,
    0.8895259056651056,
    0.8766500784429904,
    0.8631544288990163,
    0.8490574973847023,
    0.8343786191696513,
    0.8191378932865928,
    0.8033561501721485,
    0.7870549181591013,
    0.7702563888779096,
    0.7529833816270532,
    0.7352593067735488,
    0.7171081282466044,
    0.6985543251889097,
    0.6796228528314652,
    0.6603391026591464,
];

/// Writes the LLF coefficients of a block into the top-left `bw` by `bh` corner of `buf` (stride `stride`): the forward DCT of the block's LF samples `lf(x, y)`, normalised.
fn write_llf(kind: TransformType, lf: &dyn Fn(usize, usize) -> f32, buf: &mut [f32], stride: usize) {
    let (bw, bh) = kind.size_in_blocks();
    if kind.has_single_dc() {
        buf[0] = lf(0, 0);
        return;
    }
    for y in 0..bh {
        for x in 0..bw {
            buf[y * stride + x] = lf(x, y);
        }
    }
    fdct_2d(buf, stride, bw, bh);
    let (logbw, logbh) = (bw.trailing_zeros() as usize, bh.trailing_zeros() as usize);
    for y in 0..bh {
        for x in 0..bw {
            buf[y * stride + x] /= SCALE_F[y << (5 - logbh)] * SCALE_F[x << (5 - logbw)];
        }
    }
}

/// Inverse of `write_llf` for an encoder: turns the low frequency coefficients in the top-left `bw` by `bh` corner of `buf` into the LF samples of the block's 8x8 cells, in place.
pub(crate) fn lf_from_llf(kind: TransformType, buf: &mut [f32], stride: usize) {
    if kind.has_single_dc() {
        return;
    }
    let (bw, bh) = kind.size_in_blocks();
    let (logbw, logbh) = (bw.trailing_zeros() as usize, bh.trailing_zeros() as usize);
    for y in 0..bh {
        for x in 0..bw {
            buf[y * stride + x] *= SCALE_F[y << (5 - logbh)] * SCALE_F[x << (5 - logbw)];
        }
    }
    idct_2d(buf, stride, bw, bh);
}

/// Turns the coefficients of one varblock into samples. `buf` is the `8 * bw` by `8 * bh` block with stride `stride`, the HF coefficients already in place; `lf(x, y)` gives the LF samples of the block's 8x8 cells.
pub(crate) fn varblock_to_samples(
    kind: TransformType,
    lf: &dyn Fn(usize, usize) -> f32,
    buf: &mut [f32],
    stride: usize,
) {
    write_llf(kind, lf, buf, stride);
    inverse_transform(kind, buf, stride);
}

/// The inverse of the block's transform, in place.
pub(crate) fn inverse_transform(kind: TransformType, buf: &mut [f32], stride: usize) {
    use TransformType::{Afv0, Afv1, Afv2, Afv3, Dct2, Dct4, Dct4x8, Dct8x4, Hornuss};
    match kind {
        Dct2 => dct2(buf, stride),
        Dct4 => dct4(buf, stride),
        Hornuss => hornuss(buf, stride),
        Dct4x8 => dct4x8(buf, stride, false),
        Dct8x4 => dct4x8(buf, stride, true),
        Afv0 => afv(buf, stride, 0),
        Afv1 => afv(buf, stride, 1),
        Afv2 => afv(buf, stride, 2),
        Afv3 => afv(buf, stride, 3),
        _ => {
            let (bw, bh) = kind.size_in_blocks();
            idct_2d(buf, stride, bw * 8, bh * 8);
        }
    }
}

fn aux_idct2(buf: &mut [f32], stride: usize, size: usize) {
    let half = size / 2;
    let mut scratch = vec![0f32; size * size];
    for y in 0..half {
        for x in 0..half {
            let c00 = buf[y * stride + x];
            let c01 = buf[y * stride + x + half];
            let c10 = buf[(y + half) * stride + x];
            let c11 = buf[(y + half) * stride + x + half];
            scratch[2 * y * size + 2 * x] = c00 + c01 + c10 + c11;
            scratch[2 * y * size + 2 * x + 1] = c00 + c01 - c10 - c11;
            scratch[(2 * y + 1) * size + 2 * x] = c00 - c01 + c10 - c11;
            scratch[(2 * y + 1) * size + 2 * x + 1] = c00 - c01 - c10 + c11;
        }
    }
    for y in 0..size {
        buf[y * stride..y * stride + size].copy_from_slice(&scratch[y * size..(y + 1) * size]);
    }
}

fn dct2(buf: &mut [f32], stride: usize) {
    aux_idct2(buf, stride, 2);
    aux_idct2(buf, stride, 4);
    aux_idct2(buf, stride, 8);
}

fn dct4(buf: &mut [f32], stride: usize) {
    aux_idct2(buf, stride, 2);
    let mut scratch = [0f32; 64];
    for y in 0..2 {
        for x in 0..2 {
            let part = &mut scratch[(y * 2 + x) * 16..(y * 2 + x + 1) * 16];
            for iy in 0..4 {
                for ix in 0..4 {
                    part[ix * 4 + iy] = buf[(y + iy * 2) * stride + x + ix * 2];
                }
            }
            idct_2d(part, 4, 4, 4);
        }
    }
    for y in 0..2 {
        for x in 0..2 {
            let part = &scratch[(y * 2 + x) * 16..(y * 2 + x + 1) * 16];
            for iy in 0..4 {
                for ix in 0..4 {
                    buf[(y * 4 + iy) * stride + x * 4 + ix] = part[iy * 4 + ix];
                }
            }
        }
    }
}

fn hornuss(buf: &mut [f32], stride: usize) {
    aux_idct2(buf, stride, 2);
    let mut scratch = [0f32; 64];
    for y in 0..2 {
        for x in 0..2 {
            let part = &mut scratch[(y * 2 + x) * 16..(y * 2 + x + 1) * 16];
            for iy in 0..4 {
                for ix in 0..4 {
                    part[iy * 4 + ix] = buf[(y + iy * 2) * stride + x + ix * 2];
                }
            }
            let residual_sum: f32 = part[1..].iter().sum();
            let avg = part[0] - residual_sum / 16.0;
            part[0] = part[5];
            part[5] = 0.0;
            for s in part.iter_mut() {
                *s += avg;
            }
        }
    }
    for y in 0..2 {
        for x in 0..2 {
            let part = &scratch[(y * 2 + x) * 16..(y * 2 + x + 1) * 16];
            for iy in 0..4 {
                for ix in 0..4 {
                    buf[(y * 4 + iy) * stride + x * 4 + ix] = part[iy * 4 + ix];
                }
            }
        }
    }
}

fn dct4x8(buf: &mut [f32], stride: usize, transposed: bool) {
    let c0 = buf[0];
    let c1 = buf[stride];
    buf[0] = c0 + c1;
    buf[stride] = c0 - c1;
    let mut scratch = [0f32; 64];
    for half in 0..2 {
        let part = &mut scratch[half * 32..(half + 1) * 32];
        for iy in 0..4 {
            for ix in 0..8 {
                part[iy * 8 + ix] = buf[(iy * 2 + half) * stride + ix];
            }
        }
        idct_2d(part, 8, 8, 4);
    }
    if transposed {
        for y in 0..8 {
            for x in 0..8 {
                buf[x * stride + y] = scratch[y * 8 + x];
            }
        }
    } else {
        for y in 0..8 {
            buf[y * stride..y * stride + 8].copy_from_slice(&scratch[y * 8..(y + 1) * 8]);
        }
    }
}

#[allow(clippy::excessive_precision)]
#[rustfmt::skip]
const AFV_BASIS: [[f32; 16]; 16] = [
    [0.25, 0.25, 0.25, 0.25, 0.25, 0.25, 0.25, 0.25, 0.25, 0.25, 0.25, 0.25, 0.25, 0.25, 0.25, 0.25],
    [0.876902929799142, 0.2206518106944235, -0.10140050393753763, -0.1014005039375375, 0.2206518106944236, -0.10140050393753777, -0.10140050393753772, -0.10140050393753763, -0.10140050393753758, -0.10140050393753769, -0.1014005039375375, -0.10140050393753768, -0.10140050393753768, -0.10140050393753759, -0.10140050393753763, -0.10140050393753741],
    [0.0, 0.0, 0.40670075830260755, 0.44444816619734445, 0.0, 0.0, 0.19574399372042936, 0.2929100136981264, -0.40670075830260716, -0.19574399372042872, 0.0, 0.11379074460448091, -0.44444816619734384, -0.29291001369812636, -0.1137907446044814, 0.0],
    [0.0, 0.0, -0.21255748058288748, 0.3085497062849767, 0.0, 0.4706702258572536, -0.1621205195722993, 0.0, -0.21255748058287047, -0.16212051957228327, -0.47067022585725277, -0.1464291867126764, 0.3085497062849487, 0.0, -0.14642918671266536, 0.4251149611657548],
    [0.0, -0.7071067811865474, 0.0, 0.0, core::f32::consts::FRAC_1_SQRT_2, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [-0.4105377591765233, 0.6235485373547691, -0.06435071657946274, -0.06435071657946266, 0.6235485373547694, -0.06435071657946284, -0.0643507165794628, -0.06435071657946274, -0.06435071657946272, -0.06435071657946279, -0.06435071657946266, -0.06435071657946277, -0.06435071657946277, -0.06435071657946273, -0.06435071657946274, -0.0643507165794626],
    [0.0, 0.0, -0.4517556589999482, 0.15854503551840063, 0.0, -0.04038515160822202, 0.0074182263792423875, 0.39351034269210167, -0.45175565899994635, 0.007418226379244351, 0.1107416575309343, 0.08298163094882051, 0.15854503551839705, 0.3935103426921022, 0.0829816309488214, -0.45175565899994796],
    [0.0, 0.0, -0.304684750724869, 0.5112616136591823, 0.0, 0.0, -0.290480129728998, -0.06578701549142804, 0.304684750724884, 0.2904801297290076, 0.0, -0.23889773523344604, -0.5112616136592012, 0.06578701549142545, 0.23889773523345467, 0.0],
    [0.0, 0.0, 0.3017929516615495, 0.25792362796341184, 0.0, 0.16272340142866204, 0.09520022653475037, 0.0, 0.3017929516615503, 0.09520022653475055, -0.16272340142866173, -0.35312385449816297, 0.25792362796341295, 0.0, -0.3531238544981624, -0.6035859033230976],
    [0.0, 0.0, 0.40824829046386274, 0.0, 0.0, 0.0, 0.0, -0.4082482904638628, -0.4082482904638635, 0.0, 0.0, -0.40824829046386296, 0.0, 0.4082482904638634, 0.408248290463863, 0.0],
    [0.0, 0.0, 0.1747866975480809, 0.0812611176717539, 0.0, 0.0, -0.3675398009862027, -0.307882213957909, -0.17478669754808135, 0.3675398009862011, 0.0, 0.4826689115059883, -0.08126111767175039, 0.30788221395790305, -0.48266891150598584, 0.0],
    [0.0, 0.0, -0.21105601049335784, 0.18567180916109802, 0.0, 0.0, 0.49215859013738733, -0.38525013709251915, 0.21105601049335806, -0.49215859013738905, 0.0, 0.17419412659916217, -0.18567180916109904, 0.3852501370925211, -0.1741941265991621, 0.0],
    [0.0, 0.0, -0.14266084808807264, -0.3416446842253372, 0.0, 0.7367497537172237, 0.24627107722075148, -0.08574019035519306, -0.14266084808807344, 0.24627107722075137, 0.14883399227113567, -0.04768680350229251, -0.3416446842253373, -0.08574019035519267, -0.047686803502292804, -0.14266084808807242],
    [0.0, 0.0, -0.13813540350758585, 0.3302282550303788, 0.0, 0.08755115000587084, -0.07946706605909573, -0.4613374887461511, -0.13813540350758294, -0.07946706605910261, 0.49724647109535086, 0.12538059448563663, 0.3302282550303805, -0.4613374887461554, 0.12538059448564315, -0.13813540350758452],
    [0.0, 0.0, -0.17437602599651067, 0.0702790691196284, 0.0, -0.2921026642334881, 0.3623817333531167, 0.0, -0.1743760259965108, 0.36238173335311646, 0.29210266423348785, -0.4326608024727445, 0.07027906911962818, 0.0, -0.4326608024727457, 0.34875205199302267],
    [0.0, 0.0, 0.11354987314994337, -0.07417504595810355, 0.0, 0.19402893032594343, -0.435190496523228, 0.21918684838857466, 0.11354987314994257, -0.4351904965232251, 0.5550443808910661, -0.25468277124066463, -0.07417504595810233, 0.2191868483885728, -0.25468277124066413, 0.1135498731499429],
];

fn afv(buf: &mut [f32], stride: usize, variant: usize) {
    let flip_x = variant % 2;
    let flip_y = variant / 2;
    let get = |buf: &[f32], x: usize, y: usize| buf[y * stride + x];

    let mut coeff_afv = [0f32; 16];
    coeff_afv[0] = (get(buf, 0, 0) + get(buf, 1, 0) + get(buf, 0, 1)) * 4.0;
    for idx in 1..16 {
        coeff_afv[idx] = get(buf, 2 * (idx % 4), 2 * (idx / 4));
    }
    let mut samples_afv = [0f32; 16];
    for (c, basis) in coeff_afv.iter().zip(AFV_BASIS.iter()) {
        for (s, b) in samples_afv.iter_mut().zip(basis) {
            *s += c * b;
        }
    }

    let mut scratch_4x4 = [0f32; 16];
    let mut scratch_4x8 = [0f32; 32];
    scratch_4x4[0] = get(buf, 0, 0) - get(buf, 1, 0) + get(buf, 0, 1);
    for iy in 0..4 {
        for ix in 0..4 {
            if ix | iy != 0 {
                scratch_4x4[ix * 4 + iy] = get(buf, 2 * ix + 1, 2 * iy);
            }
        }
    }
    idct_2d(&mut scratch_4x4, 4, 4, 4);

    scratch_4x8[0] = get(buf, 0, 0) - get(buf, 0, 1);
    for iy in 0..4 {
        for ix in 0..8 {
            if ix | iy != 0 {
                scratch_4x8[iy * 8 + ix] = get(buf, ix, 2 * iy + 1);
            }
        }
    }
    idct_2d(&mut scratch_4x8, 8, 8, 4);

    for iy in 0..4 {
        let afv_y = if flip_y == 0 { iy } else { 3 - iy };
        for ix in 0..4 {
            let afv_x = if flip_x == 0 { ix } else { 3 - ix };
            buf[(flip_y * 4 + iy) * stride + flip_x * 4 + ix] = samples_afv[afv_y * 4 + afv_x];
        }
    }
    for iy in 0..4 {
        let y = flip_y * 4 + iy;
        for ix in 0..4 {
            buf[y * stride + (1 - flip_x) * 4 + ix] = scratch_4x4[iy * 4 + ix];
        }
    }
    for iy in 0..4 {
        let y = (1 - flip_y) * 4 + iy;
        buf[y * stride..y * stride + 8].copy_from_slice(&scratch_4x8[iy * 8..(iy + 1) * 8]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_idct_matches_the_matrix_product() {
        for n in [1usize, 2, 4, 8, 16, 32, 64, 128, 256] {
            let input: Vec<f32> = (0..n).map(|k| ((k * 37 + 11) % 23) as f32 - 11.0).collect();
            let (mut fast, mut slow) = (vec![0f32; n], vec![0f32; n]);
            idct_1d(&input, &mut fast, &mut vec![0f32; 4 * n]);
            idct_1d_matrix(&input, &mut slow);
            for (a, b) in fast.iter().zip(&slow) {
                assert!((a - b).abs() < 2e-3, "n {n}: {a} vs {b}");
            }
        }
    }

    fn assert_close(a: &[f32], b: &[f32], tol: f32) {
        assert_eq!(a.len(), b.len());
        for (i, (x, y)) in a.iter().zip(b).enumerate() {
            assert!((x - y).abs() <= tol, "index {i}: {x} vs {y}");
        }
    }

    #[test]
    fn forward_and_inverse_dct_round_trip() {
        for &(w, h) in &[(8usize, 8usize), (16, 8), (8, 32), (4, 4), (2, 2), (32, 32)] {
            let original: Vec<f32> = (0..w * h).map(|i| ((i * 37) % 101) as f32 - 50.0).collect();
            let mut buf = original.clone();
            fdct_2d(&mut buf, w, w, h);
            idct_2d(&mut buf, w, w, h);
            assert_close(&buf, &original, 1e-3);
        }
    }

    #[test]
    fn dc_only_inverse_dct_is_flat() {
        let mut buf = vec![0f32; 16 * 16];
        buf[0] = 3.5;
        idct_2d(&mut buf, 16, 16, 16);
        assert_close(&buf, &vec![3.5; 256], 1e-5);
    }

    #[test]
    fn dc_only_special_transforms_are_flat() {
        use TransformType::*;
        for kind in [Dct2, Dct4, Hornuss, Dct4x8, Dct8x4, Afv0, Afv1, Afv2, Afv3, Dct8] {
            let mut buf = vec![0f32; 64];
            buf[0] = 1.0;
            inverse_transform(kind, &mut buf, 8);
            assert_close(&buf, &[1.0; 64], 1e-4);
        }
    }

    #[test]
    fn llf_of_a_flat_block_is_a_pure_dc_after_the_inverse() {
        // a 16x16 block whose 2x2 LF samples are all 2.0 reconstructs to a flat 2.0 block
        let mut buf = vec![0f32; 16 * 16];
        varblock_to_samples(TransformType::Dct16, &|_, _| 2.0, &mut buf, 16);
        assert_close(&buf, &vec![2.0; 256], 1e-4);
    }

    #[test]
    fn transform_ids_map_to_sizes() {
        assert_eq!(TransformType::from_u32(0), Some(TransformType::Dct8));
        assert_eq!(TransformType::from_u32(26), Some(TransformType::Dct128x256));
        assert_eq!(TransformType::from_u32(27), None);
        assert_eq!(TransformType::Dct128x256.size_in_blocks(), (32, 16));
    }
}
