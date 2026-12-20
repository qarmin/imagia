//! Rate distortion optimised quantisation of the AC coefficients of one block (the idea of mozjpeg's trellis).
use super::enc::nbits;
#[cfg(not(feature = "std"))]
use crate::fmath::FloatMath;

/// Price of one bit in units of the squared quantiser step of the coefficient.
const LAMBDA: f64 = 0.12;
const COEFFICIENTS: usize = 64;
const END_OF_BLOCK: usize = 0x00;
const ZERO_RUN_16: usize = 0xF0;
const RUN_LIMIT: usize = 16;
const UNSEEN_CODE_BITS: f64 = 14.0;
/// DCT output of the encoder is scaled by this factor.
const DCT_SCALE: f64 = 8.0;

/// Code lengths per AC symbol of a table described by `bits` (counts per length) and `values`.
pub(super) fn code_lengths(bits: &[u8; 16], values: &[u8]) -> [f64; 256] {
    let mut lengths = [UNSEEN_CODE_BITS; 256];
    let mut next = values.iter();
    for (length, &count) in bits.iter().enumerate() {
        for _ in 0..count {
            if let Some(&symbol) = next.next() {
                lengths[usize::from(symbol)] = (length + 1) as f64;
            }
        }
    }
    lengths
}

/// Re-chooses the AC levels of `levels` (zigzag order, signed, DC untouched) from the unquantised coefficients `raw`
/// (zigzag order, scaled by 8) and the quantiser `steps` (zigzag order) with the code lengths `lens`.
pub(super) fn optimise(
    levels: &mut [i16; COEFFICIENTS],
    raw: &[i16; COEFFICIENTS],
    steps: &[u16; COEFFICIENTS],
    lens: &[f64; 256],
) {
    let value = |k: usize| f64::from(raw[k].unsigned_abs()) / DCT_SCALE;
    let step = |k: usize| f64::from(steps[k]);
    let mut zero_cost = [0.0_f64; COEFFICIENTS + 1];
    for k in 1..COEFFICIENTS {
        zero_cost[k + 1] = zero_cost[k] + value(k) * value(k) / (step(k) * step(k));
    }
    let zeros_between = |from: usize, to: usize| zero_cost[to] - zero_cost[from + 1];
    let run_bits = |run: usize, size: usize| {
        let full = run / RUN_LIMIT;
        full as f64 * lens[ZERO_RUN_16] + lens[((run % RUN_LIMIT) << 4) | size] + size as f64
    };

    // Costs are in units of the squared step: distortion of a coefficient is (value / step - level)^2.
    let mut best = [f64::INFINITY; COEFFICIENTS];
    let mut from = [0_usize; COEFFICIENTS];
    let mut chosen = [0_i32; COEFFICIENTS];
    best[0] = 0.0;
    for k in 1..COEFFICIENTS {
        let x = value(k) / step(k);
        let rounded = (x + 0.5).floor() as i32;
        if rounded == 0 {
            continue;
        }
        for level in [rounded, rounded - 1] {
            if level == 0 {
                continue;
            }
            let size = nbits(level) as usize;
            let distortion = (x - f64::from(level)).powi(2);
            for j in 0..k {
                if !best[j].is_finite() {
                    continue;
                }
                let cost = best[j] + zeros_between(j, k) + distortion + LAMBDA * run_bits(k - j - 1, size);
                if cost < best[k] {
                    best[k] = cost;
                    from[k] = j;
                    chosen[k] = level;
                }
            }
        }
    }
    let mut last = 0;
    let mut total = f64::INFINITY;
    for j in 0..COEFFICIENTS {
        if !best[j].is_finite() {
            continue;
        }
        let end = if j == COEFFICIENTS - 1 {
            0.0
        } else {
            LAMBDA * lens[END_OF_BLOCK]
        };
        let cost = best[j] + zeros_between(j, COEFFICIENTS) + end;
        if cost < total {
            total = cost;
            last = j;
        }
    }
    for level in &mut levels[1..] {
        *level = 0;
    }
    let mut at = last;
    while at > 0 {
        let sign = if raw[at] < 0 { -1 } else { 1 };
        levels[at] = (chosen[at] * sign) as i16;
        at = from[at];
    }
}
