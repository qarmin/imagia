//! Learns the MA tree of lossless streams: splits are added greedily, the one that saves the most bits first, estimated by the entropy of the residual tokens of a sample of the pixels.

use alloc::collections::BinaryHeap;

use super::{
    cluster::{COST_STEPS, WeightedLog},
    entropy::{extra_bits_of, hybrid, pack_signed},
    modular::{Channel, Tree},
    walk::Walk,
};
use crate::{
    codecs::jxl_dec::modular::predictor::{Predictor, predict},
    prelude::*,
};

const PREDICTORS: [Predictor; 7] = [
    Predictor::SelfCorrecting,
    Predictor::Gradient,
    Predictor::West,
    Predictor::North,
    Predictor::Select,
    Predictor::AvgWestAndNorth,
    Predictor::Zero,
];
/// Predictors a split is judged by: the best ones of the node before the split.
const SPLIT_PREDICTORS: usize = 2;
/// Properties by their number in the specification; those from 18 look at the previous channel (absolute and signed difference to its gradient).
const PROPERTIES: [u32; 17] = [0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 18, 19];
const STEPS: i64 = COST_STEPS as i64;
const TOKENS: usize = 80;
/// Samples the tree is learned from: this part of the picture within these limits.
const SAMPLED_PART: u64 = 48;
const SAMPLE_LIMITS: (u64, u64) = (1 << 16, 1 << 18);
const THRESHOLD_SAMPLES: usize = 1 << 13;
const QUANTILES: usize = 24;
pub(super) const MAX_LEAVES: usize = 256;
/// Bits a symbol adds to the description of a distribution, and a split to that of the tree and the codes.
const SYMBOL_BITS: i64 = 4;
const SPLIT_BITS: i64 = 30;
/// Least share of the description costs that counts when only some pixels are sampled, against splits that fit noise.
const LEAST_COST_SHARE: (u64, u64) = (1, 4);

/// `n * log2(n)` in [`COST_STEPS`], so that rounding errors decide nothing.
struct Logs(Vec<i64>);

impl Logs {
    fn new(largest: usize) -> Self {
        Self(
            (0..=largest as u64)
                .map(|n| (WeightedLog::exact(n) * COST_STEPS).round() as i64)
                .collect(),
        )
    }
}

struct Samples {
    /// Bucket of every property in [`PROPERTIES`]: the number of thresholds below the value.
    buckets: Vec<[u8; PROPERTIES.len()]>,
    tokens: Vec<Tokens>,
    thresholds: Vec<Vec<i32>>,
}

fn thresholds_of(values: &[Values], property: usize) -> Vec<i32> {
    let step = values.len().div_ceil(THRESHOLD_SAMPLES).max(1);
    let mut sorted: Vec<i32> = values.iter().step_by(step).map(|v| v[property]).collect();
    sorted.sort_unstable();
    let (Some(&low), Some(&high)) = (sorted.first(), sorted.last()) else {
        return Vec::new();
    };
    let quantiles = (1..QUANTILES).map(|q| sorted[q * sorted.len() / QUANTILES]);
    let powers = (0..12).map(|k| (1i32 << k) - 1).flat_map(|v| [v, -v - 1]);
    let mut out: Vec<i32> = quantiles.chain(powers).filter(|&t| t >= low && t < high).collect();
    out.sort_unstable();
    out.dedup();
    out
}

type Values = [i32; PROPERTIES.len()];
type Tokens = [u8; PREDICTORS.len()];

/// Property values and tokens of the samples of a stream, or of `wanted` in `total` of them.
fn sampled(channels: &[Channel], wanted: u64, total: u64) -> (Vec<Values>, Vec<Tokens>) {
    let own: usize = channels.iter().map(|c| c.data.len()).sum();
    let room = own.min((own as u64 * wanted / total.max(1)) as usize * 9 / 8);
    let (mut values, mut tokens) = (Vec::with_capacity(room), Vec::with_capacity(room));
    let mut random = 0x9E37_79B9_u32;
    for index in 0..channels.len() {
        Walk::new(channels, index, true).run(|sample| {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            if total > wanted && (u64::from(random) * total) >> 32 >= wanted {
                return;
            }
            values.push(PROPERTIES.map(|p| sample.property(p)));
            tokens.push(PREDICTORS.map(|p| {
                let residual = sample
                    .value
                    .wrapping_sub(predict(p, &sample.around, sample.weighted.as_ref()));
                hybrid(pack_signed(residual)).0 as u8
            }));
        });
    }
    (values, tokens)
}

impl Samples {
    fn gather(streams: &[Vec<Channel>], wanted: u64, total: u64, threads: usize) -> Self {
        let parts = crate::threading::map_parallel(streams, threads, |channels| sampled(channels, wanted, total));
        let mut values = Vec::with_capacity(parts.iter().map(|p| p.0.len()).sum());
        let mut tokens = Vec::with_capacity(values.capacity());
        for (more_values, more_tokens) in parts {
            values.extend(more_values);
            tokens.extend(more_tokens);
        }
        let thresholds: Vec<Vec<i32>> = (0..PROPERTIES.len()).map(|p| thresholds_of(&values, p)).collect();
        let buckets = values
            .iter()
            .map(|v| core::array::from_fn(|p| thresholds[p].partition_point(|&t| t < v[p]) as u8))
            .collect();
        Self {
            buckets,
            tokens,
            thresholds,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Split {
    gain: i64,
    property: usize,
    threshold: usize,
}

enum Growing {
    Leaf(Predictor),
    Split { split: Split, above: usize, below: usize },
}

/// Counts of the tokens of some samples, with the sums their cost is made of.
#[derive(Clone)]
struct Histogram {
    counts: [u32; TOKENS],
    total: usize,
    weighted: i64,
    /// Extra bits and descriptions of the symbols, in [`COST_STEPS`].
    rest: i64,
}

impl Histogram {
    const EMPTY: Self = Self {
        counts: [0; TOKENS],
        total: 0,
        weighted: 0,
        rest: 0,
    };
}

struct Examined {
    predictor: Predictor,
    cost: i64,
    split: Option<Split>,
}

struct Learner<'a> {
    samples: &'a Samples,
    logs: Logs,
    symbol_cost: i64,
    split_cost: i64,
}

impl Learner<'_> {
    fn change(&self, histogram: &mut Histogram, token: usize, count: u32) {
        let old = histogram.counts[token];
        histogram.counts[token] = count;
        histogram.total = histogram.total + count as usize - old as usize;
        histogram.weighted += self.logs.0[count as usize] - self.logs.0[old as usize];
        histogram.rest += (i64::from(count) - i64::from(old)) * i64::from(extra_bits_of(token as u32)) * STEPS
            + (i64::from(count > 0) - i64::from(old > 0)) * self.symbol_cost;
    }

    fn cost(&self, histogram: &Histogram) -> i64 {
        self.logs.0[histogram.total] - histogram.weighted + histogram.rest
    }

    /// The best predictor for the samples `of` and the split that saves the most.
    fn examine(&self, of: &[u32]) -> Examined {
        let mut counts = [[0u32; TOKENS]; PREDICTORS.len()];
        for &i in of {
            for (counts, &token) in counts.iter_mut().zip(&self.samples.tokens[i as usize]) {
                counts[usize::from(token)] += 1;
            }
        }
        let whole = counts.map(|counts| {
            let mut histogram = Histogram::EMPTY;
            for (token, &count) in counts.iter().enumerate().filter(|&(_, &count)| count > 0) {
                self.change(&mut histogram, token, count);
            }
            histogram
        });
        let mut ranking: Vec<(i64, usize)> = whole.iter().enumerate().map(|(p, h)| (self.cost(h), p)).collect();
        ranking.sort_unstable();
        let (best_cost, best) = ranking[0];
        let predictor = PREDICTORS[best];
        if best_cost <= self.split_cost {
            return Examined {
                predictor,
                cost: best_cost,
                split: None,
            };
        }
        let judges: [usize; SPLIT_PREDICTORS] = core::array::from_fn(|k| ranking[k].1);
        let used = judges
            .iter()
            .filter_map(|&p| whole[p].counts.iter().rposition(|&c| c > 0))
            .max()
            .map_or(0, |last| last + 1);
        let mut found: Option<Split> = None;
        // counts by bucket, judge and token
        let mut parts: Vec<u32> = Vec::new();
        let bucket_len = SPLIT_PREDICTORS * used;
        for (property, thresholds) in self.samples.thresholds.iter().enumerate() {
            if thresholds.is_empty() {
                continue;
            }
            parts.clear();
            parts.resize((thresholds.len() + 1) * bucket_len, 0);
            for &i in of {
                let bucket = usize::from(self.samples.buckets[i as usize][property]);
                let part = &mut parts[bucket * bucket_len..][..bucket_len];
                let tokens = &self.samples.tokens[i as usize];
                for (counts, &judge) in part.chunks_exact_mut(used).zip(&judges) {
                    counts[usize::from(tokens[judge])] += 1;
                }
            }
            let mut below = [Histogram::EMPTY; SPLIT_PREDICTORS];
            let mut above = judges.map(|p| whole[p].clone());
            for (threshold, part) in parts.chunks_exact(bucket_len).take(thresholds.len()).enumerate() {
                let before = below[0].total;
                for ((below, above), part) in below.iter_mut().zip(&mut above).zip(part.chunks_exact(used)) {
                    for (token, &count) in part.iter().enumerate().filter(|&(_, &count)| count > 0) {
                        self.change(below, token, below.counts[token] + count);
                        self.change(above, token, above.counts[token] - count);
                    }
                }
                if below[0].total == before {
                    continue;
                }
                let cheapest = |side: &[Histogram]| side.iter().map(|h| self.cost(h)).min().expect("a predictor");
                let gain = best_cost - cheapest(&below) - cheapest(&above) - self.split_cost;
                if gain > found.map_or(0, |f| f.gain) {
                    found = Some(Split {
                        gain,
                        property,
                        threshold,
                    });
                }
            }
        }
        Examined {
            predictor,
            cost: best_cost,
            split: found,
        }
    }
}

fn grown(nodes: &[Growing], at: usize, thresholds: &[Vec<i32>]) -> Tree {
    match nodes[at] {
        Growing::Leaf(predictor) => Tree::Leaf(predictor, 0),
        Growing::Split { split, above, below } => Tree::Split {
            property: PROPERTIES[split.property],
            value: thresholds[split.property][split.threshold],
            above: Box::new(grown(nodes, above, thresholds)),
            below: Box::new(grown(nodes, below, thresholds)),
        },
    }
}

pub(super) struct Learned {
    pub tree: Tree,
    /// Estimated size of all samples coded with the tree.
    pub bits: u64,
}

/// The tree for `streams` (each the channels of one modular stream), parts of a picture of `pixels` samples.
pub(super) fn learn(streams: &[Vec<Channel>], pixels: u64, threads: usize) -> Learned {
    let seen = streams.iter().flatten().map(|c| c.data.len() as u64).sum();
    let whole = pixels.max(seen);
    let wanted = (whole / SAMPLED_PART).clamp(SAMPLE_LIMITS.0, SAMPLE_LIMITS.1);
    let samples = Samples::gather(streams, wanted, seen, threads);
    let count = samples.tokens.len() as u64;
    if count == 0 {
        return Learned {
            tree: Tree::Leaf(Predictor::Zero, 0),
            bits: 0,
        };
    }
    let share = |bits: i64| {
        let steps = bits * STEPS;
        let (least, of) = LEAST_COST_SHARE;
        (steps * count as i64 / whole as i64).max(steps * least as i64 / of as i64)
    };
    let learner = Learner {
        samples: &samples,
        logs: Logs::new(count as usize),
        symbol_cost: share(SYMBOL_BITS),
        split_cost: share(SPLIT_BITS),
    };
    let all: Vec<u32> = (0..count as u32).collect();
    let Examined {
        predictor,
        mut cost,
        split,
    } = learner.examine(&all);
    let mut nodes = vec![Growing::Leaf(predictor)];
    let mut members = vec![all];
    let mut open: BinaryHeap<(Split, core::cmp::Reverse<usize>)> = BinaryHeap::new();
    open.extend(split.map(|s| (s, core::cmp::Reverse(0))));
    let mut leaves = 1;
    while leaves < MAX_LEAVES
        && let Some((split, core::cmp::Reverse(at))) = open.pop()
    {
        let parts: (Vec<u32>, Vec<u32>) = core::mem::take(&mut members[at])
            .into_iter()
            .partition(|&i| usize::from(samples.buckets[i as usize][split.property]) > split.threshold);
        nodes[at] = Growing::Split {
            split,
            above: nodes.len(),
            below: nodes.len() + 1,
        };
        for part in <[Vec<u32>; 2]>::from(parts) {
            let Examined { predictor, split, .. } = learner.examine(&part);
            open.extend(split.map(|s| (s, core::cmp::Reverse(nodes.len()))));
            nodes.push(Growing::Leaf(predictor));
            members.push(part);
        }
        leaves += 1;
        cost -= split.gain;
    }
    Learned {
        tree: grown(&nodes, 0, &samples.thresholds),
        bits: (cost / STEPS) as u64 * whole / count,
    }
}
