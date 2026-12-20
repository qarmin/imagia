//! SSE2 versions of the normal loop filter in the shape of libwebp's `dec_sse2.c`: the 16 pixels of an edge (or 8 of
//! U next to 8 of V) as bytes of one register, sign-flipped so saturating byte arithmetic does the clamping of the
//! specification. SSE2 is part of the `x86_64` baseline, so no detection.

use core::arch::x86_64::{
    __m128i, _mm_add_epi8, _mm_add_epi16, _mm_adds_epi8, _mm_adds_epu8, _mm_and_si128, _mm_andnot_si128, _mm_avg_epu8, _mm_cmpeq_epi8,
    _mm_loadl_epi64, _mm_loadu_si128, _mm_max_epu8, _mm_mulhi_epi16, _mm_or_si128, _mm_packs_epi16, _mm_set1_epi8,
    _mm_set1_epi16, _mm_setzero_si128, _mm_srai_epi16, _mm_srli_epi16, _mm_storel_epi64, _mm_storeu_si128,
    _mm_sub_epi8, _mm_subs_epi8, _mm_subs_epu8, _mm_unpackhi_epi8, _mm_unpackhi_epi16, _mm_unpackhi_epi32,
    _mm_unpackhi_epi64, _mm_unpacklo_epi8, _mm_unpacklo_epi16, _mm_unpacklo_epi32, _mm_unpacklo_epi64, _mm_xor_si128,
};

use super::loop_filter::{EdgeKind, Limits};

/// p3 p2 p1 p0 q0 q1 q2 q3, one register each.
type Taps = [__m128i; 8];

#[inline]
#[target_feature(enable = "sse2")]
fn load16(px: &[u8], at: usize) -> __m128i {
    let bytes = &px[at..at + 16];
    // SAFETY: an unaligned load of the 16 bytes of `bytes`.
    unsafe { _mm_loadu_si128(bytes.as_ptr().cast()) }
}

#[inline]
#[target_feature(enable = "sse2")]
fn store16(px: &mut [u8], at: usize, value: __m128i) {
    let bytes = &mut px[at..at + 16];
    // SAFETY: an unaligned store into the 16 bytes of `bytes`.
    unsafe { _mm_storeu_si128(bytes.as_mut_ptr().cast(), value) }
}

#[inline]
#[target_feature(enable = "sse2")]
fn load8(px: &[u8], at: usize) -> __m128i {
    let bytes = &px[at..at + 8];
    // SAFETY: an unaligned load of the 8 bytes of `bytes`.
    unsafe { _mm_loadl_epi64(bytes.as_ptr().cast()) }
}

#[inline]
#[target_feature(enable = "sse2")]
fn store8(px: &mut [u8], at: usize, value: __m128i) {
    let bytes = &mut px[at..at + 8];
    // SAFETY: an unaligned store into the 8 bytes of `bytes`.
    unsafe { _mm_storel_epi64(bytes.as_mut_ptr().cast(), value) }
}

#[inline]
#[target_feature(enable = "sse2")]
fn splat(value: u8) -> __m128i {
    _mm_set1_epi8(value.cast_signed())
}

#[inline]
#[target_feature(enable = "sse2")]
fn abs_diff(a: __m128i, b: __m128i) -> __m128i {
    _mm_or_si128(_mm_subs_epu8(a, b), _mm_subs_epu8(b, a))
}

/// All ones in the lanes whose value is at most `limit`.
#[inline]
#[target_feature(enable = "sse2")]
fn at_most(value: __m128i, limit: u8) -> __m128i {
    _mm_cmpeq_epi8(_mm_subs_epu8(value, splat(limit)), _mm_setzero_si128())
}

#[inline]
#[target_feature(enable = "sse2")]
fn flip(value: __m128i) -> __m128i {
    _mm_xor_si128(value, splat(0x80))
}

/// Arithmetic shift right by 3 of signed bytes.
#[inline]
#[target_feature(enable = "sse2")]
fn shift3(value: __m128i) -> __m128i {
    let zero = _mm_setzero_si128();
    let lo = _mm_srai_epi16(_mm_unpacklo_epi8(zero, value), 3 + 8);
    let hi = _mm_srai_epi16(_mm_unpackhi_epi8(zero, value), 3 + 8);
    _mm_packs_epi16(lo, hi)
}

/// The lanes the specification filters: the edge difference within `edge_limit`, every step within `interior_limit`.
#[inline]
#[target_feature(enable = "sse2")]
fn filter_mask(t: &Taps, limits: Limits) -> __m128i {
    let [p3, p2, p1, p0, q0, q1, q2, q3] = *t;
    let steps = _mm_max_epu8(
        _mm_max_epu8(_mm_max_epu8(abs_diff(p3, p2), abs_diff(p2, p1)), abs_diff(p1, p0)),
        _mm_max_epu8(_mm_max_epu8(abs_diff(q3, q2), abs_diff(q2, q1)), abs_diff(q1, q0)),
    );
    let half_outer = _mm_srli_epi16(_mm_and_si128(abs_diff(p1, q1), splat(0xFE)), 1);
    let inner = abs_diff(p0, q0);
    let edge = _mm_adds_epu8(_mm_adds_epu8(inner, inner), half_outer);
    _mm_and_si128(at_most(steps, limits.interior_limit), at_most(edge, limits.edge_limit))
}

#[inline]
#[target_feature(enable = "sse2")]
fn not_high_variance(t: &Taps, threshold: u8) -> __m128i {
    at_most(_mm_max_epu8(abs_diff(t[2], t[3]), abs_diff(t[5], t[4])), threshold)
}

/// `p += delta >> 7`, `q -= delta >> 7` for 16-bit halves of signed pixels, which end unsigned.
#[inline]
#[target_feature(enable = "sse2")]
fn update_pair(p: &mut __m128i, q: &mut __m128i, lo: __m128i, hi: __m128i) {
    let delta = _mm_packs_epi16(_mm_srai_epi16(lo, 7), _mm_srai_epi16(hi, 7));
    *p = flip(_mm_adds_epi8(*p, delta));
    *q = flip(_mm_subs_epi8(*q, delta));
}

#[target_feature(enable = "sse2")]
fn macroblock_edge(t: &mut Taps, mask: __m128i, hev_threshold: u8) {
    let zero = _mm_setzero_si128();
    let not_hev = not_high_variance(t, hev_threshold);
    let [_, mut p2, mut p1, mut p0, mut q0, mut q1, mut q2, _] = t.map(|x| flip(x));
    // beware of the order of the additions, for the saturation
    let q0_p0 = _mm_subs_epi8(q0, p0);
    let base = _mm_adds_epi8(
        q0_p0,
        _mm_adds_epi8(q0_p0, _mm_adds_epi8(_mm_subs_epi8(p1, q1), q0_p0)),
    );
    let simple = _mm_and_si128(base, _mm_andnot_si128(not_hev, mask));
    p0 = _mm_adds_epi8(p0, shift3(_mm_adds_epi8(simple, splat(3))));
    q0 = _mm_subs_epi8(q0, shift3(_mm_adds_epi8(simple, splat(4))));
    let strong = _mm_and_si128(base, _mm_and_si128(not_hev, mask));
    let k9 = _mm_set1_epi16(0x0900);
    let k63 = _mm_set1_epi16(63);
    let f9_lo = _mm_mulhi_epi16(_mm_unpacklo_epi8(zero, strong), k9);
    let f9_hi = _mm_mulhi_epi16(_mm_unpackhi_epi8(zero, strong), k9);
    let (a9_lo, a9_hi) = (_mm_add_epi16(f9_lo, k63), _mm_add_epi16(f9_hi, k63));
    let (a18_lo, a18_hi) = (_mm_add_epi16(a9_lo, f9_lo), _mm_add_epi16(a9_hi, f9_hi));
    let (a27_lo, a27_hi) = (_mm_add_epi16(a18_lo, f9_lo), _mm_add_epi16(a18_hi, f9_hi));
    update_pair(&mut p2, &mut q2, a9_lo, a9_hi);
    update_pair(&mut p1, &mut q1, a18_lo, a18_hi);
    update_pair(&mut p0, &mut q0, a27_lo, a27_hi);
    t[1..7].copy_from_slice(&[p2, p1, p0, q0, q1, q2]);
}


#[target_feature(enable = "sse2")]
fn subblock_edge(t: &mut Taps, mask: __m128i, hev_threshold: u8) {
    let not_hev = not_high_variance(t, hev_threshold);
    let [_, _, mut p1, mut p0, mut q0, mut q1, _, _] = t.map(|x| flip(x));
    let q0_p0 = _mm_subs_epi8(q0, p0);
    let outer = _mm_andnot_si128(not_hev, _mm_subs_epi8(p1, q1));
    let base = _mm_and_si128(
        _mm_adds_epi8(_mm_adds_epi8(_mm_adds_epi8(outer, q0_p0), q0_p0), q0_p0),
        mask,
    );
    let b = shift3(_mm_adds_epi8(base, splat(3)));
    let a = shift3(_mm_adds_epi8(base, splat(4)));
    p0 = flip(_mm_adds_epi8(p0, b));
    q0 = flip(_mm_subs_epi8(q0, a));
    // the signed (a + 1) >> 1
    let half = _mm_and_si128(
        not_hev,
        _mm_sub_epi8(_mm_avg_epu8(_mm_add_epi8(a, splat(0x80)), _mm_setzero_si128()), splat(64)),
    );
    q1 = flip(_mm_subs_epi8(q1, half));
    p1 = flip(_mm_adds_epi8(p1, half));
    t[2..6].copy_from_slice(&[p1, p0, q0, q1]);
}


#[target_feature(enable = "sse2")]
fn filter(t: &mut Taps, limits: Limits) {
    let mask = filter_mask(t, limits);
    match limits.kind {
        EdgeKind::Macroblock => macroblock_edge(t, mask, limits.hev_threshold),
        EdgeKind::Subblock => subblock_edge(t, mask, limits.hev_threshold),
    }
}

/// Byte `k` of row `i` (the low 8 bytes of `rows[i]`) to lane `i` of tap `k`.
#[inline]
#[target_feature(enable = "sse2")]
fn rows_to_taps(r: &[__m128i; 16]) -> Taps {
    let a: [__m128i; 8] = core::array::from_fn(|i| _mm_unpacklo_epi8(r[2 * i], r[2 * i + 1]));
    let lo: [__m128i; 4] = core::array::from_fn(|j| _mm_unpacklo_epi16(a[2 * j], a[2 * j + 1]));
    let hi: [__m128i; 4] = core::array::from_fn(|j| _mm_unpackhi_epi16(a[2 * j], a[2 * j + 1]));
    let c01: [__m128i; 2] = core::array::from_fn(|j| _mm_unpacklo_epi32(lo[2 * j], lo[2 * j + 1]));
    let c23: [__m128i; 2] = core::array::from_fn(|j| _mm_unpackhi_epi32(lo[2 * j], lo[2 * j + 1]));
    let c45: [__m128i; 2] = core::array::from_fn(|j| _mm_unpacklo_epi32(hi[2 * j], hi[2 * j + 1]));
    let c67: [__m128i; 2] = core::array::from_fn(|j| _mm_unpackhi_epi32(hi[2 * j], hi[2 * j + 1]));
    [
        _mm_unpacklo_epi64(c01[0], c01[1]),
        _mm_unpackhi_epi64(c01[0], c01[1]),
        _mm_unpacklo_epi64(c23[0], c23[1]),
        _mm_unpackhi_epi64(c23[0], c23[1]),
        _mm_unpacklo_epi64(c45[0], c45[1]),
        _mm_unpackhi_epi64(c45[0], c45[1]),
        _mm_unpacklo_epi64(c67[0], c67[1]),
        _mm_unpackhi_epi64(c67[0], c67[1]),
    ]
}

/// The inverse of [`rows_to_taps`]: row `i` in the low 8 bytes of element `i`.
#[inline]
#[target_feature(enable = "sse2")]
fn taps_to_rows(v: &Taps) -> [__m128i; 16] {
    let lo: [__m128i; 4] = core::array::from_fn(|p| _mm_unpacklo_epi8(v[2 * p], v[2 * p + 1]));
    let hi: [__m128i; 4] = core::array::from_fn(|p| _mm_unpackhi_epi8(v[2 * p], v[2 * p + 1]));
    let left = [
        _mm_unpacklo_epi16(lo[0], lo[1]),
        _mm_unpackhi_epi16(lo[0], lo[1]),
        _mm_unpacklo_epi16(hi[0], hi[1]),
        _mm_unpackhi_epi16(hi[0], hi[1]),
    ];
    let right = [
        _mm_unpacklo_epi16(lo[2], lo[3]),
        _mm_unpackhi_epi16(lo[2], lo[3]),
        _mm_unpacklo_epi16(hi[2], hi[3]),
        _mm_unpackhi_epi16(hi[2], hi[3]),
    ];
    let mut rows = [_mm_setzero_si128(); 16];
    for q in 0..4 {
        let first = _mm_unpacklo_epi32(left[q], right[q]);
        let second = _mm_unpackhi_epi32(left[q], right[q]);
        rows[4 * q] = first;
        rows[4 * q + 1] = _mm_unpackhi_epi64(first, first);
        rows[4 * q + 2] = second;
        rows[4 * q + 3] = _mm_unpackhi_epi64(second, second);
    }
    rows
}

/// 16 pixels along a horizontal edge: `point` is the first pixel below it, rows `stride` apart.
pub(crate) fn horizontal_edge_luma(limits: Limits, px: &mut [u8], point: usize, stride: usize) {
    // SAFETY: SSE2 is part of the x86_64 baseline.
    unsafe { horizontal_edge_luma_sse2(limits, px, point, stride) }
}

/// 16 pixels along a horizontal edge: `point` is the first pixel below it, rows `stride` apart.
#[target_feature(enable = "sse2")]
fn horizontal_edge_luma_sse2(limits: Limits, px: &mut [u8], point: usize, stride: usize) {
    let top = point - 4 * stride;
    let mut t: Taps = core::array::from_fn(|k| load16(px, top + k * stride));
    filter(&mut t, limits);
    for (k, &row) in t.iter().enumerate().take(7).skip(1) {
        store16(px, top + k * stride, row);
    }
}

/// 8 pixels of U and 8 of V along a horizontal edge at the same place of both planes.
pub(crate) fn horizontal_edge_chroma(limits: Limits, u: &mut [u8], v: &mut [u8], point: usize, stride: usize) {
    // SAFETY: SSE2 is part of the x86_64 baseline.
    unsafe { horizontal_edge_chroma_sse2(limits, u, v, point, stride) }
}

/// 8 pixels of U and 8 of V along a horizontal edge at the same place of both planes.
#[target_feature(enable = "sse2")]
fn horizontal_edge_chroma_sse2(limits: Limits, u: &mut [u8], v: &mut [u8], point: usize, stride: usize) {
    let top = point - 4 * stride;
    let mut t: Taps = core::array::from_fn(|k| {
        let at = top + k * stride;
        _mm_unpacklo_epi64(load8(u, at), load8(v, at))
    });
    filter(&mut t, limits);
    for (k, &row) in t.iter().enumerate().take(7).skip(1) {
        let at = top + k * stride;
        store8(u, at, row);
        store8(v, at, _mm_unpackhi_epi64(row, row));
    }
}

/// 16 rows across a vertical edge: `point` is the first pixel right of it in the first row.
pub(crate) fn vertical_edge_luma(limits: Limits, px: &mut [u8], point: usize, stride: usize) {
    // SAFETY: SSE2 is part of the x86_64 baseline.
    unsafe { vertical_edge_luma_sse2(limits, px, point, stride) }
}

/// 16 rows across a vertical edge: `point` is the first pixel right of it in the first row.
#[target_feature(enable = "sse2")]
fn vertical_edge_luma_sse2(limits: Limits, px: &mut [u8], point: usize, stride: usize) {
    let left = point - 4;
    let rows: [__m128i; 16] = core::array::from_fn(|i| load8(px, left + i * stride));
    let mut t = rows_to_taps(&rows);
    filter(&mut t, limits);
    for (i, &row) in taps_to_rows(&t).iter().enumerate() {
        store8(px, left + i * stride, row);
    }
}

/// 8 rows of U and 8 of V across a vertical edge at the same place of both planes.
pub(crate) fn vertical_edge_chroma(limits: Limits, u: &mut [u8], v: &mut [u8], point: usize, stride: usize) {
    // SAFETY: SSE2 is part of the x86_64 baseline.
    unsafe { vertical_edge_chroma_sse2(limits, u, v, point, stride) }
}

/// 8 rows of U and 8 of V across a vertical edge at the same place of both planes.
#[target_feature(enable = "sse2")]
fn vertical_edge_chroma_sse2(limits: Limits, u: &mut [u8], v: &mut [u8], point: usize, stride: usize) {
    let left = point - 4;
    let rows: [__m128i; 16] = core::array::from_fn(|i| {
        let at = left + (i % 8) * stride;
        if i < 8 { load8(u, at) } else { load8(v, at) }
    });
    let mut t = rows_to_taps(&rows);
    filter(&mut t, limits);
    for (i, &row) in taps_to_rows(&t).iter().enumerate() {
        let at = left + (i % 8) * stride;
        if i < 8 {
            store8(u, at, row);
        } else {
            store8(v, at, row);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codecs::webp_lossy::loop_filter::{filter_horizontal_edge, filter_vertical_edge};

    const SIDE: usize = 24;

    /// Neighbouring pixels close enough that the filters fire, with now and then a jump.
    fn plane(seed: u32) -> Vec<u8> {
        let mut state = seed.wrapping_mul(2_654_435_761).max(1);
        let mut value = 128i32;
        (0..SIDE * SIDE)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let step = if state % 11 == 0 { 90 } else { 12 };
                value = (value + (state % (2 * step + 1)) as i32 - step as i32).clamp(0, 255);
                value as u8
            })
            .collect()
    }

    fn all_limits() -> Vec<Limits> {
        let mut out = Vec::new();
        for kind in [EdgeKind::Macroblock, EdgeKind::Subblock] {
            for (hev_threshold, interior_limit, edge_limit) in [(0, 1, 2), (1, 10, 40), (2, 20, 80), (2, 63, 193), (0, 63, 193), (40, 63, 193)] {
                out.push(Limits { kind, hev_threshold, interior_limit, edge_limit });
            }
        }
        out
    }

    fn scalar(limits: Limits) -> (EdgeKind, u8, u8, u8) {
        (limits.kind, limits.hev_threshold, limits.interior_limit, limits.edge_limit)
    }

    #[test]
    fn sse2_filters_match_the_scalar_ones() {
        let point = 6 * SIDE + 6;
        for seed in 1..40 {
            for limits in all_limits() {
                let (kind, hev, interior, edge) = scalar(limits);
                let (mut fast, mut slow) = (plane(seed), plane(seed));
                horizontal_edge_luma(limits, &mut fast, point, SIDE);
                filter_horizontal_edge::<16>(kind, hev, interior, edge, &mut slow, point, SIDE);
                assert_eq!(fast, slow, "horizontal luma, seed {seed}, {:?}", scalar(limits));
                vertical_edge_luma(limits, &mut fast, point, SIDE);
                filter_vertical_edge::<16>(kind, hev, interior, edge, &mut slow, point, SIDE);
                assert_eq!(fast, slow, "vertical luma, seed {seed}");
                let (mut fast_v, mut slow_v) = (plane(seed + 100), plane(seed + 100));
                horizontal_edge_chroma(limits, &mut fast, &mut fast_v, point, SIDE);
                vertical_edge_chroma(limits, &mut fast, &mut fast_v, point + 2 * SIDE, SIDE);
                for buf in [&mut slow, &mut slow_v] {
                    filter_horizontal_edge::<8>(kind, hev, interior, edge, buf, point, SIDE);
                    filter_vertical_edge::<8>(kind, hev, interior, edge, buf, point + 2 * SIDE, SIDE);
                }
                assert_eq!((fast, fast_v), (slow, slow_v), "chroma, seed {seed}");
            }
        }
    }
}
