//! Per pass group reconstruction: HF dequantisation, chroma from luma and the inverse block transforms into XYB samples.

use super::{
    dequant::DequantMatrices,
    hf_coeff::{CoeffPlane, View},
    hf_metadata::BlockInfo,
    lf::{LfChannelCorrelation, Quantizer},
    transform::{TransformType, varblock_to_samples},
};
use crate::{Error, Result, prelude::*};

const CODEC: &str = "jxl";

fn bad(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

/// One channel of a group in float samples, `width` by `height`.
#[derive(Clone, Default)]
pub(crate) struct SamplePlane {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
}

pub(crate) struct HfDequantParams<'a> {
    pub quantizer: &'a Quantizer,
    pub matrices: &'a DequantMatrices,
    /// `(quant_bias[0..3], quant_bias_numerator)` from the opsin inverse matrix bundle.
    pub quant_biases: [f32; 4],
    pub x_qm_scale: u32,
    pub b_qm_scale: u32,
    /// Per channel (hshift, vshift), channel order X, Y, B.
    pub shifts: [(u32, u32); 3],
}

struct Varblock {
    sx: usize,
    sy: usize,
    kind: TransformType,
    hf_mul: i32,
}

/// Calls `f` for every varblock that carries data in channel with the given shifts, with its position in that channel's block grid.
fn for_each_varblock(
    block_info: &View<BlockInfo>,
    width: usize,
    height: usize,
    shift: (u32, u32),
    mut f: impl FnMut(Varblock) -> Result<()>,
) -> Result<()> {
    for by in 0..height {
        for bx in 0..width {
            let Some(BlockInfo::Data { dct_select, hf_mul }) = block_info.get(bx, by) else {
                continue;
            };
            let sx = bx >> shift.0;
            let sy = by >> shift.1;
            if shift != (0, 0) {
                if sx << shift.0 != bx || sy << shift.1 != by {
                    continue;
                }
                if !matches!(block_info.get(sx, sy), Some(BlockInfo::Data { .. })) {
                    continue;
                }
            }
            f(Varblock {
                sx,
                sy,
                kind: dct_select,
                hf_mul,
            })?;
        }
    }
    Ok(())
}

#[inline(always)]
fn dequant_row(out: &mut [f32], quantised: &[i32], matrix: &[f32], bias: f32, numerator: f32, mul: f32) {
    for ((out, &q), &m) in out.iter_mut().zip(quantised).zip(matrix) {
        let q = q as f32;
        let q = if q.abs() <= 1.0 { q * bias } else { q - numerator / q };
        *out = q * m * mul;
    }
}

/// Dequantises the HF coefficients of a group into float planes; `width` and `height` are the group size in blocks (the extent of `block_info`).
pub(crate) fn dequant_hf(
    coeffs: &[CoeffPlane; 3],
    block_info: &View<BlockInfo>,
    width: usize,
    height: usize,
    p: &HfDequantParams,
) -> Result<[SamplePlane; 3]> {
    let qm_scale = [
        0.8f32.powi(p.x_qm_scale as i32 - 2),
        1.0,
        0.8f32.powi(p.b_qm_scale as i32 - 2),
    ];
    let numerator = p.quant_biases[3];
    let mut out: [SamplePlane; 3] = core::array::from_fn(|c| SamplePlane {
        width: coeffs[c].width,
        height: coeffs[c].height,
        data: vec![0.0; coeffs[c].data.len()],
    });

    for c in 0..3 {
        let bias = p.quant_biases[c];
        let (src, dst) = (&coeffs[c], &mut out[c]);
        for_each_varblock(block_info, width, height, p.shifts[c], |v| {
            let (bw, bh) = v.kind.size_in_blocks();
            let (w, h) = (bw * 8, bh * 8);
            let (left, top) = (v.sx * 8, v.sy * 8);
            if left + w > src.width || top + h > src.height {
                return Err(bad("varblock outside the group coefficients"));
            }
            let mul = 65536.0 / (p.quantizer.global_scale as f32 * v.hf_mul as f32) * qm_scale[c];
            let matrix = if v.kind.need_transpose() {
                p.matrices.get_transposed(c, v.kind)
            } else {
                p.matrices.get(c, v.kind)
            };
            if matrix.len() != w * h {
                return Err(bad("dequant matrix does not match the varblock"));
            }
            crate::avx2::with_avx2(|| {
                for (y, matrix_row) in matrix.chunks_exact(w).enumerate() {
                    let base = (top + y) * src.width + left;
                    dequant_row(
                        &mut dst.data[base..base + w],
                        &src.data[base..base + w],
                        matrix_row,
                        bias,
                        numerator,
                        mul,
                    );
                }
            });
            Ok(())
        })?;
    }
    Ok(out)
}

/// Adds the per 64x64 luma correlation to the X and B planes; only valid when no channel is subsampled. `x_from_y` and `b_from_y` start at the group origin.
pub(crate) fn chroma_from_luma_hf(
    planes: &mut [SamplePlane; 3],
    x_from_y: &View<i32>,
    b_from_y: &View<i32>,
    corr: &LfChannelCorrelation,
) -> Result<()> {
    let [px, py, pb] = planes;
    let (width, height) = (px.width, px.height);
    if py.width != width || pb.width != width || py.height != height || pb.height != height {
        return Err(bad("chroma from luma needs equal plane sizes"));
    }
    for y in 0..height {
        for x64 in 0..width.div_ceil(64) {
            let kx = x_from_y.get(x64, y / 64).ok_or_else(|| bad("x_from_y out of range"))?;
            let kb = b_from_y.get(x64, y / 64).ok_or_else(|| bad("b_from_y out of range"))?;
            let kx = corr.base_correlation_x + kx as f32 / corr.colour_factor as f32;
            let kb = corr.base_correlation_b + kb as f32 / corr.colour_factor as f32;
            let start = y * width + x64 * 64;
            let end = y * width + (x64 * 64 + 64).min(width);
            for i in start..end {
                let luma = py.data[i];
                px.data[i] += kx * luma;
                pb.data[i] += kb * luma;
            }
        }
    }
    Ok(())
}

/// Inverse transforms all varblocks of a group in place. `lf` are the LF image views at the group origin (channel order X, Y, B, already shifted for subsampling); cells not covered by a varblock take their LF value.
pub(crate) fn transform_group(
    planes: &mut [SamplePlane; 3],
    lf: &[View<f32>; 3],
    block_info: &View<BlockInfo>,
    width: usize,
    height: usize,
    shifts: [(u32, u32); 3],
) -> Result<()> {
    for c in 0..3 {
        let plane = &mut planes[c];
        let stride = plane.width;
        let lf = lf[c];
        for_each_varblock(block_info, width, height, shifts[c], |v| {
            let (bw, bh) = v.kind.size_in_blocks();
            let (left, top) = (v.sx * 8, v.sy * 8);
            if left + bw * 8 > plane.width || top + bh * 8 > plane.height {
                return Err(bad("varblock outside the group samples"));
            }
            for dy in 0..bh {
                for dx in 0..bw {
                    if lf.get(v.sx + dx, v.sy + dy).is_none() {
                        return Err(bad("LF sample out of range"));
                    }
                }
            }
            let lf_at = |x: usize, y: usize| lf.get(v.sx + x, v.sy + y).unwrap_or(0.0);
            let start = top * stride + left;
            varblock_to_samples(v.kind, &lf_at, &mut plane.data[start..], stride);
            Ok(())
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single_block_info(kind: TransformType, hf_mul: i32) -> Vec<BlockInfo> {
        vec![BlockInfo::Data {
            dct_select: kind,
            hf_mul,
        }]
    }

    #[test]
    fn dequant_of_zero_coefficients_stays_zero() {
        let info = single_block_info(TransformType::Dct8, 1);
        let view = View { data: &info, stride: 1 };
        let coeffs = core::array::from_fn(|_| CoeffPlane::new(8, 8));
        let matrices = DequantMatrices::defaults().unwrap();
        let quantizer = Quantizer {
            global_scale: 1000,
            quant_lf: 16,
        };
        let p = HfDequantParams {
            quantizer: &quantizer,
            matrices: &matrices,
            quant_biases: [0.9, 0.9, 0.9, 0.145],
            x_qm_scale: 2,
            b_qm_scale: 2,
            shifts: [(0, 0); 3],
        };
        let out = dequant_hf(&coeffs, &view, 1, 1, &p).unwrap();
        assert!(out.iter().all(|pl| pl.data.iter().all(|&v| v == 0.0)));
    }

    #[test]
    fn dequant_scales_a_large_coefficient() {
        let info = single_block_info(TransformType::Dct8, 2);
        let view = View { data: &info, stride: 1 };
        let mut coeffs: [CoeffPlane; 3] = core::array::from_fn(|_| CoeffPlane::new(8, 8));
        coeffs[1].data[9] = 4;
        let matrices = DequantMatrices::defaults().unwrap();
        let quantizer = Quantizer {
            global_scale: 4096,
            quant_lf: 16,
        };
        let p = HfDequantParams {
            quantizer: &quantizer,
            matrices: &matrices,
            quant_biases: [0.9, 0.9, 0.9, 0.145],
            x_qm_scale: 2,
            b_qm_scale: 2,
            shifts: [(0, 0); 3],
        };
        let out = dequant_hf(&coeffs, &view, 1, 1, &p).unwrap();
        let expected = (4.0 - 0.145 / 4.0) * matrices.get(1, TransformType::Dct8)[9] * (65536.0 / (4096.0 * 2.0));
        assert!((out[1].data[9] - expected).abs() <= expected.abs() * 1e-5);
        assert_eq!(out[0].data[9], 0.0);
    }

    #[test]
    fn chroma_from_luma_adds_the_scaled_luma() {
        let mk = |v: f32| SamplePlane {
            width: 64,
            height: 1,
            data: vec![v; 64],
        };
        let mut planes = [mk(1.0), mk(2.0), mk(3.0)];
        let xf = [84];
        let bf = [-84];
        let corr = LfChannelCorrelation {
            colour_factor: 84,
            base_correlation_x: 0.0,
            base_correlation_b: 1.0,
            x_factor_lf: 128,
            b_factor_lf: 128,
        };
        chroma_from_luma_hf(
            &mut planes,
            &View { data: &xf, stride: 1 },
            &View { data: &bf, stride: 1 },
            &corr,
        )
        .unwrap();
        assert!((planes[0].data[5] - 3.0).abs() < 1e-6);
        assert!((planes[2].data[63] - 3.0).abs() < 1e-6);
    }

    #[test]
    fn dc_only_dct8_block_becomes_flat() {
        let info = single_block_info(TransformType::Dct8, 1);
        let view = View { data: &info, stride: 1 };
        let mut planes: [SamplePlane; 3] = core::array::from_fn(|_| SamplePlane {
            width: 8,
            height: 8,
            data: vec![0.0; 64],
        });
        let lf_data = [[0.5f32], [1.5], [-2.0]];
        let lf = [
            View {
                data: &lf_data[0][..],
                stride: 1,
            },
            View {
                data: &lf_data[1][..],
                stride: 1,
            },
            View {
                data: &lf_data[2][..],
                stride: 1,
            },
        ];
        transform_group(&mut planes, &lf, &view, 1, 1, [(0, 0); 3]).unwrap();
        for (c, expected) in [0.5f32, 1.5, -2.0].into_iter().enumerate() {
            assert!(
                planes[c].data.iter().all(|&v| (v - expected).abs() < 1e-4),
                "channel {c}"
            );
        }
    }
}
