//! Lossy JPEG XL encoder: `VarDCT` with 8x8 transforms only, XYB colour, a global quantiser with a multiplier per block, Gaborish (pre-compensated) and EPF, chroma from luma fixed at the default, prefix coded; alpha is a lossless modular extra channel.

mod bits;
mod entropy;
pub(crate) mod icc;
mod modular;

use bits::BitSink;
use entropy::{Coder, pack_signed};

use crate::{
    Error, Result,
    codecs::jxl_dec::{
        headers::{DEFAULT_OPSIN_BIASES, DEFAULT_OPSIN_INVERSE_MATRIX, DEFAULT_QUANT_BIASES},
        modular::predictor::Predictor,
        vardct::{
            dequant::DequantMatrices,
            hf_pass::natural_order,
            transform::{TransformType, fdct_2d},
        },
    },
};

const GROUP_BLOCKS: usize = 32;
const GROUP_PIXELS: usize = GROUP_BLOCKS * 8;
const LF_GROUP_BLOCKS: usize = 256;
const CONTEXTS: usize = 495 * 3;
const COEFF_FREQ_CONTEXT: [u32; 63] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 15, 16, 16, 17, 17, 18, 18, 19, 19, 20, 20, 21, 21, 22, 22,
    23, 23, 23, 23, 24, 24, 24, 24, 25, 25, 25, 25, 26, 26, 26, 26, 27, 27, 27, 27, 28, 28, 28, 28, 29, 29, 29, 29, 30,
    30, 30, 30,
];
const COEFF_NUM_NONZERO_CONTEXT: [u32; 63] = [
    0, 31, 62, 62, 93, 93, 93, 93, 123, 123, 123, 123, 152, 152, 152, 152, 152, 152, 152, 152, 180, 180, 180, 180, 180,
    180, 180, 180, 180, 180, 180, 180, 206, 206, 206, 206, 206, 206, 206, 206, 206, 206, 206, 206, 206, 206, 206, 206,
    206, 206, 206, 206, 206, 206, 206, 206, 206, 206, 206, 206, 206, 206, 206,
];
const QUANT_SCALE: f32 = 50000.0;
const MAX_GLOBAL_SCALE: u32 = 60000;
const X_QM_SCALE: u32 = 1;
const B_QM_SCALE: u32 = 1;
const AQ_STRENGTH: f32 = 0.4;
const AQ_LEVEL: f32 = 0.12;
const DC_QUANT_FACTOR: u32 = 4;
const EPF_SHARPNESS: i32 = 4;
const LUMA_ZERO_THRESHOLD: f32 = 0.62;
const CHROMA_ZERO_THRESHOLD: f32 = 0.9;

/// Distance (butteraugli style, 1 is visually lossless) for a quality from 0 to 100, as cjxl maps it.
fn distance(quality: u8) -> f32 {
    let q = f32::from(quality.min(100));
    if q >= 30.0 {
        0.1 + (100.0 - q) * 0.09
    } else {
        53.0 / 3000.0 * q * q - 23.0 / 20.0 * q + 25.0
    }
}

fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn invert3(m: &[f32; 9]) -> [f32; 9] {
    let m: Vec<f64> = m.iter().map(|&v| f64::from(v)).collect();
    let c = [
        m[4] * m[8] - m[5] * m[7],
        m[2] * m[7] - m[1] * m[8],
        m[1] * m[5] - m[2] * m[4],
        m[5] * m[6] - m[3] * m[8],
        m[0] * m[8] - m[2] * m[6],
        m[2] * m[3] - m[0] * m[5],
        m[3] * m[7] - m[4] * m[6],
        m[1] * m[6] - m[0] * m[7],
        m[0] * m[4] - m[1] * m[3],
    ];
    let det = m[0] * c[0] + m[1] * c[3] + m[2] * c[6];
    c.map(|v| (v / det) as f32)
}

struct Planes {
    /// Padded to whole blocks, X, Y and B.
    data: [Vec<f32>; 3],
    stride: usize,
}

fn to_xyb(planes: &[Vec<u16>], w: usize, h: usize, bits: u8, blocks: (usize, usize)) -> Planes {
    let max = (1u32 << bits) - 1;
    let lut: Vec<f32> = (0..=max).map(|v| srgb_to_linear(v as f32 / max as f32)).collect();
    let (stride, rows) = (blocks.0 * 8, blocks.1 * 8);
    let m = invert3(&DEFAULT_OPSIN_INVERSE_MATRIX);
    let bias = DEFAULT_OPSIN_BIASES;
    let cbrt_bias = bias.map(f32::cbrt);
    let mut out = [
        vec![0f32; stride * rows],
        vec![0f32; stride * rows],
        vec![0f32; stride * rows],
    ];
    for y in 0..rows {
        let sy = y.min(h - 1);
        for x in 0..stride {
            let i = sy * w + x.min(w - 1);
            let (r, g, b) = (
                lut[usize::from(planes[0][i])],
                lut[usize::from(planes[1][i])],
                lut[usize::from(planes[2][i])],
            );
            let l = (m[0] * r + m[1] * g + m[2] * b - bias[0]).cbrt() + cbrt_bias[0];
            let mm = (m[3] * r + m[4] * g + m[5] * b - bias[1]).cbrt() + cbrt_bias[1];
            let s = (m[6] * r + m[7] * g + m[8] * b - bias[2]).cbrt() + cbrt_bias[2];
            let at = y * stride + x;
            out[0][at] = (l - mm) * 0.5;
            out[1][at] = l.midpoint(mm);
            out[2][at] = s;
        }
    }
    out = out.map(|plane| inverse_gaborish(&plane, stride, rows));
    Planes { data: out, stride }
}

const GABORISH_SIDE: f32 = 0.115_169_525;
const GABORISH_DIAGONAL: f32 = 0.061_248_592;
const EPF_ITERATIONS: u64 = 2;
const GABORISH_ITERATIONS: usize = 8;

fn gaborish(plane: &[f32], stride: usize, rows: usize) -> Vec<f32> {
    let centre = 1.0 / (1.0 + 4.0 * (GABORISH_SIDE + GABORISH_DIAGONAL));
    let at = |x: isize, y: isize| {
        plane[y.clamp(0, rows as isize - 1) as usize * stride + x.clamp(0, stride as isize - 1) as usize]
    };
    let mut out = vec![0f32; plane.len()];
    for y in 0..rows as isize {
        for x in 0..stride as isize {
            let sides = at(x - 1, y) + at(x + 1, y) + at(x, y - 1) + at(x, y + 1);
            let diagonals = at(x - 1, y - 1) + at(x + 1, y - 1) + at(x - 1, y + 1) + at(x + 1, y + 1);
            out[y as usize * stride + x as usize] =
                centre * (at(x, y) + GABORISH_SIDE * sides + GABORISH_DIAGONAL * diagonals);
        }
    }
    out
}

/// Pre-compensates the decoder's Gaborish smoothing: a plane whose smoothed version is `target`.
fn inverse_gaborish(target: &[f32], stride: usize, rows: usize) -> Vec<f32> {
    let mut x = target.to_vec();
    for _ in 0..GABORISH_ITERATIONS {
        let smoothed = gaborish(&x, stride, rows);
        for ((v, t), s) in x.iter_mut().zip(target).zip(&smoothed) {
            *v += t - s;
        }
    }
    x
}

struct Quantiser {
    lf_step: [f32; 3],
    ac_step: [[f32; 64]; 3],
}

impl Quantiser {
    fn new(global_scale: u32, dc_quant: u32) -> Result<Self> {
        let matrices = DequantMatrices::defaults()?;
        let qm = [
            0.8f32.powi(X_QM_SCALE as i32 - 2),
            1.0,
            0.8f32.powi(B_QM_SCALE as i32 - 2),
        ];
        let mut ac_step = [[0f32; 64]; 3];
        for c in 0..3 {
            let weights = matrices.get_transposed(c, TransformType::Dct8);
            for i in 0..64 {
                ac_step[c][i] = weights[i] * 65536.0 / global_scale as f32 * qm[c];
            }
        }
        let m_lf = [1.0f32 / 32.0, 1.0 / 4.0, 1.0 / 2.0];
        let lf_step =
            m_lf.map(|m| (f64::from(m) * 512.0 / (u64::from(global_scale) * u64::from(dc_quant)) as f64) as f32);
        Ok(Self { lf_step, ac_step })
    }
}

const BASE_BLOCK_MUL: u32 = 32;
const MAX_BLOCK_MUL: u32 = 255;

fn dequantise(q: i32, c: usize) -> f32 {
    let bias = DEFAULT_QUANT_BIASES[c];
    let v = q as f32;
    if q.abs() <= 1 {
        v * bias
    } else {
        v - DEFAULT_QUANT_BIASES[3] / v
    }
}

fn quantise(value: f32, step: f32, c: usize) -> i32 {
    let a = value.abs() / step;
    if a < if c == 1 {
        LUMA_ZERO_THRESHOLD
    } else {
        CHROMA_ZERO_THRESHOLD
    } {
        return 0;
    }
    let base = a.round() as i32;
    let best = (base - 1..=base + 1)
        .filter(|&q| q >= 1)
        .min_by(|&p, &q| {
            (a - dequantise(p, c).abs())
                .abs()
                .total_cmp(&(a - dequantise(q, c).abs()).abs())
        })
        .unwrap_or(1);
    if value < 0.0 { -best } else { best }
}

/// Quantisation multiplier per block: busy blocks (large AC energy in Y) are quantised coarser, flat ones finer.
fn block_multipliers(xyb: &Planes, blocks: (usize, usize), base: u32) -> Vec<u32> {
    let (bw, bh) = blocks;
    let alpha = AQ_STRENGTH;
    let mut activity = Vec::with_capacity(bw * bh);
    let mut buf = [0f32; 64];
    for by in 0..bh {
        for bx in 0..bw {
            for y in 0..8 {
                let row = (by * 8 + y) * xyb.stride + bx * 8;
                buf[y * 8..y * 8 + 8].copy_from_slice(&xyb.data[1][row..row + 8]);
            }
            fdct_2d(&mut buf, 8, 8, 8);
            activity.push(buf[1..].iter().map(|v| v.abs()).sum::<f32>() / 63.0 + 1e-3);
        }
    }
    let smooth: Vec<f32> = (0..bw * bh)
        .map(|i| {
            let (x, y) = (i % bw, i / bw);
            let (mut sum, mut n) = (0.0, 0.0);
            for yy in y.saturating_sub(1)..(y + 2).min(bh) {
                for xx in x.saturating_sub(1)..(x + 2).min(bw) {
                    sum += activity[yy * bw + xx];
                    n += 1.0;
                }
            }
            sum / n
        })
        .collect();
    let mean_log = smooth.iter().map(|a| a.ln()).sum::<f32>() / smooth.len() as f32;
    let level = AQ_LEVEL;
    smooth
        .iter()
        .map(|a| {
            let log_factor = (mean_log - a.ln()) * alpha;
            let log_factor = (log_factor / level).round() * level;
            ((base as f32 * log_factor.exp()).round() as u32).clamp(1, MAX_BLOCK_MUL)
        })
        .collect()
}

/// Quantised DC and AC coefficients of every block, X, Y and B (as luma-corrected), blocks in raster order.
struct Coefficients {
    /// Quantisation multiplier of every block (1 to `MAX_BLOCK_MUL`).
    mul: Vec<u32>,
    dc: [Vec<i32>; 3],
    ac: Vec<[[i32; 63]; 3]>,
}

fn transform_blocks(xyb: &Planes, blocks: (usize, usize), q: &Quantiser, mul: &[u32]) -> Coefficients {
    let (bw, bh) = blocks;
    let mut dc = [vec![0i32; bw * bh], vec![0i32; bw * bh], vec![0i32; bw * bh]];
    let mut ac = vec![[[0i32; 63]; 3]; bw * bh];
    let mut buf = [[0f32; 64]; 3];
    for by in 0..bh {
        for bx in 0..bw {
            for c in 0..3 {
                for y in 0..8 {
                    let row = (by * 8 + y) * xyb.stride + bx * 8;
                    buf[c][y * 8..y * 8 + 8].copy_from_slice(&xyb.data[c][row..row + 8]);
                }
                fdct_2d(&mut buf[c], 8, 8, 8);
            }
            let i = by * bw + bx;
            let step = |c: usize, pos: usize| q.ac_step[c][pos] / mul[i] as f32;
            let y_dc = quantise_dc(buf[1][0], q.lf_step[1]);
            dc[1][i] = y_dc;
            dc[0][i] = quantise_dc(buf[0][0], q.lf_step[0]);
            dc[2][i] = quantise_dc(buf[2][0] - y_dc as f32 * q.lf_step[1], q.lf_step[2]);
            let mut y_deq = [0f32; 64];
            for pos in 1..64 {
                let (qy, qx) = (
                    quantise(buf[1][pos], step(1, pos), 1),
                    quantise(buf[0][pos], step(0, pos), 0),
                );
                y_deq[pos] = dequantise(qy, 1) * step(1, pos);
                let qb = quantise(buf[2][pos] - y_deq[pos], step(2, pos), 2);
                ac[i][0][pos - 1] = qx;
                ac[i][1][pos - 1] = qy;
                ac[i][2][pos - 1] = qb;
            }
        }
    }
    Coefficients {
        mul: mul.to_vec(),
        dc,
        ac,
    }
}

fn quantise_dc(value: f32, step: f32) -> i32 {
    (value / step).round() as i32
}

/// Entropy coding tokens (context, value) of the coefficients of pass group (`gx`, `gy`).
fn group_tokens(coeffs: &Coefficients, blocks: (usize, usize), gx: usize, gy: usize) -> Vec<(u32, u32)> {
    let (bw, bh) = blocks;
    let (x0, y0) = (gx * GROUP_BLOCKS, gy * GROUP_BLOCKS);
    let (gw, gh) = (GROUP_BLOCKS.min(bw - x0), GROUP_BLOCKS.min(bh - y0));
    let order = natural_order(0);
    let mut non_zeros_row = [vec![0u32; gw + 33], vec![0u32; gw + 33], vec![0u32; gw + 33]];
    let mut tokens = Vec::new();
    for y in 0..gh {
        for x in 0..gw {
            let block = &coeffs.ac[(y0 + y) * bw + x0 + x];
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
                let block_ctx = c_loop;
                let coefficients = &block[c];
                let mut non_zeros = coefficients.iter().filter(|&&v| v != 0).count() as u32;
                row[x] = non_zeros;
                tokens.push(((block_ctx + ctx_idx * 3) as u32, non_zeros));
                if non_zeros == 0 {
                    continue;
                }
                let mut prev_nonzero = usize::from(non_zeros <= 4);
                for (i, &(cx, cy)) in order[1..].iter().enumerate() {
                    let nz = (non_zeros - 1) as usize;
                    let ctx = (COEFF_NUM_NONZERO_CONTEXT[nz] + COEFF_FREQ_CONTEXT[i]) as usize * 2 + prev_nonzero;
                    let v = coefficients[usize::from(cx) * 8 + usize::from(cy) - 1];
                    tokens.push(((block_ctx * 458 + 37 * 3 + ctx) as u32, pack_signed(v)));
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

fn lf_global(global_scale: u32, dc_quant: u32, alpha: Option<&AlphaPlane>) -> BitSink {
    let mut out = BitSink::new();
    out.flag(true);
    out.u32_dist(global_scale, [(11, 1), (11, 2049), (12, 4097), (16, 8193)]);
    out.u32_dist(dc_quant, [(0, 16), (5, 1), (8, 1), (16, 1)]);
    out.flag(false);
    out.put(4, 0);
    out.put(4, 0);
    out.put(4, 0);
    out.put(4, 0);
    let map: Vec<u8> = (0..39).map(|i| (i / 13) as u8).collect();
    entropy::write_cluster_map(&mut out, &map, 3);
    out.flag(true);
    out.flag(false);
    if let Some(alpha) = alpha {
        if alpha.width <= GROUP_PIXELS && alpha.height <= GROUP_PIXELS {
            alpha.write_rect(&mut out, 0, 0, alpha.width, alpha.height);
        } else {
            modular::write_empty_stream(&mut out, &alpha_tree());
        }
    }
    out
}

struct AlphaPlane {
    width: usize,
    height: usize,
    data: Vec<i32>,
}

impl AlphaPlane {
    fn new(plane: &[u16], width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            data: plane.iter().map(|&v| i32::from(v)).collect(),
        }
    }

    fn write_rect(&self, out: &mut BitSink, x0: usize, y0: usize, w: usize, h: usize) {
        let data: Vec<i32> = (0..h)
            .flat_map(|y| {
                self.data[(y0 + y) * self.width + x0..(y0 + y) * self.width + x0 + w]
                    .iter()
                    .copied()
            })
            .collect();
        let channel = modular::Channel {
            width: w,
            height: h,
            data: &data,
        };
        modular::write_adaptive_stream(out, &[channel], &alpha_tree());
    }
}

const DC_ERROR_SPLITS: [i32; 5] = [2, 6, 16, 40, 100];

/// Weighted predictor with the leaf chosen by the size of its recent errors.
fn by_error() -> modular::Tree {
    use modular::{PROPERTY_MAX_ERROR, Tree};
    let mut tree = Tree::Leaf(Predictor::SelfCorrecting, 0);
    for &split in &DC_ERROR_SPLITS {
        tree = Tree::Split {
            property: PROPERTY_MAX_ERROR,
            value: split,
            above: Box::new(Tree::Leaf(Predictor::SelfCorrecting, 0)),
            below: Box::new(tree),
        };
    }
    tree
}

fn alpha_tree() -> modular::Tree {
    by_error()
}

fn dc_tree() -> modular::Tree {
    use modular::{PROPERTY_CHANNEL, Tree};
    let by_error = by_error;
    let split_channel = |value: i32, above: Tree, below: Tree| Tree::Split {
        property: PROPERTY_CHANNEL,
        value,
        above: Box::new(above),
        below: Box::new(below),
    };
    split_channel(1, by_error(), split_channel(0, by_error(), by_error()))
}

fn lf_group(coeffs: &Coefficients, blocks: (usize, usize), index: usize, per_row: usize) -> BitSink {
    let (bw, bh) = blocks;
    let (x0, y0) = ((index % per_row) * LF_GROUP_BLOCKS, (index / per_row) * LF_GROUP_BLOCKS);
    let (w, h) = (LF_GROUP_BLOCKS.min(bw - x0), LF_GROUP_BLOCKS.min(bh - y0));
    let mut planes: [Vec<i32>; 3] = std::array::from_fn(|_| Vec::with_capacity(w * h));
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                planes[c].push(coeffs.dc[c][(y0 + y) * bw + x0 + x]);
            }
        }
    }
    let mut out = BitSink::new();
    out.put(2, 0);
    let channel = |data| modular::Channel {
        width: w,
        height: h,
        data,
    };
    modular::write_adaptive_stream(
        &mut out,
        &[
            channel(&planes[1][..]),
            channel(&planes[0][..]),
            channel(&planes[2][..]),
        ],
        &dc_tree(),
    );
    let nb_bits = (w * h).next_power_of_two().trailing_zeros();
    out.put(nb_bits, (w * h - 1) as u64);
    let zeros = vec![0i32; (w * h * 2).max((w.div_ceil(8)) * (h.div_ceil(8)))];
    let cfl = (w * 8).div_ceil(64) * (h * 8).div_ceil(64);
    let cfl_size = ((w * 8).div_ceil(64), (h * 8).div_ceil(64));
    let mut block_info = vec![0i32; w * h * 2];
    for y in 0..h {
        for x in 0..w {
            block_info[w * h + y * w + x] = coeffs.mul[(y0 + y) * bw + x0 + x] as i32 - 1;
        }
    }
    let sharpness = vec![EPF_SHARPNESS; w * h];
    let meta = [
        modular::Channel {
            width: cfl_size.0,
            height: cfl_size.1,
            data: &zeros[..cfl],
        },
        modular::Channel {
            width: cfl_size.0,
            height: cfl_size.1,
            data: &zeros[..cfl],
        },
        modular::Channel {
            width: w * h,
            height: 2,
            data: &block_info,
        },
        modular::Channel {
            width: w,
            height: h,
            data: &sharpness,
        },
    ];
    let leaf = |offset| modular::Node::Leaf {
        predictor: Predictor::Zero,
        offset,
    };
    let tree = [
        modular::Node::Decision { property: 0, value: 1 },
        modular::Node::Decision { property: 0, value: 2 },
        leaf(0),
        leaf(EPF_SHARPNESS),
        modular::Node::Decision { property: 2, value: 0 },
        modular::Node::Leaf {
            predictor: Predictor::Gradient,
            offset: 0,
        },
        leaf(0),
    ];
    let leaf_of = |channel: usize, _x: usize, y: usize| match (channel, y) {
        (0 | 1, _) => 0,
        (3, _) => 1,
        (_, 0) => 3,
        _ => 2,
    };
    modular::write_leaf_stream(&mut out, &meta, &tree, Predictor::Zero, false, &leaf_of);
    out
}

fn image_header(w: usize, h: usize, bits: u8, gray: bool, alpha: bool) -> BitSink {
    let mut out = BitSink::new();
    out.put(16, 0x0AFF);
    out.flag(false);
    let size = [(9, 1), (13, 1), (18, 1), (30, 1)];
    out.u32_dist(h as u32, size);
    out.put(3, 0);
    out.u32_dist(w as u32, size);
    out.flag(false);
    out.flag(false);
    out.flag(false);
    if bits == 8 {
        out.put(2, 0);
    } else {
        out.put(2, 0b11);
        out.put(6, u64::from(bits - 1));
    }
    out.flag(bits <= 14);
    if alpha {
        out.put(2, 1);
        if bits == 8 {
            out.flag(true);
        } else {
            out.flag(false);
            out.put(2, 0);
            out.flag(false);
            out.put(2, 0b11);
            out.put(6, u64::from(bits - 1));
            out.put(2, 0);
            out.put(2, 0);
            out.flag(false);
        }
    } else {
        out.put(2, 0);
    }
    out.flag(true);
    if gray {
        out.flag(false);
        out.flag(false);
        out.put(2, 1);
        out.put(2, 1);
        out.flag(false);
        out.put(2, 2);
        out.put(4, 13 - 2);
        out.put(2, 1);
    } else {
        out.flag(true);
    }
    out.put(2, 0);
    out.flag(true);
    out.pad_to_byte();
    out
}

fn frame_header(sections: &[usize], alpha: bool) -> BitSink {
    let mut out = BitSink::new();
    out.flag(false);
    out.put(2, 0);
    out.flag(false);
    out.put(2, 0);
    out.put(2, 0);
    if alpha {
        out.put(2, 0);
    }
    out.put(3, u64::from(X_QM_SCALE));
    out.put(3, u64::from(B_QM_SCALE));
    out.put(2, 0);
    out.flag(false);
    out.put(2, 0);
    if alpha {
        out.put(2, 0);
    }
    out.flag(true);
    out.put(2, 0);
    out.flag(false);
    out.flag(true);
    out.flag(false);
    out.put(2, EPF_ITERATIONS);
    if EPF_ITERATIONS > 0 {
        for _ in 0..3 {
            out.flag(false);
        }
    }
    out.put(2, 0);
    out.put(2, 0);
    out.flag(false);
    out.pad_to_byte();
    for &size in sections {
        out.u32_dist(size as u32, [(10, 0), (14, 1024), (22, 17408), (30, 4_211_712)]);
    }
    out.pad_to_byte();
    out
}

/// Encodes 8 to 16 bit RGB planes; `quality` is 0 to 100.
pub(crate) fn encode(
    planes: &[Vec<u16>],
    alpha: Option<&[u16]>,
    w: usize,
    h: usize,
    bits: u8,
    quality: u8,
) -> Result<Vec<u8>> {
    let gray = planes.len() == 1;
    let expanded;
    let planes = if gray {
        expanded = [planes[0].clone(), planes[0].clone(), planes[0].clone()];
        &expanded[..]
    } else {
        planes
    };
    if planes.len() != 3 || w == 0 || h == 0 || !(8..=16).contains(&bits) || w > 1 << 24 || h > 1 << 24 {
        return Err(Error::unsupported(
            "jxl",
            "lossy encoding needs three colour channels of 8 to 16 bits",
        ));
    }
    let alpha = alpha.map(|plane| AlphaPlane::new(plane, w, h));
    let blocks = (w.div_ceil(8), h.div_ceil(8));
    let scale = (QUANT_SCALE / distance(quality)).max(1.0);
    let base_mul = (scale / MAX_GLOBAL_SCALE as f32).ceil().max(BASE_BLOCK_MUL as f32) as u32;
    let global_scale = (scale / base_mul as f32).round() as u32;
    let dc_quant = DC_QUANT_FACTOR * base_mul;
    let quantiser = Quantiser::new(global_scale, dc_quant)?;
    let xyb = to_xyb(planes, w, h, bits, blocks);
    let mul = block_multipliers(&xyb, blocks, base_mul);
    let coeffs = transform_blocks(&xyb, blocks, &quantiser, &mul);

    let groups = (w.div_ceil(256), h.div_ceil(256));
    let lf_groups = (w.div_ceil(2048), h.div_ceil(2048));
    let streams: Vec<Vec<(u32, u32)>> = (0..groups.1)
        .flat_map(|gy| (0..groups.0).map(move |gx| (gx, gy)))
        .map(|(gx, gy)| group_tokens(&coeffs, blocks, gx, gy))
        .collect();
    let coder = Coder::build(CONTEXTS, streams.iter().map(Vec::as_slice));

    let mut hf_global = BitSink::new();
    hf_global.flag(true);
    hf_global.put((groups.0 * groups.1).next_power_of_two().trailing_zeros(), 0);
    hf_global.put(2, 2);
    coder.write_header(&mut hf_global);
    let group_sections: Vec<BitSink> = streams
        .iter()
        .enumerate()
        .map(|(index, tokens)| {
            let mut out = BitSink::new();
            for &(ctx, value) in tokens {
                coder.put(&mut out, ctx, value);
            }
            if let Some(alpha) = alpha
                .as_ref()
                .filter(|a| a.width > GROUP_PIXELS || a.height > GROUP_PIXELS)
            {
                let (x0, y0) = ((index % groups.0) * GROUP_PIXELS, (index / groups.0) * GROUP_PIXELS);
                alpha.write_rect(&mut out, x0, y0, GROUP_PIXELS.min(w - x0), GROUP_PIXELS.min(h - y0));
            }
            out
        })
        .collect();

    let global = lf_global(global_scale, dc_quant, alpha.as_ref());
    let lf_sections: Vec<BitSink> = (0..lf_groups.0 * lf_groups.1)
        .map(|i| lf_group(&coeffs, blocks, i, lf_groups.0))
        .collect();

    let mut out = image_header(w, h, bits, gray, alpha.is_some()).finish();
    if groups.0 * groups.1 == 1 {
        let mut single = global;
        let mut lf = lf_sections;
        let mut gs = group_sections;
        single = join(single, lf.remove(0));
        single = join(single, hf_global);
        single = join(single, gs.remove(0));
        let body = single.finish();
        out.extend(frame_header(&[body.len()], alpha.is_some()).finish());
        out.extend(body);
    } else {
        let sections: Vec<Vec<u8>> = std::iter::once(global)
            .chain(lf_sections)
            .chain(std::iter::once(hf_global))
            .chain(group_sections)
            .map(BitSink::finish)
            .collect();
        out.extend(frame_header(&sections.iter().map(Vec::len).collect::<Vec<_>>(), alpha.is_some()).finish());
        for s in sections {
            out.extend(s);
        }
    }
    Ok(out)
}

/// Appends `tail`'s bits to `head` without padding between them.
fn join(mut head: BitSink, tail: BitSink) -> BitSink {
    head.append_bits(tail);
    head
}
