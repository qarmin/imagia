// The distortion kernels of `dist.rs` for AVX2, for the sizes that vectors fit: 8x8 Hadamard blocks, rows of 8-bit samples, 4x4 cells.

use std::arch::x86_64::*;

use crate::rav1e::dist::rust::GET_WEIGHTED_SSE_SHIFT;
use crate::rav1e::tiling::PlaneRegion;
use crate::rav1e::util::{Pixel, PixelType};

/// The side of the blocks that have a scale of their own in `get_weighted_sse`.
const CELL: usize = 4;

/// `N` (4 or 8) samples from `at`, as 16 bits each.
#[target_feature(enable = "avx2")]
#[inline]
pub fn load<T: Pixel, const N: usize>(row: &[T], at: usize) -> __m128i {
  let samples = row[at..at + N].as_ptr();
  // SAFETY: `N` samples can be read, 4 or 8 of one or two bytes.
  unsafe {
    match (T::type_enum(), N) {
      (PixelType::U8, 8) => _mm_cvtepu8_epi16(_mm_loadl_epi64(samples.cast())),
      (PixelType::U8, 4) => _mm_cvtepu8_epi16(_mm_loadu_si32(samples.cast())),
      (PixelType::U16, 8) => _mm_loadu_si128(samples.cast()),
      (PixelType::U16, 4) => _mm_loadl_epi64(samples.cast()),
      _ => unreachable!(),
    }
  }
}

/// Writes the first `N` (4 or 8) of the 16-bit `samples`, which are in the range of `T`.
#[target_feature(enable = "avx2")]
#[inline]
pub fn store<T: Pixel, const N: usize>(row: &mut [T], samples: __m128i) {
  let target = row[..N].as_mut_ptr();
  // SAFETY: `N` samples can be written, 4 or 8 of one or two bytes.
  unsafe {
    match (T::type_enum(), N) {
      (PixelType::U8, 8) => _mm_storel_epi64(target.cast(), _mm_packus_epi16(samples, samples)),
      (PixelType::U8, 4) => _mm_storeu_si32(target.cast(), _mm_packus_epi16(samples, samples)),
      (PixelType::U16, 8) => _mm_storeu_si128(target.cast(), samples),
      (PixelType::U16, 4) => _mm_storel_epi64(target.cast(), samples),
      _ => unreachable!(),
    }
  }
}

/// The sum of absolute differences of two rows of bytes.
#[target_feature(enable = "avx2")]
#[inline]
fn row_sad(a: &[u8], b: &[u8]) -> u32 {
  let mut wide = _mm256_setzero_si256();
  let mut narrow = _mm_setzero_si128();
  let (blocks_a, a) = a.as_chunks::<32>();
  let (blocks_b, b) = b.as_chunks::<32>();
  for (a, b) in blocks_a.iter().zip(blocks_b) {
    // SAFETY: both arrays have the 32 bytes that are read.
    let (a, b) = unsafe { (_mm256_loadu_si256(a.as_ptr().cast()), _mm256_loadu_si256(b.as_ptr().cast())) };
    wide = _mm256_add_epi64(wide, _mm256_sad_epu8(a, b));
  }
  let (blocks_a, a) = a.as_chunks::<16>();
  let (blocks_b, b) = b.as_chunks::<16>();
  for (a, b) in blocks_a.iter().zip(blocks_b) {
    // SAFETY: both arrays have the 16 bytes that are read.
    let (a, b) = unsafe { (_mm_loadu_si128(a.as_ptr().cast()), _mm_loadu_si128(b.as_ptr().cast())) };
    narrow = _mm_add_epi64(narrow, _mm_sad_epu8(a, b));
  }
  let (blocks_a, a) = a.as_chunks::<8>();
  let (blocks_b, b) = b.as_chunks::<8>();
  for (a, b) in blocks_a.iter().zip(blocks_b) {
    // SAFETY: both arrays have the 8 bytes that are read.
    let (a, b) = unsafe { (_mm_loadl_epi64(a.as_ptr().cast()), _mm_loadl_epi64(b.as_ptr().cast())) };
    narrow = _mm_add_epi64(narrow, _mm_sad_epu8(a, b));
  }
  narrow = _mm_add_epi64(narrow, _mm256_castsi256_si128(wide));
  narrow = _mm_add_epi64(narrow, _mm256_extracti128_si256::<1>(wide));
  narrow = _mm_add_epi64(narrow, _mm_unpackhi_epi64(narrow, narrow));
  let rest: u32 = a.iter().zip(b).map(|(&a, &b)| u32::from(a.abs_diff(b))).sum();
  _mm_cvtsi128_si32(narrow) as u32 + rest
}

/// The sum of absolute differences of a block of bytes, `None` for deeper samples.
#[target_feature(enable = "avx2")]
pub fn get_sad<T: Pixel>(
  plane_org: &PlaneRegion<'_, T>, plane_ref: &PlaneRegion<'_, T>, w: usize,
  h: usize,
) -> Option<u32> {
  let mut sum = 0;
  for (org, reference) in plane_org.rows_iter().zip(plane_ref.rows_iter()).take(h) {
    sum += row_sad(bytes(&org[..w])?, bytes(&reference[..w])?);
  }
  Some(sum)
}

#[inline(always)]
fn bytes<T: Pixel>(row: &[T]) -> Option<&[u8]> {
  match T::type_enum() {
    // SAFETY: `u8` is the only pixel of this type.
    PixelType::U8 => Some(unsafe { std::slice::from_raw_parts(row.as_ptr().cast(), row.len()) }),
    PixelType::U16 => None,
  }
}

/// Three rounds of butterflies between the rows.
#[target_feature(enable = "avx2")]
#[inline]
fn hadamard_rows(rows: [__m256i; 8]) -> [__m256i; 8] {
  let [a, b, c, d, e, f, g, h] = rows;
  let (a, b) = (_mm256_add_epi32(a, b), _mm256_sub_epi32(a, b));
  let (c, d) = (_mm256_add_epi32(c, d), _mm256_sub_epi32(c, d));
  let (e, f) = (_mm256_add_epi32(e, f), _mm256_sub_epi32(e, f));
  let (g, h) = (_mm256_add_epi32(g, h), _mm256_sub_epi32(g, h));

  let (a, c) = (_mm256_add_epi32(a, c), _mm256_sub_epi32(a, c));
  let (b, d) = (_mm256_add_epi32(b, d), _mm256_sub_epi32(b, d));
  let (e, g) = (_mm256_add_epi32(e, g), _mm256_sub_epi32(e, g));
  let (f, h) = (_mm256_add_epi32(f, h), _mm256_sub_epi32(f, h));

  [
    _mm256_add_epi32(a, e),
    _mm256_add_epi32(b, f),
    _mm256_add_epi32(c, g),
    _mm256_add_epi32(d, h),
    _mm256_sub_epi32(a, e),
    _mm256_sub_epi32(b, f),
    _mm256_sub_epi32(c, g),
    _mm256_sub_epi32(d, h),
  ]
}

/// The sum of the absolute 8x8 Hadamard coefficients of the difference, not normalised.
#[target_feature(enable = "avx2")]
pub fn satd_8x8<T: Pixel>(
  plane_org: &PlaneRegion<'_, T>, plane_ref: &PlaneRegion<'_, T>,
) -> u32 {
  let mut rows = [_mm256_setzero_si256(); 8];
  for (row, (org, reference)) in
    rows.iter_mut().zip(plane_org.rows_iter().zip(plane_ref.rows_iter()))
  {
    let difference = _mm_sub_epi16(load::<T, 8>(org, 0), load::<T, 8>(reference, 0));
    *row = _mm256_cvtepi16_epi32(difference);
  }
  let columns = crate::rav1e::transform::avx2::transpose(hadamard_rows(rows));
  let mut sum = _mm256_setzero_si256();
  for row in hadamard_rows(columns) {
    sum = _mm256_add_epi32(sum, _mm256_abs_epi32(row));
  }
  horizontal_sum(sum)
}

#[target_feature(enable = "avx2")]
#[inline]
fn horizontal_sum(vector: __m256i) -> u32 {
  let sum = _mm_add_epi32(_mm256_castsi256_si128(vector), _mm256_extracti128_si256::<1>(vector));
  let sum = _mm_add_epi32(sum, _mm_unpackhi_epi64(sum, sum));
  _mm_cvtsi128_si32(_mm_add_epi32(sum, _mm_shuffle_epi32::<0b01>(sum))) as u32
}

/// The squared errors of the two 4x4 cells (one for `N` = 4) at `x` of 4 rows.
#[target_feature(enable = "avx2")]
#[inline]
fn sse_of_cells<T: Pixel, const N: usize>(
  rows1: &[&[T]; 4], rows2: &[&[T]; 4], x: usize,
) -> [u32; 2] {
  let mut sums = _mm_setzero_si128();
  for (row1, row2) in rows1.iter().zip(rows2) {
    let difference = _mm_sub_epi16(load::<T, N>(row1, x), load::<T, N>(row2, x));
    sums = _mm_add_epi32(sums, _mm_madd_epi16(difference, difference));
  }
  let sums = _mm_hadd_epi32(sums, sums);
  [_mm_cvtsi128_si32(sums) as u32, _mm_extract_epi32::<1>(sums) as u32]
}

/// The squared errors of whole 4x4 cells, each one times its scale and rounded by `GET_WEIGHTED_SSE_SHIFT` bits.
#[target_feature(enable = "avx2")]
pub fn sum_of_scaled_sse<T: Pixel>(
  src1: &PlaneRegion<'_, T>, src2: &PlaneRegion<'_, T>, scale: &[u32],
  scale_stride: usize, w: usize, h: usize,
) -> u64 {
  let scaled = |sse: u32, scale: u32| {
    (u64::from(sse) * u64::from(scale) + (1 << GET_WEIGHTED_SSE_SHIFT >> 1)) >> GET_WEIGHTED_SSE_SHIFT
  };
  let mut sum = 0;
  for (cell_y, scales) in scale.chunks_exact(scale_stride).take(h / CELL).enumerate() {
    let y = cell_y * CELL;
    let rows1 = [&src1[y], &src1[y + 1], &src1[y + 2], &src1[y + 3]];
    let rows2 = [&src2[y], &src2[y + 1], &src2[y + 2], &src2[y + 3]];
    let (pairs, last) = scales[..w / CELL].as_chunks::<2>();
    for (index, scales) in pairs.iter().enumerate() {
      let sses = sse_of_cells::<T, 8>(&rows1, &rows2, index * 2 * CELL);
      sum += scaled(sses[0], scales[0]) + scaled(sses[1], scales[1]);
    }
    if let [scale] = last {
      let [sse, _] = sse_of_cells::<T, 4>(&rows1, &rows2, pairs.len() * 2 * CELL);
      sum += scaled(sse, *scale);
    }
  }
  sum
}

/// The sums over a block that is 8 samples wide.
pub struct Moments {
  pub s: u32,
  pub d: u32,
  pub s2: u32,
  pub d2: u32,
  pub sd: u32,
}

#[target_feature(enable = "avx2")]
#[inline]
pub fn moments<T: Pixel>(
  src: &PlaneRegion<'_, T>, dst: &PlaneRegion<'_, T>, h: usize,
) -> Moments {
  let ones = _mm256_set1_epi16(1);
  // in the low half of every vector the source, in the high one the other block
  let mut sums = _mm256_setzero_si256();
  let mut squares = _mm256_setzero_si256();
  let mut products = _mm_setzero_si128();
  for (s, d) in src.rows_iter().take(h).zip(dst.rows_iter()) {
    let (s, d) = (load::<T, 8>(s, 0), load::<T, 8>(d, 0));
    let both = _mm256_set_m128i(d, s);
    sums = _mm256_add_epi32(sums, _mm256_madd_epi16(both, ones));
    squares = _mm256_add_epi32(squares, _mm256_madd_epi16(both, both));
    products = _mm_add_epi32(products, _mm_madd_epi16(s, d));
  }
  let halves = _mm256_hadd_epi32(_mm256_hadd_epi32(sums, squares), _mm256_setzero_si256());
  let (source, other) = (_mm256_castsi256_si128(halves), _mm256_extracti128_si256::<1>(halves));
  Moments {
    s: _mm_cvtsi128_si32(source) as u32,
    d: _mm_cvtsi128_si32(other) as u32,
    s2: _mm_extract_epi32::<1>(source) as u32,
    d2: _mm_extract_epi32::<1>(other) as u32,
    sd: horizontal_sum(_mm256_castsi128_si256(products)),
  }
}
