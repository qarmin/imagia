//! In-loop filters (H.265 §8.7): deblocking filter, then sample adaptive offset (SAO).
//!
//! Both run on the whole picture after all coding units have been reconstructed.

use crate::{
    codecs::heif::hevc::{
        motion::Motion,
        params::{Pps, Sps},
        recon::Frame,
        scan::CtbLayout,
        syntax::{PredictionUnit, SaoParams},
    },
    prelude::*,
};

/// Per-slice parameters used by the filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SliceFilterParams {
    /// `slice_deblocking_filter_disabled_flag`.
    pub deblocking_disabled: bool,
    /// `slice_beta_offset_div2`.
    pub beta_offset_div2: i8,
    /// `slice_tc_offset_div2`.
    pub tc_offset_div2: i8,
    /// `slice_loop_filter_across_slices_enabled_flag`.
    pub loop_filter_across_slices: bool,
}

/// Bits of [`FilterInfo::edges`]: an edge of a prediction or transform block on the left or top of the unit.
pub const LEFT: u8 = 1;
pub const TOP: u8 = 2;
/// The edge is one of a transform block.
pub const TRANSFORM_LEFT: u8 = 4;
pub const TRANSFORM_TOP: u8 = 8;

/// Information collected during reconstruction, at 4×4 luma granularity.
#[derive(Debug, Clone)]
pub struct FilterInfo {
    /// Width of the grid (in 4×4 units).
    pub w4: usize,
    /// Height of the grid (in 4×4 units).
    pub h4: usize,
    /// Block edges at each unit: [`LEFT`], [`TOP`], [`TRANSFORM_LEFT`] and [`TRANSFORM_TOP`].
    pub edges: Vec<u8>,
    /// `QpY` of the coding unit covering each unit.
    pub qp_y: Vec<i8>,
    /// Samples that must not be modified by filters (PCM with loop filter disabled, or
    /// transquant bypass).
    pub no_filter: Vec<bool>,
    /// Index into `slices` of the slice covering each unit (in decoding order).
    pub slice: Vec<u16>,
    /// Parameters of each slice, in decoding order.
    pub slices: Vec<SliceFilterParams>,
    /// SAO parameters per CTB, raster order.
    pub sao: Vec<SaoParams>,
    /// Motion covering each unit; empty for a picture of I slices.
    pub motion: Vec<Motion>,
    /// Units of transform blocks with luma coefficients; empty like `motion`.
    coded: Vec<bool>,
}

impl FilterInfo {
    /// Creates empty information for a picture.
    pub fn new(sps: &Sps, layout: &CtbLayout) -> Self {
        let w4 = sps.pic_width_in_luma_samples.div_ceil(4) as usize;
        let h4 = sps.pic_height_in_luma_samples.div_ceil(4) as usize;
        let n = w4 * h4;
        Self {
            w4,
            h4,
            edges: vec![0; n],
            qp_y: vec![0; n],
            no_filter: vec![false; n],
            slice: vec![0; n],
            slices: Vec::new(),
            sao: vec![SaoParams::default(); (layout.width * layout.height) as usize],
            motion: Vec::new(),
            coded: Vec::new(),
        }
    }

    /// Prepares for the first P or B slice of the picture.
    pub fn enable_inter(&mut self) {
        if self.motion.is_empty() {
            self.motion = vec![Motion::INTRA; self.edges.len()];
            self.coded = vec![false; self.edges.len()];
        }
    }

    pub fn is_inter(&self, x: u32, y: u32) -> bool {
        self.motion.get(self.at(x, y)).is_some_and(Motion::is_inter)
    }

    pub fn store_motion(&mut self, pu: &PredictionUnit) {
        let columns = pu.x as usize >> 2..(pu.x + pu.w) as usize >> 2;
        for row in pu.y as usize >> 2..(pu.y + pu.h) as usize >> 2 {
            self.motion[row * self.w4..][columns.clone()].fill(pu.motion);
        }
    }

    /// Marks a square transform block with luma coefficients.
    pub fn mark_coded(&mut self, x: u32, y: u32, size: u32) {
        if self.coded.is_empty() {
            return;
        }
        let columns = x as usize >> 2..(x + size) as usize >> 2;
        for row in y as usize >> 2..(y + size) as usize >> 2 {
            self.coded[row * self.w4..][columns.clone()].fill(true);
        }
    }

    /// Boundary strength (§8.7.2.4) of the edge between the units `p` and `q`.
    fn strength(&self, p: usize, q: usize, transform_edge: bool) -> i32 {
        let (Some(mp), Some(mq)) = (self.motion.get(p), self.motion.get(q)) else {
            return 2;
        };
        if !mp.is_inter() || !mq.is_inter() {
            2
        } else if transform_edge && (self.coded[p] || self.coded[q]) {
            1
        } else {
            i32::from(mp.differs_visibly(mq))
        }
    }

    /// Whether the loop filters skip some samples of the luma area from `from` to `to` (exclusive).
    fn keeps_samples(&self, from: (u32, u32), to: (u32, u32)) -> bool {
        (from.1..to.1)
            .step_by(4)
            .any(|y| self.no_filter[self.at(from.0, y)..=self.at(to.0 - 1, y)].contains(&true))
    }

    fn at(&self, x: u32, y: u32) -> usize {
        (y as usize >> 2) * self.w4 + (x as usize >> 2)
    }
}

/// `β′` for Q = 16..=51 (Table 8-12); 0 below 16.
const BETA_TABLE: [i32; 36] = [
    6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 20, 22, 24, 26, 28, 30, 32, 34, 36, 38, 40, 42, 44, 46, 48, 50, 52,
    54, 56, 58, 60, 62, 64,
];

/// `tC′` for Q = 18..=53 (Table 8-12); 0 below 18.
const TC_TABLE: [i32; 36] = [
    1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 5, 5, 6, 6, 7, 8, 9, 10, 11, 13, 14, 16, 18, 20, 22, 24,
];

fn beta_prime(q: i32) -> i32 {
    if q < 16 { 0 } else { BETA_TABLE[(q - 16) as usize] }
}

fn tc_prime(q: i32) -> i32 {
    if q < 18 { 0 } else { TC_TABLE[(q - 18) as usize] }
}

/// Chroma QP mapping (Table 8-10) for `ChromaArrayType` 1, `Min(qPi, 51)` otherwise.
pub(crate) fn chroma_qp(qpi: i32, chroma_array_type: u8) -> i32 {
    if chroma_array_type != 1 {
        return qpi.min(51);
    }
    match qpi {
        ..30 => qpi,
        30..=43 => [29, 30, 31, 32, 33, 33, 34, 34, 35, 35, 36, 36, 37, 37][(qpi - 30) as usize],
        _ => qpi - 6,
    }
}

/// What every filter pass reads: the per-unit information, the parameter sets and the CTB layout.
struct Params<'a> {
    info: &'a FilterInfo,
    sps: &'a Sps,
    pps: &'a Pps,
    layout: &'a CtbLayout,
}

/// Pictures below this many luma samples are filtered on the calling thread.
const MIN_PARALLEL_SAMPLES: u32 = 4 << 20;

fn filter_threads(sps: &Sps, threads: usize) -> usize {
    if sps
        .pic_width_in_luma_samples
        .saturating_mul(sps.pic_height_in_luma_samples)
        >= MIN_PARALLEL_SAMPLES
    {
        threads
    } else {
        1
    }
}

/// Applies the deblocking filter to `frame` in place (§8.7.2). With `threads` above 1 every pass is split in bands
/// of rows: vertical edges touch only their own rows, and a horizontal edge at row `b` reads and writes rows
/// `b - 4..b + 4`, so bands of 8 rows shifted by 4 never overlap. The output does not depend on `threads`.
pub fn deblock(frame: &mut Frame, info: &FilterInfo, sps: &Sps, pps: &Pps, layout: &CtbLayout, threads: usize) {
    let params = Params { info, sps, pps, layout };
    let threads = filter_threads(sps, threads);
    deblock_luma::<true>(&params, frame, threads);
    deblock_luma::<false>(&params, frame, threads);
    if sps.chroma_array_type() != 0 {
        deblock_chroma::<true>(&params, frame, threads);
        deblock_chroma::<false>(&params, frame, threads);
    }
}

/// Runs `edges(chunk, origin, a_rows, b_rows)` over bands of `plane` (rows of `stride` samples, `rows` of them):
/// vertical edges per band of whole rows, horizontal edges per band of 8-row groups shifted by 4 rows.
fn for_each_edge_band<const VERTICAL: bool>(
    plane: &mut [u16],
    stride: usize,
    (cols, rows): (u32, u32),
    row_group: usize,
    threads: usize,
    edges: impl Fn(&mut [u16], usize, core::ops::Range<u32>, core::ops::Range<u32>) + Sync,
) {
    if VERTICAL {
        let band = crate::threading::rows_per_band((rows as usize).div_ceil(row_group), threads) * row_group;
        crate::threading::for_each_chunk_mut(plane, band * stride, threads, |n, chunk| {
            let first = (n * band) as u32;
            edges(
                chunk,
                n * band * stride,
                first..(first + band as u32).min(rows),
                8..cols,
            );
        });
    } else {
        let head = (rows as usize).min(4) * stride;
        let (_, rest) = plane.split_at_mut(head.min(plane.len()));
        let per_band = crate::threading::rows_per_band((rows as usize / 8).max(1), threads);
        crate::threading::for_each_chunk_mut(rest, per_band * 8 * stride, threads, |n, chunk| {
            let first = (8 * (n * per_band + 1)) as u32;
            let last = (first + (per_band * 8) as u32).min(rows);
            edges(chunk, (first as usize - 4) * stride, 0..cols, first..last);
        });
    }
}

/// Whether the edge between unit `p` (left/above) and unit `q` (the current block) at luma
/// position (`xq`, `yq`) is filtered (§8.7.2.3, filterEdgeFlag).
#[allow(clippy::too_many_arguments)]
fn edge_filtered(
    info: &FilterInfo,
    sps: &Sps,
    pps: &Pps,
    layout: &CtbLayout,
    xq: u32,
    yq: u32,
    xp: u32,
    yp: u32,
) -> bool {
    let (iq, ip) = (info.at(xq, yq), info.at(xp, yp));
    let slice_q = &info.slices[usize::from(info.slice[iq])];
    if slice_q.deblocking_disabled {
        return false;
    }
    if info.slice[iq] != info.slice[ip] && !slice_q.loop_filter_across_slices {
        return false;
    }
    let l = sps.log2_ctb_size;
    let ctb = |x: u32, y: u32| (y >> l) * layout.width + (x >> l);
    if let Some(t) = &pps.tiles
        && !t.loop_filter_across_tiles_enabled_flag
        && layout.tile_of_rs(ctb(xq, yq)) != layout.tile_of_rs(ctb(xp, yp))
    {
        return false;
    }
    true
}

/// Applies the luma deblocking filter (§8.7.2.4) across vertical (`VERTICAL`) or horizontal
/// edges.
fn deblock_luma<const VERTICAL: bool>(params: &Params<'_>, frame: &mut Frame, threads: usize) {
    let (w, h) = (
        params.sps.pic_width_in_luma_samples,
        params.sps.pic_height_in_luma_samples,
    );
    let stride = frame.widths[0] as usize;
    for_each_edge_band::<VERTICAL>(
        &mut frame.planes[0],
        stride,
        (w, h),
        4,
        threads,
        |plane, origin, a, b| {
            luma_edges::<VERTICAL>(params, plane, origin, stride, (a, b));
        },
    );
}

/// The luma edge segments at positions `outer` (4 samples apart, along the edge) and `inner` (8 apart, across it);
/// `plane` starts at sample `origin` of the picture.
///
/// `VERTICAL` is a compile-time constant so the sample addressing below collapses to a base
/// offset and two strides, with no per-sample branch.
fn luma_edges<const VERTICAL: bool>(
    params: &Params<'_>,
    plane: &mut [u16],
    origin: usize,
    stride: usize,
    (outer, inner): (core::ops::Range<u32>, core::ops::Range<u32>),
) {
    let Params { info, sps, pps, layout } = *params;
    let bit_depth = i32::from(sps.bit_depth_luma);
    let max = (1 << bit_depth) - 1;
    let (edge_bit, transform_bit) = if VERTICAL {
        (LEFT, TRANSFORM_LEFT)
    } else {
        (TOP, TRANSFORM_TOP)
    };

    // Each segment: 4 lines across an edge on the 8×8 grid.
    for a in outer.step_by(4) {
        for b in inner.clone().step_by(8) {
            let (xq, yq) = if VERTICAL { (b, a) } else { (a, b) };
            let (xp, yp) = if VERTICAL { (b - 1, a) } else { (a, b - 1) };
            let iq = info.at(xq, yq);
            if info.edges[iq] & edge_bit == 0 || !edge_filtered(info, sps, pps, layout, xq, yq, xp, yp) {
                continue;
            }
            let ip = info.at(xp, yp);
            let bs = info.strength(ip, iq, info.edges[iq] & transform_bit != 0);
            if bs == 0 {
                continue;
            }
            let qpl = (i32::from(info.qp_y[iq]) + i32::from(info.qp_y[ip]) + 1) >> 1;
            let slice = &info.slices[usize::from(info.slice[iq])];
            let beta = beta_prime((qpl + (i32::from(slice.beta_offset_div2) << 1)).clamp(0, 51)) << (bit_depth - 8);
            let tc =
                tc_prime((qpl + 2 * (bs - 1) + (i32::from(slice.tc_offset_div2) << 1)).clamp(0, 53)) << (bit_depth - 8);
            let (no_p, no_q) = (info.no_filter[ip], info.no_filter[iq]);

            // Sample p3..q3 of line `k` runs across the edge: `base` is p3 of line 0, and the
            // two strides walk along the edge and from one line to the next.
            let (base, step_i, step_k) = if VERTICAL {
                (yq as usize * stride + (xq as usize - 4), 1usize, stride)
            } else {
                ((yq as usize - 4) * stride + xq as usize, stride, 1usize)
            };
            let at = |k: usize, i: isize| base + k * step_k + (i + 4) as usize * step_i - origin;
            let s = |plane: &[u16], k: usize, i: isize| i32::from(plane[at(k, i)]);

            let dp = |plane: &[u16], k: usize| (s(plane, k, -3) - 2 * s(plane, k, -2) + s(plane, k, -1)).abs();
            let dq = |plane: &[u16], k: usize| (s(plane, k, 2) - 2 * s(plane, k, 1) + s(plane, k, 0)).abs();
            let (dp0, dp3, dq0, dq3) = (dp(plane, 0), dp(plane, 3), dq(plane, 0), dq(plane, 3));
            let (dpq0, dpq3) = (dp0 + dq0, dp3 + dq3);
            let d = dpq0 + dpq3;
            if d >= beta {
                continue;
            }
            let strong = |plane: &[u16], k: usize, dpq: i32| {
                2 * dpq < (beta >> 2)
                    && (s(plane, k, -4) - s(plane, k, -1)).abs() + (s(plane, k, 0) - s(plane, k, 3)).abs() < (beta >> 3)
                    && (s(plane, k, -1) - s(plane, k, 0)).abs() < ((5 * tc + 1) >> 1)
            };
            let de_strong = strong(plane, 0, dpq0) && strong(plane, 3, dpq3);
            let dep = dp0 + dp3 < ((beta + (beta >> 1)) >> 3);
            let deq = dq0 + dq3 < ((beta + (beta >> 1)) >> 3);

            for k in 0..4 {
                let [p3, p2, p1, p0, q0, q1, q2, q3] = core::array::from_fn(|j| s(plane, k, j as isize - 4));
                let mut out = [(p0, -1), (q0, 0), (p1, -2), (q1, 1), (p2, -3), (q2, 2)];
                let mut n = 0;
                if de_strong {
                    let c = |v: i32, f: i32| f.clamp(v - 2 * tc, v + 2 * tc);
                    out = [
                        (c(p0, (p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3), -1),
                        (c(q0, (p1 + 2 * p0 + 2 * q0 + 2 * q1 + q2 + 4) >> 3), 0),
                        (c(p1, (p2 + p1 + p0 + q0 + 2) >> 2), -2),
                        (c(q1, (p0 + q0 + q1 + q2 + 2) >> 2), 1),
                        (c(p2, (2 * p3 + 3 * p2 + p1 + p0 + q0 + 4) >> 3), -3),
                        (c(q2, (p0 + q0 + q1 + 3 * q2 + 2 * q3 + 4) >> 3), 2),
                    ];
                    n = 6;
                } else {
                    let mut delta = (9 * (q0 - p0) - 3 * (q1 - p1) + 8) >> 4;
                    if delta.abs() < tc * 10 {
                        delta = delta.clamp(-tc, tc);
                        out[0].0 = (p0 + delta).clamp(0, max);
                        out[1].0 = (q0 - delta).clamp(0, max);
                        if dep {
                            let dp = ((((p2 + p0 + 1) >> 1) - p1 + delta) >> 1).clamp(-(tc >> 1), tc >> 1);
                            out[2].0 = (p1 + dp).clamp(0, max);
                        }
                        if deq {
                            let dq = ((((q2 + q0 + 1) >> 1) - q1 - delta) >> 1).clamp(-(tc >> 1), tc >> 1);
                            out[3].0 = (q1 + dq).clamp(0, max);
                        }
                        n = 4;
                    }
                }
                for &(v, i) in &out[..n] {
                    if (i < 0 && no_p) || (i >= 0 && no_q) {
                        continue;
                    }
                    plane[at(k, i)] = v as u16;
                }
            }
        }
    }
}

/// Applies the chroma deblocking filter across vertical (`VERTICAL`) or horizontal edges.
fn deblock_chroma<const VERTICAL: bool>(params: &Params<'_>, frame: &mut Frame, threads: usize) {
    let (cw, ch) = (frame.widths[1], frame.heights[1]);
    let stride = cw as usize;
    for c in 1..3 {
        for_each_edge_band::<VERTICAL>(
            &mut frame.planes[c],
            stride,
            (cw, ch),
            1,
            threads,
            |plane, origin, a, b| {
                chroma_edges::<VERTICAL>(params, c, plane, origin, stride, (a, b));
            },
        );
    }
}

/// The chroma edge samples at positions `outer` (along the edge) and `inner` (8 apart, across it) of plane `c`;
/// `plane` starts at sample `origin` of that plane.
fn chroma_edges<const VERTICAL: bool>(
    params: &Params<'_>,
    c: usize,
    plane: &mut [u16],
    origin: usize,
    stride: usize,
    (outer, inner): (core::ops::Range<u32>, core::ops::Range<u32>),
) {
    let Params { info, sps, pps, layout } = *params;
    let (sw, sh) = sps.chroma_subsampling();
    let bit_depth = i32::from(sps.bit_depth_chroma);
    let max = (1 << bit_depth) - 1;
    let (edge_bit, transform_bit) = if VERTICAL {
        (LEFT, TRANSFORM_LEFT)
    } else {
        (TOP, TRANSFORM_TOP)
    };
    let chroma_type = sps.chroma_array_type();

    {
        let pic_offset = i32::from(if c == 1 {
            pps.pps_cb_qp_offset
        } else {
            pps.pps_cr_qp_offset
        });
        // Chroma edges lie on an 8×8 grid of chroma samples.
        for a in outer {
            for b in inner.clone().step_by(8) {
                let (xc, yc) = if VERTICAL { (b, a) } else { (a, b) };
                let (xq, yq) = (xc * sw, yc * sh);
                let (xp, yp) = if VERTICAL { (xq - 1, yq) } else { (xq, yq - 1) };
                let iq = info.at(xq, yq);
                if info.edges[iq] & edge_bit == 0 || !edge_filtered(info, sps, pps, layout, xq, yq, xp, yp) {
                    continue;
                }
                let ip = info.at(xp, yp);
                if info.strength(ip, iq, info.edges[iq] & transform_bit != 0) != 2 {
                    continue;
                }
                let qpi = ((i32::from(info.qp_y[iq]) + i32::from(info.qp_y[ip]) + 1) >> 1) + pic_offset;
                let qpc = chroma_qp(qpi, chroma_type);
                let slice = &info.slices[usize::from(info.slice[iq])];
                let tc = tc_prime((qpc + 2 + (i32::from(slice.tc_offset_div2) << 1)).clamp(0, 53)) << (bit_depth - 8);
                if tc == 0 {
                    continue;
                }
                // p1, p0, q0, q1 are two samples each side of the edge along `step`.
                let (base, step) = if VERTICAL {
                    (yc as usize * stride + (xc as usize - 2), 1usize)
                } else {
                    ((yc as usize - 2) * stride + xc as usize, stride)
                };
                let at = |i: isize| base + (i + 2) as usize * step - origin;
                let [p1, p0, q0, q1] = core::array::from_fn(|j| i32::from(plane[at(j as isize - 2)]));
                let delta = ((((q0 - p0) << 2) + p1 - q1 + 4) >> 3).clamp(-tc, tc);
                if !info.no_filter[ip] {
                    plane[at(-1)] = (p0 + delta).clamp(0, max) as u16;
                }
                if !info.no_filter[iq] {
                    plane[at(0)] = (q0 - delta).clamp(0, max) as u16;
                }
            }
        }
    }
}

/// Applies SAO to `frame` in place (§8.7.3). `frame` must already be deblocked.
///
/// Band offset only reads the sample it writes, so a plane that uses it exclusively is processed
/// in place. Edge offset reads neighbouring samples of the *pre-SAO* picture, so a plane that
/// uses it is copied first - and only then.
pub fn sao(frame: &mut Frame, info: &FilterInfo, sps: &Sps, pps: &Pps, layout: &CtbLayout, threads: usize) {
    let num_comps = if sps.chroma_array_type() != 0 { 3 } else { 1 };
    let ctb = sps.ctb_size();
    let num_ctb = (layout.width * layout.height) as usize;
    let threads = filter_threads(sps, threads);
    for c in 0..num_comps {
        let has_edge = info.sao[..num_ctb].iter().any(|p| p.type_idx[c] == 2);
        let (pw, ph) = (frame.widths[c], frame.heights[c]);
        let sh = if c == 0 { 1 } else { sps.chroma_subsampling().1 };
        let ctb_rows = layout.height as usize;
        let rows_per_chunk = crate::threading::rows_per_band(ctb_rows, threads);
        let chunk_len = rows_per_chunk * (ctb / sh) as usize * pw as usize;
        let src = has_edge.then(|| frame.planes[c].clone());
        let src = src.as_deref();
        crate::threading::for_each_chunk_mut(&mut frame.planes[c], chunk_len.max(1), threads, |n, chunk| {
            let first = (n * rows_per_chunk) as u32;
            let last = ((n + 1) * rows_per_chunk).min(ctb_rows) as u32;
            sao_plane(
                src,
                chunk,
                chunk_len * n,
                first..last,
                c,
                info,
                (sps, pps, layout),
                (ctb, pw, ph),
            );
        });
    }
}

/// Applies SAO to one colour plane. `src` is the pre-SAO copy used by edge offset; `None` means
/// the plane holds no edge-offset CTB and may be filtered in place.
#[allow(clippy::too_many_arguments)]
fn sao_plane(
    src: Option<&[u16]>,
    dst: &mut [u16],
    origin: usize,
    ctb_rows: core::ops::Range<u32>,
    c: usize,
    info: &FilterInfo,
    (sps, pps, layout): (&Sps, &Pps, &CtbLayout),
    (ctb, pw, ph): (u32, u32, u32),
) {
    let (sw, sh) = if c == 0 { (1, 1) } else { sps.chroma_subsampling() };
    let stride = pw as usize;
    let bit_depth = if c == 0 {
        sps.bit_depth_luma
    } else {
        sps.bit_depth_chroma
    };
    let max = (1i32 << bit_depth) - 1;
    for rs in ctb_rows.start * layout.width..ctb_rows.end * layout.width {
        let params = &info.sao[rs as usize];
        let type_idx = params.type_idx[c];
        if type_idx == 0 {
            continue;
        }
        let x0 = (rs % layout.width) * ctb / sw;
        let y0 = (rs / layout.width) * ctb / sh;
        let (x1, y1) = ((x0 + ctb / sw).min(pw), (y0 + ctb / sh).min(ph));
        let offsets = params.offsets[c];
        let all_filtered = !info.keeps_samples((x0 * sw, y0 * sh), (x1 * sw, y1 * sh));
        if type_idx == 1 {
            let shift = bit_depth - 5;
            let band = params.band_position[c];
            for y in y0..y1 {
                for x in x0..x1 {
                    if !all_filtered && info.no_filter[info.at(x * sw, y * sh)] {
                        continue;
                    }
                    let i = y as usize * stride + x as usize;
                    let v = i32::from(src.map_or(dst[i - origin], |s| s[i]));
                    let k = ((v >> shift) as u8).wrapping_sub(band) & 31;
                    if k < 4 {
                        dst[i - origin] = (v + i32::from(offsets[usize::from(k)])).clamp(0, max) as u16;
                    }
                }
            }
        } else {
            let src = src.expect("edge offset needs the pre-SAO picture");
            let (dx, dy): (i32, i32) = match params.eo_class[c] {
                0 => (1, 0),
                1 => (0, 1),
                2 => (1, 1),
                _ => (-1, 1),
            };
            // Samples whose neighbours lie in the same CTB need none of the checks below.
            let (left, right) = (x0 + dx.unsigned_abs(), x1.saturating_sub(dx.unsigned_abs()));
            let (top, bottom) = (y0 + dy.unsigned_abs(), y1.saturating_sub(dy.unsigned_abs()));
            let inner = all_filtered && left < right && top < bottom;
            if inner {
                let start = top as usize * stride + left as usize;
                let step = (dy as isize * stride as isize + dx as isize).unsigned_abs();
                let size = ((right - left) as usize, (bottom - top) as usize);
                sao_edges(
                    src,
                    &mut dst[start - origin..],
                    (start, stride, step),
                    size,
                    offsets,
                    max,
                );
            }
            for y in y0..y1 {
                let done = if inner && (top..bottom).contains(&y) {
                    left..right
                } else {
                    0..0
                };
                for x in (x0..x1).filter(|x| !done.contains(x)) {
                    let (xl, yl) = (x * sw, y * sh);
                    if info.no_filter[info.at(xl, yl)] {
                        continue;
                    }
                    let (ax, ay) = (x as i32 - dx, y as i32 - dy);
                    let (bx, by) = (x as i32 + dx, y as i32 + dy);
                    let inside = |px: i32, py: i32| px >= 0 && py >= 0 && px < pw as i32 && py < ph as i32;
                    if !inside(ax, ay) || !inside(bx, by) {
                        continue;
                    }
                    let same_ctb =
                        |px: i32, py: i32| px >= x0 as i32 && px < x1 as i32 && py >= y0 as i32 && py < y1 as i32;
                    let blocked = |px: i32, py: i32| {
                        !same_ctb(px, py)
                            && !sao_neighbour_ok(info, sps, pps, layout, xl, yl, px as u32 * sw, py as u32 * sh)
                    };
                    if blocked(ax, ay) || blocked(bx, by) {
                        continue;
                    }
                    let i = y as usize * stride + x as usize;
                    let v = i32::from(src[i]);
                    let a = i32::from(src[ay as usize * stride + ax as usize]);
                    let b = i32::from(src[by as usize * stride + bx as usize]);
                    let edge = 2 + (v - a).signum() + (v - b).signum();
                    // edgeIdx 0, 1, 2 are remapped to 1, 2, 0 (§8.7.3.2).
                    let edge_idx = match edge {
                        0 => 1,
                        1 => 2,
                        2 => 0,
                        e => e,
                    };
                    if edge_idx != 0 {
                        dst[i - origin] = (v + i32::from(offsets[edge_idx as usize - 1])).clamp(0, max) as u16;
                    }
                }
            }
        }
    }
}

/// Edge offset of a block of `size` samples that starts at `start` in `src` and at the start of `dst`; the neighbours are `step` samples before and after each one.
fn sao_edges(
    src: &[u16],
    dst: &mut [u16],
    place: (usize, usize, usize),
    size: (usize, usize),
    offsets: [i16; 4],
    max: i32,
) {
    #[cfg(target_arch = "x86_64")]
    if crate::cpu::cpu_has!("avx2") {
        // SAFETY: AVX2 support was checked just above.
        unsafe { sao_edges_avx2(src, dst, place, size, offsets, max) };
        return;
    }
    sao_edges_body(src, dst, place, size, offsets, max);
}

/// The same code compiled with AVX2 enabled so the sample loop uses 256-bit registers.
///
/// # Safety
///
/// The CPU must support AVX2.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn sao_edges_avx2(
    src: &[u16],
    dst: &mut [u16],
    place: (usize, usize, usize),
    size: (usize, usize),
    offsets: [i16; 4],
    max: i32,
) {
    sao_edges_body(src, dst, place, size, offsets, max);
}

#[inline(always)]
fn sao_edges_body(
    src: &[u16],
    dst: &mut [u16],
    (start, stride, step): (usize, usize, usize),
    (width, height): (usize, usize),
    offsets: [i16; 4],
    max: i32,
) {
    let [valley, concave, convex, peak] = offsets.map(i32::from);
    for (row, out) in dst.chunks_mut(stride).take(height).enumerate() {
        let at = start + row * stride;
        let samples = &src[at..at + width];
        let before = &src[at - step..][..width];
        let after = &src[at + step..][..width];
        for (((out, &v), &a), &b) in out[..width].iter_mut().zip(samples).zip(before).zip(after) {
            let edge = i32::from(v > a) - i32::from(v < a) + i32::from(v > b) - i32::from(v < b);
            let offset = match edge {
                -2 => valley,
                -1 => concave,
                1 => convex,
                2 => peak,
                _ => 0,
            };
            *out = (i32::from(v) + offset).clamp(0, max) as u16;
        }
    }
}

/// Whether a neighbouring sample may be used by edge offset (§8.7.3.2): same slice, or the
/// slice decoded later allows filtering across slices; same tile, or tiles allow it.
#[allow(clippy::too_many_arguments)]
fn sao_neighbour_ok(
    info: &FilterInfo,
    sps: &Sps,
    pps: &Pps,
    layout: &CtbLayout,
    x: u32,
    y: u32,
    xn: u32,
    yn: u32,
) -> bool {
    let (s, sn) = (info.slice[info.at(x, y)], info.slice[info.at(xn, yn)]);
    if s != sn {
        let later = s.max(sn);
        if !info.slices[usize::from(later)].loop_filter_across_slices {
            return false;
        }
    }
    let l = sps.log2_ctb_size;
    let ctb = |x: u32, y: u32| (y >> l) * layout.width + (x >> l);
    if let Some(t) = &pps.tiles
        && !t.loop_filter_across_tiles_enabled_flag
        && layout.tile_of_rs(ctb(x, y)) != layout.tile_of_rs(ctb(xn, yn))
    {
        return false;
    }
    true
}
