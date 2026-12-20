//! BC7 modes 0 to 3 (opaque blocks) and 7 (RGBA) encoder, two or three subsets chosen from the partition tables. Mode 0 has 4-bit
//! endpoints with a p-bit each and 3-bit indices, mode 1 6-bit endpoints with a shared p-bit per subset and 3-bit
//! indices, mode 2 5-bit endpoints without p-bits and 2-bit indices, mode 3 7-bit endpoints with a p-bit each and
//! 2-bit indices, mode 7 5-bit RGBA endpoints with a p-bit each and 2-bit indices.

use super::bcn::{WEIGHTS_2, WEIGHTS_3, anchor, subset_of};
use crate::prelude::*;

#[derive(Clone, Copy)]
struct Mode {
    number: u32,
    subsets: usize,
    partitions: usize,
    bits: u32,
    p: Parity,
    index_bits: u32,
    channels: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Parity {
    None,
    Shared,
    Each,
}

const MODE7: Mode = Mode {
    number: 7,
    subsets: 2,
    partitions: 64,
    bits: 5,
    p: Parity::Each,
    index_bits: 2,
    channels: 4,
};

const MODE0: Mode = Mode {
    number: 0,
    subsets: 3,
    partitions: 16,
    bits: 4,
    p: Parity::Each,
    index_bits: 3,
    channels: 3,
};
const MODE1: Mode = Mode {
    number: 1,
    subsets: 2,
    partitions: 64,
    bits: 6,
    p: Parity::Shared,
    index_bits: 3,
    channels: 3,
};
const MODE2: Mode = Mode {
    number: 2,
    subsets: 3,
    partitions: 64,
    bits: 5,
    p: Parity::None,
    index_bits: 2,
    channels: 3,
};
const MODE3: Mode = Mode {
    number: 3,
    subsets: 2,
    partitions: 64,
    bits: 7,
    p: Parity::Each,
    index_bits: 2,
    channels: 3,
};

impl Mode {
    fn weights(self) -> &'static [u32] {
        if self.index_bits == 3 { &WEIGHTS_3 } else { &WEIGHTS_2 }
    }

    fn levels(self) -> usize {
        1 << self.bits
    }

    fn partition_bits(self) -> u32 {
        if self.partitions == 16 { 4 } else { 6 }
    }

    fn width(self) -> u32 {
        self.bits + u32::from(self.p != Parity::None)
    }
}

type Rgb = [u8; 4];

/// Endpoints of one subset: values without the p-bit and the p-bit of the low and high endpoint.
#[derive(Clone, Copy, Default)]
struct Ends {
    low: Rgb,
    high: Rgb,
    p: [u8; 2],
}

fn decoded(v: u8, p: u8, mode: Mode) -> u32 {
    let full = if mode.p == Parity::None {
        u32::from(v)
    } else {
        u32::from(v) << 1 | u32::from(p)
    };
    let shifted = full << (8 - mode.width());
    shifted | shifted >> mode.width()
}

fn palette(ends: Ends, mode: Mode) -> Vec<[u32; 4]> {
    mode.weights()
        .iter()
        .map(|&w| {
            core::array::from_fn(|c| {
                (decoded(ends.low[c], ends.p[0], mode) * (64 - w) + decoded(ends.high[c], ends.p[1], mode) * w + 32)
                    >> 6
            })
        })
        .collect()
}

fn assign(pixels: &[Rgb], ends: Ends, mode: Mode) -> (u64, Vec<usize>) {
    let palette = palette(ends, mode);
    let mut error = 0u64;
    let index = pixels
        .iter()
        .map(|px| {
            let (k, e) = palette
                .iter()
                .enumerate()
                .map(|(k, entry)| {
                    let e: u64 = (0..mode.channels)
                        .map(|c| u64::from(entry[c].abs_diff(u32::from(px[c])).pow(2)))
                        .sum();
                    (k, e)
                })
                .min_by_key(|&(_, e)| e)
                .unwrap_or((0, 0));
            error += e;
            k
        })
        .collect();
    (error, index)
}

/// The value that, with parity bit `p`, decodes closest to `target`.
fn quantise_channel(target: f32, p: u8, mode: Mode) -> u8 {
    let top = mode.levels() as f32 - 1.0;
    let scale = (1 << (8 - mode.bits)) as f32;
    let guess = ((target / scale - f32::from(p) / 2.0).round()).clamp(0.0, top) as u8;
    (guess.saturating_sub(1)..=(guess + 1).min(top as u8))
        .min_by(|&a, &b| {
            let ea = (decoded(a, p, mode) as f32 - target).abs();
            let eb = (decoded(b, p, mode) as f32 - target).abs();
            ea.total_cmp(&eb)
        })
        .unwrap_or(guess)
}

fn quantise(low: [f32; 4], high: [f32; 4], p: [u8; 2], mode: Mode) -> Ends {
    Ends {
        low: core::array::from_fn(|c| quantise_channel(low[c], p[0], mode)),
        high: core::array::from_fn(|c| quantise_channel(high[c], p[1], mode)),
        p,
    }
}

fn mean_and_axis(pixels: &[Rgb]) -> ([f32; 4], [f32; 4], f32) {
    let n = pixels.len() as f32;
    let mut mean = [0.0f32; 4];
    for p in pixels {
        for c in 0..4 {
            mean[c] += f32::from(p[c]) / n;
        }
    }
    let mut covariance = [[0.0f32; 4]; 4];
    for p in pixels {
        let d: [f32; 4] = core::array::from_fn(|c| f32::from(p[c]) - mean[c]);
        for i in 0..4 {
            for j in 0..4 {
                covariance[i][j] += d[i] * d[j];
            }
        }
    }
    let mut axis = [1.0f32; 4];
    for _ in 0..8 {
        let next: [f32; 4] = core::array::from_fn(|i| (0..4).map(|j| covariance[i][j] * axis[j]).sum());
        let length = next.iter().map(|v| v * v).sum::<f32>().sqrt();
        if length < 1e-6 {
            break;
        }
        axis = next.map(|v| v / length);
    }
    let along: f32 = (0..4)
        .map(|i| axis[i] * (0..4).map(|j| covariance[i][j] * axis[j]).sum::<f32>())
        .sum();
    let total: f32 = (0..4).map(|i| covariance[i][i]).sum();
    (mean, axis, (total - along).max(0.0))
}

fn principal_ends(pixels: &[Rgb]) -> [[f32; 4]; 2] {
    let (mean, axis, _) = mean_and_axis(pixels);
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for p in pixels {
        let t: f32 = (0..4).map(|c| (f32::from(p[c]) - mean[c]) * axis[c]).sum();
        lo = lo.min(t);
        hi = hi.max(t);
    }
    [
        core::array::from_fn(|c| (mean[c] + axis[c] * lo).clamp(0.0, 255.0)),
        core::array::from_fn(|c| (mean[c] + axis[c] * hi).clamp(0.0, 255.0)),
    ]
}

/// Alternates index assignment and least-squares endpoints, then nudges the quantised endpoints while that lowers the
/// error.
fn fit_subset(pixels: &[Rgb], mode: Mode) -> (u64, Ends, Vec<usize>) {
    let mut best: Option<(u64, Ends)> = None;
    let mut ends = principal_ends(pixels);
    for round in 0..5 {
        let parities: &[[u8; 2]] = match mode.p {
            Parity::None => &[[0, 0]],
            Parity::Shared => &[[0, 0], [1, 1]],
            Parity::Each => &[[0, 0], [0, 1], [1, 0], [1, 1]],
        };
        for &p in parities {
            let q = quantise(ends[0], ends[1], p, mode);
            let (error, _) = assign(pixels, q, mode);
            if best.as_ref().is_none_or(|b| error < b.0) {
                best = Some((error, q));
            }
        }
        let Some((error, q)) = best else { break };
        if round == 4 || error == 0 {
            break;
        }
        let (_, index) = assign(pixels, q, mode);
        let (mut aa, mut ab, mut bb) = (0.0f32, 0.0f32, 0.0f32);
        let (mut ax, mut bx) = ([0.0f32; 4], [0.0f32; 4]);
        for (px, &k) in pixels.iter().zip(&index) {
            let t = mode.weights()[k] as f32 / 64.0;
            let (w, v) = (1.0 - t, t);
            aa += w * w;
            ab += w * v;
            bb += v * v;
            for c in 0..4 {
                ax[c] += w * f32::from(px[c]);
                bx[c] += v * f32::from(px[c]);
            }
        }
        #[allow(clippy::suspicious_operation_groupings)]
        let det = aa * bb - ab * ab;
        if det.abs() < 1e-6 {
            break;
        }
        ends = [
            core::array::from_fn(|c| ((bb * ax[c] - ab * bx[c]) / det).clamp(0.0, 255.0)),
            core::array::from_fn(|c| ((aa * bx[c] - ab * ax[c]) / det).clamp(0.0, 255.0)),
        ];
    }
    let (mut error, mut ends) = best.unwrap_or((u64::MAX, Ends::default()));
    let mut improved = true;
    while improved && error > 0 {
        improved = false;
        for end in 0..2 {
            for c in 0..=mode.channels {
                for delta in [-1i32, 1] {
                    let mut trial = ends;
                    if c == mode.channels {
                        if delta == 1 || mode.p == Parity::None {
                            continue;
                        }
                        if mode.p == Parity::Shared {
                            trial.p = trial.p.map(|v| v ^ 1);
                        } else {
                            trial.p[end] ^= 1;
                        }
                    } else {
                        let slot = if end == 0 {
                            &mut trial.low[c]
                        } else {
                            &mut trial.high[c]
                        };
                        let v = i32::from(*slot) + delta;
                        if !(0..mode.levels() as i32).contains(&v) {
                            continue;
                        }
                        *slot = v as u8;
                    }
                    let (e, _) = assign(pixels, trial, mode);
                    if e < error {
                        (error, ends) = (e, trial);
                        improved = true;
                    }
                }
            }
        }
    }
    let (error, index) = assign(pixels, ends, mode);
    (error, ends, index)
}

fn subset_pixels(rgb: &[Rgb; 16], subsets: usize, partition: usize, subset: usize) -> Vec<Rgb> {
    (0..16)
        .filter(|&i| subset_of(subsets, partition, i) == subset)
        .map(|i| rgb[i])
        .collect()
}

const CANDIDATES: usize = 3;

#[derive(Clone, Copy)]
struct Candidate {
    error: u64,
    mode: Mode,
    partition: usize,
    ends: [Ends; 3],
    index: [usize; 16],
}

fn fit_partition(rgb: &[Rgb; 16], partition: usize, mode: Mode) -> Candidate {
    let mut ends = [Ends::default(); 3];
    let mut index = [0usize; 16];
    let mut error = 0u64;
    for s in 0..mode.subsets {
        let px = subset_pixels(rgb, mode.subsets, partition, s);
        if px.is_empty() {
            continue;
        }
        let (e, fitted, idx) = fit_subset(&px, mode);
        error += e;
        ends[s] = fitted;
        let mut it = idx.into_iter();
        for (i, slot) in index.iter_mut().enumerate() {
            if subset_of(mode.subsets, partition, i) == s {
                *slot = it.next().unwrap_or(0);
            }
        }
    }
    Candidate {
        error,
        mode,
        partition,
        ends,
        index,
    }
}

fn pack(candidate: Candidate) -> [u8; 16] {
    let Candidate {
        mode,
        partition,
        mut ends,
        mut index,
        ..
    } = candidate;
    let top = (1usize << mode.index_bits) - 1;
    for s in 0..mode.subsets {
        if index[anchor(mode.subsets, partition, s)] > top / 2 {
            let e = &mut ends[s];
            core::mem::swap(&mut e.low, &mut e.high);
            e.p.swap(0, 1);
            for (i, k) in index.iter_mut().enumerate() {
                if subset_of(mode.subsets, partition, i) == s {
                    *k = top - *k;
                }
            }
        }
    }

    let mut bits = 0u128;
    let mut at = 0u32;
    let mut put = |value: u32, n: u32| {
        bits |= u128::from(value) << at;
        at += n;
    };
    put(1 << mode.number, mode.number + 1);
    put(partition as u32, mode.partition_bits());
    for c in 0..mode.channels {
        for e in &ends[..mode.subsets] {
            put(u32::from(e.low[c]), mode.bits);
            put(u32::from(e.high[c]), mode.bits);
        }
    }
    match mode.p {
        Parity::None => {}
        Parity::Shared => ends[..mode.subsets].iter().for_each(|e| put(u32::from(e.p[0]), 1)),
        Parity::Each => ends[..mode.subsets].iter().for_each(|e| {
            put(u32::from(e.p[0]), 1);
            put(u32::from(e.p[1]), 1);
        }),
    }
    let anchors: Vec<usize> = (0..mode.subsets).map(|s| anchor(mode.subsets, partition, s)).collect();
    for (i, &k) in index.iter().enumerate() {
        put(k as u32, mode.index_bits - u32::from(anchors.contains(&i)));
    }
    bits.to_le_bytes()
}

/// Partitions of `subsets` subsets with the lowest residual of a per-subset principal axis fit, best first.
fn ranked_partitions(rgb: &[Rgb; 16], subsets: usize, limit: usize) -> Vec<usize> {
    let mut ranked: Vec<(f32, usize)> = (0..limit)
        .map(|partition| {
            let residual: f32 = (0..subsets)
                .map(|s| {
                    let px = subset_pixels(rgb, subsets, partition, s);
                    if px.is_empty() { 0.0 } else { mean_and_axis(&px).2 }
                })
                .sum();
            (residual, partition)
        })
        .collect();
    ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
    ranked.into_iter().take(CANDIDATES).map(|(_, p)| p).collect()
}

/// The block's total squared error and its bytes, a two or three subset mode for opaque blocks and mode 7 otherwise.
pub(super) fn block(rgba: &[[u8; 4]; 16]) -> Option<(u64, [u8; 16])> {
    let rgb: [Rgb; 16] = *rgba;
    let two = ranked_partitions(&rgb, 2, 64);
    let tries: Vec<(Mode, usize)> = if rgba.iter().any(|p| p[3] != 255) {
        two.iter().map(|&p| (MODE7, p)).collect()
    } else {
        let three = ranked_partitions(&rgb, 3, 64);
        let three_low = ranked_partitions(&rgb, 3, 16);
        two.iter()
            .flat_map(|&p| [(MODE1, p), (MODE3, p)])
            .chain(three.iter().map(|&p| (MODE2, p)))
            .chain(three_low.iter().map(|&p| (MODE0, p)))
            .collect()
    };
    let best = tries
        .into_iter()
        .map(|(mode, partition)| fit_partition(&rgb, partition, mode))
        .min_by_key(|c| c.error)?;
    Some((best.error, pack(best)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codecs::bcn::bc7_block;

    #[test]
    fn three_subset_blocks_pick_mode_0_or_2() {
        let colours = [[240u8, 16, 32], [24, 232, 48], [32, 40, 224]];
        let mut used = alloc::collections::BTreeSet::new();
        for partition in [0usize, 3, 7, 12, 20, 41] {
            let rgba: [[u8; 4]; 16] = core::array::from_fn(|i| {
                let c = colours[subset_of(3, partition, i)];
                let shade = |v: u8| if i % 2 == 0 { v } else { v / 2 + 20 };
                [shade(c[0]), shade(c[1]), shade(c[2]), 255]
            });
            let (error, bytes) = block(&rgba).unwrap();
            used.insert(bytes[0].trailing_zeros());
            let back = bc7_block(&bytes);
            let diff: u64 = (0..16)
                .map(|i| {
                    (0..3)
                        .map(|c| u64::from(back[i][c].abs_diff(rgba[i][c]).pow(2)))
                        .sum::<u64>()
                })
                .sum();
            assert_eq!(diff, error);
            assert!(error < 16 * 3 * 64, "partition {partition}: {error}");
        }
        assert!(used.contains(&0) || used.contains(&2), "{used:?}");
    }

    #[test]
    fn translucent_two_region_blocks_use_mode_7() {
        let mut used = alloc::collections::BTreeSet::new();
        for partition in [1usize, 9, 30, 50] {
            let rgba: [[u8; 4]; 16] = core::array::from_fn(|i| {
                let shade = (i as u8 % 4) * 6;
                if subset_of(2, partition, i) == 0 {
                    [200 + shade / 2, 40, 30 + shade, 100 + shade]
                } else {
                    [20, 180 + shade, 90, 230 - shade]
                }
            });
            let (error, bytes) = block(&rgba).unwrap();
            used.insert(bytes[0].trailing_zeros());
            let back = bc7_block(&bytes);
            let diff: u64 = (0..16)
                .map(|i| {
                    (0..4)
                        .map(|c| u64::from(back[i][c].abs_diff(rgba[i][c]).pow(2)))
                        .sum::<u64>()
                })
                .sum();
            assert_eq!(diff, error);
            assert!(error < 16 * 4 * 16, "partition {partition}: {error}");
        }
        assert_eq!(used.into_iter().collect::<Vec<_>>(), [7]);
    }
}
