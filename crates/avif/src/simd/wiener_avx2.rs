//! AVX2 versions of the two passes of the Wiener loop restoration filter, equivalent to `rav1d::looprestoration::wiener_rust`.

use core::arch::x86_64::{
    __m128i, __m256i, _mm256_add_epi32, _mm256_cvtepu16_epi32, _mm256_max_epi32, _mm256_min_epi32, _mm256_mullo_epi32,
    _mm256_set1_epi32, _mm256_setzero_si256, _mm256_srai_epi32, _mm256_storeu_si256, _mm_cvtsi32_si128,
    _mm_loadu_si128,
};

/// The 7 filter taps of one pass; for the horizontal pass of 8-bit pictures the caller adds 128 to the centre tap.
#[derive(Clone, Copy)]
pub(crate) struct Taps {
    pub taps: [i32; 7],
}

/// Loads 8 consecutive `u16` samples starting at `start`, missing ones read as zero.
#[target_feature(enable = "avx2")]
fn load(row: &[u16], start: usize) -> __m256i {
    if let Some(src) = start.checked_add(8).and_then(|end| row.get(start..end)) {
        // SAFETY: `src` holds exactly 8 samples (16 readable bytes).
        return unsafe { _mm256_cvtepu16_epi32(_mm_loadu_si128(src.as_ptr().cast::<__m128i>())) };
    }
    let mut padded = [0u16; 8];
    if let Some(src) = row.get(start..) {
        for (lane, &v) in padded.iter_mut().zip(src) {
            *lane = v;
        }
    }
    // SAFETY: `padded` holds exactly 16 readable bytes.
    unsafe { _mm256_cvtepu16_epi32(_mm_loadu_si128(padded.as_ptr().cast::<__m128i>())) }
}

#[target_feature(enable = "avx2")]
fn store(out: &mut [u16], start: usize, v: __m256i) {
    let mut lanes = [0i32; 8];
    // SAFETY: `lanes` holds exactly 32 writable bytes.
    unsafe { _mm256_storeu_si256(lanes.as_mut_ptr().cast::<__m256i>(), v) };
    for (dst, lane) in out.iter_mut().skip(start).zip(lanes) {
        *dst = lane as u16;
    }
}

#[target_feature(enable = "avx2")]
fn round_clip(sum: __m256i, rounding: i32, bits: i32, max: i32) -> __m256i {
    let shifted = {
        let v = _mm256_add_epi32(sum, _mm256_set1_epi32(rounding));
        // The shift count must be a runtime value here; `_mm256_srai_epi32` needs a constant.
        core::arch::x86_64::_mm256_sra_epi32(v, _mm_cvtsi32_si128(bits))
    };
    _mm256_min_epi32(
        _mm256_max_epi32(shifted, _mm256_setzero_si256()),
        _mm256_set1_epi32(max),
    )
}

/// Horizontal pass: `out[i]` for `i < w` from `src[i..i + 7]`.
///
/// # Safety
///
/// The CPU must support AVX2.
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn horizontal(src: &[u16], out: &mut [u16], w: usize, taps: &Taps, bitdepth: i32) {
    let round_bits = 3 + i32::from(bitdepth == 12) * 2;
    let rounding = 1 << (round_bits - 1);
    let clip_max = (1 << (bitdepth + 1 + 7 - round_bits)) - 1;
    let base = 1 << (bitdepth + 6);
    for start in (0..w).step_by(8) {
        let mut sum = _mm256_set1_epi32(base);
        for (k, &tap) in taps.taps.iter().enumerate() {
            sum = _mm256_add_epi32(sum, _mm256_mullo_epi32(load(src, start + k), _mm256_set1_epi32(tap)));
        }
        store(out, start, round_clip(sum, rounding, round_bits, clip_max));
    }
}

/// Vertical pass: `out[i]` for `i < w` from the 7 rows of the horizontal output.
///
/// # Safety
///
/// The CPU must support AVX2.
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn vertical(rows: [&[u16]; 7], out: &mut [u16], w: usize, taps: &Taps, bitdepth: i32, max: i32) {
    let round_bits = 11 - i32::from(bitdepth == 12) * 2;
    let rounding = 1 << (round_bits - 1);
    let offset = 1 << (bitdepth + round_bits - 1);
    for start in (0..w).step_by(8) {
        let mut sum = _mm256_set1_epi32(-offset);
        for (row, &tap) in rows.iter().zip(&taps.taps) {
            sum = _mm256_add_epi32(sum, _mm256_mullo_epi32(load(row, start), _mm256_set1_epi32(tap)));
        }
        store(out, start, round_clip(sum, rounding, round_bits, max));
    }
}

#[cfg(any(test, feature = "fuzzing"))]
pub(crate) mod reference {
    #![expect(clippy::indexing_slicing, reason = "test reference mirrors the C-style scalar code")]

    pub(crate) fn horizontal(src: &[u16], out: &mut [u16], w: usize, taps: &[i32; 7], bitdepth: i32) {
        let round_bits = 3 + i32::from(bitdepth == 12) * 2;
        let clip_limit = 1 << (bitdepth + 1 + 7 - round_bits);
        for i in 0..w {
            let mut sum = 1 << (bitdepth + 6);
            for k in 0..7 {
                sum += i32::from(src.get(i + k).copied().unwrap_or(0)) * taps[k];
            }
            out[i] = ((sum + (1 << (round_bits - 1))) >> round_bits).clamp(0, clip_limit - 1) as u16;
        }
    }

    pub(crate) fn vertical(rows: [&[u16]; 7], out: &mut [u16], w: usize, taps: &[i32; 7], bitdepth: i32, max: i32) {
        let round_bits = 11 - i32::from(bitdepth == 12) * 2;
        let offset = 1 << (bitdepth + round_bits - 1);
        for i in 0..w {
            let mut sum = -offset;
            for k in 0..7 {
                sum += i32::from(rows[k].get(i).copied().unwrap_or(0)) * taps[k];
            }
            out[i] = ((sum + (1 << (round_bits - 1))) >> round_bits).clamp(0, max) as u16;
        }
    }
}

/// Differential check of both passes against the scalar reference, driven by arbitrary bytes; panics on a mismatch.
#[cfg(any(test, feature = "fuzzing"))]
#[expect(clippy::indexing_slicing, reason = "fixed-size arrays and reduced indices")]
pub(crate) fn check_against_reference(data: &[u8]) {
    if !std::is_x86_feature_detected!("avx2") {
        return;
    }
    let mut bytes = data.iter().copied().cycle();
    let mut next = move || bytes.next().unwrap_or(0);
    let bitdepth = [8, 10, 12][usize::from(next() % 3)];
    let w = usize::from(next()) % 100 + 1;
    let mut taps = [0i32; 7];
    for t in &mut taps {
        *t = i32::from(next() as i8);
    }
    let taps_wrapper = Taps { taps };
    let max = (1i32 << bitdepth) - 1;

    let src_len = w + 6 + usize::from(next() % 9);
    let src: Vec<u16> = (0..src_len)
        .map(|_| ((u32::from(next()) << 8 | u32::from(next())) & ((1 << bitdepth) - 1)) as u16)
        .collect();
    let (mut got, mut want) = (vec![0u16; w], vec![0u16; w]);
    // SAFETY: AVX2 support was checked above.
    unsafe { horizontal(&src, &mut got, w, &taps_wrapper, bitdepth) };
    reference::horizontal(&src, &mut want, w, &taps, bitdepth);
    assert_eq!(got, want, "horizontal w {w} depth {bitdepth}");

    let rows_data: Vec<Vec<u16>> = (0..7)
        .map(|_| {
            (0..w + usize::from(next() % 9))
                .map(|_| ((u32::from(next()) << 8 | u32::from(next())) & 0x3fff) as u16)
                .collect()
        })
        .collect();
    let rows = [0, 1, 2, 3, 4, 5, 6].map(|i| rows_data[i].as_slice());
    // SAFETY: AVX2 support was checked above.
    unsafe { vertical(rows, &mut got, w, &taps_wrapper, bitdepth, max) };
    reference::vertical(rows, &mut want, w, &taps, bitdepth, max);
    assert_eq!(got, want, "vertical w {w} depth {bitdepth}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avx2_passes_match_the_scalar_reference() {
        let mut state = 0x1234_5678_9abc_def1u64;
        for _ in 0..20_000 {
            let bytes: Vec<u8> = (0..1500)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    (state >> 24) as u8
                })
                .collect();
            check_against_reference(&bytes);
        }
    }

    #[test]
    fn extreme_values_match_the_scalar_reference() {
        for fill in [0x00u8, 0xff, 0x7f, 0x80] {
            for depth_selector in 0..3u8 {
                let mut bytes = vec![fill; 1500];
                bytes[0] = depth_selector;
                check_against_reference(&bytes);
            }
        }
    }
}
