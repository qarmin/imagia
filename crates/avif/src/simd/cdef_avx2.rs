//! AVX2 version of the CDEF filter for 8 pixels at a time (one row of an 8 wide block, or two rows of a 4 wide one), equivalent to the scalar loops in `rav1d::cdef`.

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

fn direction(directions: &[[i8; 2]; 12], index: usize, k: usize) -> i32 {
    i32::from(directions.get(index).and_then(|d| d.get(k)).copied().unwrap_or(0))
}

/// Everything about a block that does not change from row to row.
#[derive(Clone, Copy)]
pub(crate) struct Kernel {
    pri: Option<Primary>,
    sec: Option<Secondary>,
    pri_offsets: [i32; 2],
    sec_offsets: [[i32; 2]; 2],
}

impl Kernel {
    pub(crate) fn new(directions: &[[i8; 2]; 12], dir: usize, pri: Option<Primary>, sec: Option<Secondary>) -> Self {
        let pair = |index: usize| [direction(directions, index, 0), direction(directions, index, 1)];
        Self {
            pri,
            sec,
            pri_offsets: pair(dir + 2),
            sec_offsets: [pair(dir + 4), pair(dir)],
        }
    }
}

/// Where the lanes of a vector come from: 8 consecutive samples of one row, or 4 samples from each of two rows.
#[derive(Clone, Copy)]
pub(crate) enum Lanes {
    Row(usize),
    TwoRows(usize, usize),
}

#[target_feature(enable = "avx2")]
fn load(tmp: &[i16; TMP_LEN], lanes: Lanes, off: i32) -> __m256i {
    let at = |base: usize| base.wrapping_add_signed(off as isize);
    match lanes {
        Lanes::Row(base) => {
            let start = at(base);
            if let Some(src) = start.checked_add(8).and_then(|end| tmp.get(start..end)) {
                // SAFETY: `src` holds exactly 8 samples (16 readable bytes).
                return unsafe { _mm256_cvtepi16_epi32(_mm_loadu_si128(src.as_ptr().cast::<__m128i>())) };
            }
            let mut padded = [i16::MIN; 8];
            if let Some(src) = tmp.get(start..) {
                for (lane, &v) in padded.iter_mut().zip(src) {
                    *lane = v;
                }
            }
            // SAFETY: `padded` holds exactly 16 readable bytes.
            unsafe { _mm256_cvtepi16_epi32(_mm_loadu_si128(padded.as_ptr().cast::<__m128i>())) }
        }
        Lanes::TwoRows(first, second) => {
            let mut padded = [i16::MIN; 8];
            for (half, base) in [first, second].into_iter().enumerate() {
                let start = at(base);
                if let Some(src) = start.checked_add(4).and_then(|end| tmp.get(start..end)) {
                    if let Some(dst) = padded.get_mut(half * 4..half * 4 + 4) {
                        dst.copy_from_slice(src);
                    }
                }
            }
            // SAFETY: `padded` holds exactly 16 readable bytes.
            unsafe { _mm256_cvtepi16_epi32(_mm_loadu_si128(padded.as_ptr().cast::<__m128i>())) }
        }
    }
}

#[target_feature(enable = "avx2")]
fn constrain(diff: __m256i, threshold: __m256i, shift: __m128i) -> __m256i {
    let adiff = _mm256_abs_epi32(diff);
    let reduced = _mm256_sub_epi32(threshold, _mm256_srl_epi32(adiff, shift));
    let limited = _mm256_min_epi32(adiff, _mm256_max_epi32(reduced, _mm256_setzero_si256()));
    _mm256_sign_epi32(limited, diff)
}

/// Filters 8 pixels `px` taken from `lanes`; at most one of the strengths may be absent.
///
/// # Safety
///
/// The CPU must support AVX2.
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn filter(tmp: &[i16; TMP_LEN], lanes: Lanes, px: [i32; 8], kernel: &Kernel) -> [i32; 8] {
    // SAFETY: `px` holds exactly 32 readable bytes.
    let pxv = unsafe { _mm256_loadu_si256(px.as_ptr().cast::<__m256i>()) };
    let mut sum = _mm256_setzero_si256();
    let (mut min, mut max) = (pxv, pxv);
    let mut pri_tap = kernel.pri.map_or(0, |p| p.tap);
    for k in 0..2usize {
        if let Some(p) = kernel.pri {
            let off = kernel.pri_offsets.get(k).copied().unwrap_or(0);
            let threshold = _mm256_set1_epi32(p.strength);
            let shift = _mm_cvtsi32_si128(p.shift);
            let tap = _mm256_set1_epi32(pri_tap);
            for sign in [1, -1] {
                let v = load(tmp, lanes, off * sign);
                let c = constrain(_mm256_sub_epi32(v, pxv), threshold, shift);
                sum = _mm256_add_epi32(sum, _mm256_mullo_epi32(tap, c));
                min = _mm256_min_epu32(v, min);
                max = _mm256_max_epi32(v, max);
            }
            pri_tap = pri_tap & 3 | 2;
        }
        if let Some(s) = kernel.sec {
            let threshold = _mm256_set1_epi32(s.strength);
            let shift = _mm_cvtsi32_si128(s.shift);
            let tap = _mm256_set1_epi32(2 - k as i32);
            for offsets in kernel.sec_offsets {
                let off = offsets.get(k).copied().unwrap_or(0);
                for sign in [1, -1] {
                    let v = load(tmp, lanes, off * sign);
                    let c = constrain(_mm256_sub_epi32(v, pxv), threshold, shift);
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
    if kernel.pri.is_some() && kernel.sec.is_some() {
        out = _mm256_max_epi32(_mm256_min_epi32(out, max), min);
    }
    let mut result = [0i32; 8];
    // SAFETY: `result` holds exactly 32 writable bytes.
    unsafe { _mm256_storeu_si256(result.as_mut_ptr().cast::<__m256i>(), out) };
    result
}

#[cfg(any(test, feature = "fuzzing"))]
pub(crate) mod reference {
    #![expect(
        clippy::indexing_slicing,
        clippy::precedence,
        reason = "test reference mirrors the C-style scalar code"
    )]

    use super::{Primary, Secondary, TMP_LEN};

    pub(crate) const DIRECTIONS: [[i8; 2]; 12] = [
        [12, 24],
        [12, 23],
        [-11, -22],
        [1, 2],
        [1, -10],
        [1, 2],
        [12, 24],
        [12, 23],
        [12, 24],
        [12, 23],
        [-11, -22],
        [1, 2],
    ];

    fn constrain(diff: i32, threshold: i32, shift: i32) -> i32 {
        let adiff = diff.abs();
        let v = adiff.min((threshold - (adiff >> shift)).max(0));
        if diff < 0 {
            -v
        } else {
            v
        }
    }

    /// The scalar loops of `rav1d::cdef::cdef_filter_block_rust`, for one pixel.
    pub(crate) fn reference(
        tmp: &[i16; TMP_LEN],
        base: usize,
        x: usize,
        px: i32,
        dir: usize,
        pri: Option<Primary>,
        sec: Option<Secondary>,
    ) -> i32 {
        let at = |off: i8| i32::from(tmp[(base + x).wrapping_add_signed(isize::from(off))]);
        let (mut sum, mut min, mut max) = (0, px, px);
        let mut track = |v: i32| {
            min = (v as u32).min(min as u32) as i32;
            max = max.max(v);
        };
        let mut pri_tap = pri.map_or(0, |p| p.tap);
        for k in 0..2 {
            if let Some(p) = pri {
                let off = DIRECTIONS[dir + 2][k];
                for o in [off, -off] {
                    let v = at(o);
                    sum += pri_tap * constrain(v - px, p.strength, p.shift);
                    track(v);
                }
                pri_tap = pri_tap & 3 | 2;
            }
            if let Some(s) = sec {
                for d in [4, 0] {
                    let off = DIRECTIONS[dir + d][k];
                    for o in [off, -off] {
                        let v = at(o);
                        sum += (2 - k as i32) * constrain(v - px, s.strength, s.shift);
                        track(v);
                    }
                }
            }
        }
        let out = px + (sum - i32::from(sum < 0) + 8 >> 4);
        if pri.is_some() && sec.is_some() {
            out.clamp(min, max)
        } else {
            out
        }
    }
}

/// Differential check of [`filter_row`] against the scalar reference, driven by arbitrary bytes; panics on a mismatch.
#[cfg(any(test, feature = "fuzzing"))]
#[expect(clippy::indexing_slicing, reason = "fixed-size arrays and in-range offsets")]
pub(crate) fn check_against_reference(data: &[u8]) {
    use reference::{reference, DIRECTIONS};

    if !std::is_x86_feature_detected!("avx2") {
        return;
    }
    let mut bytes = data.iter().copied().cycle();
    let mut next = move || bytes.next().unwrap_or(0);
    let depth = [8, 10, 12][usize::from(next() % 3)];
    let mut tmp = [0i16; TMP_LEN];
    for v in &mut tmp {
        let (hi, lo) = (next(), next());
        *v = if hi == 0xff {
            i16::MIN
        } else {
            (i16::from(hi) << 8 | i16::from(lo)) & ((1 << depth) - 1)
        };
    }
    let base = (usize::from(next() % 7) + 2) * 12 + 2;
    let two_rows = next() & 1 == 0;
    let lane_base = |x: usize| {
        if two_rows && x >= 4 {
            base + 12 + x - 4
        } else {
            base + x
        }
    };
    let lanes = if two_rows {
        Lanes::TwoRows(base, base + 12)
    } else {
        Lanes::Row(base)
    };
    let mut px = [0i32; 8];
    for (x, p) in px.iter_mut().enumerate() {
        *p = i32::from(tmp[lane_base(x)]).max(0);
    }
    let scaled = |v: u8| (1 + i32::from(v % 15)) << (depth - 8);
    let shift_of = |strength: i32, extra: u8| (3 + i32::from(extra % 4) - strength.ilog2() as i32).max(0);
    let flags = next();
    let pri = (flags & 3 != 0).then(|| {
        let strength = scaled(next());
        Primary {
            strength,
            shift: shift_of(strength, next()),
            tap: 4 - (strength >> (depth - 8) & 1),
        }
    });
    let sec = (pri.is_none() || flags & 4 != 0).then(|| {
        let strength = [1, 2, 4][usize::from(next() % 3)] << (depth - 8);
        Secondary {
            strength,
            shift: shift_of(strength, next()),
        }
    });
    let dir = usize::from(next() % 8);
    // SAFETY: AVX2 support was checked above.
    let got = unsafe { filter(&tmp, lanes, px, &Kernel::new(&DIRECTIONS, dir, pri, sec)) };
    for x in 0..8 {
        let want = reference(&tmp, lane_base(x), 0, px[x], dir, pri, sec);
        assert_eq!(got[x], want, "x {x} dir {dir} depth {depth}");
    }
}

#[cfg(test)]
mod tests {
    use super::reference::DIRECTIONS;
    use super::*;

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 16) as u32
        }
    }

    #[test]
    fn avx2_row_matches_the_scalar_reference() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for _ in 0..20_000 {
            let bytes: Vec<u8> = (0..300).map(|_| rng.next() as u8).collect();
            check_against_reference(&bytes);
        }
    }

    #[test]
    fn extreme_inputs_match_the_scalar_reference() {
        for fill in [0x00u8, 0xff, 0x7f, 0x80] {
            for depth_selector in 0..3u8 {
                let mut bytes = vec![fill; 300];
                bytes[0] = depth_selector;
                check_against_reference(&bytes);
            }
        }
    }

    #[test]
    fn reads_past_the_end_of_the_buffer_are_padding() {
        if !std::is_x86_feature_detected!("avx2") {
            return;
        }
        let tmp = [100i16; TMP_LEN];
        let base = TMP_LEN - 3;
        let pri = Some(Primary {
            strength: 8,
            shift: 2,
            tap: 4,
        });
        let kernel = Kernel::new(&DIRECTIONS, 0, pri, None);
        // SAFETY: AVX2 support was checked above.
        let out = unsafe { filter(&tmp, Lanes::Row(base), [100; 8], &kernel) };
        assert_eq!(out, [100; 8]);
    }
}
