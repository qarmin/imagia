//! Does loop filtering on webp lossy images

use crate::prelude::*;

#[inline]
fn c(val: i32) -> i32 {
    val.clamp(-128, 127)
}

//unsigned to signed
#[inline]
fn u2s(val: u8) -> i32 {
    i32::from(val) - 128
}

//signed to unsigned
#[inline]
fn s2u(val: i32) -> u8 {
    (c(val) + 128) as u8
}

#[inline]
const fn diff(val1: u8, val2: u8) -> u8 {
    u8::abs_diff(val1, val2)
}

/// Used in both the simple and normal filters described in 15.2 and 15.3
///
/// Adjusts the 2 middle pixels in a vertical loop filter
fn common_adjust_vertical(use_outer_taps: bool, pixels: &mut [u8], point: usize, stride: usize) -> i32 {
    let p1 = u2s(pixels[point - 2 * stride]);
    let p0 = u2s(pixels[point - stride]);
    let q0 = u2s(pixels[point]);
    let q1 = u2s(pixels[point + stride]);

    //value for the outer 2 pixels
    let outer = if use_outer_taps { c(p1 - q1) } else { 0 };

    let a = c(outer + 3 * (q0 - p0));

    let b = (c(a + 3)) >> 3;

    let a = (c(a + 4)) >> 3;

    pixels[point] = s2u(q0 - a);
    pixels[point - stride] = s2u(p0 + b);

    a
}

/// Used in both the simple and normal filters described in 15.2 and 15.3
///
/// Adjusts the 2 middle pixels in a horizontal loop filter
fn common_adjust_horizontal(use_outer_taps: bool, pixels: &mut [u8]) -> i32 {
    let p1 = u2s(pixels[2]);
    let p0 = u2s(pixels[3]);
    let q0 = u2s(pixels[4]);
    let q1 = u2s(pixels[5]);

    //value for the outer 2 pixels
    let outer = if use_outer_taps { c(p1 - q1) } else { 0 };

    let a = c(outer + 3 * (q0 - p0));

    let b = (c(a + 3)) >> 3;

    let a = (c(a + 4)) >> 3;

    pixels[4] = s2u(q0 - a);
    pixels[3] = s2u(p0 + b);

    a
}

#[inline]
fn simple_threshold_vertical(filter_limit: i32, pixels: &[u8], point: usize, stride: usize) -> bool {
    i32::from(diff(pixels[point - stride], pixels[point])) * 2
        + i32::from(diff(pixels[point - 2 * stride], pixels[point + stride])) / 2
        <= filter_limit
}

#[inline]
fn simple_threshold_horizontal(filter_limit: i32, pixels: &[u8]) -> bool {
    assert!(pixels.len() >= 6); // one bounds check up front eliminates all subsequent checks in this function
    i32::from(diff(pixels[3], pixels[4])) * 2 + i32::from(diff(pixels[2], pixels[5])) / 2 <= filter_limit
}

/// Part of the simple filter described in 15.2 in the specification
///
/// Affects 4 pixels on an edge(2 each side)
pub(crate) fn simple_segment_vertical(edge_limit: u8, pixels: &mut [u8], point: usize, stride: usize) {
    if simple_threshold_vertical(i32::from(edge_limit), pixels, point, stride) {
        common_adjust_vertical(true, pixels, point, stride);
    }
}

/// Part of the simple filter described in 15.2 in the specification
///
/// Affects 4 pixels on an edge(2 each side)
pub(crate) fn simple_segment_horizontal(edge_limit: u8, pixels: &mut [u8]) {
    if simple_threshold_horizontal(i32::from(edge_limit), pixels) {
        common_adjust_horizontal(true, pixels);
    }
}

/// Eight rows of `N` lanes: p3 p2 p1 p0 q0 q1 q2 q3 (values 0..=255).
type Lanes<const N: usize> = [[i16; N]; 8];

#[inline(always)]
fn clamp_signed(v: i16) -> i16 {
    v.clamp(-128, 127)
}

#[inline(always)]
fn to_unsigned(v: i16) -> i16 {
    clamp_signed(v) + 128
}

/// Branch free version of the macroblock edge filter for all lanes.
#[inline(always)]
fn macroblock_lanes<const N: usize>(hev_threshold: u8, interior_limit: u8, edge_limit: u8, v: &mut Lanes<N>) {
    let (hev_t, interior, edge) = (i16::from(hev_threshold), i16::from(interior_limit), i16::from(edge_limit));
    for i in 0..N {
        let [p3, p2, p1, p0, q0, q1, q2, q3] = core::array::from_fn(|k| v[k][i]);
        let ok = (p0 - q0).abs() * 2 + (p1 - q1).abs() / 2 <= edge
            && (p3 - p2).abs() <= interior
            && (p2 - p1).abs() <= interior
            && (p1 - p0).abs() <= interior
            && (q3 - q2).abs() <= interior
            && (q2 - q1).abs() <= interior
            && (q1 - q0).abs() <= interior;
        let hev = (p1 - p0).abs() > hev_t || (q1 - q0).abs() > hev_t;
        let (sp2, sp1, sp0, sq0, sq1, sq2) = (p2 - 128, p1 - 128, p0 - 128, q0 - 128, q1 - 128, q2 - 128);
        let w = clamp_signed(clamp_signed(sp1 - sq1) + 3 * (sq0 - sp0));
        let b = clamp_signed(w + 3) >> 3;
        let a = clamp_signed(w + 4) >> 3;
        let a27 = clamp_signed((27 * w + 63) >> 7);
        let a18 = clamp_signed((18 * w + 63) >> 7);
        let a9 = clamp_signed((9 * w + 63) >> 7);
        let wide = ok && !hev;
        v[3][i] = if ok { to_unsigned(sp0 + if hev { b } else { a27 }) } else { p0 };
        v[4][i] = if ok { to_unsigned(sq0 - if hev { a } else { a27 }) } else { q0 };
        v[2][i] = if wide { to_unsigned(sp1 + a18) } else { p1 };
        v[5][i] = if wide { to_unsigned(sq1 - a18) } else { q1 };
        v[1][i] = if wide { to_unsigned(sp2 + a9) } else { p2 };
        v[6][i] = if wide { to_unsigned(sq2 - a9) } else { q2 };
    }
}

/// Branch free version of the subblock edge filter for all lanes.
#[inline(always)]
fn subblock_lanes<const N: usize>(hev_threshold: u8, interior_limit: u8, edge_limit: u8, v: &mut Lanes<N>) {
    let (hev_t, interior, edge) = (i16::from(hev_threshold), i16::from(interior_limit), i16::from(edge_limit));
    for i in 0..N {
        let [p3, p2, p1, p0, q0, q1, q2, q3] = core::array::from_fn(|k| v[k][i]);
        let ok = (p0 - q0).abs() * 2 + (p1 - q1).abs() / 2 <= edge
            && (p3 - p2).abs() <= interior
            && (p2 - p1).abs() <= interior
            && (p1 - p0).abs() <= interior
            && (q3 - q2).abs() <= interior
            && (q2 - q1).abs() <= interior
            && (q1 - q0).abs() <= interior;
        let hev = (p1 - p0).abs() > hev_t || (q1 - q0).abs() > hev_t;
        let (sp1, sp0, sq0, sq1) = (p1 - 128, p0 - 128, q0 - 128, q1 - 128);
        let outer = if hev { clamp_signed(sp1 - sq1) } else { 0 };
        let w = clamp_signed(outer + 3 * (sq0 - sp0));
        let b = clamp_signed(w + 3) >> 3;
        let a = clamp_signed(w + 4) >> 3;
        let a2 = (a + 1) >> 1;
        let wide = ok && !hev;
        v[3][i] = if ok { to_unsigned(sp0 + b) } else { p0 };
        v[4][i] = if ok { to_unsigned(sq0 - a) } else { q0 };
        v[2][i] = if wide { to_unsigned(sp1 + a2) } else { p1 };
        v[5][i] = if wide { to_unsigned(sq1 - a2) } else { q1 };
    }
}

/// The thresholds of one edge.
#[derive(Clone, Copy)]
pub(crate) struct Limits {
    pub(crate) kind: EdgeKind,
    pub(crate) hev_threshold: u8,
    pub(crate) interior_limit: u8,
    pub(crate) edge_limit: u8,
}

/// Which of the two edge filters to run.
#[derive(Clone, Copy, Debug)]
pub(crate) enum EdgeKind {
    Macroblock,
    Subblock,
}

#[inline(always)]
fn run_lanes<const N: usize>(kind: EdgeKind, hev_threshold: u8, interior_limit: u8, edge_limit: u8, v: &mut Lanes<N>) {
    match kind {
        EdgeKind::Macroblock => macroblock_lanes(hev_threshold, interior_limit, edge_limit, v),
        EdgeKind::Subblock => subblock_lanes(hev_threshold, interior_limit, edge_limit, v),
    }
}

#[cfg(any(not(target_arch = "x86_64"), test))]
/// Filters `N` neighbouring pixels along a horizontal edge: `point` is the first pixel below the edge, rows are `stride` apart.
pub(crate) fn filter_horizontal_edge<const N: usize>(
    kind: EdgeKind,
    hev_threshold: u8,
    interior_limit: u8,
    edge_limit: u8,
    pixels: &mut [u8],
    point: usize,
    stride: usize,
) {
    let mut v: Lanes<N> = [[0; N]; 8];
    for (k, row) in v.iter_mut().enumerate() {
        let start = point + k * stride - 4 * stride;
        for (lane, &p) in row.iter_mut().zip(&pixels[start..start + N]) {
            *lane = i16::from(p);
        }
    }
    run_lanes(kind, hev_threshold, interior_limit, edge_limit, &mut v);
    for k in 1..7 {
        let start = point + k * stride - 4 * stride;
        for (p, &lane) in pixels[start..start + N].iter_mut().zip(&v[k]) {
            *p = lane as u8;
        }
    }
}

#[cfg(any(not(target_arch = "x86_64"), test))]
/// Filters `N` rows across a vertical edge: `point` is the index of the first pixel right of the edge in the first row.
pub(crate) fn filter_vertical_edge<const N: usize>(
    kind: EdgeKind,
    hev_threshold: u8,
    interior_limit: u8,
    edge_limit: u8,
    pixels: &mut [u8],
    point: usize,
    stride: usize,
) {
    let mut v: Lanes<N> = [[0; N]; 8];
    for i in 0..N {
        let row = &pixels[point + i * stride - 4..][..8];
        for k in 0..8 {
            v[k][i] = i16::from(row[k]);
        }
    }
    run_lanes(kind, hev_threshold, interior_limit, edge_limit, &mut v);
    for i in 0..N {
        let row = &mut pixels[point + i * stride - 4..][..8];
        for k in 1..7 {
            row[k] = v[k][i] as u8;
        }
    }
}

/// 16 pixels of luma along a horizontal edge: `point` is the first pixel below it, rows `stride` apart.
pub(crate) fn horizontal_edge_luma(limits: Limits, px: &mut [u8], point: usize, stride: usize) {
    #[cfg(target_arch = "x86_64")]
    super::loop_filter_sse2::horizontal_edge_luma(limits, px, point, stride);
    #[cfg(not(target_arch = "x86_64"))]
    filter_horizontal_edge::<16>(limits.kind, limits.hev_threshold, limits.interior_limit, limits.edge_limit, px, point, stride);
}

/// 8 pixels of U and of V along a horizontal edge at the same place of both planes.
pub(crate) fn horizontal_edge_chroma(limits: Limits, u: &mut [u8], v: &mut [u8], point: usize, stride: usize) {
    #[cfg(target_arch = "x86_64")]
    super::loop_filter_sse2::horizontal_edge_chroma(limits, u, v, point, stride);
    #[cfg(not(target_arch = "x86_64"))]
    for plane in [u, v] {
        filter_horizontal_edge::<8>(limits.kind, limits.hev_threshold, limits.interior_limit, limits.edge_limit, plane, point, stride);
    }
}

/// 16 rows of luma across a vertical edge: `point` is the first pixel right of it in the first row.
pub(crate) fn vertical_edge_luma(limits: Limits, px: &mut [u8], point: usize, stride: usize) {
    #[cfg(target_arch = "x86_64")]
    super::loop_filter_sse2::vertical_edge_luma(limits, px, point, stride);
    #[cfg(not(target_arch = "x86_64"))]
    filter_vertical_edge::<16>(limits.kind, limits.hev_threshold, limits.interior_limit, limits.edge_limit, px, point, stride);
}

/// 8 rows of U and of V across a vertical edge at the same place of both planes.
pub(crate) fn vertical_edge_chroma(limits: Limits, u: &mut [u8], v: &mut [u8], point: usize, stride: usize) {
    #[cfg(target_arch = "x86_64")]
    super::loop_filter_sse2::vertical_edge_chroma(limits, u, v, point, stride);
    #[cfg(not(target_arch = "x86_64"))]
    for plane in [u, v] {
        filter_vertical_edge::<8>(limits.kind, limits.hev_threshold, limits.interior_limit, limits.edge_limit, plane, point, stride);
    }
}
