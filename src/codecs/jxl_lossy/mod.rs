//! Lossy JPEG XL encoder: `VarDCT` with 8x8, 16x16 and 32x32 DCTs and the small transforms of 8x8 blocks, XYB colour, one quantiser for all blocks, Gaborish (pre-compensated) and EPF, chroma from luma fixed at the default, repeated shapes as patches, rANS coded (prefix codes only in the small header streams); alpha is a lossless modular extra channel.

use crate::prelude::*;
mod ans_enc;
mod bits;
mod blocks;
mod cluster;
mod dct;
mod entropy;
pub(crate) mod icc;
mod learn;
pub(crate) mod lossless;
mod modular;
mod patches;
mod sections;
mod walk;

pub(crate) use bits::BitSink;
use blocks::{Coefficients, group_tokens, transform_blocks};
use entropy::Coder;
use patches::AlphaChannel;
use sections::{AlphaPlane, XybSteps, frame_header, lf_global, lf_group};
pub(crate) use sections::{ImageHead, image_header};

use crate::{
    Error, Result,
    codecs::{
        jxl_dec::{
            headers::{DEFAULT_OPSIN_BIASES, DEFAULT_OPSIN_INVERSE_MATRIX, DEFAULT_QUANT_BIASES},
            vardct::{dequant::DequantMatrices, transform::TransformType},
        },
        jxl_sequence::FramePlace,
    },
};

const GROUP_BLOCKS: usize = 32;
const GROUP_PIXELS: usize = GROUP_BLOCKS * 8;
const LF_GROUP_BLOCKS: usize = 256;
const LF_GROUP_PIXELS: usize = LF_GROUP_BLOCKS * 8;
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
/// Quantiser scales of the X and B channels, each step 25 percent finer; 2 is neutral.
const X_QM_SCALE: u32 = 2;
const B_QM_SCALE: u32 = 3;
const MASKING_STRENGTH: f32 = 1.5;
const DC_QUANT_FACTOR: u32 = 4;
const EPF_SHARPNESS: i32 = 4;
/// Larger shapes that occur only once, like small pictures on a page, are smaller as DCT coefficients.
const SINGLE_PATCH_AREA: usize = 1024;
const ZERO_THRESHOLD: f32 = 0.58;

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

/// X, Y and B of every pixel.
fn to_xyb(planes: &[Vec<u16>], w: usize, h: usize, bits: u8, threads: usize) -> [Vec<f32>; 3] {
    let max = (1u32 << bits) - 1;
    let lut: Vec<f32> = (0..=max).map(|v| srgb_to_linear(v as f32 / max as f32)).collect();
    let m = invert3(&DEFAULT_OPSIN_INVERSE_MATRIX);
    let bias = DEFAULT_OPSIN_BIASES;
    let cbrt_bias = bias.map(f32::cbrt);
    let row_ids: Vec<usize> = (0..h).collect();
    let converted = crate::threading::map_parallel(&row_ids, threads, |&y| {
        let mut row: [Vec<f32>; 3] = core::array::from_fn(|_| Vec::with_capacity(w));
        for i in y * w..(y + 1) * w {
            let (r, g, b) = (
                lut[usize::from(planes[0][i])],
                lut[usize::from(planes[1][i])],
                lut[usize::from(planes[2][i])],
            );
            let l = (m[0] * r + m[1] * g + m[2] * b - bias[0]).cbrt() + cbrt_bias[0];
            let mm = (m[3] * r + m[4] * g + m[5] * b - bias[1]).cbrt() + cbrt_bias[1];
            let s = (m[6] * r + m[7] * g + m[8] * b - bias[2]).cbrt() + cbrt_bias[2];
            row[0].push((l - mm) * 0.5);
            row[1].push(l.midpoint(mm));
            row[2].push(s);
        }
        row
    });
    core::array::from_fn(|c| converted.iter().flat_map(|row| row[c].iter().copied()).collect())
}

/// What the decoder has to smooth to get `xyb`, padded to whole blocks.
fn filtered(xyb: &[Vec<f32>; 3], w: usize, h: usize, blocks: (usize, usize), threads: usize) -> Planes {
    // the decoder smooths up to the edge of the picture, not of the padding
    let stride = blocks.0 * 8;
    let filtered = crate::threading::map_parallel(xyb, threads, |plane| {
        pad(&inverse_gaborish(plane, w, h), w, stride, blocks.1 * 8)
    });
    let out: [Vec<f32>; 3] = filtered.try_into().unwrap_or_else(|_| unreachable!("three planes"));
    Planes { data: out, stride }
}

/// Repeats the last sample of each row and the last row.
fn pad(plane: &[f32], width: usize, stride: usize, rows: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(stride * rows);
    for row in plane.chunks_exact(width) {
        out.extend_from_slice(row);
        out.resize(out.len() + stride - width, row[width - 1]);
    }
    let last = out.len() - stride;
    for _ in plane.len() / width..rows {
        out.extend_from_within(last..last + stride);
    }
    out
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
    /// Quantiser step of every coefficient of the supported transforms per channel (with the multiplier of the blocks), in the layout of the transform.
    ac_steps: Vec<(TransformType, [Vec<f32>; 3])>,
    /// Mean square step of the 8x8 DCT per channel.
    reference: [f32; 3],
}

impl Quantiser {
    fn new(global_scale: u32, block_mul: u32, dc_quant: u32) -> Result<Self> {
        let matrices = DequantMatrices::defaults()?;
        let qm = [
            0.8f32.powi(X_QM_SCALE as i32 - 2),
            1.0,
            0.8f32.powi(B_QM_SCALE as i32 - 2),
        ];
        let ac_steps = blocks::supported()
            .map(|kind| {
                let steps = core::array::from_fn(|c| {
                    let weights = if kind.need_transpose() {
                        matrices.get_transposed(c, kind)
                    } else {
                        matrices.get(c, kind)
                    };
                    weights
                        .iter()
                        .map(|w| w * 65536.0 / global_scale as f32 / block_mul as f32 * qm[c])
                        .collect()
                });
                (kind, steps)
            })
            .collect();
        let m_lf = [1.0f32 / 32.0, 1.0 / 4.0, 1.0 / 2.0];
        let lf_step =
            m_lf.map(|m| (f64::from(m) * 512.0 / (u64::from(global_scale) * u64::from(dc_quant)) as f64) as f32);
        let mut quantiser = Self {
            lf_step,
            ac_steps,
            reference: [0.0; 3],
        };
        let steps = quantiser.steps(TransformType::Dct8);
        quantiser.reference = core::array::from_fn(|c| steps[c][1..].iter().map(|s| s * s).sum::<f32>() / 63.0);
        Ok(quantiser)
    }

    fn steps(&self, kind: TransformType) -> &[Vec<f32>; 3] {
        &self
            .ac_steps
            .iter()
            .find(|(k, _)| *k == kind)
            .expect("supported transform")
            .1
    }
}

const BASE_BLOCK_MUL: u32 = 32;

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
    if a < ZERO_THRESHOLD {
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

/// Mean magnitude of the AC coefficients of the Y channel per 8x8 block.
fn block_activity(xyb: &Planes, blocks: (usize, usize)) -> Vec<f32> {
    let (bw, bh) = blocks;
    let mut activity = Vec::with_capacity(bw * bh);
    let mut buf = [0f32; 64];
    for by in 0..bh {
        for bx in 0..bw {
            for y in 0..8 {
                let row = (by * 8 + y) * xyb.stride + bx * 8;
                buf[y * 8..y * 8 + 8].copy_from_slice(&xyb.data[1][row..row + 8]);
            }
            dct::forward_dct(&mut buf, 8);
            activity.push(buf[1..].iter().map(|v| v.abs()).sum::<f32>() / 63.0 + 1e-3);
        }
    }
    activity
}

/// How visible an error is in each cell, relative to the geometric mean of its 4 by 4 cell region.
fn masking(activity: &[f32], (bw, bh): (usize, usize)) -> Vec<f32> {
    let mut weights = vec![1f32; activity.len()];
    for ry in (0..bh).step_by(4) {
        for rx in (0..bw).step_by(4) {
            let cells = || (ry..(ry + 4).min(bh)).flat_map(|y| (rx..(rx + 4).min(bw)).map(move |x| y * bw + x));
            let mean = cells().map(|i| activity[i].ln()).sum::<f32>() / cells().count() as f32;
            for i in cells() {
                weights[i] = ((mean - activity[i].ln()) * MASKING_STRENGTH).exp();
            }
        }
    }
    weights
}

fn quantise_dc(value: f32, step: f32) -> i32 {
    (value / step).round() as i32
}

/// Encodes 8 to 16 bit RGB planes with an optional alpha plane; `quality` is 0 to 100.
pub(crate) fn encode(
    planes: &[Vec<u16>],
    alpha: Option<&[u16]>,
    w: usize,
    h: usize,
    bits: u8,
    quality: u8,
    threads: usize,
) -> Result<Vec<u8>> {
    let frame = encode_frame(planes, alpha, (w, h), bits, quality, FramePlace::STILL, threads)?;
    let mut out = image_header(&ImageHead {
        width: w,
        height: h,
        bits,
        gray: planes.len() == 1,
        alpha: alpha.is_some(),
        xyb: true,
        loops: None,
    });
    out.extend(frame);
    Ok(out)
}

/// One frame with its header, without the header of the image.
pub(crate) fn encode_frame(
    planes: &[Vec<u16>],
    alpha: Option<&[u16]>,
    (w, h): (usize, usize),
    bits: u8,
    quality: u8,
    place: FramePlace,
    threads: usize,
) -> Result<Vec<u8>> {
    let expanded;
    let planes = if planes.len() == 1 {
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
    let head = FrameHead {
        size: (w, h),
        distance: distance(quality),
        alpha: alpha.as_ref(),
        place,
    };
    let mut xyb = to_xyb(planes, w, h, bits, threads);
    let whole = head.write(&xyb, None, threads)?;
    let steps = XybSteps::for_distance(head.distance);
    let alpha_channel = if alpha.is_some() {
        AlphaChannel::Untouched
    } else {
        AlphaChannel::Absent
    };
    let Some(patched) = patches::find(&in_steps(&xyb, steps), w, alpha_channel, SINGLE_PATCH_AREA) else {
        return Ok(whole);
    };
    for plane in &mut xyb {
        patches::cover(plane, &patched.covered);
    }
    let mut out = lossless::xyb_patch_frame(&patched, steps, alpha.is_some(), threads);
    out.extend(head.write(&xyb, Some(&patched.dictionary), threads)?);
    Ok(if out.len() < whole.len() { out } else { whole })
}

/// Y, X and B - Y as a modular frame holds them.
fn in_steps([x, y, b]: &[Vec<f32>; 3], steps: XybSteps) -> [Vec<i32>; 3] {
    let [step_x, step_y, step_b] = steps.values();
    let rounded = |plane: &[f32], step: f32| -> Vec<i32> { plane.iter().map(|v| (v / step).round() as i32).collect() };
    let y = rounded(y, step_y);
    let b = rounded(b, step_b).iter().zip(&y).map(|(b, y)| b - y).collect();
    [y, rounded(x, step_x), b]
}

struct FrameHead<'a> {
    size: (usize, usize),
    distance: f32,
    alpha: Option<&'a AlphaPlane>,
    place: FramePlace,
}

impl FrameHead<'_> {
    /// The frame with its header; `patches` is the dictionary of the patches the decoder adds to `xyb`.
    fn write(&self, xyb: &[Vec<f32>; 3], patches: Option<&BitSink>, threads: usize) -> Result<Vec<u8>> {
        let &Self {
            size: (w, h),
            distance,
            alpha,
            place,
        } = self;
        let blocks = (w.div_ceil(8), h.div_ceil(8));
        let scale = (QUANT_SCALE / distance).max(1.0);
        let base_mul = (scale / MAX_GLOBAL_SCALE as f32).ceil().max(BASE_BLOCK_MUL as f32) as u32;
        let global_scale = (scale / base_mul as f32).round() as u32;
        let dc_quant = DC_QUANT_FACTOR * base_mul;
        let quantiser = Quantiser::new(global_scale, base_mul, dc_quant)?;
        let xyb = filtered(xyb, w, h, blocks, threads);
        let activity = block_activity(&xyb, blocks);
        let coeffs = transform_blocks(&xyb, blocks, &quantiser, &masking(&activity, blocks), threads);

        let groups = (w.div_ceil(256), h.div_ceil(256));
        let lf_groups = (w.div_ceil(2048), h.div_ceil(2048));
        let streams: Vec<Vec<(u32, u32)>> = (0..groups.1)
            .flat_map(|gy| (0..groups.0).map(move |gx| (gx, gy)))
            .map(|(gx, gy)| group_tokens(&coeffs, blocks, gx, gy))
            .collect();
        let mut coder = Coder::build_ans(CONTEXTS, streams.iter().map(Vec::as_slice));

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
                coder.write_stream(&mut out, tokens);
                if let Some(alpha) = alpha.filter(|a| a.width > GROUP_PIXELS || a.height > GROUP_PIXELS) {
                    let (x0, y0) = ((index % groups.0) * GROUP_PIXELS, (index / groups.0) * GROUP_PIXELS);
                    alpha.write_rect(&mut out, x0, y0, GROUP_PIXELS.min(w - x0), GROUP_PIXELS.min(h - y0));
                }
                out
            })
            .collect();

        let global = lf_global(global_scale, dc_quant, alpha, patches);
        let lf_sections: Vec<BitSink> = (0..lf_groups.0 * lf_groups.1)
            .map(|i| lf_group(&coeffs, blocks, base_mul, i, lf_groups.0))
            .collect();

        if groups.0 * groups.1 == 1 {
            let mut single = global;
            let mut lf = lf_sections;
            let mut gs = group_sections;
            single.append_bits(&lf.remove(0));
            single.append_bits(&hf_global);
            single.append_bits(&gs.remove(0));
            let body = single.finish();
            let mut out = frame_header(&[body.len()], alpha.is_some(), patches.is_some(), place).finish();
            out.extend(body);
            Ok(out)
        } else {
            let sections: Vec<Vec<u8>> = core::iter::once(global)
                .chain(lf_sections)
                .chain(core::iter::once(hf_global))
                .chain(group_sections)
                .map(BitSink::finish)
                .collect();
            let lengths: Vec<usize> = sections.iter().map(Vec::len).collect();
            let mut out = frame_header(&lengths, alpha.is_some(), patches.is_some(), place).finish();
            for s in sections {
                out.extend(s);
            }
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The decoder smooths the picture without its padding, so that has to give the colours back up to the last row and column.
    #[test]
    fn smoothing_the_planes_restores_the_edges() {
        let (w, h) = (11, 5);
        let gray: Vec<u16> = (0..w * h).map(|i| ((i % w) * 20 + (i / w) * 9) as u16).collect();
        let xyb = to_xyb(&[gray.clone(), gray.clone(), gray.clone()], w, h, 8, 1);
        let planes = filtered(&xyb, w, h, (2, 1), 1);
        let picture: Vec<f32> = planes.data[1]
            .chunks_exact(planes.stride)
            .take(h)
            .flat_map(|row| &row[..w])
            .copied()
            .collect();
        let bias = DEFAULT_OPSIN_BIASES[0];
        for (i, (shown, &v)) in gaborish(&picture, w, h).iter().zip(&gray).enumerate() {
            let expected = (srgb_to_linear(f32::from(v) / 255.0) - bias).cbrt() + bias.cbrt();
            assert!((shown - expected).abs() < 1e-3, "{i}: {shown} against {expected}");
        }
    }
}
