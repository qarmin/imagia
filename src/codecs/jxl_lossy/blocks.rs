//! Block layout (8x8, 16x16 and 32x32 DCTs chosen by a rate distortion estimate), quantised coefficients and their entropy coding tokens.

use super::{
    COEFF_FREQ_CONTEXT, COEFF_NUM_NONZERO_CONTEXT, GROUP_BLOCKS, Planes, Quantiser, dequantise, entropy::pack_signed,
    quantise,
};
use crate::{
    codecs::jxl_dec::vardct::{
        hf_pass::natural_order,
        transform::{TransformType, fdct_2d, lf_from_llf},
    },
    prelude::*,
};

/// Weight of one bit against the squared error in quantiser steps (about the slope of the rate distortion curve of a uniform quantiser) when a block size is chosen.
const LAMBDA: f32 = 0.08;
/// Estimated bits of a zero coefficient.
const ZERO_BITS: f32 = 0.1;
const NONZERO_BITS: f32 = 2.5;

pub(super) const SUPPORTED: [TransformType; 3] = [TransformType::Dct8, TransformType::Dct16, TransformType::Dct32];

pub(super) struct VarBlock {
    pub x: usize,
    pub y: usize,
    pub kind: TransformType,
    pub mul: u32,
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

/// Forward transform of the region of `kind` at cell (`x`, `y`), per channel, in the layout the decoder expects.
fn forward(xyb: &Planes, kind: TransformType, x: usize, y: usize) -> [Vec<f32>; 3] {
    let n = side(kind);
    core::array::from_fn(|c| {
        let mut buf = vec![0f32; n * n];
        for row in 0..n {
            let start = (y * 8 + row) * xyb.stride + x * 8;
            buf[row * n..(row + 1) * n].copy_from_slice(&xyb.data[c][start..start + n]);
        }
        fdct_2d(&mut buf, n, n, n);
        buf
    })
}

fn in_corner(kind: TransformType, index: usize) -> bool {
    let (n, blocks) = (side(kind), kind.size_in_blocks().0);
    index / n < blocks && index % n < blocks
}

/// Rate and distortion (in units of the quantiser step) of the coefficients outside the low frequency corner.
fn cost_of(coefficients: &[Vec<f32>; 3], kind: TransformType, steps: &[Vec<f32>; 3], mul: f32) -> f32 {
    let mut cost = 0.0;
    for c in 0..3 {
        for (i, (&v, &step)) in coefficients[c].iter().zip(&steps[c]).enumerate() {
            if in_corner(kind, i) {
                continue;
            }
            let step = step / mul;
            let q = quantise(v, step, c);
            let a = v.abs() / step;
            if q == 0 {
                cost += a.powi(2) + LAMBDA * ZERO_BITS;
            } else {
                let error = a - dequantise(q, c).abs();
                cost += error * error + LAMBDA * (NONZERO_BITS + 2.0 * (q.abs() as f32).log2());
            }
        }
    }
    cost
}

struct Chooser<'a> {
    xyb: &'a Planes,
    q: &'a Quantiser,
    mul: &'a [u32],
    cells: (usize, usize),
}

impl Chooser<'_> {
    fn mean_mul(&self, x: usize, y: usize, size: usize) -> f32 {
        let mut sum = 0.0;
        for dy in 0..size {
            for dx in 0..size {
                sum += self.mul[(y + dy) * self.cells.0 + x + dx] as f32;
            }
        }
        sum / (size * size) as f32
    }

    fn cost(&self, kind: TransformType, x: usize, y: usize) -> f32 {
        let size = kind.size_in_blocks().0;
        cost_of(
            &forward(self.xyb, kind, x, y),
            kind,
            self.q.steps(kind),
            self.mean_mul(x, y, size),
        )
    }

    /// Cheapest tiling of the `size` by `size` cell region at (`x`, `y`).
    fn best(&self, x: usize, y: usize, size: usize, out: &mut Vec<(usize, usize, TransformType)>) -> f32 {
        let kind = match size {
            1 => {
                return {
                    out.push((x, y, TransformType::Dct8));
                    self.cost(TransformType::Dct8, x, y)
                };
            }
            2 => TransformType::Dct16,
            _ => TransformType::Dct32,
        };
        let half = size / 2;
        let mark = out.len();
        let mut split = 0.0;
        for (dx, dy) in [(0, 0), (half, 0), (0, half), (half, half)] {
            split += self.best(x + dx, y + dy, half, out);
        }
        if x + size <= self.cells.0 && y + size <= self.cells.1 {
            let whole = self.cost(kind, x, y);
            if whole < split {
                out.truncate(mark);
                out.push((x, y, kind));
                return whole;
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
    mul: &[u32],
    threads: usize,
) -> Vec<(usize, usize, TransformType)> {
    let chooser = Chooser { xyb, q, mul, cells };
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
    mul: &[u32],
    threads: usize,
) -> Coefficients {
    let (bw, bh) = cells;
    let layout = choose_layout(xyb, cells, q, mul, threads);
    let mut dc = [vec![0i32; bw * bh], vec![0i32; bw * bh], vec![0i32; bw * bh]];
    let mut owner = vec![0usize; bw * bh];
    let mut blocks = Vec::with_capacity(layout.len());
    for (index, &(x, y, kind)) in layout.iter().enumerate() {
        let size = kind.size_in_blocks().0;
        let n = side(kind);
        let mut coefficients = forward(xyb, kind, x, y);
        let mut mean = 0.0;
        for dy in 0..size {
            for dx in 0..size {
                owner[(y + dy) * bw + x + dx] = index;
                mean += mul[(y + dy) * bw + x + dx] as f32;
            }
        }
        let block_mul = ((mean / (size * size) as f32).round() as u32).max(1);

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
            let step = |c: usize| steps[c][pos] / block_mul as f32;
            let qy = quantise(coefficients[1][pos], step(1), 1);
            let qx = quantise(coefficients[0][pos], step(0), 0);
            let y_deq = dequantise(qy, 1) * step(1);
            coefficients[2][pos] -= y_deq;
            let qb = quantise(coefficients[2][pos], step(2), 2);
            ac[0][pos] = qx;
            ac[1][pos] = qy;
            ac[2][pos] = qb;
        }
        blocks.push(VarBlock {
            x,
            y,
            kind,
            mul: block_mul,
            ac,
        });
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
