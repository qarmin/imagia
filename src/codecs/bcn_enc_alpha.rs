//! BC7 modes 4 and 5 encoder: one subset, colour and alpha with their own endpoints and indices, and a channel rotation
//! that moves any of R, G, B into the separate alpha slot. Mode 4 has 5-bit colour and 6-bit alpha endpoints with 2-bit
//! and 3-bit index sets (either may drive the colour), mode 5 has 7-bit and 8-bit endpoints with 2-bit indices.

use super::bcn::{WEIGHTS_2, WEIGHTS_3};
use crate::prelude::*;

#[derive(Clone, Copy)]
struct Mode {
    number: u32,
    color_bits: u32,
    alpha_bits: u32,
    /// Index widths of the first and the second index set.
    index_bits: [u32; 2],
}

const MODE4: Mode = Mode {
    number: 4,
    color_bits: 5,
    alpha_bits: 6,
    index_bits: [2, 3],
};
const MODE5: Mode = Mode {
    number: 5,
    color_bits: 7,
    alpha_bits: 8,
    index_bits: [2, 2],
};

/// Quantised endpoints (levels, not expanded), indices and squared error of one channel group.
struct Fit {
    error: u64,
    ends: [[u8; 3]; 2],
    index: [usize; 16],
}

fn weights(index_bits: u32) -> &'static [u32] {
    if index_bits == 2 { &WEIGHTS_2 } else { &WEIGHTS_3 }
}

fn expand(level: u8, bits: u32) -> u32 {
    let shifted = u32::from(level) << (8 - bits);
    shifted | (shifted >> bits)
}

fn quantise(v: f32, bits: u32) -> u8 {
    let top = ((1u32 << bits) - 1) as f32;
    (v.clamp(0.0, 255.0) * top / 255.0 + 0.5) as u8
}

fn assign(points: &[[f32; 3]; 16], n: usize, ends: [[u8; 3]; 2], bits: u32, index_bits: u32) -> (u64, [usize; 16]) {
    let w = weights(index_bits);
    let palette: Vec<[u32; 3]> = w
        .iter()
        .map(|&w| {
            core::array::from_fn(|c| (expand(ends[0][c], bits) * (64 - w) + expand(ends[1][c], bits) * w + 32) >> 6)
        })
        .collect();
    let mut index = [0usize; 16];
    let mut error = 0u64;
    for (i, p) in points.iter().enumerate() {
        let (k, e) = palette
            .iter()
            .enumerate()
            .map(|(k, entry)| {
                let e: u64 = (0..n).map(|c| u64::from(entry[c].abs_diff(p[c] as u32).pow(2))).sum();
                (k, e)
            })
            .min_by_key(|&(_, e)| e)
            .unwrap_or((0, 0));
        index[i] = k;
        error += e;
    }
    (error, index)
}

fn principal_ends(points: &[[f32; 3]; 16], n: usize) -> [[f32; 3]; 2] {
    let mean: [f32; 3] = core::array::from_fn(|c| points.iter().map(|p| p[c]).sum::<f32>() / 16.0);
    let mut cov = [[0.0f32; 3]; 3];
    for p in points {
        for i in 0..n {
            for j in 0..n {
                cov[i][j] += (p[i] - mean[i]) * (p[j] - mean[j]);
            }
        }
    }
    let mut axis = [1.0f32; 3];
    for _ in 0..8 {
        let next: [f32; 3] = core::array::from_fn(|i| (0..n).map(|j| cov[i][j] * axis[j]).sum());
        let length = next.iter().map(|v| v * v).sum::<f32>().sqrt();
        if length < 1e-6 {
            break;
        }
        axis = next.map(|v| v / length);
    }
    let project = |p: &[f32; 3]| -> f32 { (0..n).map(|c| (p[c] - mean[c]) * axis[c]).sum() };
    let lo = points.iter().map(project).fold(f32::MAX, f32::min);
    let hi = points.iter().map(project).fold(f32::MIN, f32::max);
    [
        core::array::from_fn(|c| (mean[c] + axis[c] * lo).clamp(0.0, 255.0)),
        core::array::from_fn(|c| (mean[c] + axis[c] * hi).clamp(0.0, 255.0)),
    ]
}

/// Fits one line to the first `n` channels of `points`: alternating assignment and least squares, then one-step nudges.
fn fit(points: &[[f32; 3]; 16], n: usize, bits: u32, index_bits: u32) -> Fit {
    let mut lo = [255.0f32; 3];
    let mut hi = [0.0f32; 3];
    for p in points {
        for c in 0..n {
            lo[c] = lo[c].min(p[c]);
            hi[c] = hi[c].max(p[c]);
        }
    }
    let w = weights(index_bits);
    let top = ((1u16 << bits) - 1) as u8;
    let mut best = Fit {
        error: u64::MAX,
        ends: [[0; 3]; 2],
        index: [0; 16],
    };
    for mut real in [[lo, hi], principal_ends(points, n)] {
        for round in 0..6 {
            let ends = real.map(|e| e.map(|v| quantise(v, bits)));
            let (error, index) = assign(points, n, ends, bits, index_bits);
            if error < best.error {
                best = Fit { error, ends, index };
            }
            if round == 5 || error == 0 {
                break;
            }
            let (mut aa, mut ab, mut bb) = (0.0f32, 0.0f32, 0.0f32);
            let (mut ax, mut bx) = ([0.0f32; 3], [0.0f32; 3]);
            for (i, p) in points.iter().enumerate() {
                let v = w[index[i]] as f32 / 64.0;
                let u = 1.0 - v;
                aa += u * u;
                ab += u * v;
                bb += v * v;
                for c in 0..n {
                    ax[c] += u * p[c];
                    bx[c] += v * p[c];
                }
            }
            #[allow(clippy::suspicious_operation_groupings)]
            let det = aa * bb - ab * ab;
            if det.abs() < 1e-6 {
                break;
            }
            real = [
                core::array::from_fn(|c| ((bb * ax[c] - ab * bx[c]) / det).clamp(0.0, 255.0)),
                core::array::from_fn(|c| ((aa * bx[c] - ab * ax[c]) / det).clamp(0.0, 255.0)),
            ];
        }
    }
    let mut improved = true;
    while improved && best.error > 0 {
        improved = false;
        for end in 0..2 {
            for c in 0..n {
                for delta in [-1i32, 1] {
                    let v = i32::from(best.ends[end][c]) + delta;
                    if !(0..=i32::from(top)).contains(&v) {
                        continue;
                    }
                    let mut ends = best.ends;
                    ends[end][c] = v as u8;
                    let (error, index) = assign(points, n, ends, bits, index_bits);
                    if error < best.error {
                        best = Fit { error, ends, index };
                        improved = true;
                    }
                }
            }
        }
    }
    best
}

/// Makes the anchor index (pixel 0) fit in one bit less by swapping the endpoints.
fn normalise(fit: &mut Fit, index_bits: u32) {
    if fit.index[0] >= 1 << (index_bits - 1) {
        fit.ends.swap(0, 1);
        for k in &mut fit.index {
            *k = (1 << index_bits) - 1 - *k;
        }
    }
}

struct Writer {
    bits: u128,
    at: u32,
}

impl Writer {
    fn put(&mut self, value: u32, n: u32) {
        self.bits |= u128::from(value) << self.at;
        self.at += n;
    }
}

fn pack(mode: Mode, rotation: u32, select: bool, color: &mut Fit, alpha: &mut Fit) -> [u8; 16] {
    let (color_set, alpha_set) = if select { (1, 0) } else { (0, 1) };
    normalise(color, mode.index_bits[color_set]);
    normalise(alpha, mode.index_bits[alpha_set]);
    let mut w = Writer { bits: 0, at: 0 };
    w.put(1 << mode.number, mode.number + 1);
    w.put(rotation, 2);
    if mode.number == 4 {
        w.put(u32::from(select), 1);
    }
    for c in 0..3 {
        for end in 0..2 {
            w.put(u32::from(color.ends[end][c]), mode.color_bits);
        }
    }
    for end in 0..2 {
        w.put(u32::from(alpha.ends[end][0]), mode.alpha_bits);
    }
    for set in 0..2 {
        let (fit, bits) = if set == color_set {
            (&*color, mode.index_bits[set])
        } else {
            (&*alpha, mode.index_bits[set])
        };
        for (i, &k) in fit.index.iter().enumerate() {
            w.put(k as u32, if i == 0 { bits - 1 } else { bits });
        }
    }
    w.bits.to_le_bytes()
}

/// The block's total squared error and its bytes for the best of modes 4 and 5 over the four rotations.
pub(super) fn block(rgba: &[[u8; 4]; 16]) -> Option<(u64, [u8; 16])> {
    let mut best: Option<(u64, [u8; 16])> = None;
    for rotation in 0..4u32 {
        let coded: [[u8; 4]; 16] = core::array::from_fn(|i| {
            let mut p = rgba[i];
            if rotation != 0 {
                p.swap(3, rotation as usize - 1);
            }
            p
        });
        let colour: [[f32; 3]; 16] =
            core::array::from_fn(|i| [f32::from(coded[i][0]), f32::from(coded[i][1]), f32::from(coded[i][2])]);
        let alpha: [[f32; 3]; 16] = core::array::from_fn(|i| [f32::from(coded[i][3]), 0.0, 0.0]);
        for (mode, selects) in [(MODE4, &[false, true][..]), (MODE5, &[false][..])] {
            for &select in selects {
                let (color_set, alpha_set) = if select { (1, 0) } else { (0, 1) };
                let mut c = fit(&colour, 3, mode.color_bits, mode.index_bits[color_set]);
                let mut a = fit(&alpha, 1, mode.alpha_bits, mode.index_bits[alpha_set]);
                let error = c.error + a.error;
                if best.is_none_or(|(e, _)| error < e) {
                    best = Some((error, pack(mode, rotation, select, &mut c, &mut a)));
                }
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codecs::bcn::bc7_block;

    fn error(a: &[[u8; 4]; 16], b: &[[u8; 4]; 16]) -> u64 {
        (0..16)
            .map(|i| (0..4).map(|c| u64::from(a[i][c].abs_diff(b[i][c]).pow(2))).sum::<u64>())
            .sum()
    }

    #[test]
    fn independent_alpha_blocks_decode_to_the_reported_error() {
        let mut used = alloc::collections::BTreeSet::new();
        for seed in 0..40u32 {
            let rgba: [[u8; 4]; 16] = core::array::from_fn(|i| {
                let t = (i as u32 * 17 + seed * 5) % 16;
                let u = (i as u32 * 7 + seed) % 16;
                let base = [(seed * 37 % 200) as u8, 90, 160];
                [
                    base[0] + t as u8 * 3,
                    base[1] + t as u8 * 2,
                    base[2] - t as u8 * 4,
                    (u * 16) as u8,
                ]
            });
            let (reported, bytes) = block(&rgba).unwrap();
            used.insert(bytes[0].trailing_zeros());
            assert_eq!(error(&bc7_block(&bytes), &rgba), reported, "seed {seed}");
        }
        assert!(used.contains(&4) || used.contains(&5), "{used:?}");
    }

    #[test]
    fn rotation_moves_a_varying_channel_into_alpha() {
        let rgba: [[u8; 4]; 16] = core::array::from_fn(|i| [10, 200, (i % 4 * 80) as u8, 128]);
        let (reported, bytes) = block(&rgba).unwrap();
        assert_eq!(error(&bc7_block(&bytes), &rgba), reported);
        assert!(reported < 16 * 4, "mode {}: {reported}", bytes[0].trailing_zeros());
    }
}
