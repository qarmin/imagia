//! Entropy decoding of the HF coefficients of one pass group (a rectangle of up to 32x32 blocks).

use super::{hf_metadata::BlockInfo, hf_pass::HfPass, lf::HfBlockContext};
use crate::{
    Error, Result,
    codecs::jxl_dec::bitreader::{BitReader, unpack_signed},
    prelude::*,
};

const CODEC: &str = "jxl";

fn bad(message: &str) -> Error {
    Error::corrupt(CODEC, message)
}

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

/// Coefficients of one channel of a group: `width` by `height` samples, 8x8 coefficients per (subsampled) block.
pub(crate) struct CoeffPlane {
    pub width: usize,
    pub height: usize,
    pub data: Vec<i32>,
}

impl CoeffPlane {
    pub(crate) fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            data: vec![0; width * height],
        }
    }
}

/// A read-only window onto a plane of i32 values that starts at the group origin.
#[derive(Clone, Copy)]
pub(crate) struct View<'a, T> {
    pub data: &'a [T],
    pub stride: usize,
}

impl<T: Copy> View<'_, T> {
    pub(crate) fn get(&self, x: usize, y: usize) -> Option<T> {
        self.data.get(y * self.stride + x).copied()
    }
}

pub(crate) struct HfCoeffParams<'a> {
    pub num_hf_presets: u32,
    pub hf_block_ctx: &'a HfBlockContext,
    /// Block info of the group, `width` by `height` blocks.
    pub block_info: View<'a, BlockInfo>,
    pub width: usize,
    pub height: usize,
    pub jpeg_upsampling: [u32; 3],
    /// Quantised LF image at the group origin (channel order X, Y, B), only needed when the context map uses LF thresholds.
    pub lf_quant: Option<[View<'a, i32>; 3]>,
    pub hf_pass: &'a HfPass,
    pub coeff_shift: u32,
}

fn shifts(jpeg_upsampling: [u32; 3]) -> Result<([u32; 3], [u32; 3])> {
    let hscale = jpeg_upsampling.iter().any(|&v| v == 1 || v == 2);
    let vscale = jpeg_upsampling.iter().any(|&v| v == 1 || v == 3);
    let mut hs = [0; 3];
    let mut vs = [0; 3];
    for c in 0..3 {
        let (h, v) = match jpeg_upsampling[c] {
            0 => (hscale, vscale),
            1 => (false, false),
            2 => (false, vscale),
            3 => (hscale, false),
            _ => return Err(bad("invalid jpeg upsampling")),
        };
        hs[c] = h as u32;
        vs[c] = v as u32;
    }
    Ok((hs, vs))
}

/// Decodes the HF coefficients of a group and adds them to `out` (channel order X, Y, B).
pub(crate) fn read_hf_coeff(r: &mut BitReader, p: &HfCoeffParams, out: &mut [CoeffPlane; 3]) -> Result<()> {
    let ctx = p.hf_block_ctx;
    let mut dist = p.hf_pass.clone_decoder();
    let clusters = ctx.num_block_clusters;
    let lf_idx_mul =
        (ctx.lf_thresholds[0].len() + 1) * (ctx.lf_thresholds[1].len() + 1) * (ctx.lf_thresholds[2].len() + 1);
    let hf_idx_mul = ctx.qf_thresholds.len() + 1;
    let (hshifts, vshifts) = shifts(p.jpeg_upsampling)?;

    let hfp_bits = p.num_hf_presets.next_power_of_two().trailing_zeros();
    let hfp = r.read(hfp_bits)?;
    if hfp >= p.num_hf_presets {
        return Err(bad("selected HF preset out of bounds"));
    }
    let ctx_size = 495 * clusters;
    let cluster_map = dist
        .cluster_map()
        .get(ctx_size * hfp as usize..)
        .and_then(|m| m.get(..ctx_size))
        .ok_or_else(|| bad("HF cluster map too short").with_kind(crate::ErrorKind::Truncated))?
        .to_vec();
    dist.begin(r)?;

    let mut non_zeros_row: [Vec<u32>; 3] = core::array::from_fn(|c| vec![0u32; (p.width >> hshifts[c]) + 33]);

    for y in 0..p.height {
        for x in 0..p.width {
            let Some(BlockInfo::Data { dct_select, hf_mul: qf }) = p.block_info.get(x, y) else {
                continue;
            };
            let (w8, h8) = dct_select.size_in_blocks();
            let num_blocks = (w8 * h8) as u32;
            let num_blocks_log = num_blocks.trailing_zeros();
            let order_id = dct_select.order_id();

            let mut lf_idx = 0usize;
            if let Some(lf_quant) = &p.lf_quant {
                for c in [0usize, 2, 1] {
                    let thresholds = &ctx.lf_thresholds[c];
                    lf_idx *= thresholds.len() + 1;
                    let q = lf_quant[c]
                        .get(x >> hshifts[c], y >> vshifts[c])
                        .ok_or_else(|| bad("LF quant out of range"))?;
                    lf_idx += thresholds.iter().filter(|&&t| q > t).count();
                }
            }
            let hf_idx = ctx.qf_thresholds.iter().filter(|&&t| qf > t as i32).count();

            for c_loop in 0..3usize {
                let ch_idx = c_loop * 13 + order_id;
                let c = [1usize, 0, 2][c_loop];
                let sx = x >> hshifts[c];
                let sy = y >> vshifts[c];
                if hshifts[c] != 0 || vshifts[c] != 0 {
                    if sx << hshifts[c] != x || sy << vshifts[c] != y {
                        continue;
                    }
                    if !matches!(p.block_info.get(sx, sy), Some(BlockInfo::Data { .. })) {
                        continue;
                    }
                }

                let idx = (ch_idx * hf_idx_mul + hf_idx) * lf_idx_mul + lf_idx;
                let block_ctx = *ctx
                    .block_ctx_map
                    .get(idx)
                    .ok_or_else(|| bad("block context out of range"))? as usize;
                let row = &mut non_zeros_row[c];
                let predicted = if sy == 0 {
                    if sx == 0 { 32 } else { row[sx - 1] }
                } else if sx == 0 {
                    row[sx]
                } else {
                    (row[sx] + row[sx - 1] + 1) >> 1
                };
                let predicted = predicted.min(63) as usize;
                let ctx_idx = if predicted >= 8 { 4 + predicted / 2 } else { predicted };
                let non_zeros_ctx = block_ctx + ctx_idx * clusters;

                let cluster = *cluster_map
                    .get(non_zeros_ctx)
                    .ok_or_else(|| bad("non zeros context out of range"))?;
                let mut non_zeros = dist.read_clustered(r, cluster, 0)?;
                if non_zeros > (63u32 << num_blocks_log) {
                    return Err(bad("non_zeros too large"));
                }

                let non_zeros_val = (non_zeros + num_blocks - 1) >> num_blocks_log;
                for dx in 0..w8 {
                    if let Some(v) = row.get_mut(sx + dx) {
                        *v = non_zeros_val;
                    }
                }
                if non_zeros == 0 {
                    continue;
                }

                let plane = &mut out[c];
                let mut prev_nonzero = (non_zeros <= num_blocks * 4) as usize;
                let order = p.hf_pass.order(order_id, c);
                let coeff_ctx_base = block_ctx * 458 + 37 * clusters;
                let coeff_clusters = cluster_map
                    .get(coeff_ctx_base..)
                    .and_then(|m| m.get(..458))
                    .ok_or_else(|| bad("coefficient context out of range"))?;
                for (i, &(cx, cy)) in order[num_blocks as usize..].iter().enumerate() {
                    let nz = ((non_zeros - 1) >> num_blocks_log) as usize;
                    let freq = i >> num_blocks_log;
                    let coeff_ctx =
                        (COEFF_NUM_NONZERO_CONTEXT[nz] + COEFF_FREQ_CONTEXT[freq]) as usize * 2 + prev_nonzero;
                    let cluster = *coeff_clusters
                        .get(coeff_ctx)
                        .ok_or_else(|| bad("too many zeros in varblock HF coefficient"))?;
                    let ucoeff = dist.read_clustered(r, cluster, 0)?;
                    if ucoeff == 0 {
                        prev_nonzero = 0;
                        continue;
                    }
                    let coeff = unpack_signed(ucoeff).wrapping_shl(p.coeff_shift);
                    let (mut dx, mut dy) = (cx as usize, cy as usize);
                    if dct_select.need_transpose() {
                        core::mem::swap(&mut dx, &mut dy);
                    }
                    let px = sx * 8 + dx;
                    let py = sy * 8 + dy;
                    if px >= plane.width || py >= plane.height {
                        return Err(bad("HF coefficient outside the group"));
                    }
                    let cell = &mut plane.data[py * plane.width + px];
                    *cell = cell.wrapping_add(coeff);

                    prev_nonzero = 1;
                    non_zeros -= 1;
                    if non_zeros == 0 {
                        break;
                    }
                }
            }
        }
    }
    dist.finalize(r)
}
