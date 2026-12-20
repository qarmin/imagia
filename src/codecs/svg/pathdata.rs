//! The `d` attribute of `path`: the grammar of SVG 1.1 (appendix F.6) turned into absolute lines and curves. Parsing
//! stops at the first error and keeps what was read, as the specification asks. An arc is at most four curves.

use super::raster::PathBuilder;

const ARC_QUADRANT: f64 = core::f64::consts::FRAC_PI_2;

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn skip_separators(&mut self) {
        while self.at < self.text.len() && (self.text[self.at].is_ascii_whitespace() || self.text[self.at] == b',') {
            self.at += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_separators();
        self.text.get(self.at).copied()
    }

    fn number(&mut self) -> Option<f64> {
        self.skip_separators();
        let start = self.at;
        let t = self.text;
        let mut i = start;
        if matches!(t.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let digits = |i: &mut usize| {
            let from = *i;
            while t.get(*i).is_some_and(u8::is_ascii_digit) {
                *i += 1;
            }
            *i - from
        };
        let int = digits(&mut i);
        let frac = if t.get(i) == Some(&b'.') {
            i += 1;
            digits(&mut i)
        } else {
            0
        };
        if int + frac == 0 {
            return None;
        }
        if matches!(t.get(i), Some(b'e' | b'E')) {
            let mut j = i + 1;
            if matches!(t.get(j), Some(b'+' | b'-')) {
                j += 1;
            }
            if digits(&mut j) > 0 {
                i = j;
            }
        }
        self.at = i;
        let value: f64 = core::str::from_utf8(&t[start..i]).ok()?.parse().ok()?;
        value.is_finite().then_some(value)
    }

    fn flag(&mut self) -> Option<bool> {
        self.skip_separators();
        let flag = match self.text.get(self.at)? {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.at += 1;
        Some(flag)
    }

    fn pair(&mut self) -> Option<(f64, f64)> {
        Some((self.number()?, self.number()?))
    }
}

struct Pen<'b, F: FnMut(usize) -> bool> {
    b: &'b mut PathBuilder,
    spend: F,
    current: (f64, f64),
    start: (f64, f64),
    last_cubic: Option<(f64, f64)>,
    last_quad: Option<(f64, f64)>,
    arc_joints: Vec<usize>,
}

impl<F: FnMut(usize) -> bool> Pen<'_, F> {
    fn line(&mut self, x: f64, y: f64) -> bool {
        self.b.line_to(x as f32, y as f32);
        self.current = (x, y);
        (self.spend)(1)
    }

    fn cubic(&mut self, c1: (f64, f64), c2: (f64, f64), to: (f64, f64)) -> bool {
        self.b.cubic_to(
            c1.0 as f32,
            c1.1 as f32,
            c2.0 as f32,
            c2.1 as f32,
            to.0 as f32,
            to.1 as f32,
        );
        self.current = to;
        self.last_cubic = Some(c2);
        (self.spend)(1)
    }

    #[allow(
        clippy::float_cmp,
        reason = "exact degenerate-arc checks required by the specification"
    )]
    fn arc(&mut self, radii: (f64, f64), rotation_degrees: f64, large: bool, sweep: bool, to: (f64, f64)) -> bool {
        let (x1, y1) = self.current;
        let (x2, y2) = to;
        let (mut rx, mut ry) = (radii.0.abs(), radii.1.abs());
        if (x1 == x2 && y1 == y2) || rx == 0.0 || ry == 0.0 {
            return self.line(x2, y2);
        }
        let phi = rotation_degrees.to_radians();
        let (sin, cos) = phi.sin_cos();
        let (dx, dy) = ((x1 - x2) / 2.0, (y1 - y2) / 2.0);
        let (x1p, y1p) = (cos * dx + sin * dy, -sin * dx + cos * dy);
        let lambda = (x1p / rx).powi(2) + (y1p / ry).powi(2);
        if lambda > 1.0 {
            let s = lambda.sqrt();
            rx *= s;
            ry *= s;
        }
        let numerator = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
        let denominator = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
        let coefficient = if denominator == 0.0 {
            0.0
        } else {
            (numerator / denominator).max(0.0).sqrt()
        };
        let coefficient = if large == sweep { -coefficient } else { coefficient };
        let (cxp, cyp) = (coefficient * rx * y1p / ry, -coefficient * ry * x1p / rx);
        let (cx, cy) = (
            cos * cxp - sin * cyp + f64::midpoint(x1, x2),
            sin * cxp + cos * cyp + f64::midpoint(y1, y2),
        );
        let angle = |ux: f64, uy: f64, vx: f64, vy: f64| (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
        let theta = angle(1.0, 0.0, (x1p - cxp) / rx, (y1p - cyp) / ry);
        let mut delta = angle((x1p - cxp) / rx, (y1p - cyp) / ry, (-x1p - cxp) / rx, (-y1p - cyp) / ry);
        if !sweep && delta > 0.0 {
            delta -= core::f64::consts::TAU;
        } else if sweep && delta < 0.0 {
            delta += core::f64::consts::TAU;
        }
        let steps = ((delta.abs() / ARC_QUADRANT).ceil() as usize).clamp(1, 4);
        let step = delta / steps as f64;
        let k = 4.0 / 3.0 * (step / 4.0).tan();
        let map = |ux: f64, uy: f64| (cos * rx * ux - sin * ry * uy + cx, sin * rx * ux + cos * ry * uy + cy);
        let mut ok = true;
        for i in 0..steps {
            let (a, b) = (theta + step * i as f64, theta + step * (i + 1) as f64);
            let (c1, c2) = (
                map(a.cos() - k * a.sin(), a.sin() + k * a.cos()),
                map(b.cos() + k * b.sin(), b.sin() - k * b.cos()),
            );
            let end = if i + 1 == steps {
                (x2, y2)
            } else {
                map(b.cos(), b.sin())
            };
            ok &= self.cubic(c1, c2, end);
            if i + 1 < steps {
                self.arc_joints.push(self.b.segment_count() - 1);
            }
        }
        self.last_cubic = None;
        ok
    }
}

/// Appends the path of `text` to `b`; `spend(n)` is told how many segments were added and returns false to stop.
/// Returns the indices of the segments that end inside an arc, where no vertex (and no marker) belongs.
pub(super) fn parse(text: &str, b: &mut PathBuilder, spend: impl FnMut(usize) -> bool) -> Vec<usize> {
    let mut r = Reader {
        text: text.as_bytes(),
        at: 0,
    };
    let mut pen = Pen {
        b,
        spend,
        current: (0.0, 0.0),
        start: (0.0, 0.0),
        last_cubic: None,
        last_quad: None,
        arc_joints: Vec::new(),
    };
    let mut command = 0u8;
    let mut first = true;
    while let Some(next) = r.peek() {
        if next.is_ascii_alphabetic() {
            command = next;
            r.at += 1;
        } else if command == 0 || command.eq_ignore_ascii_case(&b'z') {
            break;
        } else if command == b'M' {
            command = b'L';
        } else if command == b'm' {
            command = b'l';
        }
        if first && !command.eq_ignore_ascii_case(&b'm') {
            break;
        }
        first = false;
        let relative = command.is_ascii_lowercase();
        let (ox, oy) = if relative { pen.current } else { (0.0, 0.0) };
        let kept_cubic = pen.last_cubic.take();
        let kept_quad = pen.last_quad.take();
        let ok = match command.to_ascii_uppercase() {
            b'M' => r.pair().is_some_and(|(x, y)| {
                pen.b.move_to((x + ox) as f32, (y + oy) as f32);
                pen.current = (x + ox, y + oy);
                pen.start = pen.current;
                true
            }),
            b'L' => r.pair().is_some_and(|(x, y)| pen.line(x + ox, y + oy)),
            b'H' => r.number().is_some_and(|x| pen.line(x + ox, pen.current.1)),
            b'V' => r.number().is_some_and(|y| pen.line(pen.current.0, y + oy)),
            b'C' => match (r.pair(), r.pair(), r.pair()) {
                (Some(a), Some(c), Some(p)) => {
                    pen.cubic((a.0 + ox, a.1 + oy), (c.0 + ox, c.1 + oy), (p.0 + ox, p.1 + oy))
                }
                _ => false,
            },
            b'S' => match (r.pair(), r.pair()) {
                (Some(c), Some(p)) => {
                    let (cx, cy) = pen.current;
                    let first_control = kept_cubic.map_or((cx, cy), |(x, y)| (2.0 * cx - x, 2.0 * cy - y));
                    pen.cubic(first_control, (c.0 + ox, c.1 + oy), (p.0 + ox, p.1 + oy))
                }
                _ => false,
            },
            b'Q' => match (r.pair(), r.pair()) {
                (Some(c), Some(p)) => quad(&mut pen, (c.0 + ox, c.1 + oy), (p.0 + ox, p.1 + oy)),
                _ => false,
            },
            b'T' => r.pair().is_some_and(|p| {
                let (cx, cy) = pen.current;
                let control = kept_quad.map_or((cx, cy), |(x, y)| (2.0 * cx - x, 2.0 * cy - y));
                quad(&mut pen, control, (p.0 + ox, p.1 + oy))
            }),
            b'A' => match (r.pair(), r.number(), r.flag(), r.flag(), r.pair()) {
                (Some(radii), Some(rotation), Some(large), Some(sweep), Some(p)) => {
                    pen.arc(radii, rotation, large, sweep, (p.0 + ox, p.1 + oy))
                }
                _ => false,
            },
            b'Z' => {
                pen.b.close();
                pen.current = pen.start;
                true
            }
            _ => false,
        };
        if !ok {
            break;
        }
    }
    pen.arc_joints
}

fn quad<F: FnMut(usize) -> bool>(pen: &mut Pen<'_, F>, control: (f64, f64), to: (f64, f64)) -> bool {
    pen.b
        .quad_to(control.0 as f32, control.1 as f32, to.0 as f32, to.1 as f32);
    pen.current = to;
    pen.last_quad = Some(control);
    (pen.spend)(1)
}
