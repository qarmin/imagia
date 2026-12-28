//! One-level 1-D and 2-D wavelet transforms of JPEG 2000 (T.800 annex F): the reversible 5/3 on integers and the
//! irreversible 9/7 on floats, in place on an interleaved signal (low-pass at even absolute positions).
//! `parity` is the absolute position of the first sample modulo two (the tile-component origin `u0 & 1`).

use crate::{avx2::with_avx2, prelude::*};

/// Whole-sample symmetric extension: index of the sample that stands for position `i` (may lie outside `0..n`).
fn mirror(i: isize, n: usize) -> usize {
    let n = n as isize;
    if n == 1 {
        return 0;
    }
    let period = 2 * (n - 1);
    let mut k = i.rem_euclid(period);
    if k >= n {
        k = period - k;
    }
    k as usize
}

/// Inverse reversible 5/3 on `x` (interleaved L/H), in place; `halves` is room for as many samples.
#[inline(always)]
pub(crate) fn inverse_53(x: &mut [i32], parity: usize, halves: &mut [i32]) {
    if x.len() <= 1 {
        if parity == 1 {
            for v in x {
                *v /= 2;
            }
        }
        return;
    }
    in_halves(
        x,
        parity,
        halves,
        |v| v,
        |v| v,
        #[inline(always)]
        |low, high| {
            lift_half(low, high, parity == 0, step_even);
            lift_half(high, low, parity == 1, step_odd);
        },
    );
}

/// Runs `lift(low, high)` on the two halves of the interleaved `x`, each contiguous in `halves`, so that the lifting
/// steps vectorise; the samples of each half are scaled on the way.
#[inline(always)]
fn in_halves<T: Copy>(
    x: &mut [T],
    parity: usize,
    halves: &mut [T],
    scale_low: impl Fn(T) -> T,
    scale_high: impl Fn(T) -> T,
    lift: impl FnOnce(&mut [T], &mut [T]),
) {
    let (low, rest) = halves.split_at_mut(low_count(x.len(), parity));
    let high = &mut rest[..x.len() - low.len()];
    let pairs = x.len() / 2;
    let (first, second): (&mut [T], &mut [T]) = if parity == 0 { (low, high) } else { (high, low) };
    for ((&[x0, x1], a), b) in x.as_chunks::<2>().0.iter().zip(&mut *first).zip(&mut *second) {
        *a = x0;
        *b = x1;
    }
    if let (Some(a), &[last]) = (first.get_mut(pairs), x.as_chunks::<2>().1) {
        *a = last;
    }
    let (low, high) = if parity == 0 { (first, second) } else { (second, first) };
    for v in &mut *low {
        *v = scale_low(*v);
    }
    for v in &mut *high {
        *v = scale_high(*v);
    }
    lift(low, high);
    let (first, second) = if parity == 0 { (low, high) } else { (high, low) };
    let (both, last) = x.as_chunks_mut::<2>();
    for ((pair, &a), &b) in both.iter_mut().zip(&*first).zip(&*second) {
        *pair = [a, b];
    }
    if let (Some(&a), [last]) = (first.get(pairs), last) {
        *last = a;
    }
}

/// Applies `update(sample, left, right)` to one half of a signal with its neighbours in the `other` half, with the
/// whole-sample symmetric extension at both ends; `leads` tells that the signal starts with a sample of `half`.
#[inline(always)]
fn lift_half<T: Copy>(half: &mut [T], other: &[T], leads: bool, update: impl Fn(T, T, T) -> T) {
    let (Some(&first), Some(&last)) = (other.first(), other.last()) else {
        return;
    };
    let half = match half.split_first_mut() {
        Some((sample, rest)) if leads => {
            *sample = update(*sample, first, first);
            rest
        }
        _ => half,
    };
    let between = other.len() - 1;
    lift_run(half, other, &other[1..], &update);
    if let Some(sample) = half.get_mut(between) {
        *sample = update(*sample, last, last);
    }
}

/// Applies `update(sample, left, right)` to every second sample from `first` on, with the whole-sample symmetric extension
/// at both ends (`x.len() >= 2`).
#[inline(always)]
fn lift_with<T: Copy>(x: &mut [T], first: usize, update: impl Fn(T, T, T) -> T) {
    let n = x.len();
    let mut i = first;
    if i == 0 {
        x[0] = update(x[0], x[1], x[1]);
        i = 2;
    }
    while i + 1 < n {
        x[i] = update(x[i], x[i - 1], x[i + 1]);
        i += 2;
    }
    if i < n {
        x[i] = update(x[i], x[i - 1], x[i - 1]);
    }
}

/// Forward reversible 5/3 on `x`, in place; the result is interleaved L/H.
pub(crate) fn forward_53(x: &mut [i32], parity: usize) {
    let n = x.len();
    if n == 0 {
        return;
    }
    if n == 1 {
        if parity == 1 {
            x[0] *= 2;
        }
        return;
    }
    let neighbours = |x: &[i32], i: usize| {
        (
            if i > 0 { x[i - 1] } else { x[1] },
            if i + 1 < n { x[i + 1] } else { x[n - 2] },
        )
    };
    let first_even = parity & 1;
    let first_odd = 1 - first_even;
    for i in (first_odd..n).step_by(2) {
        let (l, r) = neighbours(x, i);
        x[i] -= (l + r) >> 1;
    }
    for i in (first_even..n).step_by(2) {
        let (l, r) = neighbours(x, i);
        x[i] += (l + r + 2) >> 2;
    }
}

/// Forward 5/3 of a plane: the vertical pass lifts whole rows (contiguous, vectorisable), the horizontal pass runs per row.
pub(crate) fn forward_53_2d(plane: &mut [i32], w: usize, h: usize, parity: (usize, usize)) {
    if w == 0 || h == 0 {
        return;
    }
    if h == 1 {
        if parity.1 == 1 {
            plane[..w].iter_mut().for_each(|v| *v *= 2);
        }
    } else {
        let first_even = parity.1 & 1;
        for (start, predict) in [(1 - first_even, true), (first_even, false)] {
            for i in (start..h).step_by(2) {
                let (before, rest) = plane.split_at_mut(i * w);
                let (cur, after) = rest.split_at_mut(w);
                let prev = if i > 0 { &before[(i - 1) * w..] } else { &after[..w] };
                let next = if i + 1 < h { &after[..w] } else { &before[(i - 1) * w..] };
                if predict {
                    for ((c, &a), &b) in cur.iter_mut().zip(prev).zip(next) {
                        *c -= (a + b) >> 1;
                    }
                } else {
                    for ((c, &a), &b) in cur.iter_mut().zip(prev).zip(next) {
                        *c += (a + b + 2) >> 2;
                    }
                }
            }
        }
    }
    for row in plane.chunks_exact_mut(w).take(h) {
        forward_53(row, parity.0);
    }
}

const ALPHA: f32 = -1.586_134_3;
const BETA: f32 = -0.052_980_12;
const GAMMA: f32 = 0.882_911_1;
const DELTA: f32 = 0.443_506_85;
const K: f32 = 1.230_174_1;

fn lift(x: &mut [f32], first: usize, factor: f32) {
    lift_with(x, first, step_97(factor));
}

/// Inverse irreversible 9/7 on `x` (interleaved L/H), in place; `halves` is room for as many samples. Nominal gains of
/// T.800 F.3.8: low-pass times K, high-pass times 1/K (openjp2 folds a factor of two into the high-pass instead and uses
/// no band gain).
#[inline(always)]
pub(crate) fn inverse_97(x: &mut [f32], parity: usize, halves: &mut [f32]) {
    if x.len() <= 1 {
        if parity == 1 {
            for v in x {
                *v *= 0.5;
            }
        }
        return;
    }
    in_halves(
        x,
        parity,
        halves,
        |v| v * K,
        |v| v * (1.0 / K),
        #[inline(always)]
        |low, high| {
            lift_half(low, high, parity == 0, step_97(-DELTA));
            lift_half(high, low, parity == 1, step_97(-GAMMA));
            lift_half(low, high, parity == 0, step_97(-BETA));
            lift_half(high, low, parity == 1, step_97(-ALPHA));
        },
    );
}

/// Forward irreversible 9/7, the exact inverse of `inverse_97`.
pub(crate) fn forward_97(x: &mut [f32], parity: usize) {
    let n = x.len();
    if n == 0 {
        return;
    }
    let first_even = parity & 1;
    let first_odd = 1 - first_even;
    if n == 1 {
        if parity == 1 {
            x[0] *= 2.0;
        }
        return;
    }
    lift(x, first_odd, ALPHA);
    lift(x, first_even, BETA);
    lift(x, first_odd, GAMMA);
    lift(x, first_even, DELTA);
    for i in (first_even..n).step_by(2) {
        x[i] *= 1.0 / K;
    }
    for i in (first_odd..n).step_by(2) {
        x[i] *= K;
    }
}

/// Number of low-pass samples of a signal of `n` samples whose first absolute position has parity `parity`.
pub(crate) fn low_count(n: usize, parity: usize) -> usize {
    if parity == 0 { n.div_ceil(2) } else { n / 2 }
}

/// A subband plane with its size.
pub(crate) struct Band<T> {
    pub w: usize,
    pub h: usize,
    pub data: Vec<T>,
}

/// Interleaves the four subbands of a `w` x `h` region whose origin has parities `parity` = (x, y): the sample at
/// (`x`, `y`) is low-pass horizontally when `x + parity.0` is even, and its index inside the band is (`x` / 2, `y` / 2).
pub(crate) fn interleave<T: Copy + Default>(
    w: usize,
    h: usize,
    parity: (usize, usize),
    ll: &[T],
    hl: &[T],
    lh: &[T],
    hh: &[T],
) -> Vec<T> {
    let (lw, lrows) = (low_count(w, parity.0), low_count(h, parity.1));
    let hw = w - lw;
    let _ = lrows;
    let mut out = vec![T::default(); w * h];
    for (y, row) in out.chunks_exact_mut(w.max(1)).take(h).enumerate() {
        let row_low = (y + parity.1).is_multiple_of(2);
        let (low, high) = if row_low {
            (&ll[(y / 2) * lw..][..lw], &hl[(y / 2) * hw..][..hw])
        } else {
            (&lh[(y / 2) * lw..][..lw], &hh[(y / 2) * hw..][..hw])
        };
        let (even, odd) = if parity.0 == 0 { (low, high) } else { (high, low) };
        let (pairs, _) = row.as_chunks_mut::<2>();
        for (pair, (&e, &o)) in pairs.iter_mut().zip(even.iter().zip(odd)) {
            *pair = [e, o];
        }
        if w % 2 == 1 {
            row[w - 1] = even[w / 2];
        }
    }
    out
}

/// The inverse of `interleave`: returns the bands LL, HL, LH, HH.
pub(crate) fn deinterleave<T: Copy + Default>(plane: &[T], w: usize, h: usize, parity: (usize, usize)) -> [Band<T>; 4] {
    let (lw, lrows) = (low_count(w, parity.0), low_count(h, parity.1));
    let (hw, hrows) = (w - lw, h - lrows);
    let mut bands = [
        Band {
            w: lw,
            h: lrows,
            data: vec![T::default(); lw * lrows],
        },
        Band {
            w: hw,
            h: lrows,
            data: vec![T::default(); hw * lrows],
        },
        Band {
            w: lw,
            h: hrows,
            data: vec![T::default(); lw * hrows],
        },
        Band {
            w: hw,
            h: hrows,
            data: vec![T::default(); hw * hrows],
        },
    ];
    for y in 0..h {
        let row_low = (y + parity.1).is_multiple_of(2);
        for x in 0..w {
            let col_low = (x + parity.0).is_multiple_of(2);
            let band = match (row_low, col_low) {
                (true, true) => 0,
                (true, false) => 1,
                (false, true) => 2,
                (false, false) => 3,
            };
            let bw = bands[band].w;
            bands[band].data[(y / 2) * bw + x / 2] = plane[y * w + x];
        }
    }
    bands
}

macro_rules! plane_forward {
    ($forward:ident, $forward_1d:ident, $t:ty) => {
        /// Forward transform of a plane: columns first, then rows (T.800 `2D_SD`); the result is interleaved.
        pub(crate) fn $forward(plane: &mut [$t], w: usize, h: usize, parity: (usize, usize)) {
            let mut column = vec![<$t>::default(); h];
            for x in 0..w {
                for y in 0..h {
                    column[y] = plane[y * w + x];
                }
                $forward_1d(&mut column, parity.1);
                for y in 0..h {
                    plane[y * w + x] = column[y];
                }
            }
            for row in plane.chunks_exact_mut(w.max(1)).take(h) {
                $forward_1d(row, parity.0);
            }
        }
    };
}

plane_forward!(forward_97_2d, forward_97, f32);

const COLUMN_BLOCK: usize = 32;
const LANES: usize = 8;

/// Runs `lift` on blocks of `COLUMN_BLOCK` neighbouring columns (gathered into a row-major buffer so the vertical steps work on whole rows) and writes them back; blocks go to `threads` threads.
fn vertical_blocks<T: Copy + Default + Send + Sync>(
    plane: &mut [T],
    w: usize,
    h: usize,
    threads: usize,
    lift: impl Fn(&mut [T], usize) + Sync,
) {
    let starts: Vec<usize> = (0..w).step_by(COLUMN_BLOCK).collect();
    let src: &[T] = plane;
    let blocks = crate::threading::map_parallel(&starts, threads, |&c0| {
        let bw = COLUMN_BLOCK.min(w - c0);
        let mut buf = vec![T::default(); bw * h];
        for y in 0..h {
            buf[y * bw..(y + 1) * bw].copy_from_slice(&src[y * w + c0..y * w + c0 + bw]);
        }
        lift(&mut buf, bw);
        buf
    });
    for (&c0, buf) in starts.iter().zip(&blocks) {
        let bw = COLUMN_BLOCK.min(w - c0);
        for y in 0..h {
            plane[y * w + c0..y * w + c0 + bw].copy_from_slice(&buf[y * bw..(y + 1) * bw]);
        }
    }
}

/// The 5/3 lifting steps; damaged coefficients may leave the range of `i32`, so they wrap.
#[inline(always)]
fn step_even(centre: i32, before: i32, after: i32) -> i32 {
    centre.wrapping_sub(before.wrapping_add(after).wrapping_add(2) >> 2)
}

#[inline(always)]
fn step_odd(centre: i32, before: i32, after: i32) -> i32 {
    centre.wrapping_add(before.wrapping_add(after) >> 1)
}

#[inline(always)]
fn vertical_53(buf: &mut [i32], bw: usize, parity: usize) {
    let h = buf.len() / bw;
    if h == 1 {
        if parity == 1 {
            for v in buf.iter_mut() {
                *v /= 2;
            }
        }
        return;
    }
    let first_even = parity & 1;
    for i in (first_even..h).step_by(2) {
        lift_row(buf, bw, i, step_even);
    }
    for i in ((1 - first_even)..h).step_by(2) {
        lift_row(buf, bw, i, step_odd);
    }
}

/// Updates row `i` of a block of rows `bw` wide from its two mirrored neighbour rows (`h` is at least 2, so neither
/// is row `i`); split into slices so the loop has no bounds checks and vectorises.
#[inline(always)]
fn lift_row<T: Copy>(buf: &mut [T], bw: usize, i: usize, update: impl Fn(T, T, T) -> T) {
    let h = buf.len() / bw;
    let (a, b) = (mirror(i as isize - 1, h), mirror(i as isize + 1, h));
    let (before, from) = buf.split_at_mut(i * bw);
    let (cur, after) = from.split_at_mut(bw);
    let row = |r: usize| -> &[T] {
        if r < i {
            &before[r * bw..(r + 1) * bw]
        } else {
            &after[(r - i - 1) * bw..(r - i) * bw]
        }
    };
    let (ra, rb) = (row(a), row(b));
    lift_run(cur, ra, rb, update);
}

/// `update(sample, before, after)` for whole runs. Eight results are finished before any of them is stored, because the
/// compiler does not vectorise the plain loop (it cannot rule out that the three runs overlap).
#[inline(always)]
fn lift_run<T: Copy>(samples: &mut [T], before: &[T], after: &[T], update: impl Fn(T, T, T) -> T) {
    let len = samples.len().min(before.len()).min(after.len());
    let (chunks, rest) = samples[..len].as_chunks_mut::<LANES>();
    let (chunks_before, rest_before) = before[..len].as_chunks::<LANES>();
    let (chunks_after, rest_after) = after[..len].as_chunks::<LANES>();
    for ((c, b), a) in chunks.iter_mut().zip(chunks_before).zip(chunks_after) {
        *c = core::array::from_fn(
            #[inline(always)]
            |k| update(c[k], b[k], a[k]),
        );
    }
    for ((c, &b), &a) in rest.iter_mut().zip(rest_before).zip(rest_after) {
        *c = update(*c, b, a);
    }
}

#[inline(always)]
fn step_97(factor: f32) -> impl Fn(f32, f32, f32) -> f32 {
    #[inline(always)]
    move |centre, before, after| centre + factor * (before + after)
}

#[inline(always)]
fn vertical_97(buf: &mut [f32], bw: usize, parity: usize) {
    let h = buf.len() / bw;
    let first_even = parity & 1;
    let first_odd = 1 - first_even;
    if h == 1 {
        if parity == 1 {
            for v in buf.iter_mut() {
                *v *= 0.5;
            }
        }
        return;
    }
    for i in (first_even..h).step_by(2) {
        buf[i * bw..(i + 1) * bw].iter_mut().for_each(|v| *v *= K);
    }
    for i in (first_odd..h).step_by(2) {
        buf[i * bw..(i + 1) * bw].iter_mut().for_each(|v| *v *= 1.0 / K);
    }
    for (first, factor) in [
        (first_even, -DELTA),
        (first_odd, -GAMMA),
        (first_even, -BETA),
        (first_odd, -ALPHA),
    ] {
        for i in (first..h).step_by(2) {
            lift_row(buf, bw, i, step_97(factor));
        }
    }
}

/// Inverse of an interleaved plane: rows first, then columns (T.800 `2D_SR`); `threads` bounds the workers of both passes.
fn inverse_2d<T: Copy + Default + Send + Sync>(
    plane: &mut [T],
    w: usize,
    h: usize,
    threads: usize,
    row_pass: impl Fn(&mut [T], &mut [T]) + Sync,
    column_pass: impl Fn(&mut [T], usize) + Sync,
) {
    let width = w.max(1);
    let band = h.div_ceil(crate::threading::resolve(threads) * 4).max(1) * width;
    crate::threading::for_each_chunk_mut(&mut plane[..w * h], band, threads, |_, rows| {
        with_avx2(|| {
            let mut halves = vec![T::default(); w];
            for row in rows.chunks_mut(width) {
                row_pass(row, &mut halves);
            }
        });
    });
    vertical_blocks(plane, w, h, threads, |buf, bw| with_avx2(|| column_pass(buf, bw)));
}

pub(crate) fn inverse_53_2d(plane: &mut [i32], w: usize, h: usize, parity: (usize, usize), threads: usize) {
    inverse_2d(
        plane,
        w,
        h,
        threads,
        #[inline(always)]
        |row, halves| inverse_53(row, parity.0, halves),
        #[inline(always)]
        |buf, bw| vertical_53(buf, bw, parity.1),
    );
}

pub(crate) fn inverse_97_2d(plane: &mut [f32], w: usize, h: usize, parity: (usize, usize), threads: usize) {
    inverse_2d(
        plane,
        w,
        h,
        threads,
        #[inline(always)]
        |row, halves| inverse_97(row, parity.0, halves),
        #[inline(always)]
        |buf, bw| vertical_97(buf, bw, parity.1),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signal(n: usize, seed: i32) -> Vec<i32> {
        (0..n as i32)
            .map(|i| (i * 37 + seed * 11 + (i * i) % 17) % 255 - 100)
            .collect()
    }

    #[test]
    fn damaged_coefficients_wrap_the_same_way_in_rows_and_columns() {
        const SIDE: usize = 7;
        let mut plane: Vec<i32> = (0..SIDE * SIDE)
            .map(|i| {
                if (i / SIDE + i % SIDE).is_multiple_of(3) {
                    i32::MIN
                } else {
                    i32::MAX
                }
            })
            .collect();
        let mut row = plane[..SIDE].to_vec();
        inverse_53(&mut row, 0, &mut [0; SIDE]);
        let mut column = plane[..SIDE].to_vec();
        vertical_53(&mut column, 1, 0);
        assert_eq!(row, column);
        inverse_53_2d(&mut plane, SIDE, SIDE, (0, 0), 1);
    }

    #[test]
    fn reversible_1d_round_trips_for_every_length_and_parity() {
        for n in 1..40 {
            for parity in 0..2 {
                let original = signal(n, n as i32);
                let mut x = original.clone();
                forward_53(&mut x, parity);
                inverse_53(&mut x, parity, &mut vec![0; n]);
                assert_eq!(x, original, "n {n} parity {parity}");
            }
        }
    }

    #[test]
    fn rows_lifted_in_halves_equal_columns_bit_for_bit() {
        for n in 1..70 {
            for parity in 0..2 {
                let row = signal(n, 5);
                let (mut whole, mut column) = (row.clone(), row.clone());
                inverse_53(&mut whole, parity, &mut vec![0; n]);
                vertical_53(&mut column, 1, parity);
                assert_eq!(whole, column, "5/3 n {n} parity {parity}");
                let row: Vec<f32> = row.iter().map(|&v| v as f32 * 0.37).collect();
                let (mut whole, mut column) = (row.clone(), row);
                inverse_97(&mut whole, parity, &mut vec![0.0; n]);
                vertical_97(&mut column, 1, parity);
                let bits = |v: &[f32]| v.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
                assert_eq!(bits(&whole), bits(&column), "9/7 n {n} parity {parity}");
            }
        }
    }

    #[test]
    fn reversible_53_of_a_constant_has_no_high_pass() {
        let mut x = vec![40; 9];
        forward_53(&mut x, 0);
        for (i, v) in x.iter().enumerate() {
            assert_eq!(*v, if i % 2 == 0 { 40 } else { 0 });
        }
    }

    #[test]
    fn irreversible_1d_round_trips_closely() {
        for n in 1..40 {
            for parity in 0..2 {
                let original: Vec<f32> = signal(n, 3).iter().map(|&v| v as f32).collect();
                let mut x = original.clone();
                forward_97(&mut x, parity);
                inverse_97(&mut x, parity, &mut vec![0.0; n]);
                for (a, b) in x.iter().zip(&original) {
                    assert!((a - b).abs() < 1e-3, "n {n} parity {parity}: {a} vs {b}");
                }
            }
        }
    }

    #[test]
    fn irreversible_97_keeps_a_constant_in_the_low_pass() {
        let mut x = vec![100.0f32; 16];
        forward_97(&mut x, 0);
        for (i, v) in x.iter().enumerate() {
            if i % 2 == 0 {
                assert!((v - 100.0).abs() < 0.05, "{v}");
            } else {
                assert!(v.abs() < 0.05, "{v}");
            }
        }
    }

    #[test]
    fn two_dimensional_transforms_round_trip() {
        for (w, h) in [(1usize, 1usize), (1, 7), (7, 1), (8, 8), (13, 9), (2, 3)] {
            for parity in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let original = signal(w * h, (w + h) as i32);
                let mut plane = original.clone();
                forward_53_2d(&mut plane, w, h, parity);
                inverse_53_2d(&mut plane, w, h, parity, 2);
                assert_eq!(plane, original, "{w}x{h} parity {parity:?}");
                let floats: Vec<f32> = original.iter().map(|&v| v as f32).collect();
                let mut plane = floats.clone();
                forward_97_2d(&mut plane, w, h, parity);
                inverse_97_2d(&mut plane, w, h, parity, 2);
                for (a, b) in plane.iter().zip(&floats) {
                    assert!((a - b).abs() < 5e-3, "{w}x{h} parity {parity:?}");
                }
            }
        }
    }

    #[test]
    fn interleave_undoes_deinterleave() {
        for (w, h) in [(1usize, 1usize), (5, 4), (4, 5), (9, 9)] {
            for parity in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let plane = signal(w * h, 1);
                let [ll, hl, lh, hh] = deinterleave(&plane, w, h, parity);
                assert_eq!(interleave(w, h, parity, &ll.data, &hl.data, &lh.data, &hh.data), plane);
            }
        }
    }
}
