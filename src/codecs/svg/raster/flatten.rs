//! Curves to polylines.

use super::{
    budget::{Budget, LimitError},
    geom::{Point, Rect},
    path::{Path, Segment},
};

/// Most line segments one curve is split into; flatter than the tolerance is not worth more.
const MAX_CURVE_STEPS: usize = 256;

#[derive(Debug, Clone, Default)]
pub struct Contour {
    pub points: Vec<Point>,
    /// Whether a point is a vertex of the path (true) or was added inside a curve (false).
    pub corner: Vec<bool>,
    pub closed: bool,
}

impl Contour {
    fn push(&mut self, p: Point, corner: bool) {
        self.points.push(p);
        self.corner.push(corner);
    }
}

fn steps(second_difference: f32, factor: f32, tolerance: f32) -> usize {
    let n = (second_difference * factor / tolerance).sqrt().ceil();
    if n.is_finite() {
        (n as usize).clamp(1, MAX_CURVE_STEPS)
    } else {
        1
    }
}

fn outside(cull: Option<&Rect>, points: &[Point]) -> bool {
    let Some(r) = cull else { return false };
    let (mut l, mut t, mut rr, mut b) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in points {
        l = l.min(p.x);
        rr = rr.max(p.x);
        t = t.min(p.y);
        b = b.max(p.y);
    }
    rr < r.left() || l > r.right() || b < r.top() || t > r.bottom()
}

/// Flattens the path. A curve whose control points are all outside `cull` becomes a straight line to its end: for a
/// fill that changes nothing visible (only the net crossings of the rows count, and those depend on the ends), and it
/// keeps a path with huge off-screen curves cheap. Do not cull when the length of the line matters (dashes).
pub fn flatten(
    path: &Path,
    tolerance: f32,
    cull: Option<&Rect>,
    budget: &mut Budget,
) -> Result<Vec<Contour>, LimitError> {
    let tolerance = if tolerance.is_finite() && tolerance > 0.0 {
        tolerance
    } else {
        0.1
    };
    let mut out: Vec<Contour> = Vec::new();
    let mut current = Contour::default();
    let mut start = Point::default();
    let mut last = Point::default();
    let finish = |current: &mut Contour, out: &mut Vec<Contour>| {
        if !current.points.is_empty() {
            out.push(core::mem::take(current));
        }
    };
    for segment in path.segments() {
        match segment {
            Segment::Move(p) => {
                finish(&mut current, &mut out);
                budget.spend(1)?;
                current.push(p, true);
                start = p;
                last = p;
            }
            Segment::Close => {
                if !current.points.is_empty() {
                    current.closed = true;
                    finish(&mut current, &mut out);
                }
                last = start;
            }
            other => {
                if current.points.is_empty() {
                    budget.spend(1)?;
                    current.push(last, true);
                    start = last;
                }
                match other {
                    Segment::Line(p) => {
                        budget.spend(1)?;
                        current.push(p, true);
                        last = p;
                    }
                    Segment::Quad(c, p) if outside(cull, &[last, c, p]) => {
                        budget.spend(1)?;
                        current.push(p, true);
                        last = p;
                    }
                    Segment::Cubic(c1, c2, p) if outside(cull, &[last, c1, c2, p]) => {
                        budget.spend(1)?;
                        current.push(p, true);
                        last = p;
                    }
                    Segment::Quad(c, p) => {
                        let d = last - c * 2.0 + p;
                        let n = steps(d.length(), 0.25, tolerance);
                        budget.spend(n)?;
                        for i in 1..n {
                            current.push(super::path::quad_at(last, c, p, i as f32 / n as f32), false);
                        }
                        current.push(p, true);
                        last = p;
                    }
                    Segment::Cubic(c1, c2, p) => {
                        let d1 = last - c1 * 2.0 + c2;
                        let d2 = c1 - c2 * 2.0 + p;
                        let n = steps(d1.length().max(d2.length()), 0.75, tolerance);
                        budget.spend(n)?;
                        for i in 1..n {
                            current.push(super::path::cubic_at(last, c1, c2, p, i as f32 / n as f32), false);
                        }
                        current.push(p, true);
                        last = p;
                    }
                    Segment::Move(_) | Segment::Close => {}
                }
            }
        }
    }
    finish(&mut current, &mut out);
    Ok(out)
}
