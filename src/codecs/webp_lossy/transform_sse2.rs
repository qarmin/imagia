//! The VP8 inverse DCT in 16-bit SSE2 lanes, like libwebp's `TransformOne`, for blocks whose coefficients are small
//! enough that no intermediate leaves `i16`: then it equals the 64-bit scalar transform exactly. SSE2 is part of the
//! `x86_64` baseline, so no detection.

use core::arch::x86_64::{
    __m128i, _mm_add_epi16, _mm_cmpeq_epi32, _mm_cmpgt_epi16, _mm_cvtsi32_si128, _mm_cvtsi128_si32, _mm_loadu_si128,
    _mm_max_epi16, _mm_min_epi16, _mm_movemask_epi8, _mm_mulhi_epi16, _mm_or_si128, _mm_packs_epi32, _mm_packus_epi16,
    _mm_set1_epi16, _mm_setzero_si128, _mm_srai_epi16, _mm_srai_epi32, _mm_srli_si128, _mm_storeu_si128, _mm_sub_epi16,
    _mm_unpackhi_epi64, _mm_unpacklo_epi8, _mm_unpacklo_epi16, _mm_unpacklo_epi32,
};

/// The largest magnitude of a coefficient for which every intermediate fits `i16`: the first pass grows a value at
/// most 3.85 times, the second again, 2047 * 3.85 * 3.85 + 4 < 32768.
const MAX_COEFFICIENT: i16 = 2047;
/// `_mm_movemask_epi8` of a vector whose 16 bytes are all set.
const ALL_LANES: i32 = 0xFFFF;
/// A flat residual of this size or more sets every pixel to 0 or 255.
const FLAT_LIMIT: i64 = 256;
/// 20091 / 65536 = cos(pi/8) * sqrt(2) - 1.
const K1: i16 = 20091;
/// 35468 - 65536: sin(pi/8) * sqrt(2) = 35468 / 65536 does not fit `i16`, so `x * 35468 >> 16 = (x * K2 >> 16) + x`.
const K2: i16 = 35468_i32.wrapping_sub(65536) as i16;

/// Transforms `block` in place and returns true, or leaves it alone and returns false when a coefficient is too big.
pub(crate) fn idct4x4(block: &mut [i32; 16]) -> bool {
    // SAFETY: SSE2 is part of the x86_64 baseline.
    unsafe { idct4x4_sse2(block) }
}

#[target_feature(enable = "sse2")]
fn idct4x4_sse2(block: &mut [i32; 16]) -> bool {
    let Some(rows) = transformed(load(block)) else {
        return false;
    };
    for (row, out) in rows.into_iter().zip(block.chunks_exact_mut(4)) {
        let wide = _mm_srai_epi32(_mm_unpacklo_epi16(row, row), 16);
        // SAFETY: an unaligned store into the 4 values of `out`.
        unsafe { _mm_storeu_si128(out.as_mut_ptr().cast(), wide) }
    }
    true
}

/// Adds the transform of `block` to the 4x4 pixels at `y0, x0` (clamped to 0..=255, like libwebp's `TransformAdd`)
/// and returns true, or leaves them alone and returns false when a coefficient is too big.
pub(crate) fn add_transformed(pixels: &mut [u8], block: &[i32; 16], y0: usize, x0: usize, stride: usize) -> bool {
    // SAFETY: SSE2 is part of the x86_64 baseline.
    unsafe { add_transformed_sse2(pixels, block, y0, x0, stride) }
}

#[target_feature(enable = "sse2")]
fn add_transformed_sse2(pixels: &mut [u8], block: &[i32; 16], y0: usize, x0: usize, stride: usize) -> bool {
    let start = y0 * stride + x0;
    let area = &mut pixels[start..start + 3 * stride + 4];
    let loaded = load(block);
    let ac = _mm_or_si128(
        _mm_or_si128(_mm_srli_si128::<4>(loaded[0]), loaded[1]),
        _mm_or_si128(loaded[2], loaded[3]),
    );
    let rows = if _mm_movemask_epi8(_mm_cmpeq_epi32(ac, _mm_setzero_si128())) == ALL_LANES {
        if block[0] == 0 {
            return true;
        }
        // Beyond +-255 every pixel clamps the same way, so the flat value may saturate.
        let flat = ((i64::from(block[0]) + 4) >> 3).clamp(-FLAT_LIMIT, FLAT_LIMIT) as i16;
        [_mm_set1_epi16(flat); 4]
    } else if let Some(rows) = transformed(loaded) {
        rows
    } else {
        return false;
    };
    for (r, row) in rows.into_iter().enumerate() {
        let at = &mut area[r * stride..r * stride + 4];
        let old = _mm_cvtsi32_si128(i32::from_le_bytes([at[0], at[1], at[2], at[3]]));
        // A residual is within +-4096 here, so adding a pixel cannot leave i16 before the clamping pack.
        let sum = _mm_add_epi16(_mm_unpacklo_epi8(old, _mm_setzero_si128()), row);
        at.copy_from_slice(&_mm_cvtsi128_si32(_mm_packus_epi16(sum, sum)).to_le_bytes());
    }
    true
}

/// The four rows of `block`.
#[inline]
#[target_feature(enable = "sse2")]
fn load(block: &[i32; 16]) -> [__m128i; 4] {
    core::array::from_fn(|r| {
        let row = &block[4 * r..4 * r + 4];
        // SAFETY: an unaligned load of the 4 values of `row`.
        unsafe { _mm_loadu_si128(row.as_ptr().cast()) }
    })
}

/// The four transformed rows of `block` in the low four `i16` lanes of each vector, or `None` when a coefficient is
/// too big for 16-bit lanes.
#[target_feature(enable = "sse2")]
fn transformed(rows: [__m128i; 4]) -> Option<[__m128i; 4]> {
    // saturating packs keep an out of range value out of range
    let (top, bottom) = (_mm_packs_epi32(rows[0], rows[1]), _mm_packs_epi32(rows[2], rows[3]));
    let (high, low) = (_mm_max_epi16(top, bottom), _mm_min_epi16(top, bottom));
    let out_of_range = _mm_or_si128(
        _mm_cmpgt_epi16(high, _mm_set1_epi16(MAX_COEFFICIENT)),
        _mm_cmpgt_epi16(_mm_set1_epi16(-MAX_COEFFICIENT), low),
    );
    if _mm_movemask_epi8(out_of_range) != 0 {
        return None;
    }
    let r = [
        top,
        _mm_unpackhi_epi64(top, top),
        bottom,
        _mm_unpackhi_epi64(bottom, bottom),
    ];
    let columns = transpose(butterfly(r));
    let four = _mm_set1_epi16(4);
    let done = butterfly(columns).map(|c| _mm_srai_epi16(_mm_add_epi16(c, four), 3));
    Some(transpose(done))
}

/// One pass of the transform over four vectors (rows in the first pass, columns in the second) of 4 lanes.
#[inline]
#[target_feature(enable = "sse2")]
fn butterfly([x0, x1, x2, x3]: [__m128i; 4]) -> [__m128i; 4] {
    let times_k1 = |x| _mm_mulhi_epi16(x, _mm_set1_epi16(K1));
    let times_k2 = |x| _mm_add_epi16(_mm_mulhi_epi16(x, _mm_set1_epi16(K2)), x);
    let a = _mm_add_epi16(x0, x2);
    let b = _mm_sub_epi16(x0, x2);
    let c = _mm_sub_epi16(times_k2(x1), _mm_add_epi16(x3, times_k1(x3)));
    let d = _mm_add_epi16(_mm_add_epi16(x1, times_k1(x1)), times_k2(x3));
    [
        _mm_add_epi16(a, d),
        _mm_add_epi16(b, c),
        _mm_sub_epi16(b, c),
        _mm_sub_epi16(a, d),
    ]
}

/// A 4x4 block of `i16` in the low lanes of four vectors, rows to columns.
#[inline]
#[target_feature(enable = "sse2")]
fn transpose([r0, r1, r2, r3]: [__m128i; 4]) -> [__m128i; 4] {
    let (u0, u1) = (_mm_unpacklo_epi16(r0, r1), _mm_unpacklo_epi16(r2, r3));
    let (v0, v1) = (
        _mm_unpacklo_epi32(u0, u1),
        core::arch::x86_64::_mm_unpackhi_epi32(u0, u1),
    );
    [v0, _mm_unpackhi_epi64(v0, v0), v1, _mm_unpackhi_epi64(v1, v1)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scalar(mut block: [i32; 16]) -> [i32; 16] {
        super::super::transform::idct4x4_scalar(&mut block);
        block
    }

    #[test]
    fn the_sse2_transform_equals_the_scalar_one_within_its_range() {
        let mut state = 0x9E37_79B9_u32;
        let mut next = |limit: i32| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state % (2 * limit as u32 + 1)) as i32 - limit
        };
        for round in 0..20_000 {
            let limit = [2047, 300, 40][round % 3];
            let block: [i32; 16] = core::array::from_fn(|_| next(limit));
            let mut fast = block;
            assert!(idct4x4(&mut fast));
            assert_eq!(fast, scalar(block), "{block:?}");
        }
        let extreme: [i32; 16] = core::array::from_fn(|i| if i % 3 == 0 { -2047 } else { 2047 });
        let mut fast = extreme;
        assert!(idct4x4(&mut fast));
        assert_eq!(fast, scalar(extreme));
        let mut big = [0; 16];
        big[5] = 2048;
        assert!(!idct4x4(&mut big), "out of range is left to the scalar transform");
        assert_eq!(big[5], 2048);
        big[5] = 70_000;
        assert!(!idct4x4(&mut big), "beyond i16 too");
    }

    #[test]
    fn adding_the_sse2_transform_equals_the_scalar_transform_and_add() {
        let mut state = 0x2545_F491_u32;
        let mut next = |limit: u32| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state % limit
        };
        let stride = 9;
        for round in 0..20_000 {
            let limit = [2047, 300, 40][round % 3];
            let block: [i32; 16] = core::array::from_fn(|_| next(2 * limit + 1) as i32 - limit as i32);
            let pixels: Vec<u8> = (0..stride * 6).map(|_| next(256) as u8).collect();
            let mut fast = pixels.clone();
            assert!(add_transformed(&mut fast, &block, 1, 2, stride));
            let mut slow = pixels;
            super::super::prediction::add_residue(&mut slow, &scalar(block), 1, 2, stride);
            assert_eq!(fast, slow, "{block:?}");
        }
        for dc in [0, 1, -3, 9, 2000, -2000, 300_000, -300_000] {
            let mut block = [0; 16];
            block[0] = dc;
            let pixels: Vec<u8> = (0..stride * 6).map(|i| (i * 37 % 256) as u8).collect();
            let mut fast = pixels.clone();
            assert!(add_transformed(&mut fast, &block, 1, 2, stride));
            let mut slow = pixels;
            super::super::prediction::add_residue(&mut slow, &scalar(block), 1, 2, stride);
            assert_eq!(fast, slow, "only a DC of {dc}");
        }
        let mut big = [0; 16];
        big[3] = 4000;
        let mut pixels = [7; 40];
        assert!(!add_transformed(&mut pixels, &big, 0, 0, 9));
        assert_eq!(pixels, [7; 40], "left alone");
    }
}
