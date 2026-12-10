//! BC7 modes 1 and 3 encoder (opaque blocks, two subsets chosen from 64 partitions). Mode 1 has 6-bit endpoints with a
//! shared p-bit per subset and 3-bit indices, mode 3 has 7-bit endpoints with a p-bit each and 2-bit indices.

use super::bcn::{WEIGHTS_2, WEIGHTS_3, anchor, subset_of};

#[derive(Clone, Copy)]
struct Mode {
    number: u32,
    bits: u32,
    shared_p: bool,
    index_bits: u32,
}

const MODE1: Mode = Mode {
    number: 1,
    bits: 6,
    shared_p: true,
    index_bits: 3,
};
const MODE3: Mode = Mode {
    number: 3,
    bits: 7,
    shared_p: false,
    index_bits: 2,
};

impl Mode {
    fn weights(self) -> &'static [u32] {
        if self.index_bits == 3 { &WEIGHTS_3 } else { &WEIGHTS_2 }
    }

    fn levels(self) -> usize {
        1 << self.bits
    }
}

type Rgb = [u8; 3];

/// Endpoints of one subset: values without the p-bit and the p-bit of the low and high endpoint.
#[derive(Clone, Copy, Default)]
struct Ends {
    low: Rgb,
    high: Rgb,
    p: [u8; 2],
}

fn decoded(v: u8, p: u8, mode: Mode) -> u32 {
    let full = u32::from(v) << 1 | u32::from(p);
    if mode.bits == 6 { full << 1 | full >> 6 } else { full }
}

fn palette(ends: Ends, mode: Mode) -> Vec<[u32; 3]> {
    mode.weights()
        .iter()
        .map(|&w| {
            std::array::from_fn(|c| {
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
                    let e: u64 = (0..3)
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
    let scale = if mode.bits == 6 { 4.0 } else { 2.0 };
    let guess = ((target / scale - f32::from(p) / 2.0).round()).clamp(0.0, top) as u8;
    (guess.saturating_sub(1)..=(guess + 1).min(top as u8))
        .min_by(|&a, &b| {
            let ea = (decoded(a, p, mode) as f32 - target).abs();
            let eb = (decoded(b, p, mode) as f32 - target).abs();
            ea.total_cmp(&eb)
        })
        .unwrap_or(guess)
}

fn quantise(low: [f32; 3], high: [f32; 3], p: [u8; 2], mode: Mode) -> Ends {
    Ends {
        low: std::array::from_fn(|c| quantise_channel(low[c], p[0], mode)),
        high: std::array::from_fn(|c| quantise_channel(high[c], p[1], mode)),
        p,
    }
}

fn mean_and_axis(pixels: &[Rgb]) -> ([f32; 3], [f32; 3], f32) {
    let n = pixels.len() as f32;
    let mut mean = [0.0f32; 3];
    for p in pixels {
        for c in 0..3 {
            mean[c] += f32::from(p[c]) / n;
        }
    }
    let mut covariance = [[0.0f32; 3]; 3];
    for p in pixels {
        let d: [f32; 3] = std::array::from_fn(|c| f32::from(p[c]) - mean[c]);
        for i in 0..3 {
            for j in 0..3 {
                covariance[i][j] += d[i] * d[j];
            }
        }
    }
    let mut axis = [1.0f32; 3];
    for _ in 0..8 {
        let next: [f32; 3] = std::array::from_fn(|i| (0..3).map(|j| covariance[i][j] * axis[j]).sum());
        let length = next.iter().map(|v| v * v).sum::<f32>().sqrt();
        if length < 1e-6 {
            break;
        }
        axis = next.map(|v| v / length);
    }
    let along: f32 = (0..3)
        .map(|i| axis[i] * (0..3).map(|j| covariance[i][j] * axis[j]).sum::<f32>())
        .sum();
    let total: f32 = (0..3).map(|i| covariance[i][i]).sum();
    (mean, axis, (total - along).max(0.0))
}

fn principal_ends(pixels: &[Rgb]) -> [[f32; 3]; 2] {
    let (mean, axis, _) = mean_and_axis(pixels);
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for p in pixels {
        let t: f32 = (0..3).map(|c| (f32::from(p[c]) - mean[c]) * axis[c]).sum();
        lo = lo.min(t);
        hi = hi.max(t);
    }
    [
        std::array::from_fn(|c| (mean[c] + axis[c] * lo).clamp(0.0, 255.0)),
        std::array::from_fn(|c| (mean[c] + axis[c] * hi).clamp(0.0, 255.0)),
    ]
}

/// Alternates index assignment and least-squares endpoints, then nudges the quantised endpoints while that lowers the
/// error.
fn fit_subset(pixels: &[Rgb], mode: Mode) -> (u64, Ends, Vec<usize>) {
    let mut best: Option<(u64, Ends)> = None;
    let mut ends = principal_ends(pixels);
    for round in 0..5 {
        let parities: &[[u8; 2]] = if mode.shared_p {
            &[[0, 0], [1, 1]]
        } else {
            &[[0, 0], [0, 1], [1, 0], [1, 1]]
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
        let (mut ax, mut bx) = ([0.0f32; 3], [0.0f32; 3]);
        for (px, &k) in pixels.iter().zip(&index) {
            let t = mode.weights()[k] as f32 / 64.0;
            let (w, v) = (1.0 - t, t);
            aa += w * w;
            ab += w * v;
            bb += v * v;
            for c in 0..3 {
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
            std::array::from_fn(|c| ((bb * ax[c] - ab * bx[c]) / det).clamp(0.0, 255.0)),
            std::array::from_fn(|c| ((aa * bx[c] - ab * ax[c]) / det).clamp(0.0, 255.0)),
        ];
    }
    let (mut error, mut ends) = best.unwrap_or((u64::MAX, Ends::default()));
    let mut improved = true;
    while improved && error > 0 {
        improved = false;
        for end in 0..2 {
            for c in 0..4 {
                for delta in [-1i32, 1] {
                    let mut trial = ends;
                    if c == 3 {
                        if delta == 1 {
                            continue;
                        }
                        if mode.shared_p {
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

fn subset_pixels(rgb: &[Rgb; 16], partition: usize, subset: usize) -> Vec<Rgb> {
    (0..16)
        .filter(|&i| subset_of(2, partition, i) == subset)
        .map(|i| rgb[i])
        .collect()
}

const CANDIDATES: usize = 3;

#[derive(Clone, Copy)]
struct Candidate {
    error: u64,
    mode: Mode,
    partition: usize,
    ends: [Ends; 2],
    index: [usize; 16],
}

fn fit_partition(rgb: &[Rgb; 16], partition: usize, mode: Mode) -> Candidate {
    let mut ends = [Ends::default(); 2];
    let mut index = [0usize; 16];
    let mut error = 0u64;
    for s in 0..2 {
        let px = subset_pixels(rgb, partition, s);
        if px.is_empty() {
            continue;
        }
        let (e, fitted, idx) = fit_subset(&px, mode);
        error += e;
        ends[s] = fitted;
        let mut it = idx.into_iter();
        for (i, slot) in index.iter_mut().enumerate() {
            if subset_of(2, partition, i) == s {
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
    for s in 0..2 {
        if index[anchor(2, partition, s)] > top / 2 {
            let e = &mut ends[s];
            std::mem::swap(&mut e.low, &mut e.high);
            e.p.swap(0, 1);
            for (i, k) in index.iter_mut().enumerate() {
                if subset_of(2, partition, i) == s {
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
    put(partition as u32, 6);
    for c in 0..3 {
        for e in &ends {
            put(u32::from(e.low[c]), mode.bits);
            put(u32::from(e.high[c]), mode.bits);
        }
    }
    if mode.shared_p {
        put(u32::from(ends[0].p[0]), 1);
        put(u32::from(ends[1].p[0]), 1);
    } else {
        for e in &ends {
            put(u32::from(e.p[0]), 1);
            put(u32::from(e.p[1]), 1);
        }
    }
    let anchors = [anchor(2, partition, 0), anchor(2, partition, 1)];
    for (i, &k) in index.iter().enumerate() {
        put(k as u32, mode.index_bits - u32::from(anchors.contains(&i)));
    }
    bits.to_le_bytes()
}

/// The block's total squared error and its bytes; `None` for a block that is not opaque.
pub(super) fn block(rgba: &[[u8; 4]; 16]) -> Option<(u64, [u8; 16])> {
    if rgba.iter().any(|p| p[3] != 255) {
        return None;
    }
    let rgb: [Rgb; 16] = std::array::from_fn(|i| [rgba[i][0], rgba[i][1], rgba[i][2]]);
    let mut ranked: Vec<(f32, usize)> = (0..64)
        .map(|partition| {
            let residual: f32 = (0..2)
                .map(|s| {
                    let px = subset_pixels(&rgb, partition, s);
                    if px.is_empty() { 0.0 } else { mean_and_axis(&px).2 }
                })
                .sum();
            (residual, partition)
        })
        .collect();
    ranked.sort_by(|a, b| a.0.total_cmp(&b.0));

    let best = ranked
        .iter()
        .take(CANDIDATES)
        .flat_map(|&(_, partition)| [MODE1, MODE3].map(|mode| fit_partition(&rgb, partition, mode)))
        .min_by_key(|c| c.error)?;
    Some((best.error, pack(best)))
}
