// The transforms on 8 rows or columns at a time, with the arithmetic of the portable ones: `i32` lanes that wrap.
// The one-dimensional transforms are those of rav1e, expanded for `I32X8` by `impl_1d_tx!` and `impl_inverse_1d!`.

pub(super) mod forward;
pub(super) mod inverse;

use std::arch::x86_64::*;
use std::mem::MaybeUninit;

use crate::rav1e::util::slice_assume_init_mut;

pub(super) const LANES: usize = 8;
/// The vectors of a 64x64 block.
pub(super) const BLOCK: usize = 64 * 64 / LANES;

#[derive(Copy, Clone)]
pub(super) struct I32X8(__m256i);

impl Default for I32X8 {
  #[inline(always)]
  fn default() -> Self {
    [0; LANES].into()
  }
}

impl From<[i32; LANES]> for I32X8 {
  #[inline(always)]
  fn from(lanes: [i32; LANES]) -> Self {
    // SAFETY: both are 32 bytes for which every bit pattern is valid.
    Self(unsafe { std::mem::transmute::<[i32; LANES], __m256i>(lanes) })
  }
}

impl From<I32X8> for [i32; LANES] {
  #[inline(always)]
  fn from(vector: I32X8) -> Self {
    // SAFETY: both are 32 bytes for which every bit pattern is valid.
    unsafe { std::mem::transmute::<__m256i, [i32; LANES]>(vector.0) }
  }
}

impl I32X8 {
  #[target_feature(enable = "avx2")]
  #[inline]
  fn round_shift(self, bit: i32) -> Self {
    let rounding = _mm256_set1_epi32(1 << bit >> 1);
    Self(_mm256_sra_epi32(_mm256_add_epi32(self.0, rounding), _mm_cvtsi32_si128(bit)))
  }

  #[target_feature(enable = "avx2")]
  #[inline]
  fn shift_left(self, bit: i32) -> Self {
    Self(_mm256_sll_epi32(self.0, _mm_cvtsi32_si128(bit)))
  }

  #[target_feature(enable = "avx2")]
  #[inline]
  fn clamp(self, min: i32, max: i32) -> Self {
    Self(_mm256_min_epi32(_mm256_max_epi32(self.0, _mm256_set1_epi32(min)), _mm256_set1_epi32(max)))
  }

  #[target_feature(enable = "avx2")]
  #[inline]
  fn is_zero(self) -> bool {
    _mm256_testz_si256(self.0, self.0) == 1
  }
}

/// `len` vectors of zeros in `storage`, which is not initialised as a whole because most blocks are small.
#[inline(always)]
pub(super) fn zeroed<const N: usize>(
  storage: &mut [MaybeUninit<I32X8>; N], len: usize,
) -> &mut [I32X8] {
  let used = &mut storage[..len];
  for vector in used.iter_mut() {
    vector.write(I32X8::default());
  }
  // SAFETY: the loop above has written every element.
  unsafe { slice_assume_init_mut(used) }
}

#[target_feature(enable = "avx2")]
#[inline]
pub fn transpose(rows: [__m256i; LANES]) -> [__m256i; LANES] {
  let [a, b, c, d, e, f, g, h] = rows;
  let pairs = [
    _mm256_unpacklo_epi32(a, b),
    _mm256_unpackhi_epi32(a, b),
    _mm256_unpacklo_epi32(c, d),
    _mm256_unpackhi_epi32(c, d),
    _mm256_unpacklo_epi32(e, f),
    _mm256_unpackhi_epi32(e, f),
    _mm256_unpacklo_epi32(g, h),
    _mm256_unpackhi_epi32(g, h),
  ];
  let quads = [
    _mm256_unpacklo_epi64(pairs[0], pairs[2]),
    _mm256_unpackhi_epi64(pairs[0], pairs[2]),
    _mm256_unpacklo_epi64(pairs[1], pairs[3]),
    _mm256_unpackhi_epi64(pairs[1], pairs[3]),
    _mm256_unpacklo_epi64(pairs[4], pairs[6]),
    _mm256_unpackhi_epi64(pairs[4], pairs[6]),
    _mm256_unpacklo_epi64(pairs[5], pairs[7]),
    _mm256_unpackhi_epi64(pairs[5], pairs[7]),
  ];
  const LOW_HALVES: i32 = 0x20;
  const HIGH_HALVES: i32 = 0x31;
  [
    _mm256_permute2x128_si256::<LOW_HALVES>(quads[0], quads[4]),
    _mm256_permute2x128_si256::<LOW_HALVES>(quads[1], quads[5]),
    _mm256_permute2x128_si256::<LOW_HALVES>(quads[2], quads[6]),
    _mm256_permute2x128_si256::<LOW_HALVES>(quads[3], quads[7]),
    _mm256_permute2x128_si256::<HIGH_HALVES>(quads[0], quads[4]),
    _mm256_permute2x128_si256::<HIGH_HALVES>(quads[1], quads[5]),
    _mm256_permute2x128_si256::<HIGH_HALVES>(quads[2], quads[6]),
    _mm256_permute2x128_si256::<HIGH_HALVES>(quads[3], quads[7]),
  ]
}

/// Transposes the square at `from` of `source` to `to` of `target`; a missing row is zero and a missing column is dropped, which is what
/// blocks with a side of 4 need.
#[target_feature(enable = "avx2")]
#[inline]
fn transpose_square(source: &[I32X8], from: usize, target: &mut [I32X8], to: usize) {
  let mut square = [_mm256_setzero_si256(); LANES];
  for (row, &vector) in square.iter_mut().zip(&source[from..]) {
    *row = vector.0;
  }
  for (vector, column) in target[to..].iter_mut().zip(transpose(square)) {
    *vector = I32X8(column);
  }
}
