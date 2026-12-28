//! Bit costs of coefficient tokens for the token probabilities in use, and the choice of levels of a block priced with them.

use crate::prelude::*;

use super::super::common::*;
use super::super::arithmetic_encoder::tree_decisions;

/// Squared steps that one bit is worth, by the `Plane` values; the best values of a sweep over photos and drawings. The
/// steps of chroma are finer and an error in it weighs more in RGB.
const QUANT_LAMBDA: [f64; PLANES] = [0.09, 0.07, 0.055, 0.09];
const MAX_PRICED_LEVEL: usize = 67;
const SIGN_BITS: f64 = 1.0;
const CONTEXTS: usize = 3;
const BANDS: usize = 8;
const PLANES: usize = 4;

type Costs = [[[[f64; MAX_PRICED_LEVEL + 1]; 2]; CONTEXTS]; BANDS];

/// Quantiser steps of a block type.
#[derive(Clone, Copy)]
pub(super) struct Steps {
    pub(super) dc: i16,
    pub(super) ac: i16,
}

pub(super) struct RateModel {
    /// `level[plane][band][context][after_zero][level]`: token, extra bits and sign.
    level: Box<[Costs; PLANES]>,
    /// `end[plane][band][context]`.
    end: [[[f64; CONTEXTS]; BANDS]; PLANES],
}

/// Bits of a decision with a probability of `p / 256` for zero, as `[p][bit]`.
type DecisionBits = [[f64; 2]; 256];

fn decision_bits() -> DecisionBits {
    core::array::from_fn(|p| {
        let p = p as f64 / 256.0;
        [-p.log2(), -(1.0 - p).log2()]
    })
}

fn tree_bits(bits: &DecisionBits, probs: &[u8], value: i8, start: usize) -> f64 {
    tree_decisions(&DCT_TOKEN_TREE, value, start)
        .map(|(bit, index)| bits[usize::from(probs[index])][usize::from(bit)])
        .sum()
}

fn extra_bits(category: i8) -> f64 {
    PROB_DCT_CAT[(category - DCT_CAT1) as usize].iter().take_while(|&&p| p != 0).count() as f64
}

fn category_of(level: usize) -> i8 {
    match level {
        5..=6 => DCT_CAT1,
        7..=10 => DCT_CAT2,
        11..=18 => DCT_CAT3,
        19..=34 => DCT_CAT4,
        35..=66 => DCT_CAT5,
        _ => DCT_CAT6,
    }
}

impl RateModel {
    pub(super) fn new(probs: &TokenProbTables) -> Self {
        let mut model = Self {
            level: Box::new([[[[[0.0; MAX_PRICED_LEVEL + 1]; 2]; CONTEXTS]; BANDS]; PLANES]),
            end: [[[0.0; CONTEXTS]; BANDS]; PLANES],
        };
        let bits = decision_bits();
        for plane in 0..PLANES {
            for band in 0..BANDS {
                for ctx in 0..CONTEXTS {
                    let p = &probs[plane][band][ctx];
                    model.end[plane][band][ctx] = tree_bits(&bits, p, DCT_EOB, 0);
                    for (skip, start) in [(0, 0), (1, 2)] {
                        let costs = &mut model.level[plane][band][ctx][skip];
                        // DCT_0 to DCT_4 are the levels themselves
                        let token: [f64; DCT_EOB as usize] =
                            core::array::from_fn(|token| tree_bits(&bits, p, token as i8, start));
                        costs[0] = token[0];
                        for level in 1..=4 {
                            costs[level] = token[level] + SIGN_BITS;
                        }
                        for level in 5..=MAX_PRICED_LEVEL {
                            let category = category_of(level);
                            costs[level] = token[category as usize] + extra_bits(category) + SIGN_BITS;
                        }
                    }
                }
            }
        }
        model
    }

    fn level_bits(&self, plane: usize, position: usize, ctx: usize, after_zero: bool, level: u32) -> f64 {
        let band = usize::from(COEFF_BANDS[position]);
        self.level[plane][band][ctx][usize::from(after_zero)][(level as usize).min(MAX_PRICED_LEVEL)]
    }

    fn end_bits(&self, plane: usize, position: usize, ctx: usize) -> f64 {
        self.end[plane][usize::from(COEFF_BANDS[position])][ctx]
    }

    /// Bits of the levels of one block (natural order); `context` is the one of the first token.
    pub(super) fn block_bits(&self, plane: Plane, levels: &[i32; 16], first: usize, context: usize) -> f64 {
        let plane = plane as usize;
        let scan = |p: usize| levels[usize::from(ZIGZAG[p])];
        let Some(last) = (first..16).rev().find(|&p| scan(p) != 0) else {
            return self.end_bits(plane, first, context);
        };
        let mut ctx = context;
        let mut after_zero = false;
        let mut bits = 0.0;
        for p in first..=last {
            let level = scan(p).unsigned_abs();
            bits += self.level_bits(plane, p, ctx, after_zero, level);
            ctx = level.min(2) as usize;
            after_zero = level == 0;
        }
        if last < 15 {
            bits += self.end_bits(plane, last + 1, ctx);
        }
        bits
    }

    /// Levels of a block (natural order) chosen by a search over the last non-zero level and, for every coefficient,
    /// zero, the rounded level and the one below it; scan positions below `first` stay zero.
    pub(super) fn quantise(&self, plane: Plane, block: &[i32; 16], steps: Steps, first: usize, context: usize) -> [i32; 16] {
        /// Magnitudes in steps below this round to no level.
        const HALF: f64 = 0.5;
        const NO_STATE: usize = usize::MAX;

        let plane = plane as usize;
        let lambda = QUANT_LAMBDA[plane];
        let mut out = [0_i32; 16];
        let step = |at: usize| i32::from(if at == 0 { steps.dc } else { steps.ac });
        // most trials of a coarse quantiser end here
        if (first..16).all(|at| 2 * block[at].abs() < step(at)) {
            return out;
        }
        let mut value = [0.0_f64; 16];
        for (p, &at) in ZIGZAG.iter().enumerate().skip(first) {
            let at = usize::from(at);
            value[p] = f64::from(block[at].abs()) / f64::from(step(at));
        }
        let Some(last) = value.iter().rposition(|&x| x >= HALF) else {
            return out;
        };

        // Costs against a block without levels, so that coefficients left at zero add nothing. A state is the context
        // for the next token: the class of the last level, 0 after a zero.
        let mut cost = [f64::INFINITY; CONTEXTS];
        cost[context] = 0.0;
        let mut from = [[NO_STATE; CONTEXTS]; 16];
        let mut chosen = [[0_i32; CONTEXTS]; 16];
        let mut best = (lambda * self.end[plane][usize::from(COEFF_BANDS[first])][context], NO_STATE, 0);
        for p in first..=last {
            let x = value[p];
            let costs = &self.level[plane][usize::from(COEFF_BANDS[p])];
            let mut next = [f64::INFINITY; CONTEXTS];
            let rounded = (x + HALF) as i32;
            for level in [0, rounded - 1, rounded] {
                if level < 0 || (level == 0 && next[0].is_finite()) {
                    continue;
                }
                let gain = f64::from(level) * (f64::from(level) - 2.0 * x);
                let class = level.min(2) as usize;
                for (state, &before) in cost.iter().enumerate() {
                    if before == f64::INFINITY {
                        continue;
                    }
                    let after_zero = usize::from(state == 0 && p > first);
                    let bits = costs[state][after_zero][(level as usize).min(MAX_PRICED_LEVEL)];
                    let total = before + gain + lambda * bits;
                    if total < next[class] {
                        next[class] = total;
                        from[p][class] = state;
                        chosen[p][class] = level;
                    }
                }
            }
            cost = next;
            for class in 1..CONTEXTS {
                let end = if p == 15 { 0.0 } else { lambda * self.end[plane][usize::from(COEFF_BANDS[p + 1])][class] };
                if cost[class] + end < best.0 {
                    best = (cost[class] + end, p, class);
                }
            }
        }
        let (_, end, mut class) = best;
        if end == NO_STATE {
            return out;
        }
        for p in (first..=end).rev() {
            let at = usize::from(ZIGZAG[p]);
            out[at] = chosen[p][class] * block[at].signum();
            class = from[p][class];
        }
        out
    }
}
