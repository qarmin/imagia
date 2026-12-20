//! CSS basic shapes as the value of `clip-path`: `inset()`, `circle()`, `ellipse()`, `polygon()` and `path()`.
//!
//! The reference box is the object bounding box (`fill-box`, the default), the box with strokes (`stroke-box`, `border-box`, `margin-box`) or the viewport (`view-box`).

use super::{
    attr::LengthUnit,
    pathdata,
    raster::{FillRule, Path, PathBuilder, Rect},
    units::{self, Units},
};

/// A cubic Bezier approximation of a quarter circle.
const KAPPA: f32 = 0.552_284_8;
const PERCENT: f32 = 100.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum ReferenceBox {
    #[default]
    Fill,
    Stroke,
    View,
}

impl ReferenceBox {
    fn of(keyword: &str) -> Option<Self> {
        Some(match keyword {
            "fill-box" | "content-box" | "padding-box" => Self::Fill,
            "stroke-box" | "border-box" | "margin-box" => Self::Stroke,
            "view-box" => Self::View,
            _ => return None,
        })
    }
}

/// The reference box a `clip-path` value names (the last word after the closing parenthesis).
pub(super) fn reference_box(value: &str) -> ReferenceBox {
    value
        .rsplit_once(')')
        .and_then(|(_, rest)| ReferenceBox::of(rest.trim()))
        .unwrap_or_default()
}

/// The shape in the space of the element and its fill rule; `None` when the value is not a supported shape function.
pub(super) fn parse(value: &str, bbox: Rect, units: Units) -> Option<(Path, FillRule)> {
    let (name, tail) = value.trim().split_once('(')?;
    let (args, rest) = tail.rsplit_once(')')?;
    let (name, args, rest) = (name.trim(), args.trim(), rest.trim());
    if !rest.is_empty() && ReferenceBox::of(rest).is_none() {
        return None;
    }
    let ctx = Context { bbox, units };
    match name {
        "inset" => ctx.inset(args).map(|p| (p, FillRule::Winding)),
        "circle" => ctx.round(args, false).map(|p| (p, FillRule::Winding)),
        "ellipse" => ctx.round(args, true).map(|p| (p, FillRule::Winding)),
        "polygon" => ctx.polygon(args),
        "path" => ctx.path(args),
        _ => None,
    }
}

/// Which of `count` (1 to 4) values of a box shorthand applies to side or corner `i` (top, right, bottom, left).
fn side_index(count: usize, i: usize) -> Option<usize> {
    match count {
        1 => Some(0),
        2 => Some(i % 2),
        3 => Some(if i == 3 { 1 } else { i }),
        4 => Some(i),
        _ => None,
    }
}

struct Context {
    bbox: Rect,
    units: Units,
}

#[derive(Clone, Copy)]
enum Axis {
    X,
    Y,
    Radius,
}

impl Context {
    fn extent(&self, axis: Axis) -> f32 {
        let (w, h) = (self.bbox.width(), self.bbox.height());
        match axis {
            Axis::X => w,
            Axis::Y => h,
            Axis::Radius => f32::midpoint(w * w, h * h).sqrt(),
        }
    }

    /// A length or percentage in user units (percentages of the box along the axis).
    fn length(&self, text: &str, axis: Axis) -> Option<f32> {
        let length = units::parse(text)?;
        if length.unit == LengthUnit::Percent {
            return Some(length.number as f32 / PERCENT * self.extent(axis));
        }
        Some(self.units.resolve(length, units::Axis::Diagonal) as f32)
    }

    /// A position coordinate: a length or one of the keywords.
    fn position(&self, text: &str, axis: Axis) -> Option<f32> {
        let (low, high) = match axis {
            Axis::X => ("left", "right"),
            _ => ("top", "bottom"),
        };
        let extent = self.extent(axis);
        Some(match text {
            "center" => extent / 2.0,
            t if t == low => 0.0,
            t if t == high => extent,
            t => self.length(t, axis)?,
        })
    }

    fn at(&self, words: &[&str]) -> Option<(f32, f32)> {
        let (x, y) = match words {
            [] => ("center", "center"),
            [one] if matches!(*one, "top" | "bottom") => ("center", *one),
            [one] => (*one, "center"),
            [a, b] if matches!(*a, "top" | "bottom") || matches!(*b, "left" | "right") => (*b, *a),
            [a, b] => (*a, *b),
            _ => return None,
        };
        Some((
            self.bbox.x() + self.position(x, Axis::X)?,
            self.bbox.y() + self.position(y, Axis::Y)?,
        ))
    }

    fn inset(&self, args: &str) -> Option<Path> {
        let (edges, round) = match args.split_once("round") {
            Some((edges, round)) => (edges, Some(round)),
            None => (args, None),
        };
        let edge_axes = [Axis::Y, Axis::X, Axis::Y, Axis::X];
        let values: Vec<&str> = edges.split_whitespace().collect();
        let pick = |i: usize| -> Option<f32> { self.length(values.get(side_index(values.len(), i)?)?, edge_axes[i]) };
        let (top, right, bottom, left) = (pick(0)?, pick(1)?, pick(2)?, pick(3)?);
        let rect = Rect::from_ltrb(
            self.bbox.x() + left,
            self.bbox.y() + top,
            self.bbox.right() - right,
            self.bbox.bottom() - bottom,
        )?;
        let radii = match round {
            Some(text) if !text.contains('/') => self.corner_radii(text, rect)?,
            Some(_) => return None,
            None => [(0.0, 0.0); 4],
        };
        rounded_rect(rect, radii)
    }

    /// Radii of the corners top left, top right, bottom right, bottom left, reduced so that neighbours do not overlap.
    fn corner_radii(&self, text: &str, rect: Rect) -> Option<[(f32, f32); 4]> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let value = |i: usize| -> Option<(f32, f32)> {
            let word = words.get(side_index(words.len(), i)?)?;
            Some((
                self.length(word, Axis::X)?.max(0.0),
                self.length(word, Axis::Y)?.max(0.0),
            ))
        };
        let mut radii = [value(0)?, value(1)?, value(2)?, value(3)?];
        let (w, h) = (rect.width(), rect.height());
        let sums = [
            (radii[0].0 + radii[1].0, w),
            (radii[3].0 + radii[2].0, w),
            (radii[0].1 + radii[3].1, h),
            (radii[1].1 + radii[2].1, h),
        ];
        let factor = sums
            .iter()
            .filter(|(sum, _)| *sum > 0.0)
            .map(|(sum, side)| side / sum)
            .fold(1.0, f32::min);
        if factor < 1.0 {
            radii = radii.map(|(x, y)| (x * factor, y * factor));
        }
        Some(radii)
    }

    fn round(&self, args: &str, ellipse: bool) -> Option<Path> {
        let (radii, at) = match args.split_once("at") {
            Some((radii, at)) => (radii, Some(at)),
            None => (args, None),
        };
        let at_words: Vec<&str> = at.map(|a| a.split_whitespace().collect()).unwrap_or_default();
        let (cx, cy) = self.at(&at_words)?;
        let words: Vec<&str> = radii.split_whitespace().collect();
        let side = |keyword: &str, axis: Axis| -> Option<f32> {
            let (centre, from, to) = match axis {
                Axis::X => (cx, self.bbox.x(), self.bbox.right()),
                _ => (cy, self.bbox.y(), self.bbox.bottom()),
            };
            let (near, far) = ((centre - from).abs(), (to - centre).abs());
            match keyword {
                "closest-side" => Some(near.min(far)),
                "farthest-side" => Some(near.max(far)),
                text => self.length(text, axis),
            }
        };
        let (rx, ry) = match (ellipse, words.as_slice()) {
            (false, [r]) => (self.circle_radius(r, cx, cy)?, None),
            (false, []) => (self.circle_radius("closest-side", cx, cy)?, None),
            (true, []) => (side("closest-side", Axis::X)?, Some(side("closest-side", Axis::Y)?)),
            (true, [a, b]) => (side(a, Axis::X)?, Some(side(b, Axis::Y)?)),
            _ => return None,
        };
        let ry = ry.unwrap_or(rx);
        if rx < 0.0 || ry < 0.0 {
            return None;
        }
        ellipse_path(cx, cy, rx, ry)
    }

    fn circle_radius(&self, text: &str, cx: f32, cy: f32) -> Option<f32> {
        let sides = [
            cx - self.bbox.x(),
            self.bbox.right() - cx,
            cy - self.bbox.y(),
            self.bbox.bottom() - cy,
        ]
        .map(f32::abs);
        match text {
            "closest-side" => sides.into_iter().reduce(f32::min),
            "farthest-side" => sides.into_iter().reduce(f32::max),
            text => self.length(text, Axis::Radius),
        }
    }

    fn polygon(&self, args: &str) -> Option<(Path, FillRule)> {
        let mut parts = args.split(',').map(str::trim).peekable();
        let rule = match parts.peek().copied() {
            Some("evenodd") => FillRule::EvenOdd,
            _ => FillRule::Winding,
        };
        if matches!(parts.peek().copied(), Some("nonzero" | "evenodd")) {
            parts.next();
        }
        let mut b = PathBuilder::new();
        for (count, part) in parts.enumerate() {
            let (x, y) = part.split_once(char::is_whitespace)?;
            let (x, y) = (
                self.bbox.x() + self.length(x.trim(), Axis::X)?,
                self.bbox.y() + self.length(y.trim(), Axis::Y)?,
            );
            if count == 0 {
                b.move_to(x, y);
            } else {
                b.line_to(x, y);
            }
        }
        b.close();
        b.finish().map(|p| (p, rule))
    }

    fn path(&self, args: &str) -> Option<(Path, FillRule)> {
        let (rule, data) = match args.split_once(',') {
            Some((rule, data)) if matches!(rule.trim(), "nonzero" | "evenodd") => (
                if rule.trim() == "evenodd" {
                    FillRule::EvenOdd
                } else {
                    FillRule::Winding
                },
                data.trim(),
            ),
            _ => (FillRule::Winding, args),
        };
        let data = data.trim().strip_prefix(['"', '\''])?.strip_suffix(['"', '\''])?;
        let mut b = PathBuilder::new();
        pathdata::parse(data, &mut b, |_| true);
        let path = b.finish()?;
        let moved = path.transform(super::raster::Transform::from_translate(self.bbox.x(), self.bbox.y()))?;
        Some((moved, rule))
    }
}

fn ellipse_path(cx: f32, cy: f32, rx: f32, ry: f32) -> Option<Path> {
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    let mut b = PathBuilder::new();
    b.move_to(cx + rx, cy);
    b.cubic_to(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry);
    b.cubic_to(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy);
    b.cubic_to(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry);
    b.cubic_to(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy);
    b.close();
    b.finish()
}

fn rounded_rect(rect: Rect, radii: [(f32, f32); 4]) -> Option<Path> {
    let [(tlx, tly), (trx, try_), (brx, bry), (blx, bly)] = radii;
    let (l, t, r, bt) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    let mut b = PathBuilder::new();
    b.move_to(l + tlx, t);
    b.line_to(r - trx, t);
    b.cubic_to(r - trx + trx * KAPPA, t, r, t + try_ - try_ * KAPPA, r, t + try_);
    b.line_to(r, bt - bry);
    b.cubic_to(r, bt - bry + bry * KAPPA, r - brx + brx * KAPPA, bt, r - brx, bt);
    b.line_to(l + blx, bt);
    b.cubic_to(l + blx - blx * KAPPA, bt, l, bt - bly + bly * KAPPA, l, bt - bly);
    b.line_to(l, t + tly);
    b.cubic_to(l, t + tly - tly * KAPPA, l + tlx - tlx * KAPPA, t, l + tlx, t);
    b.close();
    b.finish()
}
