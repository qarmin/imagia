// The CDEF filter of `cdef.rs` for AVX2, two rows of 8 (or 4) pixels at a time.

use std::arch::x86_64::*;

use crate::rav1e::cdef::CDEF_VERY_LARGE;
use crate::rav1e::dist_avx2::{load, store};
use crate::rav1e::tiling::PlaneRegionMut;
use crate::rav1e::util::{msb, Pixel};

/// One of the two filters: its strength, damping and the weights of the near and the far tap.
#[derive(Clone, Copy)]
pub struct Direction {
  pub strength: i32,
  pub damping: i32,
  pub taps: [i32; 2],
}

/// The offsets from a pixel of the near and the far taps, the opposite ones are their negatives.
#[derive(Clone, Copy)]
pub struct Offsets {
  pub primary: [isize; 2],
  pub secondary: [[isize; 2]; 2],
}

/// Two rows of `N` samples, one in each half.
///
/// # Safety
///
/// `N` samples can be read from `at` and from `at + stride`.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn two_rows<U: Pixel, const N: usize>(at: *const U, stride: isize) -> __m256i {
  // SAFETY: guaranteed by the caller.
  let (first, second) = unsafe {
    (std::slice::from_raw_parts(at, N), std::slice::from_raw_parts(at.offset(stride), N))
  };
  _mm256_set_m128i(load::<U, N>(second, 0), load::<U, N>(first, 0))
}

/// The running result of a pair of rows.
struct Lanes {
  center: __m256i,
  sum: __m256i,
  min: __m256i,
  max: __m256i,
}

impl Lanes {
  /// Adds the taps `samples` of `direction`, `shift` is what its damping leaves of the difference.
  #[target_feature(enable = "avx2")]
  #[inline]
  fn add(&mut self, samples: __m256i, direction: &Direction, shift: __m128i, tap: i32) {
    let outside = _mm256_cmpeq_epi16(samples, _mm256_set1_epi16(CDEF_VERY_LARGE as i16));
    // the mark for pixels outside is the smallest signed and a large unsigned number, neither comparison takes it
    self.max = _mm256_max_epi16(self.max, samples);
    self.min = _mm256_min_epu16(self.min, samples);
    if direction.strength == 0 {
      return;
    }
    let difference = _mm256_andnot_si256(outside, _mm256_sub_epi16(samples, self.center));
    let size = _mm256_abs_epi16(difference);
    let strength = _mm256_set1_epi16(direction.strength as i16);
    let limit = _mm256_subs_epu16(strength, _mm256_srl_epi16(size, shift));
    let constrained = _mm256_sign_epi16(_mm256_min_epi16(limit, size), difference);
    let weighted = _mm256_mullo_epi16(constrained, _mm256_set1_epi16(tap as i16));
    self.sum = _mm256_add_epi16(self.sum, weighted);
  }
}

/// Filters a block `N` (4 or 8) wide with an even `height`.
///
/// # Safety
///
/// `input` points to the block in a buffer with rows `stride` apart, whose pixels up to 2 rows and columns outside the block can be
/// read.
#[target_feature(enable = "avx2")]
pub unsafe fn filter_block<T: Pixel, U: Pixel, const N: usize>(
  dst: &mut PlaneRegionMut<'_, T>, input: *const U, stride: isize,
  height: usize, offsets: &Offsets, primary: Direction, secondary: Direction,
) {
  let shift_of = |direction: &Direction| match direction.strength {
    0 => 0,
    strength => (direction.damping - msb(strength)).max(0),
  };
  let primary_shift = _mm_cvtsi32_si128(shift_of(&primary));
  let secondary_shift = _mm_cvtsi32_si128(shift_of(&secondary));

  for y in (0..height).step_by(2) {
    // SAFETY: the taps are at most 2 rows and columns away from the block.
    let row = unsafe { input.offset(y as isize * stride) };
    let read = |offset: isize| unsafe { two_rows::<U, N>(row.offset(offset), stride) };
    let center = read(0);
    let mut lanes = Lanes { center, sum: _mm256_setzero_si256(), min: center, max: center };
    for k in 0..2 {
      for offset in [offsets.primary[k], -offsets.primary[k]] {
        lanes.add(read(offset), &primary, primary_shift, primary.taps[k]);
      }
      for direction in offsets.secondary {
        for offset in [direction[k], -direction[k]] {
          lanes.add(read(offset), &secondary, secondary_shift, secondary.taps[k]);
        }
      }
    }

    let Lanes { center, sum, min, max } = lanes;
    let negative = _mm256_srai_epi16::<15>(sum);
    let rounded = _mm256_add_epi16(_mm256_add_epi16(sum, _mm256_set1_epi16(8)), negative);
    let value = _mm256_add_epi16(center, _mm256_srai_epi16::<4>(rounded));
    let value = _mm256_min_epi16(_mm256_max_epi16(value, min), max);
    store::<T, N>(&mut dst[y], _mm256_castsi256_si128(value));
    store::<T, N>(&mut dst[y + 1], _mm256_extracti128_si256::<1>(value));
  }
}
