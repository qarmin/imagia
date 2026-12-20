//! Bit costs of coefficient tokens for the token probabilities in use, and the choice of levels of a block priced with them.

use crate::prelude::*;

use super::super::common::*;
use super::super::arithmetic_encoder::tree_decisions;

const QUANT_LAMBDA: f64 = 0.07;
const MAX_PRICED_LEVEL: usize = 67;
const SIGN_BITS: f64 = 1.0;
/// The context of the first token of a block: the real one depends on the neighbours, which the quantiser must not see
/// (the reconstruction and the writer have to choose the same levels).
const FIRST_CONTEXT: usize = 1;
const CONTEXTS: usize = 3;
const BANDS: usize = 8;
const PLANES: usize = 4;

type Costs = [[[[f64; MAX_PRICED_LEVEL + 1]; 2]; CONTEXTS]; BANDS];

pub(super) struct RateModel {
    /// `level[plane][band][context][after_zero][level]`: token, extra bits and sign.
    level: Box<[Costs; PLANES]>,
    /// `end[plane][band][context]`.
    end: [[[f64; CONTEXTS]; BANDS]; PLANES],
}

fn tree_bits(probs: &[u8], value: i8, start: usize) -> f64 {
    tree_decisions(&DCT_TOKEN_TREE, value, start)
        .into_iter()
        .map(|(bit, index)| {
            let p = f64::from(probs[index]) / 256.0;
            -if bit { 1.0 - p } else { p }.log2()
        })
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
        for plane in 0..PLANES {
            for band in 0..BANDS {
                for ctx in 0..CONTEXTS {
                    let p = &probs[plane][band][ctx];
                    model.end[plane][band][ctx] = tree_bits(p, DCT_EOB, 0);
                    for (skip, start) in [(0, 0), (1, 2)] {
                        let costs = &mut model.level[plane][band][ctx][skip];
                        costs[0] = tree_bits(p, DCT_0, start);
                        for level in 1..=MAX_PRICED_LEVEL {
                            let token = if level <= 4 { level as i8 } else { category_of(level) };
                            let extra = if level <= 4 { 0.0 } else { extra_bits(token) };
                            costs[level] = tree_bits(p, token, start) + extra + SIGN_BITS;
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

    /// Bits of the levels of one block (natural order), with the first token in `FIRST_CONTEXT`.
    pub(super) fn block_bits(&self, plane: Plane, levels: &[i32], first: usize) -> f64 {
        let plane = plane as usize;
        let scan = |p: usize| levels[usize::from(ZIGZAG[p])];
        let Some(last) = (first..16).rev().find(|&p| scan(p) != 0) else {
            return self.end_bits(plane, first, FIRST_CONTEXT);
        };
        let mut ctx = FIRST_CONTEXT;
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

    /// Levels of a block (natural order) chosen by a search over the last non-zero level and the choice between the
    /// rounded level and the one below it; scan positions below `first` stay zero.
    pub(super) fn quantise(&self, plane: Plane, block: &[i32; 16], dc_step: i32, ac_step: i32, first: usize) -> [i32; 16] {
        let plane = plane as usize;
        let scan = |p: usize| usize::from(ZIGZAG[p]);
        let step = |p: usize| f64::from(if scan(p) == 0 { dc_step } else { ac_step });
        let value = |p: usize| f64::from(block[scan(p)].unsigned_abs()) / step(p);
        let mut zero_cost = [0.0_f64; 17];
        // Bits of a zero after another zero, summed over positions.
        let mut zero_bits = [0.0_f64; 17];
        for p in first..16 {
            zero_cost[p + 1] = zero_cost[p] + value(p).powi(2);
            zero_bits[p + 1] = zero_bits[p] + self.level_bits(plane, p, 0, true, 0);
        }
        // State (position + 1, class of the last level: 0 = level 1, 1 = larger); `first` stands for no level yet,
        // which is kept in class 0 and priced with FIRST_CONTEXT.
        let mut best = [[f64::INFINITY; 2]; 17];
        let mut from = [[(0_usize, 0_usize); 2]; 17];
        let mut chosen = [[0_i32; 2]; 17];
        best[first][0] = 0.0;
        let class_ctx = |j: usize, class: usize| if j == first { FIRST_CONTEXT } else { class + 1 };
        for p in first..16 {
            let x = value(p);
            let rounded = (x + 0.5).floor() as i32;
            for level in [rounded, rounded - 1] {
                if level < 1 {
                    continue;
                }
                let distortion = (x - f64::from(level)).powi(2);
                let class = usize::from(level > 1);
                for j in first..=p {
                    for prev in 0..2 {
                        if !best[j][prev].is_finite() {
                            continue;
                        }
                        let ctx = class_ctx(j, prev);
                        let bits = if p == j {
                            self.level_bits(plane, p, ctx, false, level as u32)
                        } else {
                            self.level_bits(plane, j, ctx, false, 0)
                                + (zero_bits[p] - zero_bits[j + 1])
                                + self.level_bits(plane, p, 0, true, level as u32)
                        };
                        let cost = best[j][prev] + (zero_cost[p] - zero_cost[j]) + distortion + QUANT_LAMBDA * bits;
                        if cost < best[p + 1][class] {
                            best[p + 1][class] = cost;
                            from[p + 1][class] = (j, prev);
                            chosen[p + 1][class] = level;
                        }
                    }
                }
            }
        }
        let mut end_state = (first, 0);
        let mut total = f64::INFINITY;
        for j in first..=16 {
            for class in 0..2 {
                if !best[j][class].is_finite() {
                    continue;
                }
                let end = if j == 16 {
                    0.0
                } else {
                    QUANT_LAMBDA * self.end_bits(plane, j, class_ctx(j, class))
                };
                let cost = best[j][class] + (zero_cost[16] - zero_cost[j]) + end;
                if cost < total {
                    total = cost;
                    end_state = (j, class);
                }
            }
        }
        let mut out = [0_i32; 16];
        let (mut at, mut class) = end_state;
        while at > first {
            let p = at - 1;
            out[scan(p)] = chosen[at][class] * block[scan(p)].signum();
            (at, class) = from[at][class];
        }
        out
    }
}
