//! BC6H encoder (unsigned or signed) over all 14 modes: one region (modes 10 to 13) or two regions from the 32 partitions (modes 0
//! to 9). Per region the endpoints are the two farthest pixels, also refined by least squares over the indices they give, quantised to the mode's width; delta modes store the
//! other endpoints relative to the first one, clamped to the delta width. The candidate with the lowest linear squared
//! error wins.

use super::bcn::{
    ANCHOR_2, BC6H_DELTA, BC6H_LAYOUTS, BC6H_WIDTH, Field, WEIGHTS_3, WEIGHTS_4, half_to_f32, subset_of, to_half,
    unquantize,
};
use crate::prelude::*;

type Pixels = [[f32; 3]; 16];

/// Mode field value and its width in bits, per layout index.
const MODE_BITS: [(u32, u32); 14] = [
    (0, 2),
    (1, 2),
    (2, 5),
    (6, 5),
    (10, 5),
    (14, 5),
    (18, 5),
    (22, 5),
    (26, 5),
    (30, 5),
    (3, 5),
    (7, 5),
    (11, 5),
    (15, 5),
];

const TWO_REGION_MODES: [usize; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
const ONE_REGION_MODES: [usize; 4] = [10, 11, 12, 13];
const PARTITIONS_TRIED: usize = 2;
const REFINE_ROUNDS: usize = 2;

/// Half-float value as a sign and magnitude integer (negative values only when `signed`).
fn f32_to_half(v: f32, signed: bool) -> i32 {
    let magnitude = i32::from(super::bcn::f32_to_half_unsigned(v.abs()));
    if signed && v < 0.0 {
        -magnitude
    } else if v < 0.0 {
        0
    } else {
        magnitude
    }
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|c| (a[c] - b[c]).powi(2)).sum()
}

fn quantise(half: i32, bits: u32, signed: bool) -> i32 {
    if signed {
        let magnitude = half.abs() as f32;
        let q = if bits >= 16 {
            magnitude * 32.0 / 31.0
        } else {
            magnitude * (1u32 << (bits - 1)) as f32 / 31744.0
        };
        let q = (q.round() as i32).clamp(0, (1 << (bits - 1)) - 1);
        return if half < 0 { -q } else { q };
    }
    let max = (1i32 << bits) - 1;
    let q = if bits >= 15 {
        half as f32 * 64.0 / 31.0
    } else {
        half as f32 * (1u32 << bits) as f32 / 31744.0 - 0.5
    };
    (q.round() as i32).clamp(0, max)
}

fn farthest_pair(pixels: &Pixels, members: &[usize]) -> (usize, usize, f32) {
    let (mut first, mut second, mut widest) = (members[0], members[0], 0.0f32);
    for (n, &i) in members.iter().enumerate() {
        for &j in &members[n + 1..] {
            let d = distance(pixels[i], pixels[j]);
            if d > widest {
                (first, second, widest) = (i, j, d);
            }
        }
    }
    (first, second, widest)
}

struct Candidate {
    error: f32,
    block: [u8; 16],
}

/// Least squares endpoints for the indices the pixels get on the line `a`-`b` (`steps` palette entries), repeated `REFINE_ROUNDS` times.
fn refine_endpoints(pixels: &Pixels, members: &[usize], mut ends: [[f32; 3]; 2], steps: usize) -> [[f32; 3]; 2] {
    let top = (steps - 1) as f32;
    for _ in 0..REFINE_ROUNDS {
        let axis: [f32; 3] = core::array::from_fn(|c| ends[1][c] - ends[0][c]);
        let length: f32 = axis.iter().map(|v| v * v).sum();
        if length <= f32::EPSILON {
            break;
        }
        let (mut aa, mut ab, mut bb) = (0.0f32, 0.0f32, 0.0f32);
        let mut sums = [[0.0f32; 3]; 2];
        for &i in members {
            let t = (0..3).map(|c| (pixels[i][c] - ends[0][c]) * axis[c]).sum::<f32>() / length;
            let w = (t * top).round().clamp(0.0, top) / top;
            let u = 1.0 - w;
            aa += u * u;
            ab += u * w;
            bb += w * w;
            for c in 0..3 {
                sums[0][c] += u * pixels[i][c];
                sums[1][c] += w * pixels[i][c];
            }
        }
        let det = aa * bb - ab.powi(2);
        if det.abs() < 1e-6 {
            break;
        }
        for c in 0..3 {
            ends[0][c] = (bb * sums[0][c] - ab * sums[1][c]) / det;
            ends[1][c] = (aa * sums[1][c] - ab * sums[0][c]) / det;
        }
    }
    ends
}

fn encode_mode(pixels: &Pixels, mode: usize, partition: usize, signed: bool, refine: bool) -> Candidate {
    let two = mode < 10;
    let subsets = if two { 2 } else { 1 };
    let (index_bits, width) = (if two { 3 } else { 4 }, BC6H_WIDTH[mode]);
    let subset = |pixel: usize| if two { subset_of(2, partition, pixel) } else { 0 };
    let anchors = [0, if two { usize::from(ANCHOR_2[partition]) } else { 0 }];

    let mut ends = [[[0i32; 3]; 2]; 2];
    for s in 0..subsets {
        let members: Vec<usize> = (0..16).filter(|&p| subset(p) == s).collect();
        let (a, b, _) = farthest_pair(pixels, &members);
        let mut line = [pixels[a], pixels[b]];
        if refine {
            line = refine_endpoints(pixels, &members, line, 1 << index_bits);
        }
        if distance(pixels[anchors[s]], line[1]) < distance(pixels[anchors[s]], line[0]) {
            line.swap(0, 1);
        }
        ends[s] = line.map(|end| end.map(|v| quantise(f32_to_half(v, signed), width, signed)));
    }

    let delta_mode = mode != 9 && mode != 10;
    let mut values = [0u32; 12];
    if delta_mode {
        for c in 0..3 {
            let base = ends[0][0][c];
            values[c] = base as u32;
            for e in 1..4 {
                let bits = BC6H_DELTA[mode][c];
                let (low, high) = (-(1i32 << (bits - 1)), (1i32 << (bits - 1)) - 1);
                let (floor, ceiling) = if signed {
                    (-(1i32 << (width - 1)), (1i32 << (width - 1)) - 1)
                } else {
                    (0, (1i32 << width) - 1)
                };
                // Pillow does not sign extend a wrapped negative sum below 16 bits (docs/EXTERNAL_DEPS.md), so it is never written
                let floor = if signed && width < 16 { 0 } else { floor };
                let (lower, upper) = (low.max(floor - base), high.min(ceiling - base));
                if lower > upper {
                    return Candidate {
                        error: f32::INFINITY,
                        block: [0; 16],
                    };
                }
                let delta = (ends[e / 2][e % 2][c] - base).clamp(lower, upper);
                ends[e / 2][e % 2][c] = base + delta;
                values[e * 3 + c] = (delta as u32) & ((1u32 << bits) - 1);
            }
        }
    } else {
        for e in 0..2 * subsets {
            for c in 0..3 {
                values[e * 3 + c] = ends[e / 2][e % 2][c] as u32;
            }
        }
    }

    let weights: &[u32] = if two { &WEIGHTS_3 } else { &WEIGHTS_4 };
    let palette: [[[f32; 3]; 16]; 2] = core::array::from_fn(|s| {
        core::array::from_fn(|k| {
            let w = weights.get(k).copied().unwrap_or(64) as i32;
            core::array::from_fn(|c| {
                let a = unquantize(ends[s][0][c], width, signed);
                let b = unquantize(ends[s][1][c], width, signed);
                half_to_f32(to_half((a * (64 - w) + b * w + 32) >> 6, signed))
            })
        })
    });

    let count = 1usize << index_bits;
    let mut index = [0usize; 16];
    let mut error = 0.0f32;
    for (p, target) in pixels.iter().enumerate() {
        let s = subset(p);
        let target = target.map(|v| v.clamp(if signed { -65504.0 } else { 0.0 }, 65504.0));
        let usable = if anchors.contains(&p) && (p == 0 || s == 1) {
            count / 2
        } else {
            count
        };
        let (best, e) = (0..usable)
            .map(|k| (k, distance(palette[s][k], target)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0, 0.0));
        index[p] = best;
        error += e;
    }

    let mut bits = 0u128;
    let mut at = 0u32;
    let mut put = |value: u32, count: u32| {
        bits |= u128::from(value & ((1u32 << count) - 1)) << at;
        at += count;
    };
    put(MODE_BITS[mode].0, MODE_BITS[mode].1);
    for &Field(id, hi, lo, reversed) in BC6H_LAYOUTS[mode] {
        let n = u32::from(hi - lo + 1);
        let mut v = (values[usize::from(id)] >> lo) & ((1u32 << n) - 1);
        if reversed {
            v = v.reverse_bits() >> (32 - n);
        }
        put(v, n);
    }
    if two {
        put(partition as u32, 5);
    }
    for (p, &k) in index.iter().enumerate() {
        let anchor = p == 0 || (two && p == anchors[1] && subset(p) == 1);
        put(k as u32, index_bits - u32::from(anchor));
    }
    Candidate {
        error,
        block: bits.to_le_bytes(),
    }
}

fn best(pixels: &Pixels, modes: &[usize], signed: bool) -> Candidate {
    let mut best: Option<Candidate> = None;
    let mut consider = |c: Candidate| {
        if best.as_ref().is_none_or(|b| c.error < b.error) {
            best = Some(c);
        }
    };
    for &mode in modes.iter().filter(|&&m| m >= 10) {
        for refine in [false, true] {
            consider(encode_mode(pixels, mode, 0, signed, refine));
        }
    }
    if modes.iter().any(|&m| m < 10) {
        let mut ranked: Vec<(f32, usize)> = (0..32)
            .map(|partition| {
                let spread = (0..2)
                    .map(|s| {
                        let members: Vec<usize> = (0..16).filter(|&p| subset_of(2, partition, p) == s).collect();
                        farthest_pair(pixels, &members).2
                    })
                    .sum();
                (spread, partition)
            })
            .collect();
        ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
        for &(_, partition) in ranked.iter().take(PARTITIONS_TRIED) {
            for &mode in modes.iter().filter(|&&m| m < 10) {
                for refine in [false, true] {
                    consider(encode_mode(pixels, mode, partition, signed, refine));
                }
            }
        }
    }
    best.unwrap_or_else(|| encode_mode(pixels, 10, 0, signed, false))
}

/// One BC6H block (`BC6H_UF16` or, with `signed`, `BC6H_SF16`) for 16 linear RGB pixels, row-major.
pub(super) fn block(pixels: &Pixels, signed: bool) -> [u8; 16] {
    let modes: Vec<usize> = TWO_REGION_MODES.iter().chain(&ONE_REGION_MODES).copied().collect();
    best(pixels, &modes, signed).block
}

#[cfg(test)]
mod tests {
    use super::{super::bcn::bc6h_block, *};

    fn decoded_error(pixels: &Pixels, block: &[u8; 16], signed: bool) -> f32 {
        let out = bc6h_block(block, signed);
        let low = if signed { -65504.0 } else { 0.0 };
        (0..16)
            .map(|i| distance(out[i].map(half_to_f32), pixels[i].map(|v| v.clamp(low, 65504.0))))
            .sum()
    }

    fn random_pixels(seed: &mut u64, two_regions: bool) -> Pixels {
        let mut next = || {
            *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (*seed >> 33) as f32 / (1u64 << 31) as f32
        };
        let colours: [[f32; 3]; 4] = core::array::from_fn(|_| core::array::from_fn(|_| next() * 8.0));
        core::array::from_fn(|i| {
            let (left, t) = (i % 4 < 2, next() * 0.2);
            let pair = if two_regions && !left {
                [colours[2], colours[3]]
            } else {
                [colours[0], colours[1]]
            };
            core::array::from_fn(|c| pair[0][c] * (1.0 - t) + pair[1][c] * t)
        })
    }

    #[test]
    fn reported_error_equals_decoded_error_in_every_mode() {
        let mut seed = 7;
        for mode in 0..14 {
            for n in 0..10 {
                let pixels = random_pixels(&mut seed, n % 2 == 0);
                let c = best(&pixels, &[mode], false);
                let decoded = decoded_error(&pixels, &c.block, false);
                assert!(
                    (decoded - c.error).abs() <= 1e-3 * (1.0 + c.error),
                    "mode {mode}: {decoded} vs {}",
                    c.error
                );
            }
        }
    }

    #[test]
    fn all_modes_do_not_lose_to_mode_10_and_win_on_two_regions() {
        let mut seed = 99;
        let mut wins = 0;
        for _ in 0..40 {
            let pixels = random_pixels(&mut seed, true);
            let single = best(&pixels, &[10], false).error;
            let all = decoded_error(&pixels, &block(&pixels, false), false);
            assert!(all <= single * 1.0001 + 1e-6, "{all} vs {single}");
            wins += usize::from(all < single * 0.5);
        }
        assert!(wins >= 20, "only {wins} blocks improved");
    }

    #[test]
    fn refinement_lowers_the_total_error_of_noisy_blocks() {
        let mut seed = 21;
        let (mut plain, mut refined) = (0.0f32, 0.0f32);
        for _ in 0..60 {
            let pixels = random_pixels(&mut seed, false);
            plain += encode_mode(&pixels, 12, 0, false, false).error;
            refined += encode_mode(&pixels, 12, 0, false, true).error;
        }
        assert!(refined < plain, "{refined} vs {plain}");
    }

    #[test]
    fn signed_blocks_decode_to_the_reported_error() {
        let mut seed = 5;
        let mut used = [false; 14];
        for n in 0..140 {
            let mut pixels = random_pixels(&mut seed, n % 2 == 0);
            for p in pixels.iter_mut().flatten() {
                *p = (*p - 4.0) * if n % 3 == 0 { 0.01 } else { 1.0 };
            }
            let mode = n % 14;
            let c = best(&pixels, &[mode], true);
            if c.error.is_infinite() {
                continue;
            }
            used[mode] = true;
            let decoded = decoded_error(&pixels, &c.block, true);
            assert!(
                (decoded - c.error).abs() <= 1e-3 * (1.0 + c.error),
                "mode {mode}: {decoded} vs {}",
                c.error
            );
            let all = decoded_error(&pixels, &block(&pixels, true), true);
            assert!(all <= decoded * 1.0001 + 1e-6, "{all} vs {decoded}");
        }
        assert!(used.iter().filter(|&&u| u).count() >= 10, "{used:?}");
    }
}
