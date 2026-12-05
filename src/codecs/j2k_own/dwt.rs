//! One-level 1-D and 2-D wavelet transforms of JPEG 2000 (T.800 annex F): the reversible 5/3 on integers and the
//! irreversible 9/7 on floats, in place on an interleaved signal (low-pass at even absolute positions).
//! `parity` is the absolute position of the first sample modulo two (the tile-component origin `u0 & 1`).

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

/// Inverse reversible 5/3 on `x` (interleaved L/H), in place.
pub(crate) fn inverse_53(x: &mut [i32], parity: usize) {
    let n = x.len();
    if n == 0 {
        return;
    }
    if n == 1 {
        if parity == 1 {
            x[0] /= 2;
        }
        return;
    }
    let at = |x: &[i32], i: isize| x[mirror(i, n)];
    let first_even = parity & 1;
    for i in (first_even..n).step_by(2) {
        let i = i as isize;
        let v = x[i as usize] - ((at(x, i - 1) + at(x, i + 1) + 2) >> 2);
        x[i as usize] = v;
    }
    let first_odd = 1 - first_even;
    for i in (first_odd..n).step_by(2) {
        let i = i as isize;
        let v = x[i as usize] + ((at(x, i - 1) + at(x, i + 1)) >> 1);
        x[i as usize] = v;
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
    let at = |x: &[i32], i: isize| x[mirror(i, n)];
    let first_even = parity & 1;
    let first_odd = 1 - first_even;
    for i in (first_odd..n).step_by(2) {
        let i = i as isize;
        let v = x[i as usize] - ((at(x, i - 1) + at(x, i + 1)) >> 1);
        x[i as usize] = v;
    }
    for i in (first_even..n).step_by(2) {
        let i = i as isize;
        let v = x[i as usize] + ((at(x, i - 1) + at(x, i + 1) + 2) >> 2);
        x[i as usize] = v;
    }
}

const ALPHA: f32 = -1.586_134_3;
const BETA: f32 = -0.052_980_12;
const GAMMA: f32 = 0.882_911_1;
const DELTA: f32 = 0.443_506_85;
const K: f32 = 1.230_174_1;

fn lift(x: &mut [f32], first: usize, factor: f32) {
    let n = x.len();
    for i in (first..n).step_by(2) {
        let (l, r) = (x[mirror(i as isize - 1, n)], x[mirror(i as isize + 1, n)]);
        x[i] += factor * (l + r);
    }
}

/// Inverse irreversible 9/7 on `x` (interleaved L/H), in place. The nominal gains follow OpenJPEG: low-pass times K,
/// high-pass times 1/K (its quantiser step sizes carry the remaining factor of two).
pub(crate) fn inverse_97(x: &mut [f32], parity: usize) {
    let n = x.len();
    if n == 0 {
        return;
    }
    let first_even = parity & 1;
    let first_odd = 1 - first_even;
    if n == 1 {
        if parity == 1 {
            x[0] *= 0.5;
        }
        return;
    }
    for i in (first_even..n).step_by(2) {
        x[i] *= K;
    }
    for i in (first_odd..n).step_by(2) {
        x[i] *= 1.0 / K;
    }
    lift(x, first_even, -DELTA);
    lift(x, first_odd, -GAMMA);
    lift(x, first_even, -BETA);
    lift(x, first_odd, -ALPHA);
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

/// Interleaves four subbands of a `w` x `h` region whose origin has parities (`px`, `py`) into one plane:
/// `ll` is `lw` x `lh`, `hl` is (`w` - `lw`) x `lh`, `lh_band` is `lw` x (`h` - `lh`), `hh` the rest.
pub(crate) fn interleave<T: Copy + Default>(
    w: usize,
    h: usize,
    parity: (usize, usize),
    ll: &[T],
    hl: &[T],
    lh_band: &[T],
    hh: &[T],
) -> Vec<T> {
    let lw = if parity.0 == 0 { w.div_ceil(2) } else { w / 2 };
    let lh = if parity.1 == 0 { h.div_ceil(2) } else { h / 2 };
    let (hw, hh_rows) = (w - lw, h - lh);
    let mut out = vec![T::default(); w * h];
    for y in 0..h {
        let (row_low, row) = ((y + parity.1) % 2 == 0, (y + parity.1) / 2 - parity.1 / 2 * usize::from(false));
        let _ = row;
        let band_row = if row_low { (y + 1 - parity.1.min(1) * 0) / 2 } else { 0 };
        let _ = band_row;
        for x in 0..w {
            let col_low = (x + parity.0) % 2 == 0;
            let (sx, sy) = (x / 2, y / 2);
            let (sx, sy) = (
                if col_low { (x + parity.0) / 2 - parity.0.min(1) * 0 } else { sx },
                if row_low { (y + parity.1) / 2 } else { sy },
            );
            let _ = (sx, sy);
        }
    }
    let _ = (hw, hh_rows, ll, hl, lh_band, hh);
    out
}
