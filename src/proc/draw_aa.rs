use super::draw::Canvas;

const BEZIER_STEPS_PER_PIXEL: f32 = 0.5;
const MAX_BEZIER_STEPS: usize = 1 << 16;
const FILL_SUBSCANLINES: usize = 8;

impl Canvas {
    /// Antialiased line (Xiaolin Wu) between points with sub-pixel coordinates; pixels next to the line are blended
    /// with their coverage.
    pub fn line_aa(&mut self, from: (f32, f32), to: (f32, f32), color: &[u16]) {
        let steep = (to.1 - from.1).abs() > (to.0 - from.0).abs();
        let (mut p0, mut p1) = if steep {
            ((from.1, from.0), (to.1, to.0))
        } else {
            (from, to)
        };
        if p0.0 > p1.0 {
            core::mem::swap(&mut p0, &mut p1);
        }
        let gradient = (p1.1 - p0.1) / (p1.0 - p0.0).max(f32::EPSILON);
        let first = p0.0.round() as i32;
        let last = p1.0.round() as i32;
        let limit = if steep { self.height } else { self.width };
        for x in first.max(0)..=last.min(limit - 1) {
            let y = p0.1 + gradient * (x as f32 - p0.0);
            let base = y.floor();
            let frac = y - base;
            let end_weight = if x == first {
                1.0 - (p0.0 + 0.5).fract()
            } else if x == last {
                (p1.0 + 0.5).fract()
            } else {
                1.0
            };
            self.plot_pair(x, base as i32, steep, [1.0 - frac, frac], end_weight, color);
        }
    }

    fn plot_pair(&mut self, x: i32, y: i32, steep: bool, coverage: [f32; 2], weight: f32, color: &[u16]) {
        for (offset, c) in coverage.into_iter().enumerate() {
            let y = y.saturating_add(offset as i32);
            let (px, py) = if steep { (y, x) } else { (x, y) };
            self.put_weighted(px, py, color, c * weight);
        }
    }

    /// Antialiased polyline through the points, closed back to the first one.
    pub fn polygon_aa(&mut self, points: &[(f32, f32)], color: &[u16]) {
        for (i, &p) in points.iter().enumerate() {
            self.line_aa(p, points[(i + 1) % points.len()], color);
        }
    }

    /// Antialiased scanline fill with the even-odd rule: exact horizontal and 8x vertical coverage per pixel.
    pub fn fill_polygon_aa(&mut self, points: &[(f32, f32)], color: &[u16]) {
        if points.len() < 3 {
            return;
        }
        let top = points
            .iter()
            .map(|p| p.1)
            .fold(f32::INFINITY, f32::min)
            .floor()
            .max(0.0) as i32;
        let bottom = (points.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max).ceil() as i32).min(self.height - 1);
        let mut coverage = vec![0.0f32; self.width as usize];
        let mut crossings = Vec::new();
        for y in top..=bottom {
            coverage.fill(0.0);
            for sub in 0..FILL_SUBSCANLINES {
                let sample_y = y as f32 + (sub as f32 + 0.5) / FILL_SUBSCANLINES as f32;
                crossings.clear();
                for (i, &(x0, y0)) in points.iter().enumerate() {
                    let (x1, y1) = points[(i + 1) % points.len()];
                    if (y0 <= sample_y && y1 > sample_y) || (y1 <= sample_y && y0 > sample_y) {
                        crossings.push(x0 + (sample_y - y0) / (y1 - y0) * (x1 - x0));
                    }
                }
                crossings.sort_by(f32::total_cmp);
                for pair in crossings.as_chunks::<2>().0 {
                    add_span(&mut coverage, pair[0], pair[1], 1.0 / FILL_SUBSCANLINES as f32);
                }
            }
            for (x, &c) in coverage.iter().enumerate() {
                if c > 0.0 {
                    self.put_weighted(x as i32, y, color, c.min(1.0));
                }
            }
        }
    }

    /// Cubic Bezier curve from `p0` to `p3` with the control points `p1` and `p2`, drawn with Bresenham segments.
    pub fn cubic_bezier(&mut self, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), color: &[u16]) {
        let points = flatten_cubic(p0, p1, p2, p3);
        let mut outline = self.outline();
        for pair in points.windows(2) {
            let round = |p: (f32, f32)| (p.0.round() as i32, p.1.round() as i32);
            outline.line(round(pair[0]), round(pair[1]));
        }
        self.put_outline(outline, color);
    }

    /// Antialiased variant of [`Canvas::cubic_bezier`].
    pub fn cubic_bezier_aa(&mut self, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), color: &[u16]) {
        let points = flatten_cubic(p0, p1, p2, p3);
        for pair in points.windows(2) {
            self.line_aa(pair[0], pair[1], color);
        }
    }
}

fn flatten_cubic(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), p3: (f32, f32)) -> Vec<(f32, f32)> {
    let length = dist(p0, p1) + dist(p1, p2) + dist(p2, p3);
    let steps = ((length * BEZIER_STEPS_PER_PIXEL).ceil() as usize).clamp(2, MAX_BEZIER_STEPS) * 2;
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            (
                a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
                a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
            )
        })
        .collect()
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn add_span(coverage: &mut [f32], start: f32, end: f32, weight: f32) {
    let first = start.floor().max(0.0) as usize;
    let last = (end.ceil().max(0.0) as usize).min(coverage.len());
    for (x, slot) in coverage.iter_mut().enumerate().take(last).skip(first) {
        let overlap = (end.min(x as f32 + 1.0) - start.max(x as f32)).max(0.0);
        *slot += overlap * weight;
    }
}
