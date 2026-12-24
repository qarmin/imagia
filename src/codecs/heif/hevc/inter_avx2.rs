//! AVX2 version of the interpolation filter of `inter`.

use core::arch::x86_64::{
    __m128i, __m256i, _mm_add_epi32, _mm_cvtsi32_si128, _mm_loadl_epi64, _mm_madd_epi16, _mm_packs_epi32,
    _mm_set1_epi32, _mm_sra_epi32, _mm_storel_epi64, _mm_unpacklo_epi16, _mm256_add_epi32, _mm256_castsi256_si128,
    _mm256_loadu_si256, _mm256_madd_epi16, _mm256_packs_epi32, _mm256_set1_epi32, _mm256_sra_epi32,
    _mm256_storeu_si256, _mm256_unpackhi_epi16, _mm256_unpacklo_epi16,
};

use super::inter::{Lines, Sample};

/// Samples of the narrow step; the narrower rest of a line is left to the caller.
const NARROW: usize = 4;
const WIDE: usize = 16;

/// Two neighbouring factors in the layout of the multiply-add instruction.
const fn pair(first: i16, second: i16) -> i32 {
    (first as u16 as i32) | ((second as i32) << 16)
}

/// Filters the first columns of the `width` wide lines in `out` and returns how many (a multiple of 4), see `inter::filter_lines`.
///
/// # Safety
///
/// The CPU must support AVX2.
#[target_feature(enable = "avx2")]
pub(super) unsafe fn filter_columns<T: Sample, const N: usize>(
    out: &mut [i16],
    width: usize,
    filter: &[i16; N],
    lines: Lines<'_, T>,
    shift: u32,
    bias: i32,
) -> usize {
    const { assert!(size_of::<T>() == size_of::<i16>() && N.is_multiple_of(2)) };
    let height = out.len() / width;
    let columns = width / NARROW * NARROW;
    if height == 0 || columns == 0 {
        return 0;
    }
    let last = (height - 1) * lines.stride + (N - 1) * lines.tap_step + columns;
    assert!(last <= lines.samples.len());
    let shift_count = _mm_cvtsi32_si128(shift as i32);
    let start = -(bias << shift);
    for row in 0..height {
        let mut x = 0;
        while x + WIDE <= columns {
            let (mut low, mut high) = (_mm256_set1_epi32(start), _mm256_set1_epi32(start));
            for tap in (0..N).step_by(2) {
                let at = row * lines.stride + tap * lines.tap_step + x;
                // SAFETY: `at + tap_step + WIDE <= last`, which was checked against the length above.
                let (a, b) = unsafe {
                    let from = lines.samples.as_ptr().add(at);
                    (
                        _mm256_loadu_si256(from.cast::<__m256i>()),
                        _mm256_loadu_si256(from.add(lines.tap_step).cast::<__m256i>()),
                    )
                };
                let factors = _mm256_set1_epi32(pair(filter[tap], filter[tap + 1]));
                low = _mm256_add_epi32(low, _mm256_madd_epi16(_mm256_unpacklo_epi16(a, b), factors));
                high = _mm256_add_epi32(high, _mm256_madd_epi16(_mm256_unpackhi_epi16(a, b), factors));
            }
            let packed = _mm256_packs_epi32(_mm256_sra_epi32(low, shift_count), _mm256_sra_epi32(high, shift_count));
            // SAFETY: `x + WIDE <= width` and `row < height`, so the samples lie inside of `out`.
            unsafe {
                _mm256_storeu_si256(out.as_mut_ptr().add(row * width + x).cast::<__m256i>(), packed);
            }
            x += WIDE;
        }
        while x < columns {
            let mut sum = _mm_set1_epi32(start);
            for tap in (0..N).step_by(2) {
                let at = row * lines.stride + tap * lines.tap_step + x;
                // SAFETY: `at + tap_step + NARROW <= last`, which was checked against the length above.
                let (a, b) = unsafe {
                    let from = lines.samples.as_ptr().add(at);
                    (
                        _mm_loadl_epi64(from.cast::<__m128i>()),
                        _mm_loadl_epi64(from.add(lines.tap_step).cast::<__m128i>()),
                    )
                };
                let factors = _mm256_castsi256_si128(_mm256_set1_epi32(pair(filter[tap], filter[tap + 1])));
                sum = _mm_add_epi32(sum, _mm_madd_epi16(_mm_unpacklo_epi16(a, b), factors));
            }
            let sum = _mm_sra_epi32(sum, shift_count);
            // SAFETY: `x + NARROW <= width` and `row < height`, so the samples lie inside of `out`.
            unsafe {
                _mm_storel_epi64(
                    out.as_mut_ptr().add(row * width + x).cast::<__m128i>(),
                    _mm_packs_epi32(sum, sum),
                );
            }
            x += NARROW;
        }
    }
    columns
}
