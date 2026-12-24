//! CSS basic shapes as the value of `clip-path`: `inset()`, `rect()`, `xywh()`, `circle()`, `ellipse()`, `polygon()` and `path()`.
//!
//! The reference box is the object bounding box (`fill-box`, the default), the box with strokes (`stroke-box`, `border-box`, `margin-box`) or the viewport (`view-box`).

use super::{
    css_calc,
    css_words::{split_list, split_words},
    pathdata,
    raster::{FillRule, Path, PathBuilder, Rect},
    units::Units,
};

/// A cubic Bezier approximation of a quarter circle.
const KAPPA: f32 = 0.552_284_8;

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

/// The shape function of a `clip-path` value and the box it names before or after it; `None` when the value is not that.
fn parts(value: &str) -> Option<(&str, Option<ReferenceBox>)> {
    match split_words(value).as_slice() {
        [shape] => Some((shape, None)),
        [a, b] => match (ReferenceBox::of(a), ReferenceBox::of(b)) {
            (None, Some(named)) => Some((a, Some(named))),
            (Some(named), None) => Some((b, Some(named))),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn reference_box(value: &str) -> ReferenceBox {
    parts(value).and_then(|(_, named)| named).unwrap_or_default()
}

/// The shape in the space of the element (`None` when it is empty) and its fill rule; `None` when the value is not a supported shape function.
pub(super) fn parse(value: &str, bbox: Rect, units: Units) -> Option<(Option<Path>, FillRule)> {
    let (name, tail) = parts(value)?.0.split_once('(')?;
    let args = tail.strip_suffix(')')?.trim();
    let ctx = Context { bbox, units };
    let path = match name {
        "inset" => ctx.inset(args),
        "rect" => ctx.rect(args),
        "xywh" => ctx.xywh(args),
        "circle" => ctx.round(args, false),
        "ellipse" => ctx.round(args, true),
        "polygon" => return ctx.polygon(args),
        "path" => return ctx.path(args),
        _ => None,
    };
    path.map(|p| (p, FillRule::Winding))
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

/// The words before `keyword` and those after it, if it is there.
fn split_at_word<'a>(args: &'a str, keyword: &str) -> (Vec<&'a str>, Option<Vec<&'a str>>) {
    let mut before = split_words(args);
    match before.iter().position(|w| *w == keyword) {
        Some(at) => {
            let after = before.split_off(at + 1);
            before.pop();
            (before, Some(after))
        }
        None => (before, None),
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
        self.units
            .text_against(text, f64::from(self.extent(axis)))
            .map(|v| v as f32)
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

    /// An offset from the edge `edge`, which may be the far one (`right 10px`).
    fn edge_offset(&self, edge: &str, offset: &str, axis: Axis) -> Option<f32> {
        let offset = self.length(offset, axis)?;
        match (axis, edge) {
            (Axis::X, "left") | (Axis::Y, "top") => Some(offset),
            (Axis::X, "right") | (Axis::Y, "bottom") => Some(self.extent(axis) - offset),
            _ => None,
        }
    }

    fn at(&self, words: &[&str]) -> Option<(f32, f32)> {
        let is_vertical = |word: &str| matches!(word, "top" | "bottom");
        let (x, y) = match *words {
            [] => ("center", "center"),
            [one] if is_vertical(one) => ("center", one),
            [one] => (one, "center"),
            [a, b] if is_vertical(a) || matches!(b, "left" | "right") => (b, a),
            [a, b] => (a, b),
            [a, a_offset, b, b_offset] => {
                let (x, y) = if is_vertical(a) {
                    ((b, b_offset), (a, a_offset))
                } else {
                    ((a, a_offset), (b, b_offset))
                };
                return Some((
                    self.bbox.x() + self.edge_offset(x.0, x.1, Axis::X)?,
                    self.bbox.y() + self.edge_offset(y.0, y.1, Axis::Y)?,
                ));
            }
            _ => return None,
        };
        Some((
            self.bbox.x() + self.position(x, Axis::X)?,
            self.bbox.y() + self.position(y, Axis::Y)?,
        ))
    }

    fn inset(&self, args: &str) -> Option<Option<Path>> {
        let (values, round) = split_at_word(args, "round");
        let edge_axes = [Axis::Y, Axis::X, Axis::Y, Axis::X];
        let pick = |i: usize| -> Option<f32> { self.length(values.get(side_index(values.len(), i)?)?, edge_axes[i]) };
        let (top, right, bottom, left) = (pick(0)?, pick(1)?, pick(2)?, pick(3)?);
        self.rounded(
            [left, top, self.bbox.width() - right, self.bbox.height() - bottom],
            round.as_deref(),
        )
    }

    /// `rect(top right bottom left)`: distances of the edges from the top and left edge of the box.
    fn rect(&self, args: &str) -> Option<Option<Path>> {
        let (values, round) = split_at_word(args, "round");
        let [top, right, bottom, left] = *values.as_slice() else {
            return None;
        };
        let edge = |text: &str, axis: Axis, auto: f32| {
            if text == "auto" {
                Some(auto)
            } else {
                self.length(text, axis)
            }
        };
        let left = edge(left, Axis::X, 0.0)?;
        let top = edge(top, Axis::Y, 0.0)?;
        let right = edge(right, Axis::X, self.bbox.width())?.max(left);
        let bottom = edge(bottom, Axis::Y, self.bbox.height())?.max(top);
        self.rounded([left, top, right, bottom], round.as_deref())
    }

    fn xywh(&self, args: &str) -> Option<Option<Path>> {
        let (values, round) = split_at_word(args, "round");
        let [x, y, width, height] = *values.as_slice() else {
            return None;
        };
        let (x, y) = (self.length(x, Axis::X)?, self.length(y, Axis::Y)?);
        let (width, height) = (self.length(width, Axis::X)?, self.length(height, Axis::Y)?);
        if width < 0.0 || height < 0.0 {
            return None;
        }
        self.rounded([x, y, x + width, y + height], round.as_deref())
    }

    /// A rectangle given by its left, top, right and bottom edge inside the box, with the radii after `round`.
    fn rounded(&self, [left, top, right, bottom]: [f32; 4], round: Option<&[&str]>) -> Option<Option<Path>> {
        let (x, y) = (self.bbox.x(), self.bbox.y());
        let radii = match round {
            Some(words) => self.corner_radii(words, right - left, bottom - top)?,
            None => [(0.0, 0.0); 4],
        };
        if right <= left || bottom <= top {
            return Some(None);
        }
        let rect = Rect::from_ltrb(x + left, y + top, x + right, y + bottom)?;
        Some(rounded_rect(rect, radii))
    }

    /// Radii of the corners top left, top right, bottom right, bottom left, reduced so that neighbours do not overlap.
    fn corner_radii(&self, words: &[&str], w: f32, h: f32) -> Option<[(f32, f32); 4]> {
        let mut sides = vec![Vec::new()];
        for word in words {
            let pieces = if css_calc::is_function(word) {
                vec![*word]
            } else {
                word.split('/').collect()
            };
            for (i, piece) in pieces.into_iter().enumerate() {
                if i > 0 {
                    sides.push(Vec::new());
                }
                sides.last_mut()?.extend(Some(piece).filter(|p| !p.is_empty()));
            }
        }
        let (horizontal, vertical) = match sides.as_slice() {
            [both] => (both, both),
            [horizontal, vertical] => (horizontal, vertical),
            _ => return None,
        };
        let of = |side: &[&str], i: usize, axis: Axis| -> Option<f32> {
            Some(self.length(side.get(side_index(side.len(), i)?)?, axis)?.max(0.0))
        };
        let value = |i: usize| Some((of(horizontal, i, Axis::X)?, of(vertical, i, Axis::Y)?));
        let mut radii = [value(0)?, value(1)?, value(2)?, value(3)?];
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

    fn round(&self, args: &str, ellipse: bool) -> Option<Option<Path>> {
        let (words, at) = split_at_word(args, "at");
        let (cx, cy) = self.at(&at.unwrap_or_default())?;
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
        if rx == 0.0 || ry == 0.0 {
            return Some(None);
        }
        Some(ellipse_path(cx, cy, rx, ry))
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

    fn polygon(&self, args: &str) -> Option<(Option<Path>, FillRule)> {
        let mut parts = split_list(args).into_iter().peekable();
        let rule = match parts.peek().copied() {
            Some("evenodd") => FillRule::EvenOdd,
            _ => FillRule::Winding,
        };
        if matches!(parts.peek().copied(), Some("nonzero" | "evenodd")) {
            parts.next();
        }
        let mut b = PathBuilder::new();
        for (count, part) in parts.enumerate() {
            let [x, y] = *split_words(part).as_slice() else {
                return None;
            };
            let (x, y) = (
                self.bbox.x() + self.length(x, Axis::X)?,
                self.bbox.y() + self.length(y, Axis::Y)?,
            );
            if count == 0 {
                b.move_to(x, y);
            } else {
                b.line_to(x, y);
            }
        }
        b.close();
        Some((b.finish(), rule))
    }

    fn path(&self, args: &str) -> Option<(Option<Path>, FillRule)> {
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
        Some((Some(moved), rule))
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
