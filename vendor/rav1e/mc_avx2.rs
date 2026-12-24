// The subpixel interpolation of `mc.rs` for AVX2, 8 (or 4) columns at a time. Blocks 2 pixels wide use the portable code.

use std::arch::x86_64::*;
use std::mem::MaybeUninit;

use crate::rav1e::dist_avx2::{load, store};
use crate::rav1e::frame::PlaneSlice;
use crate::rav1e::mc::SUBPEL_FILTER_SIZE;
use crate::rav1e::tiling::PlaneRegionMut;
use crate::rav1e::util::{slice_assume_init_mut, Pixel};

type Filter = [i32; SUBPEL_FILTER_SIZE];

const TAPS_BEFORE: usize = 3;
const MAX_LINES: usize = 128 + SUBPEL_FILTER_SIZE - 1;

/// What to interpolate and how to round it, a missing filter stands for a whole pixel position.
#[derive(Clone, Copy)]
pub struct Interpolation {
  pub width: usize,
  pub height: usize,
  pub x: Option<Filter>,
  pub y: Option<Filter>,
  pub bit_depth: usize,
}

impl Interpolation {
  pub const fn supports(width: usize) -> bool {
    width >= 4
  }

  /// The bits that stay below the pixel after the first of two filters.
  const fn intermediate_bits(&self) -> i32 {
    if self.bit_depth == 12 { 2 } else { 4 }
  }
}

/// The taps in pairs, as `_mm256_madd_epi16` takes them.
#[derive(Clone, Copy)]
struct Taps([__m256i; SUBPEL_FILTER_SIZE / 2]);

impl Taps {
  #[target_feature(enable = "avx2")]
  #[inline]
  fn new(filter: Filter) -> Self {
    let pair = |k: usize| (filter[2 * k] & 0xffff) | (filter[2 * k + 1] << 16);
    Self([
      _mm256_set1_epi32(pair(0)),
      _mm256_set1_epi32(pair(1)),
      _mm256_set1_epi32(pair(2)),
      _mm256_set1_epi32(pair(3)),
    ])
  }

  /// The sum over the taps of every column, `rows` are 16-bit samples.
  #[target_feature(enable = "avx2")]
  #[inline]
  fn sum(self, rows: [__m128i; SUBPEL_FILTER_SIZE]) -> __m256i {
    let [a, b, c, d, e, f, g, h] = rows;
    let left = _mm256_add_epi32(self.pair(0, a, b), self.pair(1, c, d));
    let right = _mm256_add_epi32(self.pair(2, e, f), self.pair(3, g, h));
    _mm256_add_epi32(left, right)
  }

  #[target_feature(enable = "avx2")]
  #[inline]
  fn pair(self, k: usize, a: __m128i, b: __m128i) -> __m256i {
    let samples = _mm256_set_m128i(_mm_unpackhi_epi16(a, b), _mm_unpacklo_epi16(a, b));
    _mm256_madd_epi16(samples, self.0[k])
  }
}

#[target_feature(enable = "avx2")]
#[inline]
fn round_shift(value: __m256i, bit: i32) -> __m256i {
  let rounding = _mm256_set1_epi32(1 << bit >> 1);
  _mm256_sra_epi32(_mm256_add_epi32(value, rounding), _mm_cvtsi32_si128(bit))
}

#[target_feature(enable = "avx2")]
#[inline]
fn load_taps<T: Pixel, const N: usize>(
  row: &[T], at: usize,
) -> [__m128i; SUBPEL_FILTER_SIZE] {
  let row = &row[at..][..N + SUBPEL_FILTER_SIZE - 1];
  [
    load::<T, N>(row, 0),
    load::<T, N>(row, 1),
    load::<T, N>(row, 2),
    load::<T, N>(row, 3),
    load::<T, N>(row, 4),
    load::<T, N>(row, 5),
    load::<T, N>(row, 6),
    load::<T, N>(row, 7),
  ]
}

#[target_feature(enable = "avx2")]
#[inline]
fn pack(value: __m256i) -> __m128i {
  _mm_packs_epi32(_mm256_castsi256_si128(value), _mm256_extracti128_si256::<1>(value))
}

/// `len` times `value` in `storage`, which is not initialised as a whole because most blocks are small.
#[inline(always)]
fn filled<V: Copy, const N: usize>(
  storage: &mut [MaybeUninit<V>; N], len: usize, value: V,
) -> &mut [V] {
  let used = &mut storage[..len];
  for slot in used.iter_mut() {
    slot.write(value);
  }
  // SAFETY: the loop above has written every element.
  unsafe { slice_assume_init_mut(used) }
}

/// The rows of the columns `left..left + N`, filtered but not rounded after the last filter.
#[target_feature(enable = "avx2")]
#[inline]
fn filter_columns<T: Pixel, const N: usize>(
  src: PlaneSlice<'_, T>, left: usize, how: &Interpolation,
  out: &mut [__m256i],
) {
  match (how.x, how.y) {
    (x, Some(y)) => {
      let mut storage = [MaybeUninit::uninit(); MAX_LINES];
      let lines = filled(&mut storage, out.len() + SUBPEL_FILTER_SIZE - 1, _mm_setzero_si128());
      if let Some(x) = x {
        let x = Taps::new(x);
        let before = src.go_left(TAPS_BEFORE).go_up(TAPS_BEFORE);
        let shift = 7 - how.intermediate_bits();
        for (r, line) in lines.iter_mut().enumerate() {
          let sum = x.sum(load_taps::<T, N>(&before[r], left));
          *line = pack(round_shift(sum, shift));
        }
      } else {
        let above = src.go_up(TAPS_BEFORE);
        for (r, line) in lines.iter_mut().enumerate() {
          *line = load::<T, N>(&above[r], left);
        }
      }
      let y = Taps::new(y);
      for (out, rows) in out.iter_mut().zip(lines.windows(SUBPEL_FILTER_SIZE)) {
        let rows: &[__m128i; SUBPEL_FILTER_SIZE] = rows.try_into().unwrap();
        *out = y.sum(*rows);
      }
    }
    (Some(x), None) => {
      let x = Taps::new(x);
      let before = src.go_left(TAPS_BEFORE);
      for (r, out) in out.iter_mut().enumerate() {
        *out = x.sum(load_taps::<T, N>(&before[r], left));
      }
    }
    (None, None) => {
      for (r, out) in out.iter_mut().enumerate() {
        *out = _mm256_cvtepu16_epi32(load::<T, N>(&src[r], left));
      }
    }
  }
}

/// The interpolated block, clamped to the bit depth.
#[target_feature(enable = "avx2")]
pub fn put_8tap<T: Pixel>(
  dst: &mut PlaneRegionMut<'_, T>, src: PlaneSlice<'_, T>, how: &Interpolation,
) {
  if how.width == 4 {
    put_columns::<T, 4>(dst, src, 0, how);
  } else {
    for left in (0..how.width).step_by(8) {
      put_columns::<T, 8>(dst, src, left, how);
    }
  }
}

#[target_feature(enable = "avx2")]
fn put_columns<T: Pixel, const N: usize>(
  dst: &mut PlaneRegionMut<'_, T>, src: PlaneSlice<'_, T>, left: usize,
  how: &Interpolation,
) {
  let mut storage = [MaybeUninit::uninit(); 128];
  let lines = filled(&mut storage, how.height, _mm256_setzero_si256());
  filter_columns::<T, N>(src, left, how, lines);
  let bits = how.intermediate_bits();
  let max = _mm256_set1_epi32((1 << how.bit_depth) - 1);
  for (r, &(mut value)) in lines.iter().enumerate() {
    value = match (how.x, how.y) {
      (None, None) => value,
      (None, Some(_)) => round_shift(value, 7),
      (Some(_), None) => round_shift(round_shift(value, 7 - bits), bits),
      (Some(_), Some(_)) => round_shift(value, 7 + bits),
    };
    value = _mm256_min_epi32(_mm256_max_epi32(value, _mm256_setzero_si256()), max);
    store::<T, N>(&mut dst[r][left..], pack(value));
  }
}

/// The interpolated block with the precision `mc_avg` takes, minus `bias`.
#[target_feature(enable = "avx2")]
pub fn prep_8tap<T: Pixel>(
  tmp: &mut [i16], src: PlaneSlice<'_, T>, bias: i32, how: &Interpolation,
) {
  if how.width == 4 {
    prep_columns::<T, 4>(tmp, src, 0, bias, how);
  } else {
    for left in (0..how.width).step_by(8) {
      prep_columns::<T, 8>(tmp, src, left, bias, how);
    }
  }
}

#[target_feature(enable = "avx2")]
fn prep_columns<T: Pixel, const N: usize>(
  tmp: &mut [i16], src: PlaneSlice<'_, T>, left: usize, bias: i32,
  how: &Interpolation,
) {
  let mut storage = [MaybeUninit::uninit(); 128];
  let lines = filled(&mut storage, how.height, _mm256_setzero_si256());
  filter_columns::<T, N>(src, left, how, lines);
  let bits = how.intermediate_bits();
  let bias = _mm256_set1_epi32(bias);
  for (r, &(mut value)) in lines.iter().enumerate() {
    value = match (how.x, how.y) {
      (None, None) => _mm256_sll_epi32(value, _mm_cvtsi32_si128(bits)),
      (Some(_), Some(_)) => round_shift(value, 7),
      _ => round_shift(value, 7 - bits),
    };
    let samples = pack(_mm256_sub_epi32(value, bias));
    let target = tmp[r * how.width + left..][..N].as_mut_ptr();
    // SAFETY: `N` values of two bytes can be written, 4 or 8.
    unsafe {
      if N == 8 {
        _mm_storeu_si128(target.cast(), samples);
      } else {
        _mm_storel_epi64(target.cast(), samples);
      }
    }
  }
}
