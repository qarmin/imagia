//! Syntax of P and B slices: skipped and inter coding units, prediction units (§7.3.8.6) and vector differences
//! (§7.3.8.9).

use super::{Parser, Picture, PredictionUnit, Sink, TreeCtx};
use crate::codecs::heif::hevc::{
    Error,
    contexts::ctx,
    motion::{Block, CodedVector, InterSlice, Motion, Mv, PartMode},
};

/// `PartMode`: which way a coding unit is cut and the length of its first part (width or height), in quarters.
#[derive(Clone, Copy)]
struct Partition {
    mode: PartMode,
    quarters: u32,
}

const WHOLE: Partition = Partition {
    mode: PartMode::Whole,
    quarters: 4,
};

impl Partition {
    /// The prediction blocks of a coding block at (`x0`, `y0`).
    fn blocks(self, x0: u32, y0: u32, size: u32) -> impl Iterator<Item = Block> {
        let cut = size * self.quarters / 4;
        let rest = size - cut;
        let half = size / 2;
        let areas = match self.mode {
            PartMode::Whole => [(0, 0, size, size); 4],
            PartMode::Rows => [(0, 0, size, cut), (0, cut, size, rest), (0, 0, 0, 0), (0, 0, 0, 0)],
            PartMode::Columns => [(0, 0, cut, size), (cut, 0, rest, size), (0, 0, 0, 0), (0, 0, 0, 0)],
            PartMode::Quarters => [
                (0, 0, half, half),
                (half, 0, half, half),
                (0, half, half, half),
                (half, half, half, half),
            ],
        };
        let count = match self.mode {
            PartMode::Whole => 1,
            PartMode::Rows | PartMode::Columns => 2,
            PartMode::Quarters => 4,
        };
        areas
            .into_iter()
            .take(count)
            .zip(0..)
            .map(move |((dx, dy, w, h), index)| Block {
                cb: (x0, y0),
                cb_size: size,
                x: x0 + dx,
                y: y0 + dy,
                w,
                h,
                part: self.mode,
                index,
            })
    }
}

/// What the start of a coding unit in a P or B slice says.
pub(super) enum UnitKind {
    Intra,
    /// An inter unit whose prediction is done; `Some` with its transform tree context when a residual follows.
    Inter(Option<TreeCtx>),
}

impl Parser<'_, '_> {
    /// The part of `coding_unit()` before the intra syntax in P and B slices.
    pub(super) fn inter_unit(
        &mut self,
        slice: &InterSlice,
        (x0, y0): (u32, u32),
        log2_size: u8,
        depth: u8,
        sink: &mut impl Sink,
    ) -> Result<UnitKind, Error> {
        let size = 1u32 << log2_size;
        let neighbours = [(i64::from(x0) - 1, i64::from(y0)), (i64::from(x0), i64::from(y0) - 1)];
        let skipped = neighbours
            .into_iter()
            .filter(|&(x, y)| self.pic.available(x0, y0, x, y) && self.pic.skipped[self.pic.idx(x as u32, y as u32)])
            .count();
        let skip = self.flag(ctx::CU_SKIP_FLAG + skipped);
        Picture::fill(|p| &mut p.skipped, self.pic, x0, y0, size, skip);
        if skip {
            for block in WHOLE.blocks(x0, y0, size) {
                let merge_idx = self.merge_idx(slice);
                self.finish_prediction_unit(slice, &block, Err(merge_idx), sink);
            }
            return Ok(UnitKind::Inter(None));
        }
        if self.flag(ctx::PRED_MODE_FLAG) {
            return Ok(UnitKind::Intra);
        }
        let partition = self.partition(log2_size);
        let mut merged = false;
        for block in partition.blocks(x0, y0, size) {
            merged = self.flag(ctx::MERGE_FLAG);
            let motion = if merged {
                Err(self.merge_idx(slice))
            } else {
                Ok(self.coded_vectors(slice, &block, depth)?)
            };
            self.finish_prediction_unit(slice, &block, motion, sink);
        }
        let whole = partition.mode == PartMode::Whole;
        let residual = (whole && merged) || self.flag(ctx::RQT_ROOT_CBF);
        let max_depth = self.sps.max_transform_hierarchy_depth_inter;
        Ok(UnitKind::Inter(residual.then_some(TreeCtx {
            x_cu: x0,
            y_cu: y0,
            log2_cb: log2_size,
            part_nxn: false,
            luma_modes: [1; 4],
            chroma_modes: [1; 4],
            max_depth,
            inter: true,
            split_first: max_depth == 0 && !whole,
        })))
    }

    /// `part_mode` of an inter coding unit (§9.3.3.7).
    fn partition(&mut self, log2_size: u8) -> Partition {
        let halves = |mode| Partition { mode, quarters: 2 };
        if self.flag(ctx::PART_MODE) {
            return WHOLE;
        }
        let rows = self.flag(ctx::PART_MODE + 1);
        let mode = if rows { PartMode::Rows } else { PartMode::Columns };
        if log2_size == self.sps.log2_min_luma_coding_block_size {
            if rows || log2_size == 3 || self.flag(ctx::PART_MODE + 2) {
                return halves(mode);
            }
            return halves(PartMode::Quarters);
        }
        if !self.sps.amp_enabled_flag || self.flag(ctx::PART_MODE + 3) {
            return halves(mode);
        }
        let quarters = if self.bypass() == 1 { 3 } else { 1 };
        Partition { mode, quarters }
    }

    fn merge_idx(&mut self, slice: &InterSlice) -> usize {
        let max = slice.max_merge_candidates as u32 - 1;
        if max == 0 || !self.flag(ctx::MERGE_IDX) {
            return 0;
        }
        1 + self.tr_bypass(max - 1) as usize
    }

    fn coded_vectors(
        &mut self,
        slice: &InterSlice,
        block: &Block,
        depth: u8,
    ) -> Result<[Option<CodedVector>; 2], Error> {
        let small = block.w + block.h == 12;
        let used = if !slice.bi {
            [true, false]
        } else if !small && self.flag(ctx::INTER_PRED_IDC + usize::from(depth)) {
            [true, true]
        } else {
            let second = self.flag(ctx::INTER_PRED_IDC + 4);
            [!second, second]
        };
        let mut coded = [None, None];
        for list in 0..2 {
            if !used[list] {
                continue;
            }
            let ref_idx = self.ref_idx(slice.lists[list].len());
            let implied = list == 1 && slice.mvd_l1_zero && used[0];
            let difference = if implied { Mv::default() } else { self.mvd()? };
            coded[list] = Some(CodedVector {
                ref_idx,
                difference,
                mvp_flag: self.flag(ctx::MVP_FLAG),
            });
        }
        Ok(coded)
    }

    /// `ref_idx_lX`: truncated unary, the first two bins with contexts.
    fn ref_idx(&mut self, count: usize) -> usize {
        let max = count - 1;
        let mut value = 0;
        while value < max {
            let more = if value < 2 {
                self.flag(ctx::REF_IDX + value)
            } else {
                self.bypass() == 1
            };
            if !more {
                break;
            }
            value += 1;
        }
        value
    }

    fn mvd(&mut self) -> Result<Mv, Error> {
        let greater0 = [
            self.flag(ctx::ABS_MVD_GREATER0_FLAG),
            self.flag(ctx::ABS_MVD_GREATER0_FLAG),
        ];
        let mut greater1 = [false; 2];
        for (one, &zero) in greater1.iter_mut().zip(&greater0) {
            *one = zero && self.flag(ctx::ABS_MVD_GREATER1_FLAG);
        }
        let mut value = [0i16; 2];
        for ((v, &nonzero), &large) in value.iter_mut().zip(&greater0).zip(&greater1) {
            if !nonzero {
                continue;
            }
            let magnitude = if large { self.eg_bypass(1)?.saturating_add(2) } else { 1 };
            let negative = self.bypass() == 1;
            let magnitude = i32::try_from(magnitude).map_err(|_| Error::Invalid("motion vector difference"))?;
            *v = i16::try_from(if negative { -magnitude } else { magnitude })
                .map_err(|_| Error::Invalid("motion vector difference"))?;
        }
        Ok(Mv {
            x: value[0],
            y: value[1],
        })
    }

    /// Derives the motion of a block from its coded vectors or its merge index, and predicts it.
    fn finish_prediction_unit(
        &mut self,
        slice: &InterSlice,
        block: &Block,
        coded: Result<[Option<CodedVector>; 2], usize>,
        sink: &mut impl Sink,
    ) {
        let motion: Motion = match coded {
            Ok(vectors) => self.pic.coded_motion(slice, block, &vectors),
            Err(merge_idx) => self
                .pic
                .merge_motion(slice, block, merge_idx, self.pps.log2_parallel_merge_level),
        };
        self.pic.store_motion(block, motion);
        sink.prediction_unit(&PredictionUnit {
            x: block.x,
            y: block.y,
            w: block.w,
            h: block.h,
            motion,
        });
    }
}
