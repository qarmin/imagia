//! Outlines of strokes: caps and joins as polygons that are filled with the non-zero rule.

use super::{
    budget::{Budget, LimitError},
    flatten::Contour,
    geom::Point,
};

const MAX_ARC_STEPS: usize = 128;
/// A curve vertex that turns sharper than this miter ratio is rounded.
const SMOOTH_MITER_LIMIT: f32 = 2.0;
const DUPLICATE_DISTANCE: f32 = 1.0e-6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineCap {
    Butt,
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineJoin {
    Miter,
    MiterClip,
    Round,
    Bevel,
}

#[derive(Clone, Copy)]
pub struct Style {
    pub half_width: f32,
    pub cap: LineCap,
    pub join: LineJoin,
    pub miter_limit: f32,
    /// How far a polygon may be from the true round shape, in the units of the contours.
    pub tolerance: f32,
}

fn rotate(p: Point, angle: f32) -> Point {
    let (s, c) = angle.sin_cos();
    Point::new(p.x * c - p.y * s, p.x * s + p.y * c)
}

fn perp(d: Point, length: f32) -> Point {
    Point::new(-d.y * length, d.x * length)
}

fn arc_steps(style: &Style, angle: f32) -> usize {
    let step = if style.half_width > style.tolerance {
        2.0 * (1.0 - style.tolerance / style.half_width).acos()
    } else {
        core::f32::consts::FRAC_PI_2
    };
    let n = (angle.abs() / step.max(1.0e-3)).ceil();
    if n.is_finite() {
        (n as usize).clamp(1, MAX_ARC_STEPS)
    } else {
        1
    }
}

fn arc(out: &mut Vec<Point>, pivot: Point, from: Point, angle: f32, style: &Style) {
    let n = arc_steps(style, angle);
    for k in 1..n {
        out.push(pivot + rotate(from, angle * k as f32 / n as f32));
    }
}

struct Vertex {
    pivot: Point,
    prev: Point,
    next: Point,
    prev_length: f32,
    next_length: f32,
    corner: bool,
}

/// One vertex of the left offset of the travel direction (unit vectors `prev` and `next`).
fn join(out: &mut Vec<Point>, v: &Vertex, style: &Style) {
    let hw = style.half_width;
    let (n_prev, n_next) = (perp(v.prev, hw), perp(v.next, hw));
    let cross = v.prev.x * v.next.y - v.prev.y * v.next.x;
    let dot = v.prev.x * v.next.x + v.prev.y * v.next.y;
    if cross.abs() < 1.0e-6 && dot > 0.0 {
        out.push(v.pivot + n_next);
        return;
    }
    if cross > 0.0 {
        // turning towards this side: where both segments are longer than the overlap the offsets meet in one point,
        // otherwise the join goes through the pivot so that no loop winds backwards
        let reach = hw * cross.abs() / (1.0 + dot);
        if dot > -0.99 && v.prev_length >= reach && v.next_length >= reach {
            out.push(v.pivot + (n_prev + n_next) * (1.0 / (1.0 + dot)));
            return;
        }
        out.push(v.pivot + n_prev);
        out.push(v.pivot);
        out.push(v.pivot + n_next);
        return;
    }
    let join = if v.corner { style.join } else { LineJoin::Miter };
    let limit = if v.corner {
        style.miter_limit
    } else {
        SMOOTH_MITER_LIMIT
    };
    match join {
        LineJoin::Miter | LineJoin::MiterClip => {
            let cos_half = f32::midpoint(1.0, dot).max(0.0).sqrt();
            if cos_half > 1.0e-6 && 1.0 / cos_half <= limit {
                out.push(v.pivot + (n_prev + n_next) * (1.0 / (1.0 + dot)));
            } else if v.corner {
                out.push(v.pivot + n_prev);
                out.push(v.pivot + n_next);
            } else {
                round(out, v, n_prev, cross, dot, style);
            }
        }
        LineJoin::Bevel => {
            out.push(v.pivot + n_prev);
            out.push(v.pivot + n_next);
        }
        LineJoin::Round => round(out, v, n_prev, cross, dot, style),
    }
}

fn round(out: &mut Vec<Point>, v: &Vertex, n_prev: Point, cross: f32, dot: f32, style: &Style) {
    out.push(v.pivot + n_prev);
    arc(out, v.pivot, n_prev, cross.atan2(dot), style);
    out.push(v.pivot + perp(v.next, style.half_width));
}

fn cap(out: &mut Vec<Point>, pivot: Point, dir: Point, style: &Style) {
    let hw = style.half_width;
    let n = perp(dir, hw);
    match style.cap {
        LineCap::Butt => {}
        LineCap::Square => {
            out.push(pivot + n + dir * hw);
            out.push(pivot - n + dir * hw);
        }
        LineCap::Round => {
            out.push(pivot + n);
            arc(out, pivot, n, -core::f32::consts::PI, style);
            out.push(pivot - n);
        }
    }
}

/// The left offset of a polyline (with the joins), in the order of travel.
fn offset_side(points: &[Point], corner: &[bool], closed: bool, style: &Style, out: &mut Vec<Point>) {
    let n = points.len();
    let segments = if closed { n } else { n - 1 };
    let dir = |i: usize| {
        let d = points[(i + 1) % n] - points[i];
        d * (1.0 / d.length())
    };
    let dirs: Vec<Point> = (0..segments).map(dir).collect();
    let lengths: Vec<f32> = (0..segments)
        .map(|i| (points[(i + 1) % n] - points[i]).length())
        .collect();
    if closed {
        for i in 0..n {
            let prev = dirs[(i + n - 1) % n];
            let vertex = Vertex {
                pivot: points[i],
                prev,
                next: dirs[i],
                prev_length: lengths[(i + n - 1) % n],
                next_length: lengths[i],
                corner: corner[i],
            };
            join(out, &vertex, style);
        }
    } else {
        out.push(points[0] + perp(dirs[0], style.half_width));
        for i in 1..n - 1 {
            let vertex = Vertex {
                pivot: points[i],
                prev: dirs[i - 1],
                next: dirs[i],
                prev_length: lengths[i - 1],
                next_length: lengths[i],
                corner: corner[i],
            };
            join(out, &vertex, style);
        }
        out.push(points[n - 1] + perp(dirs[n - 2], style.half_width));
    }
}

fn dedupe(c: &Contour) -> (Vec<Point>, Vec<bool>) {
    let mut points: Vec<Point> = Vec::with_capacity(c.points.len());
    let mut corner: Vec<bool> = Vec::with_capacity(c.points.len());
    for (p, k) in c.points.iter().zip(&c.corner) {
        match points.last() {
            Some(last) if (*p - *last).length() <= DUPLICATE_DISTANCE => {
                if let Some(flag) = corner.last_mut() {
                    *flag |= *k;
                }
            }
            _ => {
                points.push(*p);
                corner.push(*k);
            }
        }
    }
    if c.closed && points.len() > 1 && (points[0] - points[points.len() - 1]).length() <= DUPLICATE_DISTANCE {
        points.pop();
        corner.pop();
    }
    (points, corner)
}

/// A dot for a subpath without length: a disc for round caps, a square for square caps.
fn dot(at: Point, style: &Style) -> Vec<Point> {
    let hw = style.half_width;
    match style.cap {
        LineCap::Butt => Vec::new(),
        LineCap::Square => vec![
            at + Point::new(-hw, -hw),
            at + Point::new(hw, -hw),
            at + Point::new(hw, hw),
            at + Point::new(-hw, hw),
        ],
        LineCap::Round => {
            let mut out = vec![at + Point::new(hw, 0.0)];
            arc(&mut out, at, Point::new(hw, 0.0), core::f32::consts::TAU, style);
            out
        }
    }
}

pub fn stroke_contours(
    contours: &[Contour],
    style: &Style,
    budget: &mut Budget,
) -> Result<Vec<Vec<Point>>, LimitError> {
    let mut polygons = Vec::new();
    for c in contours {
        let (points, corner) = dedupe(c);
        if points.is_empty() {
            continue;
        }
        if points.len() == 1 {
            let d = dot(points[0], style);
            if !d.is_empty() {
                budget.spend(d.len())?;
                polygons.push(d);
            }
            continue;
        }
        budget.spend(points.len() * 3 + 2 * MAX_ARC_STEPS)?;
        let mut forward = Vec::new();
        offset_side(&points, &corner, c.closed, style, &mut forward);
        let reversed_points: Vec<Point> = points.iter().rev().copied().collect();
        let reversed_corner: Vec<bool> = corner.iter().rev().copied().collect();
        if c.closed {
            let mut backward = Vec::new();
            offset_side(&reversed_points, &reversed_corner, true, style, &mut backward);
            polygons.push(forward);
            polygons.push(backward);
        } else {
            let n = points.len();
            let end_dir = (points[n - 1] - points[n - 2]) * (1.0 / (points[n - 1] - points[n - 2]).length());
            cap(&mut forward, points[n - 1], end_dir, style);
            offset_side(&reversed_points, &reversed_corner, false, style, &mut forward);
            let start_dir = (points[0] - points[1]) * (1.0 / (points[0] - points[1]).length());
            cap(&mut forward, points[0], start_dir, style);
            polygons.push(forward);
        }
    }
    Ok(polygons)
}
