//! PNG scanline filters (None, Sub, Up, Average, Paeth), forward and inverse.

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (ia, ib, ic) = (i16::from(a), i16::from(b), i16::from(c));
    let p = ia + ib - ic;
    let (pa, pb, pc) = ((p - ia).abs(), (p - ib).abs(), (p - ic).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Reverses filter `kind` in place; `prev` is the previous unfiltered row (zeros for the first). False for an unknown filter.
pub(super) fn unfilter(kind: u8, bpp: usize, cur: &mut [u8], prev: &[u8]) -> bool {
    #[cfg(target_arch = "x86_64")]
    if kind == 1 && matches!(bpp, 1 | 2) {
        sse2::sub_narrow(bpp, cur);
        return true;
    }
    if kind == 3 && matches!(bpp, 1 | 2) {
        average_narrow(bpp, cur, prev);
        return true;
    }
    #[cfg(target_arch = "x86_64")]
    if matches!(kind, 1 | 3 | 4)
        && (matches!(bpp, 3 | 4 | 6 | 8) || kind == 4 && matches!(bpp, 1 | 2))
        && cur.len().is_multiple_of(bpp)
        && prev.len() >= cur.len()
    {
        macro_rules! run {
            ($bpp:literal) => {
                match kind {
                    1 => sse2::sub::<$bpp>(cur),
                    3 => sse2::average::<$bpp>(cur, prev),
                    _ => sse2::paeth::<$bpp>(cur, prev),
                }
            };
        }
        match bpp {
            1 => run!(1),
            2 => run!(2),
            3 => run!(3),
            4 => run!(4),
            6 => run!(6),
            _ => run!(8),
        }
        return true;
    }
    if matches!(kind, 1 | 3 | 4) && cur.len().is_multiple_of(bpp) && prev.len() >= cur.len() {
        match bpp {
            1 => return unfilter_pixels::<1>(kind, cur, prev),
            2 => return unfilter_pixels::<2>(kind, cur, prev),
            3 => return unfilter_pixels::<3>(kind, cur, prev),
            4 => return unfilter_pixels::<4>(kind, cur, prev),
            6 => return unfilter_pixels::<6>(kind, cur, prev),
            8 => return unfilter_pixels::<8>(kind, cur, prev),
            _ => {}
        }
    }
    unfilter_scalar(kind, bpp, cur, prev)
}

/// Inverse Average for one and two bytes per pixel with the left pixel in registers (a store-to-load round trip per pixel
/// would dominate the dependency chain).
fn average_narrow(bpp: usize, cur: &mut [u8], prev: &[u8]) {
    let prev = &prev[..cur.len()];
    let avg = |left: u8, up: u8| u16::midpoint(u16::from(left), u16::from(up)) as u8;
    if bpp == 1 {
        let mut left = 0u8;
        for (c, &up) in cur.iter_mut().zip(prev) {
            left = c.wrapping_add(avg(left, up));
            *c = left;
        }
    } else {
        let (mut l0, mut l1) = (0u8, 0u8);
        let (pairs, tail) = cur.as_chunks_mut::<2>();
        let (up_pairs, _) = prev.as_chunks::<2>();
        for (c, up) in pairs.iter_mut().zip(up_pairs) {
            l0 = c[0].wrapping_add(avg(l0, up[0]));
            l1 = c[1].wrapping_add(avg(l1, up[1]));
            *c = [l0, l1];
        }
        if let Some(c) = tail.first_mut() {
            *c = c.wrapping_add(avg(l0, prev[prev.len() - 1]));
        }
    }
}

/// Sub, Average and Paeth a pixel at a time with the left and upper-left pixels in locals: no bounds checks, and the
/// bytes of a pixel go in parallel.
#[inline(always)]
fn unfilter_pixels<const B: usize>(kind: u8, cur: &mut [u8], prev: &[u8]) -> bool {
    let pixels = cur.as_chunks_mut::<B>().0.iter_mut().zip(prev.as_chunks::<B>().0);
    let (mut left, mut upleft) = ([0_u8; B], [0_u8; B]);
    match kind {
        1 => {
            for (px, _) in pixels {
                for k in 0..B {
                    left[k] = px[k].wrapping_add(left[k]);
                }
                *px = left;
            }
        }
        3 => {
            for (px, up) in pixels {
                for k in 0..B {
                    left[k] = px[k].wrapping_add(left[k].midpoint(up[k]));
                }
                *px = left;
            }
        }
        4 => {
            for (px, up) in pixels {
                for k in 0..B {
                    left[k] = px[k].wrapping_add(paeth_select(left[k], up[k], upleft[k]));
                }
                *px = left;
                upleft = *up;
            }
        }
        _ => return false,
    }
    true
}

fn unfilter_scalar(kind: u8, bpp: usize, cur: &mut [u8], prev: &[u8]) -> bool {
    match kind {
        0 => {}
        1 => {
            for i in bpp..cur.len() {
                cur[i] = cur[i].wrapping_add(cur[i - bpp]);
            }
        }
        2 => {
            for (c, &p) in cur.iter_mut().zip(prev) {
                *c = c.wrapping_add(p);
            }
        }
        3 => {
            let head = bpp.min(cur.len());
            for i in 0..head {
                cur[i] = cur[i].wrapping_add(prev[i] / 2);
            }
            for i in head..cur.len() {
                cur[i] = cur[i].wrapping_add(cur[i - bpp].midpoint(prev[i]));
            }
        }
        4 => {
            let head = bpp.min(cur.len());
            for i in 0..head {
                cur[i] = cur[i].wrapping_add(prev[i]);
            }
            for i in head..cur.len() {
                cur[i] = cur[i].wrapping_add(paeth(cur[i - bpp], prev[i], prev[i - bpp]));
            }
        }
        _ => return false,
    }
    true
}

/// One pixel (3, 4, 6 or 8 bytes) per step in the low lanes of an SSE2 register; SSE2 is part of the `x86_64` baseline, so no detection.
#[cfg(target_arch = "x86_64")]
#[allow(unused_unsafe)]
mod sse2 {
    use core::arch::x86_64::{
        __m128i, _mm_add_epi8, _mm_add_epi16, _mm_and_si128, _mm_andnot_si128, _mm_cmpgt_epi16, _mm_cvtsi64_si128,
        _mm_cvtsi128_si64, _mm_loadu_si128, _mm_max_epi16, _mm_or_si128, _mm_packus_epi16, _mm_set1_epi8,
        _mm_set1_epi16, _mm_setzero_si128, _mm_slli_si128, _mm_srli_epi16, _mm_storeu_si128, _mm_sub_epi16,
        _mm_unpacklo_epi8,
    };

    fn load<const BPP: usize>(row: &[u8], at: usize) -> __m128i {
        let mut bytes = [0u8; 8];
        bytes[..BPP].copy_from_slice(&row[at..at + BPP]);
        // SAFETY: register-only SSE2 intrinsic.
        unsafe { _mm_cvtsi64_si128(i64::from_le_bytes(bytes)) }
    }

    fn store<const BPP: usize>(row: &mut [u8], at: usize, value: __m128i) {
        // SAFETY: register-only SSE2 intrinsic.
        let bytes = unsafe { _mm_cvtsi128_si64(value) }.to_le_bytes();
        row[at..at + BPP].copy_from_slice(&bytes[..BPP]);
    }

    /// Widens the low eight bytes to 16-bit lanes.
    fn widen(value: __m128i) -> __m128i {
        // SAFETY: register-only SSE2 intrinsic.
        unsafe { _mm_unpacklo_epi8(value, _mm_setzero_si128()) }
    }

    /// `cur.len()` must be a multiple of `bpp` (3, 4, 6 or 8).
    pub(super) fn sub<const BPP: usize>(cur: &mut [u8]) {
        // SAFETY: register-only SSE2 intrinsics.
        unsafe {
            let mut left = _mm_setzero_si128();
            let mut i = 0;
            while i + BPP <= cur.len() {
                left = _mm_add_epi8(load::<BPP>(cur, i), left);
                store::<BPP>(cur, i, left);
                i += BPP;
            }
        }
    }

    /// Inverse Sub for one and two bytes per pixel: in-register prefix sum over 16 bytes, the last pixel carries into the next chunk.
    pub(super) fn sub_narrow(bpp: usize, cur: &mut [u8]) {
        let mut i = 0;
        // SAFETY: register-only SSE2 intrinsics; the unaligned load and store stay inside `cur[i..i + 16]`.
        unsafe {
            let mut carry = _mm_setzero_si128();
            while i + 16 <= cur.len() {
                let mut v = _mm_loadu_si128(cur[i..i + 16].as_ptr().cast());
                if bpp == 1 {
                    v = _mm_add_epi8(v, _mm_slli_si128::<1>(v));
                }
                v = _mm_add_epi8(v, _mm_slli_si128::<2>(v));
                v = _mm_add_epi8(v, _mm_slli_si128::<4>(v));
                v = _mm_add_epi8(v, _mm_slli_si128::<8>(v));
                v = _mm_add_epi8(v, carry);
                _mm_storeu_si128(cur[i..i + 16].as_mut_ptr().cast(), v);
                carry = if bpp == 1 {
                    _mm_set1_epi8(cur[i + 15] as i8)
                } else {
                    _mm_set1_epi16(i16::from_le_bytes([cur[i + 14], cur[i + 15]]))
                };
                i += 16;
            }
        }
        for j in i.max(bpp)..cur.len() {
            cur[j] = cur[j].wrapping_add(cur[j - bpp]);
        }
    }

    /// `cur.len()` must be a multiple of `bpp` (3, 4, 6 or 8), `prev` at least as long.
    pub(super) fn average<const BPP: usize>(cur: &mut [u8], prev: &[u8]) {
        // SAFETY: register-only SSE2 intrinsics.
        unsafe {
            let zero = _mm_setzero_si128();
            let low_byte = _mm_set1_epi16(0xFF);
            let mut left = zero;
            let mut i = 0;
            while i + BPP <= cur.len() {
                let up = widen(load::<BPP>(prev, i));
                let x = widen(load::<BPP>(cur, i));
                let mean = _mm_srli_epi16::<1>(_mm_add_epi16(left, up));
                left = _mm_and_si128(_mm_add_epi16(x, mean), low_byte);
                store::<BPP>(cur, i, _mm_packus_epi16(left, zero));
                i += BPP;
            }
        }
    }

    /// `cur.len()` must be a multiple of `bpp` (3, 4, 6 or 8), `prev` at least as long.
    pub(super) fn paeth<const BPP: usize>(cur: &mut [u8], prev: &[u8]) {
        // SAFETY: register-only SSE2 intrinsics.
        unsafe {
            let zero = _mm_setzero_si128();
            let low_byte = _mm_set1_epi16(0xFF);
            let abs = |v: __m128i| _mm_max_epi16(v, _mm_sub_epi16(zero, v));
            let mut left = zero;
            let mut upleft = zero;
            let mut i = 0;
            while i + BPP <= cur.len() {
                let up = widen(load::<BPP>(prev, i));
                let x = widen(load::<BPP>(cur, i));
                let pa = abs(_mm_sub_epi16(up, upleft));
                let pb = abs(_mm_sub_epi16(left, upleft));
                let pc = abs(_mm_sub_epi16(_mm_add_epi16(left, up), _mm_add_epi16(upleft, upleft)));
                let not_left = _mm_or_si128(_mm_cmpgt_epi16(pa, pb), _mm_cmpgt_epi16(pa, pc));
                let upleft_wins = _mm_cmpgt_epi16(pb, pc);
                let up_or_upleft = _mm_or_si128(_mm_and_si128(upleft_wins, upleft), _mm_andnot_si128(upleft_wins, up));
                let predictor = _mm_or_si128(_mm_and_si128(not_left, up_or_upleft), _mm_andnot_si128(not_left, left));
                left = _mm_and_si128(_mm_add_epi16(x, predictor), low_byte);
                store::<BPP>(cur, i, _mm_packus_epi16(left, zero));
                upleft = up;
                i += BPP;
            }
        }
    }

    fn load8(row: &[u8], at: usize) -> __m128i {
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(&row[at..at + 8]);
        // SAFETY: register-only SSE2 intrinsic.
        unsafe { _mm_unpacklo_epi8(_mm_cvtsi64_si128(i64::from_le_bytes(bytes)), _mm_setzero_si128()) }
    }

    /// Forward Paeth for any `bpp` from byte `start` on, eight bytes per step; returns the first byte left for the scalar tail.
    pub(super) fn paeth_forward(bpp: usize, start: usize, cur: &[u8], prev: &[u8], out: &mut [u8]) -> usize {
        let mut i = start;
        // SAFETY: register-only SSE2 intrinsics.
        unsafe {
            let zero = _mm_setzero_si128();
            let abs = |v: __m128i| _mm_max_epi16(v, _mm_sub_epi16(zero, v));
            while i >= bpp && i + 8 <= cur.len() {
                let left = load8(cur, i - bpp);
                let up = load8(prev, i);
                let upleft = load8(prev, i - bpp);
                let x = load8(cur, i);
                let pa = abs(_mm_sub_epi16(up, upleft));
                let pb = abs(_mm_sub_epi16(left, upleft));
                let pc = abs(_mm_sub_epi16(_mm_add_epi16(left, up), _mm_add_epi16(upleft, upleft)));
                let not_left = _mm_or_si128(_mm_cmpgt_epi16(pa, pb), _mm_cmpgt_epi16(pa, pc));
                let upleft_wins = _mm_cmpgt_epi16(pb, pc);
                let up_or_upleft = _mm_or_si128(_mm_and_si128(upleft_wins, upleft), _mm_andnot_si128(upleft_wins, up));
                let predictor = _mm_or_si128(_mm_and_si128(not_left, up_or_upleft), _mm_andnot_si128(not_left, left));
                let residual = _mm_and_si128(_mm_sub_epi16(x, predictor), _mm_set1_epi16(0xFF));
                let bytes = _mm_cvtsi128_si64(_mm_packus_epi16(residual, zero)).to_le_bytes();
                out[i..i + 8].copy_from_slice(&bytes);
                i += 8;
            }
        }
        i
    }
}

/// Filters `cur` with `kind` into `out` (same length); the loops index equal-length slices so they auto-vectorise.
pub(super) fn filter(kind: u8, bpp: usize, cur: &[u8], prev: &[u8], out: &mut [u8]) {
    let n = cur.len();
    let (prev, out) = (&prev[..n], &mut out[..n]);
    let head = bpp.min(n);
    match kind {
        // Zipped slices instead of `cur[i - bpp]` indexing, so the loops vectorise whatever `bpp` is.
        0 => out.copy_from_slice(cur),
        1 => {
            out[..head].copy_from_slice(&cur[..head]);
            for ((o, &c), &left) in out[head..].iter_mut().zip(&cur[head..]).zip(&cur[..n - head]) {
                *o = c.wrapping_sub(left);
            }
        }
        2 => {
            for ((o, &c), &up) in out.iter_mut().zip(cur).zip(prev) {
                *o = c.wrapping_sub(up);
            }
        }
        3 => {
            for ((o, &c), &up) in out[..head].iter_mut().zip(&cur[..head]).zip(&prev[..head]) {
                *o = c.wrapping_sub(up / 2);
            }
            let rest = out[head..].iter_mut().zip(&cur[head..]).zip(&prev[head..]);
            for (((o, &c), &up), &left) in rest.zip(&cur[..n - head]) {
                *o = c.wrapping_sub(left.midpoint(up));
            }
        }
        _ => {
            for i in 0..head {
                out[i] = cur[i].wrapping_sub(prev[i]);
            }
            #[cfg(target_arch = "x86_64")]
            let start = sse2::paeth_forward(bpp, head, cur, prev, out);
            #[cfg(not(target_arch = "x86_64"))]
            let start = head;
            for i in start..n {
                out[i] = cur[i].wrapping_sub(paeth_select(cur[i - bpp], prev[i], prev[i - bpp]));
            }
        }
    }
}

/// `paeth` without branches, so loops over it vectorise.
#[inline(always)]
fn paeth_select(a: u8, b: u8, c: u8) -> u8 {
    let (a16, b16, c16) = (i16::from(a), i16::from(b), i16::from(c));
    let pa = (b16 - c16).abs();
    let pb = (a16 - c16).abs();
    let pc = (a16 + b16 - 2 * c16).abs();
    let nearer = if pb < pa { b } else { a };
    if pc < pa.min(pb) { c } else { nearer }
}

#[inline(always)]
fn cost(residual: u8) -> u32 {
    u32::from((residual as i8).unsigned_abs())
}

/// Sum of absolute residuals of every filter kind, computed without storing the filtered row.
fn costs(bpp: usize, cur: &[u8], prev: &[u8]) -> [u32; 5] {
    let n = cur.len();
    let prev = &prev[..n];
    let head = bpp.min(n);
    let (cur_head, cur_tail) = cur.split_at(head);
    let (prev_head, prev_tail) = prev.split_at(head);
    let left = &cur[..n - head];
    let upleft = &prev[..n - head];

    let none: u32 = cur.iter().map(|&x| cost(x)).sum();
    let sub: u32 = cur_head.iter().map(|&x| cost(x)).sum::<u32>()
        + cur_tail
            .iter()
            .zip(left)
            .map(|(&x, &a)| cost(x.wrapping_sub(a)))
            .sum::<u32>();
    let up: u32 = cur.iter().zip(prev).map(|(&x, &b)| cost(x.wrapping_sub(b))).sum();
    let average: u32 = cur_head
        .iter()
        .zip(prev_head)
        .map(|(&x, &b)| cost(x.wrapping_sub(b / 2)))
        .sum::<u32>()
        + cur_tail
            .iter()
            .zip(prev_tail)
            .zip(left)
            .map(|((&x, &b), &a)| cost(x.wrapping_sub(a.midpoint(b))))
            .sum::<u32>();
    let paeth: u32 = cur_head
        .iter()
        .zip(prev_head)
        .map(|(&x, &b)| cost(x.wrapping_sub(b)))
        .sum::<u32>()
        + cur_tail
            .iter()
            .zip(prev_tail)
            .zip(left.iter().zip(upleft))
            .map(|((&x, &b), (&a, &c))| cost(x.wrapping_sub(paeth_select(a, b, c))))
            .sum::<u32>();
    [none, sub, up, average, paeth]
}

/// Picks the filter with the smallest sum of absolute residuals (the usual heuristic) and writes it to `out`.
pub(super) fn filter_best(bpp: usize, cur: &[u8], prev: &[u8], out: &mut [u8]) -> u8 {
    let costs = costs(bpp, cur, prev);
    let mut best = 0;
    for kind in 1..5 {
        if costs[kind] < costs[best] {
            best = kind;
        }
    }
    filter(best as u8, bpp, cur, prev, out);
    best as u8
}

/// Dispatched (SIMD) inverse filters against the scalar ones, and every forward filter against its inverse.
#[cfg(feature = "fuzzing")]
pub fn fuzz_filters_match_scalar(data: &[u8]) {
    let [kind, bpp, pixels, rest @ ..] = data else { return };
    let kind = *kind % 5;
    let bpp = [1usize, 2, 3, 4, 6, 8][usize::from(*bpp) % 6];
    let len = usize::from(*pixels) * bpp;
    if rest.is_empty() {
        return;
    }
    let byte = |i: usize| rest[i % rest.len()].wrapping_add((i / rest.len()) as u8);
    let prev: Vec<u8> = (0..len).map(|i| byte(i * 7 + 1)).collect();
    let cur: Vec<u8> = (0..len).map(byte).collect();
    let mut fast = cur.clone();
    let mut slow = cur.clone();
    assert_eq!(
        unfilter(kind, bpp, &mut fast, &prev),
        unfilter_scalar(kind, bpp, &mut slow, &prev)
    );
    assert_eq!(fast, slow, "unfilter kind {kind} bpp {bpp} len {len}");
    let mut filtered = vec![0; len];
    filter(kind, bpp, &cur, &prev, &mut filtered);
    assert!(unfilter(kind, bpp, &mut filtered, &prev));
    assert_eq!(filtered, cur, "round trip kind {kind} bpp {bpp} len {len}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branchless_paeth_matches_for_every_input() {
        for a in 0..=255u8 {
            for b in 0..=255u8 {
                for c in 0..=255u8 {
                    assert_eq!(paeth_select(a, b, c), paeth(a, b, c), "{a} {b} {c}");
                }
            }
        }
    }

    fn reference_filter(kind: u8, bpp: usize, cur: &[u8], prev: &[u8]) -> Vec<u8> {
        (0..cur.len())
            .map(|i| {
                let left = if i >= bpp { cur[i - bpp] } else { 0 };
                let upleft = if i >= bpp { prev[i - bpp] } else { 0 };
                let predictor = match kind {
                    0 => 0,
                    1 => left,
                    2 => prev[i],
                    3 => u16::midpoint(u16::from(left), u16::from(prev[i])) as u8,
                    _ => paeth(left, prev[i], upleft),
                };
                cur[i].wrapping_sub(predictor)
            })
            .collect()
    }

    #[test]
    fn filters_match_the_straightforward_definition_for_short_rows() {
        for len in [0usize, 1, 2, 3, 5, 8, 9, 31, 64, 67] {
            let prev: Vec<u8> = (0..len as u32).map(|i| (i * 53 % 251) as u8).collect();
            let cur: Vec<u8> = (0..len as u32).map(|i| (i * 97 % 241) as u8).collect();
            for bpp in [1, 2, 3, 4, 6, 8] {
                for kind in 0..5 {
                    let mut out = vec![0; len];
                    filter(kind, bpp, &cur, &prev, &mut out);
                    assert_eq!(
                        out,
                        reference_filter(kind, bpp, &cur, &prev),
                        "kind {kind} bpp {bpp} len {len}"
                    );
                    assert!(unfilter(kind, bpp, &mut out, &prev));
                    assert_eq!(out, cur, "round trip kind {kind} bpp {bpp} len {len}");
                }
            }
        }
    }

    #[test]
    fn dispatched_unfilter_matches_the_scalar_one() {
        let mut state = 0x1234_5678u32;
        let mut next = move || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        };
        for bpp in [1usize, 2, 3, 4, 6, 8] {
            for pixels in [0usize, 1, 2, 7, 17, 64, 333] {
                let len = pixels * bpp;
                let prev: Vec<u8> = (0..len).map(|_| next()).collect();
                let cur: Vec<u8> = (0..len).map(|_| next()).collect();
                for kind in 1..5u8 {
                    let mut fast = cur.clone();
                    let mut slow = cur.clone();
                    let mut pixelwise = cur.clone();
                    assert!(unfilter(kind, bpp, &mut fast, &prev));
                    assert!(unfilter_scalar(kind, bpp, &mut slow, &prev));
                    assert!(
                        match bpp {
                            1 => unfilter_pixels::<1>(kind, &mut pixelwise, &prev),
                            2 => unfilter_pixels::<2>(kind, &mut pixelwise, &prev),
                            3 => unfilter_pixels::<3>(kind, &mut pixelwise, &prev),
                            4 => unfilter_pixels::<4>(kind, &mut pixelwise, &prev),
                            6 => unfilter_pixels::<6>(kind, &mut pixelwise, &prev),
                            _ => unfilter_pixels::<8>(kind, &mut pixelwise, &prev),
                        } || kind == 2
                    );
                    assert_eq!(fast, slow, "kind {kind} bpp {bpp} pixels {pixels}");
                    if kind != 2 {
                        assert_eq!(pixelwise, slow, "pixelwise kind {kind} bpp {bpp} pixels {pixels}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_filter_round_trips() {
        let prev: Vec<u8> = (0..37u32).map(|i| (i * 53 % 251) as u8).collect();
        let cur: Vec<u8> = (0..37u32).map(|i| (i * 97 % 241) as u8).collect();
        for bpp in [1, 2, 3, 4, 6, 8] {
            for kind in 0..5 {
                let mut filtered = vec![0; cur.len()];
                filter(kind, bpp, &cur, &prev, &mut filtered);
                assert!(unfilter(kind, bpp, &mut filtered, &prev));
                assert_eq!(filtered, cur, "filter {kind} bpp {bpp}");
            }
        }
    }
}
