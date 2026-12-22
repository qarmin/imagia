//! Token statistics of a first pass and the probabilities fitted to them.

use crate::prelude::*;

use super::super::arithmetic_encoder::{ArithmeticEncoder, tree_decisions};
use super::super::common::*;

const PROBABILITY_SCALE: f64 = 256.0;
const UPDATE_FLAG_BITS: f64 = 8.0;

pub(super) struct TokenStats {
    counts: Box<[[[[[u32; 2]; NUM_DCT_TOKENS - 1]; 3]; 8]; 4]>,
}

impl TokenStats {
    pub(super) fn new() -> Self {
        Self {
            counts: Box::new([[[[[0; 2]; NUM_DCT_TOKENS - 1]; 3]; 8]; 4]),
        }
    }

    fn bits(counts: [u32; 2], prob: u8) -> f64 {
        let p = f64::from(prob) / PROBABILITY_SCALE;
        -f64::from(counts[0]) * p.log2() - f64::from(counts[1]) * (1.0 - p).log2()
    }

    /// The probabilities worth sending: the default ones where the saving does not pay for the update.
    pub(super) fn fitted(&self) -> TokenProbTables {
        let mut probs = COEFF_PROBS;
        for (i, plane) in self.counts.iter().enumerate() {
            for (j, band) in plane.iter().enumerate() {
                for (k, context) in band.iter().enumerate() {
                    for (l, &counts) in context.iter().enumerate() {
                        let total = counts[0] + counts[1];
                        if total == 0 {
                            continue;
                        }
                        let old = COEFF_PROBS[i][j][k][l];
                        let new = (f64::from(counts[0]) * PROBABILITY_SCALE / f64::from(total))
                            .round()
                            .clamp(1.0, 255.0) as u8;
                        let update = f64::from(COEFF_UPDATE_PROBS[i][j][k][l]) / PROBABILITY_SCALE;
                        let flag_extra = update.log2() - (1.0 - update).log2();
                        let saving = Self::bits(counts, old) - Self::bits(counts, new);
                        if saving > UPDATE_FLAG_BITS + flag_extra {
                            probs[i][j][k][l] = new;
                        }
                    }
                }
            }
        }
        probs
    }
}

pub(super) fn put_token(
    encoder: &mut ArithmeticEncoder,
    stats: &mut Option<TokenStats>,
    place: (usize, usize, usize),
    probs: &[u8],
    value: i8,
    start: usize,
) {
    match stats {
        Some(stats) => {
            for (bit, index) in tree_decisions(&DCT_TOKEN_TREE, value, start) {
                stats.counts[place.0][place.1][place.2][index][usize::from(bit)] += 1;
            }
        }
        None => encoder.write_with_tree_start_index(&DCT_TOKEN_TREE, probs, value, start),
    }
}
