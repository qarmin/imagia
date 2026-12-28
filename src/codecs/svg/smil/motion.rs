//! `animateMotion`: a position (and an angle) along a path, as a `translate rotate` transform.

use roxmltree::{Document, Node};

use super::{
    super::{
        raster::{Budget, Point, flatten},
        shapes,
    },
    XLINK_NS,
};

const FLATNESS: f32 = 0.1;
const SEGMENT_BUDGET: usize = 1 << 16;
const HALF_TURN: f32 = 180.0;

#[derive(Clone, Copy, PartialEq)]
enum Rotate {
    Fixed(f32),
    Auto,
    AutoReverse,
    AutoPlus(f32),
}

fn polyline(points: &[Point], closed: bool) -> Vec<Point> {
    let mut out = points.to_vec();
    if closed && let Some(first) = points.first() {
        out.push(*first);
    }
    out
}

fn path_points(node: Node, doc: &Document) -> Option<Vec<Point>> {
    let mut left = SEGMENT_BUDGET;
    let data = if let Some(path) = node.attribute("path") {
        Some(path.to_owned())
    } else if let Some(mpath) = node
        .children()
        .find(|c| c.is_element() && c.tag_name().name() == "mpath")
    {
        let href = mpath
            .attribute("href")
            .or_else(|| mpath.attribute((XLINK_NS, "href")))?;
        let id = href.trim().strip_prefix('#')?;
        doc.descendants()
            .find(|n| n.is_element() && n.attribute("id") == Some(id))?
            .attribute("d")
            .map(str::to_owned)
    } else {
        None
    };
    if let Some(data) = data {
        let path = shapes::path_data(&data, &mut left).ok()??;
        let contours = flatten(&path, FLATNESS, None, &mut Budget::default()).ok()?;
        let first = contours.first()?;
        return Some(polyline(&first.points, first.closed));
    }
    let pair = |text: &str| -> Option<Point> {
        let n = super::value::numbers(text);
        (n.len() == 2).then(|| Point::new(n[0] as f32, n[1] as f32))
    };
    if let Some(values) = node.attribute("values") {
        return super::value::list(values).into_iter().map(pair).collect();
    }
    let to = pair(node.attribute("to").or_else(|| node.attribute("by"))?)?;
    let from = node.attribute("from").and_then(pair).unwrap_or(Point::new(0.0, 0.0));
    Some(vec![from, to])
}

fn list(node: Node, name: &str) -> Option<Vec<f64>> {
    super::value::list(node.attribute(name)?)
        .into_iter()
        .map(|v| v.parse::<f64>().ok())
        .collect()
}

/// `keyPoints` (distances along the path, 0 to 1) at the `keyTimes` (linear between them) instead of the plain fraction.
fn key_points_progress(node: Node, fraction: f64) -> Option<f64> {
    let (points, times) = (list(node, "keyPoints")?, list(node, "keyTimes")?);
    let valid = points.len() == times.len()
        && points.len() >= 2
        && times.windows(2).all(|w| w[0] <= w[1])
        && points.iter().all(|p| (0.0..=1.0).contains(p));
    if !valid || times.first() != Some(&0.0) || times.last() != Some(&1.0) {
        return None;
    }
    let segment = times
        .iter()
        .rposition(|t| *t <= fraction)
        .unwrap_or(0)
        .min(times.len() - 2);
    let span = times[segment + 1] - times[segment];
    let local = if span > 0.0 {
        ((fraction - times[segment]) / span).clamp(0.0, 1.0)
    } else {
        1.0
    };
    Some(points[segment] + (points[segment + 1] - points[segment]) * local)
}

/// The transform (`translate(x y) rotate(a)`) at `fraction` (0 to 1) of the length of the motion path.
pub(super) fn transform_at(node: Node, doc: &Document, fraction: f64) -> Option<String> {
    let points = path_points(node, doc)?;
    let rotate = match node.attribute("rotate").map(str::trim) {
        Some("auto") => Rotate::Auto,
        Some("auto-reverse") => Rotate::AutoReverse,
        Some(angle) => Rotate::Fixed(angle.parse().ok()?),
        None => Rotate::Fixed(0.0),
    };
    place(&points, key_points_progress(node, fraction).unwrap_or(fraction), rotate)
}

/// The transform at `fraction` of the polyline, turned by `rotate`.
fn place(points: &[Point], fraction: f64, rotate: Rotate) -> Option<String> {
    let lengths: Vec<f32> = points
        .windows(2)
        .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
        .collect();
    let total: f32 = lengths.iter().sum();
    let mut remaining = fraction.clamp(0.0, 1.0) as f32 * total;
    let (mut at, mut angle) = (*points.first()?, 0.0f32);
    for (w, length) in points.windows(2).zip(&lengths) {
        if *length <= 0.0 {
            continue;
        }
        angle = (w[1].y - w[0].y).atan2(w[1].x - w[0].x).to_degrees();
        let t = (remaining / length).min(1.0);
        at = Point::new(w[0].x + (w[1].x - w[0].x) * t, w[0].y + (w[1].y - w[0].y) * t);
        if remaining <= *length {
            break;
        }
        remaining -= length;
    }
    let turn = match rotate {
        Rotate::Fixed(a) => a,
        Rotate::Auto => angle,
        Rotate::AutoReverse => angle + HALF_TURN,
        Rotate::AutoPlus(extra) => angle + extra,
    };
    Some(format!("translate({} {}) rotate({})", at.x, at.y, turn))
}

const FULL_TURN: f32 = 360.0;
const GRADIANS_PER_TURN: f32 = 400.0;

fn angle(text: &str) -> Option<f32> {
    let text = text.trim();
    let (number, per_turn) = [
        ("deg", FULL_TURN),
        ("grad", GRADIANS_PER_TURN),
        ("turn", 1.0),
        ("rad", core::f32::consts::TAU),
    ]
    .iter()
    .find_map(|(unit, per_turn)| text.strip_suffix(unit).map(|n| (n, *per_turn)))?;
    Some(number.trim().parse::<f32>().ok()? * FULL_TURN / per_turn)
}

fn offset_rotate(text: Option<&str>) -> Option<Rotate> {
    let Some(text) = text.map(str::trim) else {
        return Some(Rotate::Auto);
    };
    let words: Vec<&str> = text.split_whitespace().collect();
    Some(match words.as_slice() {
        ["auto"] => Rotate::Auto,
        ["reverse"] => Rotate::AutoReverse,
        [value] => Rotate::Fixed(angle(value)?),
        ["auto", extra] | [extra, "auto"] => Rotate::AutoPlus(angle(extra)?),
        _ => return None,
    })
}

/// CSS motion path: `offset-path: path("...")` with `offset-distance` (a length in px or a percentage of the path) and `offset-rotate`, as a `translate rotate` transform; `None` without a usable path.
pub(in crate::codecs::svg) fn css_offset(path: &str, distance: Option<&str>, rotate: Option<&str>) -> Option<String> {
    let inner = path.trim().strip_prefix("path(")?.strip_suffix(')')?.trim();
    let data = inner.trim_matches(['"', '\'']);
    let mut left = SEGMENT_BUDGET;
    let path = shapes::path_data(data, &mut left).ok()??;
    let contours = flatten(&path, FLATNESS, None, &mut Budget::default()).ok()?;
    let first = contours.first()?;
    let points = polyline(&first.points, first.closed);
    let total: f32 = points
        .windows(2)
        .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
        .sum();
    let fraction = match distance.map(str::trim) {
        None => 0.0,
        Some(d) => match d.strip_suffix('%') {
            Some(percent) => f64::from(percent.trim().parse::<f32>().ok()?) / 100.0,
            None if total > 0.0 => f64::from(d.trim_end_matches("px").trim().parse::<f32>().ok()? / total),
            None => 0.0,
        },
    };
    place(&points, fraction, offset_rotate(rotate)?)
}
