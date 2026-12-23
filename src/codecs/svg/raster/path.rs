//! Paths of lines, quadratic and cubic curves.

use super::geom::{Point, Rect, Transform};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Move,
    Line,
    Quad,
    Cubic,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Move(Point),
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
    Close,
}

#[derive(Clone, Debug)]
pub struct Path {
    verbs: Vec<Verb>,
    points: Vec<Point>,
}

impl Path {
    pub fn segments(&self) -> impl Iterator<Item = Segment> + '_ {
        let mut at = 0;
        self.verbs.iter().map(move |verb| {
            let p = &self.points[at..];
            match verb {
                Verb::Move => {
                    at += 1;
                    Segment::Move(p[0])
                }
                Verb::Line => {
                    at += 1;
                    Segment::Line(p[0])
                }
                Verb::Quad => {
                    at += 2;
                    Segment::Quad(p[0], p[1])
                }
                Verb::Cubic => {
                    at += 3;
                    Segment::Cubic(p[0], p[1], p[2])
                }
                Verb::Close => Segment::Close,
            }
        })
    }

    /// The arc length of all contours (curves measured on a fixed subdivision, closing lines included).
    pub fn length(&self) -> f32 {
        let (mut start, mut at) = (Point::new(0.0, 0.0), Point::new(0.0, 0.0));
        let mut total = 0.0;
        let walk = |from: &mut Point, eval: &dyn Fn(f32) -> Point| -> f32 {
            let mut sum = 0.0;
            for i in 1..=CURVE_LENGTH_STEPS {
                let next = eval(i as f32 / CURVE_LENGTH_STEPS as f32);
                sum += (next - *from).length();
                *from = next;
            }
            sum
        };
        for segment in self.segments() {
            match segment {
                Segment::Move(p) => {
                    start = p;
                    at = p;
                }
                Segment::Line(p) => {
                    total += (p - at).length();
                    at = p;
                }
                Segment::Quad(b, c) => {
                    let a = at;
                    total += walk(&mut at, &|t| quad_at(a, b, c, t));
                }
                Segment::Cubic(b, c, d) => {
                    let a = at;
                    total += walk(&mut at, &|t| cubic_at(a, b, c, d, t));
                }
                Segment::Close => {
                    total += (start - at).length();
                    at = start;
                }
            }
        }
        total
    }

    /// The bounds of the drawn geometry (curve extrema instead of control points).
    pub fn compute_tight_bounds(&self) -> Option<Rect> {
        let mut acc: Option<Rect> = None;
        let mut add = |p: Point| {
            if let Some(r) = Rect::from_ltrb(p.x, p.y, p.x, p.y) {
                acc = Some(acc.map_or(r, |a| a.union(&r)));
            }
        };
        let mut current = Point::default();
        for s in self.segments() {
            match s {
                Segment::Move(p) | Segment::Line(p) => {
                    add(p);
                    current = p;
                }
                Segment::Quad(c, p) => {
                    add(current);
                    add(p);
                    for t in extrema(&[current.x, c.x, p.x]).chain(extrema(&[current.y, c.y, p.y])) {
                        add(quad_at(current, c, p, t));
                    }
                    current = p;
                }
                Segment::Cubic(c1, c2, p) => {
                    add(current);
                    add(p);
                    for t in extrema(&[current.x, c1.x, c2.x, p.x]).chain(extrema(&[current.y, c1.y, c2.y, p.y])) {
                        add(cubic_at(current, c1, c2, p, t));
                    }
                    current = p;
                }
                Segment::Close => {}
            }
        }
        acc
    }

    pub fn empty() -> Self {
        Self {
            verbs: Vec::new(),
            points: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.verbs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.verbs.is_empty()
    }

    pub fn extend(&mut self, other: &Self) {
        self.verbs.extend_from_slice(&other.verbs);
        self.points.extend_from_slice(&other.points);
    }

    pub fn transform(mut self, ts: Transform) -> Option<Self> {
        for p in &mut self.points {
            *p = ts.map(*p);
            if !p.is_finite() {
                return None;
            }
        }
        Some(self)
    }
}

const CURVE_LENGTH_STEPS: usize = 64;

pub fn quad_at(a: Point, b: Point, c: Point, t: f32) -> Point {
    let u = 1.0 - t;
    a * (u * u) + b * (2.0 * u * t) + c * (t * t)
}

pub fn cubic_at(a: Point, b: Point, c: Point, d: Point, t: f32) -> Point {
    let u = 1.0 - t;
    a * (u * u * u) + b * (3.0 * u * u * t) + c * (3.0 * u * t * t) + d * (t * t * t)
}

/// Parameters in (0, 1) where the derivative of a Bezier with these control values is zero.
fn extrema(v: &[f32]) -> impl Iterator<Item = f32> {
    let mut out = [f64::NAN; 2];
    match *v {
        [a, b, c] => {
            let [a, b, c] = [a, b, c].map(f64::from);
            out[0] = (a - b) / (a - 2.0 * b + c);
        }
        [a, b, c, d] => {
            let [a, b, c, d] = [a, b, c, d].map(f64::from);
            // derivative / 3: (b-a)(1-t)^2 + 2(c-b)t(1-t) + (d-c)t^2 = qa t^2 + qb t + qc
            let (qa, qb, qc) = (-a + 3.0 * b - 3.0 * c + d, 2.0 * (a - 2.0 * b + c), b - a);
            let disc = qb * qb - 4.0 * qa * qc;
            if disc >= 0.0 {
                // no difference of nearly equal numbers, also when the cubic is almost a quadratic (`qa` near 0)
                let q = -0.5 * (qb + disc.sqrt().copysign(qb));
                out = [q / qa, qc / q];
            }
        }
        _ => {}
    }
    out.into_iter().filter(|t| *t > 0.0 && *t < 1.0).map(|t| t as f32)
}

#[derive(Default)]
pub struct PathBuilder {
    verbs: Vec<Verb>,
    points: Vec<Point>,
    contour_start: Option<Point>,
    open: bool,
    invalid: bool,
}

impl PathBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_rect(r: Rect) -> Path {
        let mut b = Self::new();
        b.move_to(r.left(), r.top());
        b.line_to(r.right(), r.top());
        b.line_to(r.right(), r.bottom());
        b.line_to(r.left(), r.bottom());
        b.close();
        Path {
            verbs: b.verbs,
            points: b.points,
        }
    }

    pub fn segment_count(&self) -> usize {
        self.verbs.len()
    }

    fn push(&mut self, verb: Verb, points: &[Point]) {
        if points.iter().any(|p| !p.is_finite()) {
            self.invalid = true;
            return;
        }
        self.verbs.push(verb);
        self.points.extend_from_slice(points);
    }

    fn last(&self) -> Option<Point> {
        self.points.last().copied()
    }

    fn ensure_contour(&mut self) {
        if !self.open {
            let start = self.contour_start.or_else(|| self.last()).unwrap_or_default();
            self.push(Verb::Move, &[start]);
            self.contour_start = Some(start);
            self.open = true;
        }
    }

    pub fn move_to(&mut self, x: f32, y: f32) {
        let p = Point::new(x, y);
        if self.open && self.verbs.last() == Some(&Verb::Move) {
            let n = self.points.len();
            self.points[n - 1] = p;
            self.contour_start = Some(p);
            self.invalid |= !p.is_finite();
            return;
        }
        self.push(Verb::Move, &[p]);
        self.contour_start = Some(p);
        self.open = true;
    }

    pub fn line_to(&mut self, x: f32, y: f32) {
        self.ensure_contour();
        self.push(Verb::Line, &[Point::new(x, y)]);
    }

    pub fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.ensure_contour();
        self.push(Verb::Quad, &[Point::new(x1, y1), Point::new(x, y)]);
    }

    pub fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.ensure_contour();
        self.push(Verb::Cubic, &[Point::new(x1, y1), Point::new(x2, y2), Point::new(x, y)]);
    }

    pub fn close(&mut self) {
        if self.open && self.verbs.last() != Some(&Verb::Close) {
            self.verbs.push(Verb::Close);
        }
        self.open = false;
    }

    /// `None` for an empty path, one that only moves, or one with a non-finite coordinate.
    pub fn finish(self) -> Option<Path> {
        let drawn = self.verbs.iter().any(|v| !matches!(v, Verb::Move));
        (!self.invalid && drawn).then_some(Path {
            verbs: self.verbs,
            points: self.points,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quadratic_written_as_a_cubic_has_the_same_bounds() {
        // x(t) = 1000 t, y(t) = 2 t (1 - t) c + t^2 e with its peak at t = c / (2 c - e)
        for (c, e) in [(1000.7_f32, 0.0_f32), (733.3, 100.1), (91.7, 33.3), (12_345.6, 789.1)] {
            let mut b = PathBuilder::new();
            b.move_to(0.0, 0.0);
            b.cubic_to(
                1000.0 / 3.0,
                2.0 / 3.0 * c,
                2000.0 / 3.0,
                2.0 / 3.0 * c + e / 3.0,
                1000.0,
                e,
            );
            let peak = c * c / (2.0 * c - e);
            let bounds = b.finish().unwrap().compute_tight_bounds().unwrap();
            assert!(
                (bounds.bottom() - peak).abs() < peak * 1.0e-5,
                "{} for {peak}",
                bounds.bottom()
            );
        }
    }
}
