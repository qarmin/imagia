//! AVX2 version of one row (up to 8 pixels) of the CDEF filter, equivalent to the scalar loops in `rav1d::cdef`.

use core::arch::x86_64::{
    __m128i, __m256i, _mm256_abs_epi32, _mm256_add_epi32, _mm256_cmpgt_epi32, _mm256_cvtepi16_epi32,
    _mm256_loadu_si256, _mm256_max_epi32, _mm256_min_epi32, _mm256_min_epu32, _mm256_mullo_epi32, _mm256_set1_epi32,
    _mm256_setzero_si256, _mm256_sign_epi32, _mm256_srai_epi32, _mm256_srl_epi32, _mm256_storeu_si256,
    _mm256_sub_epi32, _mm_cvtsi32_si128, _mm_loadu_si128,
};

pub(crate) const TMP_LEN: usize = 12 * 12;

/// Primary filter strength, damping shift and the first tap weight.
#[derive(Clone, Copy)]
pub(crate) struct Primary {
    pub strength: i32,
    pub shift: i32,
    pub tap: i32,
}

#[derive(Clone, Copy)]
pub(crate) struct Secondary {
    pub strength: i32,
    pub shift: i32,
}

fn direction(directions: &[[i8; 2]; 12], index: usize, k: usize) -> i8 {
    directions.get(index).and_then(|d| d.get(k)).copied().unwrap_or(0)
}

#[target_feature(enable = "avx2")]
fn load(tmp: &[i16; TMP_LEN], base: usize, off: i8) -> __m256i {
    let mut lanes = [i16::MIN; 8];
    let start = base.wrapping_add_signed(isize::from(off));
    if let Some(src) = tmp.get(start..) {
        for (lane, &v) in lanes.iter_mut().zip(src) {
            *lane = v;
        }
    }
    // SAFETY: `lanes` holds exactly 16 readable bytes.
    unsafe { _mm256_cvtepi16_epi32(_mm_loadu_si128(lanes.as_ptr().cast::<__m128i>())) }
}

#[target_feature(enable = "avx2")]
fn constrain(diff: __m256i, threshold: __m256i, shift: i32) -> __m256i {
    let adiff = _mm256_abs_epi32(diff);
    let reduced = _mm256_sub_epi32(threshold, _mm256_srl_epi32(adiff, _mm_cvtsi32_si128(shift)));
    let limited = _mm256_min_epi32(adiff, _mm256_max_epi32(reduced, _mm256_setzero_si256()));
    _mm256_sign_epi32(limited, diff)
}

/// Filters the pixels `px` of the row whose first sample sits at `tmp[base]`; at most one of the strengths may be absent.
///
/// # Safety
///
/// The CPU must support AVX2.
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn filter_row(
    tmp: &[i16; TMP_LEN],
    base: usize,
    px: [i32; 8],
    directions: &[[i8; 2]; 12],
    dir: usize,
    pri: Option<Primary>,
    sec: Option<Secondary>,
) -> [i32; 8] {
    // SAFETY: `px` holds exactly 32 readable bytes.
    let pxv = unsafe { _mm256_loadu_si256(px.as_ptr().cast::<__m256i>()) };
    let mut sum = _mm256_setzero_si256();
    let (mut min, mut max) = (pxv, pxv);
    let mut pri_tap = pri.map_or(0, |p| p.tap);
    for k in 0..2 {
        if let Some(p) = pri {
            let off = direction(directions, dir + 2, k);
            let threshold = _mm256_set1_epi32(p.strength);
            let tap = _mm256_set1_epi32(pri_tap);
            for sign in [1i8, -1] {
                let v = load(tmp, base, off * sign);
                let c = constrain(_mm256_sub_epi32(v, pxv), threshold, p.shift);
                sum = _mm256_add_epi32(sum, _mm256_mullo_epi32(tap, c));
                min = _mm256_min_epu32(v, min);
                max = _mm256_max_epi32(v, max);
            }
            pri_tap = pri_tap & 3 | 2;
        }
        if let Some(s) = sec {
            let threshold = _mm256_set1_epi32(s.strength);
            let tap = _mm256_set1_epi32(2 - k as i32);
            for dir_offset in [4, 0] {
                let off = direction(directions, dir + dir_offset, k);
                for sign in [1i8, -1] {
                    let v = load(tmp, base, off * sign);
                    let c = constrain(_mm256_sub_epi32(v, pxv), threshold, s.shift);
                    sum = _mm256_add_epi32(sum, _mm256_mullo_epi32(tap, c));
                    min = _mm256_min_epu32(v, min);
                    max = _mm256_max_epi32(v, max);
                }
            }
        }
    }
    let negative = _mm256_cmpgt_epi32(_mm256_setzero_si256(), sum);
    let delta = _mm256_srai_epi32::<4>(_mm256_add_epi32(_mm256_add_epi32(sum, negative), _mm256_set1_epi32(8)));
    let mut out = _mm256_add_epi32(pxv, delta);
    if pri.is_some() && sec.is_some() {
        out = _mm256_max_epi32(_mm256_min_epi32(out, max), min);
    }
    let mut result = [0i32; 8];
    // SAFETY: `result` holds exactly 32 writable bytes.
    unsafe { _mm256_storeu_si256(result.as_mut_ptr().cast::<__m256i>(), out) };
    result
}
