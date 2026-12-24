//! Block layout (8x8, 16x16 and 32x32 DCTs and the transforms of a single block, chosen by a rate distortion estimate), quantised coefficients and their entropy coding tokens.

use super::{
    COEFF_FREQ_CONTEXT, COEFF_NUM_NONZERO_CONTEXT, GROUP_BLOCKS, Planes, Quantiser,
    dct::{BLOCK, forward_dct, product},
    dequantise,
    entropy::pack_signed,
    quantise,
};
use crate::{
    codecs::jxl_dec::vardct::{
        hf_pass::natural_order,
        transform::{TransformType, idct_2d, inverse_transform, lf_from_llf},
    },
    prelude::*,
    sync::OnceLock,
};

/// Weight of one bit against the squared error in quantiser steps (about the slope of the rate distortion curve of a uniform quantiser) when a block size is chosen.
const LAMBDA: f32 = 0.05;
/// Estimated bits of a zero coefficient.
const ZERO_BITS: f32 = 0.1;
const NONZERO_BITS: f32 = 2.5;
/// Estimated bits of a block below which it has no coefficients, so that no other transform can be better.
const EMPTY_BLOCK_BITS: f32 = 20.0;
/// How much cheaper another transform has to be than the 8x8 DCT, whose neighbours can still be merged.
const SMALL_TRANSFORM_PENALTY: f32 = 1.1;
/// Blocks are not merged when that makes the squared error of the samples this many times larger: the steps of the large transforms are made for smooth content.
const MAX_ERROR_GROWTH: f32 = 3.0;

const SMALL: [TransformType; 9] = [
    TransformType::Dct4,
    TransformType::Dct4x8,
    TransformType::Dct8x4,
    TransformType::Dct2,
    TransformType::Hornuss,
    TransformType::Afv0,
    TransformType::Afv1,
    TransformType::Afv2,
    TransformType::Afv3,
];
const LARGE: [TransformType; 3] = [TransformType::Dct8, TransformType::Dct16, TransformType::Dct32];

pub(super) fn supported() -> impl Iterator<Item = TransformType> {
    LARGE.into_iter().chain(SMALL)
}

pub(super) struct VarBlock {
    pub x: usize,
    pub y: usize,
    pub kind: TransformType,
    /// Quantised coefficients per channel in the layout of the transform (row-major, `8 * width` per row); the low frequency corner is left zero.
    pub ac: [Vec<i32>; 3],
}

/// Quantised LF samples per 8x8 cell and the blocks, in raster order of their top-left cells.
pub(super) struct Coefficients {
    pub dc: [Vec<i32>; 3],
    pub blocks: Vec<VarBlock>,
    /// Index into `blocks` of the block covering each cell.
    pub owner: Vec<usize>,
}

fn side(kind: TransformType) -> usize {
    8 * kind.size_in_blocks().0
}

type Matrix = [[f32; BLOCK]; BLOCK];

/// A transform of one 8x8 block as products of a row vector with a matrix.
struct SmallTransform {
    kind: TransformType,
    /// One row of coefficients per sample.
    forward: Matrix,
    /// One row of samples per coefficient.
    inverse: Matrix,
}

/// Gauss-Jordan elimination with row pivots.
fn invert(matrix: &Matrix) -> Matrix {
    let mut rows: Vec<Vec<f64>> = matrix
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let identity = (0..BLOCK).map(|j| f64::from(u8::from(i == j)));
            row.iter().map(|&v| f64::from(v)).chain(identity).collect()
        })
        .collect();
    for column in 0..BLOCK {
        let pivot = (column..BLOCK)
            .max_by(|&a, &b| rows[a][column].abs().total_cmp(&rows[b][column].abs()))
            .unwrap_or(column);
        rows.swap(column, pivot);
        let scale = 1.0 / rows[column][column];
        for v in &mut rows[column] {
            *v *= scale;
        }
        let source = rows[column].clone();
        for (_, row) in rows.iter_mut().enumerate().filter(|(i, _)| *i != column) {
            let factor = row[column];
            for (v, s) in row.iter_mut().zip(&source) {
                *v -= factor * s;
            }
        }
    }
    core::array::from_fn(|i| core::array::from_fn(|j| rows[i][BLOCK + j] as f32))
}

fn small_transforms() -> &'static [SmallTransform] {
    static TRANSFORMS: OnceLock<Vec<SmallTransform>> = OnceLock::new();
    TRANSFORMS.get_or_init(|| {
        SMALL
            .iter()
            .map(|&kind| {
                let inverse = core::array::from_fn(|i| {
                    let mut samples = [0f32; BLOCK];
                    samples[i] = 1.0;
                    inverse_transform(kind, &mut samples, 8);
                    samples
                });
                SmallTransform {
                    kind,
                    forward: invert(&inverse),
                    inverse,
                }
            })
            .collect()
    })
}

type Samples = [Vec<f32>; 3];

/// The samples of the region of `side` by `side` samples at cell (`x`, `y`), per channel.
fn region(xyb: &Planes, side: usize, x: usize, y: usize) -> Samples {
    xyb.data.each_ref().map(|plane| {
        let mut out = Vec::with_capacity(side * side);
        for row in y * 8..y * 8 + side {
            out.extend_from_slice(&plane[row * xyb.stride + x * 8..][..side]);
        }
        out
    })
}

/// Forward transform of the samples of a block, in the layout the decoder expects.
fn forward(mut samples: Samples, kind: TransformType) -> Samples {
    if let Some(small) = small_transforms().iter().find(|t| t.kind == kind) {
        samples.map(|plane| product(&plane.as_chunks().0[0], &small.forward).to_vec())
    } else {
        for plane in &mut samples {
            forward_dct(plane, side(kind));
        }
        samples
    }
}

fn in_corner(kind: TransformType, index: usize) -> bool {
    let (n, blocks) = (side(kind), kind.size_in_blocks().0);
    index / n < blocks && index % n < blocks
}

/// Of the coefficients outside the low frequency corner.
struct Cost {
    /// In bits.
    rate: f32,
    /// Squared error in quantiser steps of the transform, weighted with the visibility of the cells it falls into.
    distortion: f32,
    /// The same for the samples, in steps of the 8x8 DCT.
    error: f32,
}

impl Cost {
    fn total(&self) -> f32 {
        self.distortion + LAMBDA * self.rate
    }
}

/// Cost and sample error of a region.
#[derive(Clone, Copy)]
struct Choice {
    cost: f32,
    error: f32,
}

struct Chooser<'a> {
    xyb: &'a Planes,
    q: &'a Quantiser,
    visibility: &'a [f32],
    cells: (usize, usize),
}

impl Chooser<'_> {
    fn cost(&self, samples: &Samples, kind: TransformType, x: usize, y: usize) -> Cost {
        let n = side(kind);
        let size = n / 8;
        let steps = self.q.steps(kind);
        let coefficients = forward(samples.clone(), kind);
        let visible = |i: usize| self.visibility[(y + i / size) * self.cells.0 + x + i % size];
        let mut cost = Cost {
            rate: 0.0,
            distortion: 0.0,
            error: 0.0,
        };
        let mut luma = vec![0f32; n * n];
        for c in [1, 0, 2] {
            let mut errors = vec![0f32; n * n];
            let mut total = 0f32;
            for (i, (&v, &step)) in coefficients[c].iter().zip(&steps[c]).enumerate() {
                if in_corner(kind, i) {
                    continue;
                }
                let v = if c == 2 { v - luma[i] } else { v };
                let q = quantise(v, step, c);
                let a = v / step;
                cost.rate += if q == 0 {
                    ZERO_BITS
                } else {
                    NONZERO_BITS + 2.0 * (q.abs() as f32).log2()
                };
                let decoded = if q == 0 { 0.0 } else { dequantise(q, c) };
                if c == 1 {
                    luma[i] = decoded * step;
                }
                errors[i] = a - decoded;
                total += errors[i] * errors[i];
            }
            if total == 0.0 {
                continue;
            }
            if size == 1 {
                cost.distortion += total * visible(0);
                for (e, step) in errors.iter_mut().zip(&steps[c]) {
                    *e *= step;
                }
                let squared = |values: &[f32]| values.iter().map(|e| e * e).sum::<f32>();
                let squared = match small_transforms().iter().find(|t| t.kind == kind) {
                    Some(small) => squared(&product(&errors.as_chunks().0[0], &small.inverse)) / BLOCK as f32,
                    None => squared(&errors),
                };
                cost.error += squared * visible(0) / self.q.reference[c];
                continue;
            }
            let squared = errors.iter().zip(&steps[c]).map(|(e, s)| (e * s).powi(2)).sum::<f32>();
            let squared = squared * (size * size) as f32 / self.q.reference[c];
            idct_2d(&mut errors, n, n, n);
            let energy = |cell: usize| {
                let (x, y) = (cell % size * 8, cell / size * 8);
                let rows = (y..y + 8).map(|row| errors[row * n + x..][..8].iter().map(|v| v * v).sum::<f32>());
                rows.sum::<f32>()
            };
            let (mut seen, mut all) = (0f32, 0f32);
            for cell in 0..size * size {
                let energy = energy(cell);
                all += energy;
                seen += energy * visible(cell);
            }
            cost.distortion += total * seen / all;
            cost.error += squared * seen / all;
        }
        cost
    }

    /// The best transform of a single block. The transforms are compared by the error of the samples, because their quantiser steps have no common scale.
    fn best_small(&self, x: usize, y: usize) -> (TransformType, Choice) {
        let samples = region(self.xyb, 8, x, y);
        let dct = self.cost(&samples, TransformType::Dct8, x, y);
        let choice = |factor: f32, error: f32| Choice {
            cost: dct.total() * factor,
            error,
        };
        let mut best = (TransformType::Dct8, choice(1.0, dct.error));
        if dct.rate < EMPTY_BLOCK_BITS {
            return best;
        }
        let by_samples = |cost: &Cost| cost.error + LAMBDA * cost.rate;
        for kind in SMALL {
            let cost = self.cost(&samples, kind, x, y);
            let choice = choice(
                SMALL_TRANSFORM_PENALTY * by_samples(&cost) / by_samples(&dct),
                cost.error,
            );
            if choice.cost < best.1.cost {
                best = (kind, choice);
            }
        }
        best
    }

    /// Cheapest tiling of the `size` by `size` cell region at (`x`, `y`).
    fn best(&self, x: usize, y: usize, size: usize, out: &mut Vec<(usize, usize, TransformType)>) -> Choice {
        let kind = match size {
            1 => {
                let (kind, choice) = self.best_small(x, y);
                out.push((x, y, kind));
                return choice;
            }
            2 => TransformType::Dct16,
            _ => TransformType::Dct32,
        };
        let half = size / 2;
        let mark = out.len();
        let mut split = Choice { cost: 0.0, error: 0.0 };
        for (dx, dy) in [(0, 0), (half, 0), (0, half), (half, half)] {
            let part = self.best(x + dx, y + dy, half, out);
            split.cost += part.cost;
            split.error += part.error;
        }
        if x + size <= self.cells.0 && y + size <= self.cells.1 {
            let whole = self.cost(&region(self.xyb, size * 8, x, y), kind, x, y);
            if whole.total() < split.cost && whole.error <= MAX_ERROR_GROWTH * split.error {
                out.truncate(mark);
                out.push((x, y, kind));
                return Choice {
                    cost: whole.total(),
                    error: whole.error,
                };
            }
        }
        split
    }
}

fn clipped_best(chooser: &Chooser, x: usize, y: usize, size: usize, out: &mut Vec<(usize, usize, TransformType)>) {
    let (w, h) = chooser.cells;
    if x >= w || y >= h {
        return;
    }
    if size == 1 {
        chooser.best(x, y, 1, out);
        return;
    }
    if x + size <= w && y + size <= h {
        chooser.best(x, y, size, out);
        return;
    }
    let half = size / 2;
    for (dx, dy) in [(0, 0), (half, 0), (0, half), (half, half)] {
        clipped_best(chooser, x + dx, y + dy, half, out);
    }
}

/// Splits the image into blocks, keeping them inside 32 by 32 cell regions; rows of regions run on `threads` threads.
fn choose_layout(
    xyb: &Planes,
    cells: (usize, usize),
    q: &Quantiser,
    visibility: &[f32],
    threads: usize,
) -> Vec<(usize, usize, TransformType)> {
    let chooser = Chooser {
        xyb,
        q,
        visibility,
        cells,
    };
    let rows: Vec<usize> = (0..cells.1).step_by(4).collect();
    let mut layout: Vec<(usize, usize, TransformType)> = crate::threading::map_parallel(&rows, threads, |&ry| {
        let mut part = Vec::new();
        for rx in (0..cells.0).step_by(4) {
            clipped_best(&chooser, rx, ry, 4, &mut part);
        }
        part
    })
    .into_iter()
    .flatten()
    .collect();
    layout.sort_by_key(|&(x, y, _)| (y, x));
    layout
}

pub(super) fn transform_blocks(
    xyb: &Planes,
    cells: (usize, usize),
    q: &Quantiser,
    visibility: &[f32],
    threads: usize,
) -> Coefficients {
    let (bw, bh) = cells;
    let layout = choose_layout(xyb, cells, q, visibility, threads);
    let mut dc = [vec![0i32; bw * bh], vec![0i32; bw * bh], vec![0i32; bw * bh]];
    let mut owner = vec![0usize; bw * bh];
    let mut blocks = Vec::with_capacity(layout.len());
    for (index, &(x, y, kind)) in layout.iter().enumerate() {
        let size = kind.size_in_blocks().0;
        let n = side(kind);
        let mut coefficients = forward(region(xyb, n, x, y), kind);
        for dy in 0..size {
            for dx in 0..size {
                owner[(y + dy) * bw + x + dx] = index;
            }
        }

        let lf: [Vec<f32>; 3] = core::array::from_fn(|c| {
            let mut corner = vec![0f32; size * size];
            for cy in 0..size {
                corner[cy * size..(cy + 1) * size].copy_from_slice(&coefficients[c][cy * n..cy * n + size]);
            }
            if size > 1 {
                lf_from_llf(kind, &mut corner, size);
            }
            corner
        });
        let mut y_cells = vec![0i32; size * size];
        for i in 0..size * size {
            let (cx, cy) = (x + i % size, y + i / size);
            let y_dc = super::quantise_dc(lf[1][i], q.lf_step[1]);
            y_cells[i] = y_dc;
            dc[1][cy * bw + cx] = y_dc;
            dc[0][cy * bw + cx] = super::quantise_dc(lf[0][i], q.lf_step[0]);
            dc[2][cy * bw + cx] = super::quantise_dc(lf[2][i] - y_dc as f32 * q.lf_step[1], q.lf_step[2]);
        }

        let steps = q.steps(kind);
        let mut ac: [Vec<i32>; 3] = core::array::from_fn(|_| vec![0i32; n * n]);
        for pos in 0..n * n {
            if in_corner(kind, pos) {
                continue;
            }
            let step = |c: usize| steps[c][pos];
            let qy = quantise(coefficients[1][pos], step(1), 1);
            let qx = quantise(coefficients[0][pos], step(0), 0);
            let y_deq = dequantise(qy, 1) * step(1);
            coefficients[2][pos] -= y_deq;
            let qb = quantise(coefficients[2][pos], step(2), 2);
            ac[0][pos] = qx;
            ac[1][pos] = qy;
            ac[2][pos] = qb;
        }
        blocks.push(VarBlock { x, y, kind, ac });
    }
    Coefficients { dc, blocks, owner }
}

/// Entropy coding tokens (context, value) of the coefficients of pass group (`gx`, `gy`), in the order the decoder reads them.
pub(super) fn group_tokens(coeffs: &Coefficients, cells: (usize, usize), gx: usize, gy: usize) -> Vec<(u32, u32)> {
    let (bw, bh) = cells;
    let (x0, y0) = (gx * GROUP_BLOCKS, gy * GROUP_BLOCKS);
    let (gw, gh) = (GROUP_BLOCKS.min(bw - x0), GROUP_BLOCKS.min(bh - y0));
    let mut non_zeros_row = [vec![0u32; gw + 33], vec![0u32; gw + 33], vec![0u32; gw + 33]];
    let mut tokens = Vec::new();
    for y in 0..gh {
        for x in 0..gw {
            let block = &coeffs.blocks[coeffs.owner[(y0 + y) * bw + x0 + x]];
            if (block.x, block.y) != (x0 + x, y0 + y) {
                continue;
            }
            let (w8, _) = block.kind.size_in_blocks();
            let num_blocks = w8 * w8;
            let log = num_blocks.trailing_zeros();
            let order = natural_order(block.kind.order_id());
            let n = 8 * w8;
            for (c_loop, c) in [1usize, 0, 2].into_iter().enumerate() {
                let row = &mut non_zeros_row[c];
                let predicted = if y == 0 {
                    if x == 0 { 32 } else { row[x - 1] }
                } else if x == 0 {
                    row[x]
                } else {
                    (row[x] + row[x - 1] + 1) >> 1
                };
                let predicted = predicted.min(63) as usize;
                let ctx_idx = if predicted >= 8 { 4 + predicted / 2 } else { predicted };
                let coefficients = &block.ac[c];
                let value_at = |&(cx, cy): &(u16, u16)| {
                    let (dx, dy) = if block.kind.need_transpose() {
                        (usize::from(cy), usize::from(cx))
                    } else {
                        (usize::from(cx), usize::from(cy))
                    };
                    coefficients[dy * n + dx]
                };
                let mut non_zeros = order[num_blocks..].iter().filter(|p| value_at(p) != 0).count() as u32;
                let stored = (non_zeros + num_blocks as u32 - 1) >> log;
                for slot in row.iter_mut().skip(x).take(w8) {
                    *slot = stored;
                }
                tokens.push(((c_loop + ctx_idx * 3) as u32, non_zeros));
                if non_zeros == 0 {
                    continue;
                }
                let mut prev_nonzero = usize::from(non_zeros <= 4 * num_blocks as u32);
                for (i, position) in order[num_blocks..].iter().enumerate() {
                    let nz = ((non_zeros - 1) >> log) as usize;
                    let freq = i >> log;
                    let ctx = (COEFF_NUM_NONZERO_CONTEXT[nz] + COEFF_FREQ_CONTEXT[freq]) as usize * 2 + prev_nonzero;
                    let v = value_at(position);
                    tokens.push(((c_loop * 458 + 37 * 3 + ctx) as u32, pack_signed(v)));
                    if v == 0 {
                        prev_nonzero = 0;
                        continue;
                    }
                    prev_nonzero = 1;
                    non_zeros -= 1;
                    if non_zeros == 0 {
                        break;
                    }
                }
            }
        }
    }
    tokens
}
