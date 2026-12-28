//! Motion data of inter predicted blocks and its derivation from neighbours: merge candidates (H.265 §8.5.3.2.2 to
//! §8.5.3.2.5), motion vector prediction (§8.5.3.2.6, §8.5.3.2.7) and the temporal candidates (§8.5.3.2.8).

use alloc::sync::Arc;

use crate::{
    codecs::heif::hevc::{
        recon::Frame,
        slice::{PredWeights, SliceHeader, SliceType},
        syntax::Picture,
    },
    prelude::*,
};

/// Motion vector in quarter luma samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mv {
    pub x: i16,
    pub y: i16,
}

impl Mv {
    /// `uLX` of §8.5.3.2.1: the sum wraps at 16 bits.
    pub fn plus(self, delta: Self) -> Self {
        Self {
            x: self.x.wrapping_add(delta.x),
            y: self.y.wrapping_add(delta.y),
        }
    }

    /// The vector for another picture distance (8-179 to 8-183).
    fn scaled(self, distance: i32, neighbour_distance: i32) -> Self {
        let td = neighbour_distance.clamp(-128, 127);
        let tb = distance.clamp(-128, 127);
        if td == 0 {
            return self;
        }
        let tx = (16384 + (td.abs() >> 1)) / td;
        let factor = ((tb * tx + 32) >> 6).clamp(-4096, 4095);
        let scale = |v: i16| {
            let product = factor * i32::from(v);
            (product.signum() * ((product.abs() + 127) >> 8)).clamp(-32768, 32767) as i16
        };
        Self {
            x: scale(self.x),
            y: scale(self.y),
        }
    }
}

/// Motion of a prediction block, per reference list. Lists that are not used hold their default values, so equal
/// motion compares as equal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Motion {
    pub mv: [Mv; 2],
    /// Index into the reference picture list, -1 when the list is not used.
    pub ref_idx: [i8; 2],
    /// Picture order count of the reference pictures.
    pub ref_poc: [i32; 2],
    pub long_term: [bool; 2],
}

impl Default for Motion {
    fn default() -> Self {
        Self::INTRA
    }
}

impl Motion {
    /// No motion: intra predicted or not decoded.
    pub const INTRA: Self = Self {
        mv: [Mv { x: 0, y: 0 }; 2],
        ref_idx: [-1; 2],
        ref_poc: [0; 2],
        long_term: [false; 2],
    };

    pub fn uses(&self, list: usize) -> bool {
        self.ref_idx[list] >= 0
    }

    pub fn is_inter(&self) -> bool {
        self.uses(0) || self.uses(1)
    }

    fn set(&mut self, list: usize, mv: Mv, ref_idx: usize, slice: &InterSlice) {
        let entry = &slice.lists[list][ref_idx];
        self.mv[list] = mv;
        self.ref_idx[list] = ref_idx as i8;
        self.ref_poc[list] = entry.picture.poc;
        self.long_term[list] = entry.long_term;
    }

    fn clear(&mut self, list: usize) {
        self.mv[list] = Mv::default();
        self.ref_idx[list] = -1;
        self.ref_poc[list] = 0;
        self.long_term[list] = false;
    }

    /// Whether an edge between two inter predicted blocks is filtered for their motion alone (§8.7.2.4).
    pub fn differs_visibly(&self, other: &Self) -> bool {
        let far =
            |a: Mv, b: Mv| (i32::from(a.x) - i32::from(b.x)).abs() >= 4 || (i32::from(a.y) - i32::from(b.y)).abs() >= 4;
        let bi = |m: &Self| m.uses(0) && m.uses(1);
        match (bi(self), bi(other)) {
            (true, true) => {
                let ([p0, p1], [q0, q1]) = (self.ref_poc, other.ref_poc);
                let ([a0, a1], [b0, b1]) = (self.mv, other.mv);
                let straight = p0 == q0 && p1 == q1;
                let crossed = p0 == q1 && p1 == q0;
                let straight_far = far(a0, b0) || far(a1, b1);
                let crossed_far = far(a0, b1) || far(a1, b0);
                match (straight, crossed) {
                    (true, true) => straight_far && crossed_far,
                    (true, false) => straight_far,
                    (false, true) => crossed_far,
                    (false, false) => true,
                }
            }
            (false, false) => {
                let (a, b) = (usize::from(!self.uses(0)), usize::from(!other.uses(0)));
                self.ref_poc[a] != other.ref_poc[b] || far(self.mv[a], other.mv[b])
            }
            _ => true,
        }
    }
}

/// Side of the blocks whose motion is kept for later pictures.
const COLLOCATED_LOG2: u32 = 4;

/// A decoded picture other pictures may refer to.
#[derive(Debug)]
pub struct RefPicture {
    pub poc: i32,
    /// Coded size, before cropping.
    pub frame: Frame,
    /// Motion of the top left 4x4 block of every 16x16 block; empty when the picture has intra blocks only.
    motion: Vec<Motion>,
    motion_width: usize,
}

impl RefPicture {
    /// `motion` holds one entry per 4x4 luma block, `width` of them in a row, or nothing.
    pub fn new(poc: i32, frame: Frame, motion: &[Motion], width: usize) -> Self {
        let step = 1 << (COLLOCATED_LOG2 - 2);
        let rows = motion.chunks_exact(width.max(1)).step_by(step);
        Self {
            poc,
            frame,
            motion: rows.flat_map(|row| row.iter().step_by(step).copied()).collect(),
            motion_width: width.div_ceil(step),
        }
    }

    fn collocated(&self, x: u32, y: u32) -> Motion {
        let at = (y >> COLLOCATED_LOG2) as usize * self.motion_width + (x >> COLLOCATED_LOG2) as usize;
        self.motion.get(at).copied().unwrap_or_default()
    }
}

/// An entry of a reference picture list.
#[derive(Debug, Clone)]
pub struct Reference {
    pub picture: Arc<RefPicture>,
    pub long_term: bool,
}

/// What the blocks of a P or B slice need besides the slice header.
#[derive(Debug)]
pub struct InterSlice {
    pub poc: i32,
    pub lists: [Vec<Reference>; 2],
    pub bi: bool,
    pub max_merge_candidates: usize,
    pub mvd_l1_zero: bool,
    pub weights: Option<PredWeights>,
    collocated: Option<Arc<RefPicture>>,
    collocated_from_l0: bool,
    /// `NoBackwardPredFlag`: no reference picture is shown after the current one.
    no_backward: bool,
}

impl InterSlice {
    pub fn new(header: &SliceHeader, poc: i32, lists: [Vec<Reference>; 2]) -> Self {
        let inter = &header.inter;
        let from = usize::from(!inter.collocated_from_l0);
        let collocated = header
            .slice_temporal_mvp_enabled_flag
            .then(|| lists[from].get(usize::from(inter.collocated_ref_idx)))
            .flatten()
            .map(|r| Arc::clone(&r.picture));
        Self {
            poc,
            no_backward: lists.iter().flatten().all(|r| r.picture.poc <= poc),
            lists,
            bi: header.slice_type == SliceType::B,
            max_merge_candidates: usize::from(inter.max_num_merge_cand),
            mvd_l1_zero: inter.mvd_l1_zero_flag,
            weights: inter.weights.clone(),
            collocated,
            collocated_from_l0: inter.collocated_from_l0,
        }
    }
}

/// `PartMode` of an inter coding unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartMode {
    Whole,
    /// Two parts one above the other: `PART_2NxN`, `PART_2NxnU`, `PART_2NxnD`.
    Rows,
    /// Two parts side by side: `PART_Nx2N`, `PART_nLx2N`, `PART_nRx2N`.
    Columns,
    Quarters,
}

/// Position of a prediction block and of its coding block, in luma samples.
#[derive(Debug, Clone, Copy)]
pub struct Block {
    pub cb: (u32, u32),
    pub cb_size: u32,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub part: PartMode,
    pub index: u8,
}

/// Merge candidates found so far; the search stops once the wanted one is known.
struct Candidates {
    list: [Motion; 5],
    len: usize,
}

impl Candidates {
    fn push(&mut self, motion: Motion) {
        self.list[self.len] = motion;
        self.len += 1;
    }
}

/// Which candidates of the list a combined bi-predictive one takes its two halves from (Table 8-6).
const COMBINED: [(usize, usize); 12] = [
    (0, 1),
    (1, 0),
    (0, 2),
    (2, 0),
    (1, 2),
    (2, 1),
    (0, 3),
    (3, 0),
    (1, 3),
    (3, 1),
    (2, 3),
    (3, 2),
];

impl Picture<'_> {
    /// Motion of the block that covers a neighbouring position, when it is available and inter predicted (§6.4.2). Parts
    /// of the same coding block that are not decoded yet hold no motion.
    fn neighbour(&self, b: &Block, x: i64, y: i64) -> Option<Motion> {
        if !self.available(b.x, b.y, x, y) {
            return None;
        }
        Some(self.motion[self.idx(x as u32, y as u32)]).filter(Motion::is_inter)
    }

    /// Motion of the merge candidate `merge_idx`.
    pub fn merge_motion(&self, slice: &InterSlice, block: &Block, merge_idx: usize, parallel_level: u8) -> Motion {
        let mut b = *block;
        if parallel_level > 2 && b.cb_size == 8 {
            b = Block {
                x: b.cb.0,
                y: b.cb.1,
                w: 8,
                h: 8,
                part: PartMode::Whole,
                index: 0,
                ..b
            };
        }
        let mut motion = self.merge_candidate(slice, &b, merge_idx, parallel_level);
        if block.w + block.h == 12 && motion.uses(0) && motion.uses(1) {
            motion.clear(1);
        }
        motion
    }

    fn merge_candidate(&self, slice: &InterSlice, b: &Block, wanted: usize, parallel_level: u8) -> Motion {
        let (x, y) = (i64::from(b.x), i64::from(b.y));
        let (w, h) = (i64::from(b.w), i64::from(b.h));
        let level = u32::from(parallel_level);
        let spatial = |xn: i64, yn: i64| {
            let same_region = x >> level == xn >> level && y >> level == yn >> level;
            if same_region { None } else { self.neighbour(b, xn, yn) }
        };
        let mut found = Candidates {
            list: [Motion::INTRA; 5],
            len: 0,
        };

        let second = b.index == 1;
        let a1 = spatial(x - 1, y + h - 1).filter(|_| !(second && b.part == PartMode::Columns));
        if let Some(m) = a1 {
            found.push(m);
        }
        let b1 = spatial(x + w - 1, y - 1).filter(|_| !(second && b.part == PartMode::Rows));
        if let Some(m) = b1.filter(|_| b1 != a1) {
            found.push(m);
        }
        let b0 = spatial(x + w, y - 1);
        if let Some(m) = b0.filter(|_| b0 != b1) {
            found.push(m);
        }
        let a0 = spatial(x - 1, y + h);
        if let Some(m) = a0.filter(|_| a0 != a1) {
            found.push(m);
        }
        if found.len < 4 {
            let b2 = spatial(x - 1, y - 1);
            if let Some(m) = b2.filter(|_| b2 != a1 && b2 != b1) {
                found.push(m);
            }
        }
        if found.len > wanted {
            return found.list[wanted];
        }

        if found.len < slice.max_merge_candidates {
            let mut m = Motion::INTRA;
            for list in 0..1 + usize::from(slice.bi) {
                if let Some(mv) = self.temporal(slice, b, list, 0) {
                    m.set(list, mv, 0, slice);
                }
            }
            if m.is_inter() {
                found.push(m);
            }
        }
        if found.len > wanted {
            return found.list[wanted];
        }

        let original = found.len;
        if slice.bi && original > 1 {
            for &(l0, l1) in COMBINED.iter().take(original * (original - 1)) {
                if found.len >= slice.max_merge_candidates {
                    break;
                }
                let (first, other) = (found.list[l0], found.list[l1]);
                if !first.uses(0) || !other.uses(1) {
                    continue;
                }
                if first.ref_poc[0] != other.ref_poc[1] || first.mv[0] != other.mv[1] {
                    found.push(Motion {
                        mv: [first.mv[0], other.mv[1]],
                        ref_idx: [first.ref_idx[0], other.ref_idx[1]],
                        ref_poc: [first.ref_poc[0], other.ref_poc[1]],
                        long_term: [first.long_term[0], other.long_term[1]],
                    });
                }
            }
        }
        if found.len > wanted {
            return found.list[wanted];
        }

        let references = if slice.bi {
            slice.lists[0].len().min(slice.lists[1].len())
        } else {
            slice.lists[0].len()
        };
        let zero_index = wanted - found.len;
        let ref_idx = if zero_index < references { zero_index } else { 0 };
        let mut m = Motion::INTRA;
        for list in 0..1 + usize::from(slice.bi) {
            m.set(list, Mv::default(), ref_idx, slice);
        }
        m
    }

    /// Temporal motion vector prediction for reference `ref_idx` of `list`.
    fn temporal(&self, slice: &InterSlice, b: &Block, list: usize, ref_idx: usize) -> Option<Mv> {
        let picture = slice.collocated.as_ref()?;
        let (right, bottom) = (b.x + b.w, b.y + b.h);
        let ctb = self.sps.log2_ctb_size;
        let inside = bottom < self.sps.pic_height_in_luma_samples && right < self.sps.pic_width_in_luma_samples;
        let corner = (inside && b.y >> ctb == bottom >> ctb)
            .then(|| collocated_mv(slice, picture, (right, bottom), list, ref_idx))
            .flatten();
        corner.or_else(|| collocated_mv(slice, picture, (b.x + b.w / 2, b.y + b.h / 2), list, ref_idx))
    }

    /// The motion vector predictor chosen by `mvp_flag` for reference `ref_idx` of `list`.
    pub fn predicted_mv(&self, slice: &InterSlice, b: &Block, list: usize, ref_idx: usize, mvp_flag: bool) -> Mv {
        let target = &slice.lists[list][ref_idx];
        let (x, y) = (i64::from(b.x), i64::from(b.y));
        let (w, h) = (i64::from(b.w), i64::from(b.h));
        let same_picture = |m: &Motion| {
            [list, 1 - list]
                .into_iter()
                .find(|&l| m.uses(l) && m.ref_poc[l] == target.picture.poc)
                .map(|l| m.mv[l])
        };
        let any_picture = |m: &Motion| {
            let l = [list, 1 - list]
                .into_iter()
                .find(|&l| m.uses(l) && m.long_term[l] == target.long_term)?;
            Some(if target.long_term {
                m.mv[l]
            } else {
                let wanted = slice.poc.wrapping_sub(target.picture.poc);
                let own = slice.poc.wrapping_sub(m.ref_poc[l]);
                if wanted == own {
                    m.mv[l]
                } else {
                    m.mv[l].scaled(wanted, own)
                }
            })
        };

        let left = [self.neighbour(b, x - 1, y + h), self.neighbour(b, x - 1, y + h - 1)];
        let above = [
            self.neighbour(b, x + w, y - 1),
            self.neighbour(b, x + w - 1, y - 1),
            self.neighbour(b, x - 1, y - 1),
        ];
        let has_left = left.iter().any(Option::is_some);
        let mut from_left = left.iter().flatten().find_map(same_picture);
        from_left = from_left.or_else(|| left.iter().flatten().find_map(any_picture));
        let mut from_above = above.iter().flatten().find_map(same_picture);
        if !has_left {
            from_left = from_above;
            from_above = above.iter().flatten().find_map(any_picture);
        }

        let mut candidates = [Mv::default(); 2];
        let mut len = 0;
        for mv in [from_left, from_above.filter(|_| from_above != from_left)]
            .into_iter()
            .flatten()
        {
            candidates[len] = mv;
            len += 1;
        }
        let wanted = usize::from(mvp_flag);
        if len <= wanted
            && len < 2
            && let Some(mv) = self.temporal(slice, b, list, ref_idx)
        {
            candidates[len] = mv;
        }
        candidates[wanted]
    }

    /// Stores the motion of a prediction block.
    pub fn store_motion(&mut self, b: &Block, motion: Motion) {
        let columns = b.x as usize >> 2..(b.x + b.w) as usize >> 2;
        for row in b.y as usize >> 2..(b.y + b.h) as usize >> 2 {
            self.motion[row * self.w4..][columns.clone()].fill(motion);
        }
    }

    /// Motion of a block that is not merged: the coded differences added to the predictors.
    pub fn coded_motion(&self, slice: &InterSlice, b: &Block, coded: &[Option<CodedVector>; 2]) -> Motion {
        let mut motion = Motion::INTRA;
        for (list, vector) in coded.iter().enumerate() {
            if let Some(v) = vector {
                let predictor = self.predicted_mv(slice, b, list, v.ref_idx, v.mvp_flag);
                motion.set(list, predictor.plus(v.difference), v.ref_idx, slice);
            }
        }
        motion
    }
}

/// Reference index, vector difference and predictor choice of one list, as coded.
#[derive(Debug, Clone, Copy)]
pub struct CodedVector {
    pub ref_idx: usize,
    pub difference: Mv,
    pub mvp_flag: bool,
}

/// Collocated motion vectors (§8.5.3.2.9).
fn collocated_mv(
    slice: &InterSlice,
    picture: &RefPicture,
    (x, y): (u32, u32),
    list: usize,
    ref_idx: usize,
) -> Option<Mv> {
    let m = picture.collocated(x, y);
    let from = match (m.uses(0), m.uses(1)) {
        (false, false) => return None,
        (false, true) => 1,
        (true, false) => 0,
        (true, true) if slice.no_backward => list,
        (true, true) => usize::from(slice.collocated_from_l0),
    };
    let target = &slice.lists[list][ref_idx];
    if target.long_term != m.long_term[from] {
        return None;
    }
    let wanted = slice.poc.wrapping_sub(target.picture.poc);
    let own = picture.poc.wrapping_sub(m.ref_poc[from]);
    Some(if target.long_term || wanted == own {
        m.mv[from]
    } else {
        m.mv[from].scaled(wanted, own)
    })
}
