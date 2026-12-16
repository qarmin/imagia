use super::components::convex_hull;

/// A rotated rectangle: its centre, side lengths (`width` along the direction of `angle`) and the angle in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RotatedRect {
    pub center: (f64, f64),
    pub width: f64,
    pub height: f64,
    pub angle: f64,
}

impl RotatedRect {
    pub fn area(&self) -> f64 {
        self.width * self.height
    }

    /// The four corners in order around the rectangle.
    pub fn corners(&self) -> [(f64, f64); 4] {
        let (sin, cos) = self.angle.sin_cos();
        let (hw, hh) = (self.width / 2.0, self.height / 2.0);
        [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)]
            .map(|(x, y)| (self.center.0 + x * cos - y * sin, self.center.1 + x * sin + y * cos))
    }
}

/// The area of a closed polygon (shoelace formula, absolute value).
pub fn contour_area(points: &[(usize, usize)]) -> f64 {
    let n = points.len();
    let twice: i64 = (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a.0 as i64 * b.1 as i64 - b.0 as i64 * a.1 as i64
        })
        .sum();
    twice.abs() as f64 / 2.0
}

/// The length of a polyline, or of a closed polygon when `closed` is set.
pub fn arc_length(points: &[(usize, usize)], closed: bool) -> f64 {
    let n = points.len();
    let segments = if closed { n } else { n.saturating_sub(1) };
    (0..segments)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            (a.0 as f64 - b.0 as f64).hypot(a.1 as f64 - b.1 as f64)
        })
        .sum()
}

/// The smallest area rectangle containing all points (one side lies on an edge of the convex hull), or `None` for
/// an empty set.
pub fn min_area_rect(points: &[(usize, usize)]) -> Option<RotatedRect> {
    let hull = convex_hull(points);
    match hull.len() {
        0 => return None,
        1 | 2 => {
            let (a, b) = (hull[0], *hull.last()?);
            let (dx, dy) = (b.0 as f64 - a.0 as f64, b.1 as f64 - a.1 as f64);
            return Some(RotatedRect {
                center: ((a.0 + b.0) as f64 / 2.0, (a.1 + b.1) as f64 / 2.0),
                width: dx.hypot(dy),
                height: 0.0,
                angle: dy.atan2(dx),
            });
        }
        _ => {}
    }
    let pts: Vec<(f64, f64)> = hull.iter().map(|&(x, y)| (x as f64, y as f64)).collect();
    let mut best: Option<RotatedRect> = None;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        let angle = (b.1 - a.1).atan2(b.0 - a.0);
        let (sin, cos) = angle.sin_cos();
        let (mut min_u, mut max_u, mut min_v, mut max_v) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for &(x, y) in &pts {
            let (u, v) = (x * cos + y * sin, -x * sin + y * cos);
            min_u = min_u.min(u);
            max_u = max_u.max(u);
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
        let (width, height) = (max_u - min_u, max_v - min_v);
        if best.is_none_or(|r| width * height < r.area()) {
            let (cu, cv) = (f64::midpoint(min_u, max_u), f64::midpoint(min_v, max_v));
            best = Some(RotatedRect {
                center: (cu * cos - cv * sin, cu * sin + cv * cos),
                width,
                height,
                angle,
            });
        }
    }
    best
}
