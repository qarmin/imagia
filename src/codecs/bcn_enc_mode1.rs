//! BC7 mode 1 encoder (opaque blocks, two subsets chosen from 64 partitions, 6-bit endpoints with a shared p-bit per
//! subset, 3-bit indices).

use super::bcn::{WEIGHTS_3, anchor, subset_of};

type Rgb = [u8; 3];

/// Endpoints of one subset: 6-bit values and the shared p-bit.
#[derive(Clone, Copy)]
struct Ends {
    low: Rgb,
    high: Rgb,
    p: u8,
}

fn decoded(v6: u8, p: u8) -> u32 {
    let v7 = u32::from(v6 << 1 | p);
    v7 << 1 | v7 >> 6
}

fn palette(ends: Ends) -> [[u32; 3]; 8] {
    std::array::from_fn(|k| {
        let w = WEIGHTS_3[k];
        std::array::from_fn(|c| (decoded(ends.low[c], ends.p) * (64 - w) + decoded(ends.high[c], ends.p) * w + 32) >> 6)
    })
}

fn assign(pixels: &[Rgb], ends: Ends) -> (u64, Vec<usize>) {
    let palette = palette(ends);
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

/// The 6-bit value that, with parity bit `p`, decodes closest to `target`.
fn quantise_channel(target: f32, p: u8) -> u8 {
    let guess = ((target / 2.0 - f32::from(p)) / 2.0).round().clamp(0.0, 63.0) as u8;
    (guess.saturating_sub(1)..=(guess + 1).min(63))
        .min_by(|&a, &b| {
            let ea = (f32::from(decoded(a, p) as u8) - target).abs();
            let eb = (f32::from(decoded(b, p) as u8) - target).abs();
            ea.total_cmp(&eb)
        })
        .unwrap_or(guess)
}

fn quantise(low: [f32; 3], high: [f32; 3], p: u8) -> Ends {
    Ends {
        low: std::array::from_fn(|c| quantise_channel(low[c], p)),
        high: std::array::from_fn(|c| quantise_channel(high[c], p)),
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
fn fit_subset(pixels: &[Rgb]) -> (u64, Ends, Vec<usize>) {
    let mut best: Option<(u64, Ends)> = None;
    let mut ends = principal_ends(pixels);
    for round in 0..5 {
        for p in 0..2u8 {
            let q = quantise(ends[0], ends[1], p);
            let (error, _) = assign(pixels, q);
            if best.as_ref().is_none_or(|b| error < b.0) {
                best = Some((error, q));
            }
        }
        let Some((error, q)) = best else { break };
        if round == 4 || error == 0 {
            break;
        }
        let (_, index) = assign(pixels, q);
        let (mut aa, mut ab, mut bb) = (0.0f32, 0.0f32, 0.0f32);
        let (mut ax, mut bx) = ([0.0f32; 3], [0.0f32; 3]);
        for (px, &k) in pixels.iter().zip(&index) {
            let t = WEIGHTS_3[k] as f32 / 64.0;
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
    let (mut error, mut ends) = best.unwrap_or((
        u64::MAX,
        Ends {
            low: [0; 3],
            high: [0; 3],
            p: 0,
        },
    ));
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
                        trial.p ^= 1;
                    } else {
                        let slot = if end == 0 {
                            &mut trial.low[c]
                        } else {
                            &mut trial.high[c]
                        };
                        let v = i32::from(*slot) + delta;
                        if !(0..64).contains(&v) {
                            continue;
                        }
                        *slot = v as u8;
                    }
                    let (e, _) = assign(pixels, trial);
                    if e < error {
                        (error, ends) = (e, trial);
                        improved = true;
                    }
                }
            }
        }
    }
    let (error, index) = assign(pixels, ends);
    (error, ends, index)
}

fn subset_pixels(rgb: &[Rgb; 16], partition: usize, subset: usize) -> Vec<Rgb> {
    (0..16)
        .filter(|&i| subset_of(2, partition, i) == subset)
        .map(|i| rgb[i])
        .collect()
}

const CANDIDATES: usize = 3;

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

    let mut best: Option<(u64, usize, [Ends; 2], [usize; 16])> = None;
    for &(_, partition) in ranked.iter().take(CANDIDATES) {
        let mut ends = [Ends {
            low: [0; 3],
            high: [0; 3],
            p: 0,
        }; 2];
        let mut index = [0usize; 16];
        let mut total = 0u64;
        for s in 0..2 {
            let px = subset_pixels(&rgb, partition, s);
            if px.is_empty() {
                continue;
            }
            let (error, e, idx) = fit_subset(&px);
            total += error;
            ends[s] = e;
            let mut it = idx.into_iter();
            for (i, slot) in index.iter_mut().enumerate() {
                if subset_of(2, partition, i) == s {
                    *slot = it.next().unwrap_or(0);
                }
            }
        }
        if best.as_ref().is_none_or(|b| total < b.0) {
            best = Some((total, partition, ends, index));
        }
    }
    let (error, partition, mut ends, mut index) = best?;
    for s in 0..2 {
        let a = anchor(2, partition, s);
        if index[a] >= 4 {
            std::mem::swap(&mut ends[s].low, &mut ends[s].high);
            for (i, k) in index.iter_mut().enumerate() {
                if subset_of(2, partition, i) == s {
                    *k = 7 - *k;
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
    put(0b10, 2);
    put(partition as u32, 6);
    for c in 0..3 {
        for e in &ends {
            put(u32::from(e.low[c]), 6);
            put(u32::from(e.high[c]), 6);
        }
    }
    put(u32::from(ends[0].p), 1);
    put(u32::from(ends[1].p), 1);
    let anchors = [anchor(2, partition, 0), anchor(2, partition, 1)];
    for (i, &k) in index.iter().enumerate() {
        put(k as u32, if anchors.contains(&i) { 2 } else { 3 });
    }
    Some((error, bits.to_le_bytes()))
}
