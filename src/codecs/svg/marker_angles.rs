//! Directions of the vertices of a path for `orient="auto"`, following usvg (zero-length segments fall back to the
//! neighbouring ones and the end of a closed sub-path joins its start).

use core::f32::consts::{FRAC_PI_2, PI, TAU};

use super::raster::{Point, Segment as PathSegment};

/// A path segment without quadratic curves.
#[derive(Clone, Copy, Debug)]
pub(super) enum Segment {
    Move(Point),
    Line(Point),
    Cubic(Point, Point, Point),
    Close,
}

type Tangent = (Point, Point);

const ULPS: i32 = 4;

fn same_point(a: Point, b: Point) -> bool {
    approx_eq(a.x, b.x) && approx_eq(a.y, b.y)
}

fn approx_eq(a: f32, b: f32) -> bool {
    if a == b {
        return true;
    }
    let (ia, ib) = (a.to_bits() as i32, b.to_bits() as i32);
    (ia < 0) == (ib < 0) && ia.wrapping_sub(ib).abs() <= ULPS
}

pub(super) fn segments(path: impl Iterator<Item = PathSegment>) -> Vec<Segment> {
    let mut out = Vec::new();
    let (mut prev, mut prev_move) = (Point::default(), Point::default());
    for segment in path {
        match segment {
            PathSegment::Move(p) => {
                out.push(Segment::Move(p));
                prev = p;
                prev_move = p;
            }
            PathSegment::Line(p) => {
                out.push(Segment::Line(p));
                prev = p;
            }
            PathSegment::Quad(c, p) => {
                let third = |a: f32, b: f32| (a + b * 2.0) / 3.0;
                out.push(Segment::Cubic(
                    Point::new(third(prev.x, c.x), third(prev.y, c.y)),
                    Point::new(third(p.x, c.x), third(p.y, c.y)),
                    p,
                ));
                prev = p;
            }
            PathSegment::Cubic(a, b, p) => {
                out.push(Segment::Cubic(a, b, p));
                prev = p;
            }
            PathSegment::Close => {
                out.push(Segment::Close);
                prev = prev_move;
            }
        }
    }
    out
}

pub(super) fn subpath_start(segments: &[Segment], idx: usize) -> Point {
    segments[..idx]
        .iter()
        .rev()
        .find_map(|s| if let Segment::Move(p) = s { Some(*p) } else { None })
        .unwrap_or_default()
}

fn prev_vertex(segments: &[Segment], idx: usize) -> Point {
    match segments[idx - 1] {
        Segment::Move(p) | Segment::Line(p) | Segment::Cubic(_, _, p) => p,
        Segment::Close => subpath_start(segments, idx),
    }
}

fn start_tangent(path: &[Segment], idx: usize) -> Option<Tangent> {
    let towards = match path[idx] {
        Segment::Move(_) => return None,
        Segment::Line(p) => [p; 3],
        Segment::Cubic(a, b, p) => [a, b, p],
        Segment::Close => [subpath_start(path, idx); 3],
    };
    let from = prev_vertex(path, idx);
    towards.into_iter().find(|&p| !same_point(from, p)).map(|p| (from, p))
}

fn end_tangent(path: &[Segment], idx: usize) -> Option<Tangent> {
    let prev = || prev_vertex(path, idx);
    let (to, from) = match path[idx] {
        Segment::Move(_) => return None,
        Segment::Line(p) => (p, [prev(); 3]),
        Segment::Cubic(a, b, p) => (p, [b, a, prev()]),
        Segment::Close => (subpath_start(path, idx), [prev(); 3]),
    };
    from.into_iter().find(|&p| !same_point(p, to)).map(|p| (p, to))
}

fn normalize(rad: f32) -> f32 {
    let v = rad % TAU;
    if v < 0.0 { v + TAU } else { v }
}

fn vector_angle(v: Point) -> f32 {
    let rad = v.y.atan2(v.x);
    if rad.is_nan() { 0.0 } else { normalize(rad) }
}

fn bisector((a, b): Tangent, (c, d): Tangent) -> f32 {
    let incoming = vector_angle(b - a);
    let outgoing = vector_angle(d - c);
    let half = (outgoing - incoming) * 0.5;
    let mut angle = incoming + half;
    if FRAC_PI_2 < half.abs() {
        angle -= PI;
    }
    normalize(angle).to_degrees()
}

pub(super) fn vertex_angles(path: &[Segment]) -> Vec<f32> {
    let mut preceding_end = vec![None; path.len()];
    let mut last = None;
    for idx in 0..path.len() {
        if matches!(path[idx], Segment::Move(_)) {
            last = None;
            continue;
        }
        preceding_end[idx] = last;
        last = end_tangent(path, idx).or(last);
    }
    let mut following_start = vec![None; path.len()];
    let mut next = None;
    for idx in (0..path.len()).rev() {
        if matches!(path[idx], Segment::Move(_)) {
            next = None;
            continue;
        }
        following_start[idx] = next;
        next = start_tangent(path, idx).or(next);
    }
    let start_direction = |idx: usize| start_tangent(path, idx).or(preceding_end[idx]).or(following_start[idx]);
    let end_direction = |idx: usize| end_tangent(path, idx).or(following_start[idx]).or(preceding_end[idx]);
    let mut angles = vec![0.0; path.len()];
    let mut start = 0;
    while start < path.len() {
        let end = (start + 1..path.len())
            .find(|&idx| matches!(path[idx], Segment::Move(_)))
            .unwrap_or(path.len());
        let closed = matches!(path[end - 1], Segment::Close);
        for idx in start..end {
            let (preceding, following) = if closed && matches!(path[idx], Segment::Move(_) | Segment::Close) {
                (Some(end - 1), Some(start + 1))
            } else {
                ((idx > start).then_some(idx), (idx + 1 < end).then_some(idx + 1))
            };
            let incoming = preceding.and_then(end_direction);
            let outgoing = following.and_then(start_direction);
            angles[idx] = match (incoming, outgoing) {
                (Some(i), Some(o)) => bisector(i, o),
                (Some(d), None) | (None, Some(d)) => bisector(d, d),
                (None, None) => 0.0,
            };
        }
        start = end;
    }
    angles
}
