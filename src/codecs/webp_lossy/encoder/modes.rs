//! Rate distortion choice of the prediction modes of a macroblock.

use super::{MacroblockInfo, Vp8Encoder};
use crate::codecs::webp_lossy::arithmetic_encoder::tree_decisions;
use crate::codecs::webp_lossy::common::*;
use crate::codecs::webp_lossy::prediction::*;
use crate::codecs::webp_lossy::transform;
use std::io::Write;
use std::sync::OnceLock;

const LAMBDA_SCALE: f64 = 0.1;
const QUANT_LAMBDA: f64 = 0.05;
const NONZERO_BITS: f64 = 3.0;
const LEVEL_BITS: f64 = 2.0;
const ZERO_BITS: f64 = 0.8;
const EMPTY_BLOCK_BITS: f64 = 0.4;
const END_OF_BLOCK_BITS: f64 = 1.0;
const LUMA_MODES: [LumaMode; 4] = [LumaMode::DC, LumaMode::V, LumaMode::H, LumaMode::TM];
const CHROMA_MODES: [ChromaMode; 4] = [ChromaMode::DC, ChromaMode::V, ChromaMode::H, ChromaMode::TM];
const SUBBLOCK_MODES: [IntraMode; 10] = [
    IntraMode::DC,
    IntraMode::TM,
    IntraMode::VE,
    IntraMode::HE,
    IntraMode::LD,
    IntraMode::RD,
    IntraMode::VR,
    IntraMode::VL,
    IntraMode::HD,
    IntraMode::HU,
];

/// Levels of a block (natural order, like `block`) chosen by a search over the last non-zero level and the choice
/// between the rounded level and the one below it, priced with the constant bit estimates of `rate`; scan positions
/// below `first` stay zero.
pub(super) fn quantise_block(block: &[i32; 16], dc_step: i32, ac_step: i32, first: usize) -> [i32; 16] {
    let scan = |p: usize| usize::from(ZIGZAG[p]);
    let step = |p: usize| f64::from(if scan(p) == 0 { dc_step } else { ac_step });
    let value = |p: usize| f64::from(block[scan(p)].unsigned_abs()) / step(p);
    let mut zero_cost = [0.0_f64; 17];
    for p in first..16 {
        zero_cost[p + 1] = zero_cost[p] + value(p).powi(2);
    }
    // States are scan positions plus one; `first` stands for no non-zero level yet.
    let mut best = [f64::INFINITY; 17];
    let mut from = [0_usize; 17];
    let mut chosen = [0_i32; 17];
    best[first] = 0.0;
    for p in first..16 {
        let x = value(p);
        let rounded = (x + 0.5).floor() as i32;
        for level in [rounded, rounded - 1] {
            if level < 1 {
                continue;
            }
            let bits = NONZERO_BITS + LEVEL_BITS * f64::from(level.unsigned_abs().ilog2());
            let distortion = (x - f64::from(level)).powi(2);
            for j in first..=p {
                if !best[j].is_finite() {
                    continue;
                }
                let cost = best[j]
                    + (zero_cost[p] - zero_cost[j])
                    + distortion
                    + QUANT_LAMBDA * (bits + ZERO_BITS * (p - j) as f64);
                if cost < best[p + 1] {
                    best[p + 1] = cost;
                    from[p + 1] = j;
                    chosen[p + 1] = level;
                }
            }
        }
    }
    let mut last = first;
    let mut total = f64::INFINITY;
    for j in first..=16 {
        if !best[j].is_finite() {
            continue;
        }
        let tail = zero_cost[16] - zero_cost[j];
        let end = if j == 16 { 0.0 } else { QUANT_LAMBDA * END_OF_BLOCK_BITS };
        if best[j] + tail + end < total {
            total = best[j] + tail + end;
            last = j;
        }
    }
    let mut out = [0_i32; 16];
    let mut at = last;
    while at > first {
        let p = at - 1;
        out[scan(p)] = chosen[at] * block[scan(p)].signum();
        at = from[at];
    }
    out
}

fn rate(levels: &[i32]) -> f64 {
    levels
        .chunks_exact(16)
        .map(|block| {
            let Some(last) = ZIGZAG.iter().rposition(|&at| block[usize::from(at)] != 0) else {
                return EMPTY_BLOCK_BITS;
            };
            ZIGZAG[..=last]
                .iter()
                .map(|&at| match block[usize::from(at)].unsigned_abs() {
                    0 => ZERO_BITS,
                    level => NONZERO_BITS + LEVEL_BITS * f64::from(level.ilog2()),
                })
                .sum::<f64>()
                + END_OF_BLOCK_BITS
        })
        .sum()
}

fn tree_bits(tree: &[i8], probs: &[u8], value: i8) -> f64 {
    tree_decisions(tree, value, 0)
        .into_iter()
        .map(|(bit, index)| {
            let p = f64::from(probs[index]) / 256.0;
            -if bit { 1.0 - p } else { p }.log2()
        })
        .sum()
}

/// Bits of every subblock mode given the modes above and to the left, indexed by the `IntraMode` values.
fn subblock_mode_bits() -> &'static [[[f64; SUBBLOCK_MODES.len()]; SUBBLOCK_MODES.len()]; SUBBLOCK_MODES.len()] {
    static TABLE: OnceLock<[[[f64; SUBBLOCK_MODES.len()]; SUBBLOCK_MODES.len()]; SUBBLOCK_MODES.len()]> = OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|top| {
            std::array::from_fn(|left| {
                std::array::from_fn(|mode| {
                    tree_bits(&KEYFRAME_BPRED_MODE_TREE, &KEYFRAME_BPRED_MODE_PROBS[top][left], mode as i8)
                })
            })
        })
    })
}

fn squared_error(a: &[u8], b: &[u8]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2))
        .sum()
}

impl<W: Write> Vp8Encoder<W> {
    fn lambda(&self) -> f64 {
        LAMBDA_SCALE * f64::from(self.segments[0].yac).powi(2)
    }

    pub(super) fn choose_macroblock_info(&self, mbx: usize, mby: usize) -> MacroblockInfo {
        let lambda = self.lambda();
        let (mut luma_mode, mut best) = (LumaMode::DC, f64::MAX);
        for mode in LUMA_MODES {
            let cost = self.luma16_cost(mode, mbx, mby, lambda);
            if cost < best {
                (luma_mode, best) = (mode, cost);
            }
        }
        let (bpred, bcost) = self.choose_subblock_modes(mbx, mby, lambda);
                let luma_bpred = (bcost < best).then_some(bpred);
        if luma_bpred.is_some() {
            luma_mode = LumaMode::B;
        }
        let (mut chroma_mode, mut best) = (ChromaMode::DC, f64::MAX);
        for mode in CHROMA_MODES {
            let cost = self.chroma_cost(mode, mbx, mby, lambda);
            if cost < best {
                (chroma_mode, best) = (mode, cost);
            }
        }
        MacroblockInfo {
            luma_mode,
            luma_bpred,
            chroma_mode,
            segment_id: None,
            coeffs_skipped: false,
        }
    }

    fn luma16_cost(&self, mode: LumaMode, mbx: usize, mby: usize, lambda: f64) -> f64 {
        let mut predicted = self.get_predicted_luma_block_16x16(mode, mbx, mby);
        let blocks = self.get_luma_blocks_from_predicted_16x16(&predicted, mbx, mby);
        let mut coeffs = self.get_luma_block_coeffs_16x16(blocks, &self.segments[0]);
        let bits = rate(&coeffs.y2_coeffs) + rate(&coeffs.y_coeffs);
        let residue = self.get_dequantized_blocks_from_coeffs_luma_16x16(&mut coeffs);
        let width = usize::from(self.macroblock_width) * 16;
        let mut distortion = 0.0;
        for (i, block) in residue.chunks_exact(16).enumerate() {
            let (x0, y0) = (1 + (i % 4) * 4, 1 + (i / 4) * 4);
            add_residue(&mut predicted, block.try_into().expect("16 values"), y0, x0, LUMA_STRIDE);
            for y in 0..4 {
                let source = (mby * 16 + y0 - 1 + y) * width + mbx * 16 + x0 - 1;
                let at = (y0 + y) * LUMA_STRIDE + x0;
                distortion += squared_error(&predicted[at..at + 4], &self.frame.ybuf[source..source + 4]);
            }
        }
        distortion + lambda * bits
    }

    fn chroma_cost(&self, mode: ChromaMode, mbx: usize, mby: usize, lambda: f64) -> f64 {
        let width = usize::from(self.macroblock_width) * 8;
        let mut total = 0.0;
        for (top, left, source) in [
            (&self.top_border_u, &self.left_border_u, &self.frame.ubuf),
            (&self.top_border_v, &self.left_border_v, &self.frame.vbuf),
        ] {
            let mut predicted = self.get_predicted_chroma_block(mode, mbx, mby, top, left);
            let blocks = self.get_chroma_blocks_from_predicted(&predicted, source, mbx, mby);
            let coeffs = self.get_chroma_block_coeffs(blocks);
            let residue = self.get_dequantized_blocks_from_coeffs_chroma(&coeffs);
            total += lambda * rate(&coeffs);
            for (i, block) in residue.chunks_exact(16).enumerate() {
                let (x0, y0) = (1 + (i % 2) * 4, 1 + (i / 2) * 4);
                add_residue(&mut predicted, block.try_into().expect("16 values"), y0, x0, CHROMA_STRIDE);
                for y in 0..4 {
                    let at = (y0 + y) * CHROMA_STRIDE + x0;
                    let from = (mby * 8 + y0 - 1 + y) * width + mbx * 8 + x0 - 1;
                    total += squared_error(&predicted[at..at + 4], &source[from..from + 4]);
                }
            }
        }
        total
    }

    fn choose_subblock_modes(&self, mbx: usize, mby: usize, lambda: f64) -> ([IntraMode; 16], f64) {
        const STRIDE: usize = 1 + 16 + 4;
        let width = usize::from(self.macroblock_width) * 16;
        let segment = self.segments[0];
        let mut buffer = create_border_luma(
            mbx,
            mby,
            self.macroblock_width.into(),
            &self.top_border_y,
            &self.left_border_y,
        );
        let mut modes = [IntraMode::DC; 16];
        let mut total = 0.0;
        for index in 0..16 {
            let (x0, y0) = ((index % 4) * 4 + 1, (index / 4) * 4 + 1);
            let source = (mby * 16 + y0 - 1) * width + mbx * 16 + x0 - 1;
            let mut best: Option<(f64, [u8; LUMA_BLOCK_SIZE], IntraMode)> = None;
            for mode in SUBBLOCK_MODES {
                let mut trial = buffer;
                match mode {
                    IntraMode::TM => predict_tmpred(&mut trial, 4, x0, y0, STRIDE),
                    IntraMode::VE => predict_bvepred(&mut trial, x0, y0, STRIDE),
                    IntraMode::HE => predict_bhepred(&mut trial, x0, y0, STRIDE),
                    IntraMode::DC => predict_bdcpred(&mut trial, x0, y0, STRIDE),
                    IntraMode::LD => predict_bldpred(&mut trial, x0, y0, STRIDE),
                    IntraMode::RD => predict_brdpred(&mut trial, x0, y0, STRIDE),
                    IntraMode::VR => predict_bvrpred(&mut trial, x0, y0, STRIDE),
                    IntraMode::VL => predict_bvlpred(&mut trial, x0, y0, STRIDE),
                    IntraMode::HD => predict_bhdpred(&mut trial, x0, y0, STRIDE),
                    IntraMode::HU => predict_bhupred(&mut trial, x0, y0, STRIDE),
                }
                let mut block = [0i32; 16];
                for y in 0..4 {
                    for x in 0..4 {
                        block[y * 4 + x] = i32::from(self.frame.ybuf[source + y * width + x])
                            - i32::from(trial[(y0 + y) * STRIDE + x0 + x]);
                    }
                }
                transform::dct4x4(&mut block);
                let levels = quantise_block(&block, i32::from(segment.ydc), i32::from(segment.yac), 0);
                let (sx, sy) = (index % 4, index / 4);
                let top = if sy == 0 { self.top_b_pred[mbx * 4 + sx] } else { modes[index - 4] };
                let left = if sx == 0 { self.left_b_pred[sy] } else { modes[index - 1] };
                let bits = rate(&levels)
                    + subblock_mode_bits()[top as usize][left as usize][mode as usize];
                for (i, (c, &l)) in block.iter_mut().zip(&levels).enumerate() {
                    *c = l * i32::from(if i > 0 { segment.yac } else { segment.ydc });
                }
                transform::idct4x4(&mut block);
                add_residue(&mut trial, &block, y0, x0, STRIDE);
                let mut distortion = 0.0;
                for y in 0..4 {
                    let at = (y0 + y) * STRIDE + x0;
                    distortion += squared_error(&trial[at..at + 4], &self.frame.ybuf[source + y * width..][..4]);
                }
                let cost = distortion + lambda * bits;
                if best.as_ref().is_none_or(|b| cost < b.0) {
                    best = Some((cost, trial, mode));
                }
            }
            let (cost, trial, mode) = best.expect("ten modes tried");
            buffer = trial;
            modes[index] = mode;
            total += cost;
        }
        (modes, total)
    }
}
