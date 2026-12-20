//! Basic shapes and path data as paths.

use roxmltree::Node;

use super::{
    attr::PointsParser,
    pathdata,
    raster::{Path, PathBuilder},
    units::{Axis, Units},
};
use crate::{Error, Result};

/// Bezier control point distance of a quarter circle, relative to the radius.
const KAPPA: f64 = 0.552_284_749_830_793_4;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    Rect,
    Circle,
    Ellipse,
    Line,
    Polyline,
    Polygon,
    Path,
}

fn point(b: &mut PathBuilder, x: f64, y: f64, first: &mut bool) {
    if core::mem::take(first) {
        b.move_to(x as f32, y as f32);
    } else {
        b.line_to(x as f32, y as f32);
    }
}

fn cubic(b: &mut PathBuilder, c1: (f64, f64), c2: (f64, f64), to: (f64, f64)) {
    b.cubic_to(
        c1.0 as f32,
        c1.1 as f32,
        c2.0 as f32,
        c2.1 as f32,
        to.0 as f32,
        to.1 as f32,
    );
}

fn rect(node: Node, units: Units) -> Option<Path> {
    let (x, y) = (
        units.attr_or(node, "x", Axis::X, 0.0),
        units.attr_or(node, "y", Axis::Y, 0.0),
    );
    let (w, h) = (
        units.attr(node, "width", Axis::X)?,
        units.attr(node, "height", Axis::Y)?,
    );
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let radius = |name, axis| units.attr(node, name, axis).filter(|r| *r >= 0.0);
    let (rx, ry) = match (radius("rx", Axis::X), radius("ry", Axis::Y)) {
        (Some(rx), Some(ry)) => (rx, ry),
        (Some(r), None) | (None, Some(r)) => (r, r),
        (None, None) => (0.0, 0.0),
    };
    let (rx, ry) = (rx.min(w / 2.0), ry.min(h / 2.0));
    let mut b = PathBuilder::new();
    if rx == 0.0 || ry == 0.0 {
        let mut first = true;
        for (px, py) in [(x, y), (x + w, y), (x + w, y + h), (x, y + h)] {
            point(&mut b, px, py, &mut first);
        }
    } else {
        let (kx, ky) = (KAPPA * rx, KAPPA * ry);
        b.move_to((x + rx) as f32, y as f32);
        b.line_to((x + w - rx) as f32, y as f32);
        cubic(&mut b, (x + w - rx + kx, y), (x + w, y + ry - ky), (x + w, y + ry));
        b.line_to((x + w) as f32, (y + h - ry) as f32);
        cubic(
            &mut b,
            (x + w, y + h - ry + ky),
            (x + w - rx + kx, y + h),
            (x + w - rx, y + h),
        );
        b.line_to((x + rx) as f32, (y + h) as f32);
        cubic(&mut b, (x + rx - kx, y + h), (x, y + h - ry + ky), (x, y + h - ry));
        b.line_to(x as f32, (y + ry) as f32);
        cubic(&mut b, (x, y + ry - ky), (x + rx - kx, y), (x + rx, y));
    }
    b.close();
    b.finish()
}

fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> Option<Path> {
    if rx <= 0.0 || ry <= 0.0 {
        return None;
    }
    let (kx, ky) = (KAPPA * rx, KAPPA * ry);
    let mut b = PathBuilder::new();
    b.move_to((cx + rx) as f32, cy as f32);
    cubic(&mut b, (cx + rx, cy + ky), (cx + kx, cy + ry), (cx, cy + ry));
    cubic(&mut b, (cx - kx, cy + ry), (cx - rx, cy + ky), (cx - rx, cy));
    cubic(&mut b, (cx - rx, cy - ky), (cx - kx, cy - ry), (cx, cy - ry));
    cubic(&mut b, (cx + kx, cy - ry), (cx + rx, cy - ky), (cx + rx, cy));
    b.close();
    b.finish()
}

fn points(node: Node, close: bool, left: &mut usize) -> Result<Option<Path>> {
    let Some(text) = node.attribute("points") else {
        return Ok(None);
    };
    let mut b = PathBuilder::new();
    let mut first = true;
    let mut count = 0;
    for (x, y) in PointsParser::new(text) {
        spend(left, 1)?;
        point(&mut b, x, y, &mut first);
        count += 1;
    }
    if count < 2 {
        return Ok(None);
    }
    if close {
        b.close();
    }
    Ok(b.finish())
}

/// Segments (and points) of all paths of one document; an arc with a huge radius alone becomes thousands of curves.
pub(super) const MAX_SEGMENTS: usize = 1 << 24;

fn limit_error() -> Error {
    Error::LimitExceeded {
        what: "svg path segments",
        value: MAX_SEGMENTS as u64,
        limit: MAX_SEGMENTS as u64,
    }
}

pub(super) fn spend(left: &mut usize, n: usize) -> Result<()> {
    *left = left.checked_sub(n).ok_or_else(limit_error)?;
    Ok(())
}

/// Path data up to the first error, as the specification asks.
pub(super) fn path_data(text: &str, left: &mut usize) -> Result<Option<Path>> {
    let mut b = PathBuilder::new();
    let mut exhausted = false;
    pathdata::parse(text, &mut b, |n| {
        exhausted = spend(left, n).is_err();
        !exhausted
    });
    if exhausted {
        return Err(limit_error());
    }
    Ok(b.finish())
}

/// Segment indices of `d` that end inside an arc; a marker-mid belongs only to the vertices of the specification.
pub(super) fn arc_joints(text: &str) -> Vec<usize> {
    let mut b = PathBuilder::new();
    pathdata::parse(text, &mut b, |_| true)
}

pub(super) fn build(shape: Shape, node: Node, units: Units, left: &mut usize) -> Result<Option<Path>> {
    spend(left, 1)?;
    build_shape(shape, node, units, left)
}

fn build_shape(shape: Shape, node: Node, units: Units, left: &mut usize) -> Result<Option<Path>> {
    let at = |name, axis| units.attr_or(node, name, axis, 0.0);
    Ok(match shape {
        Shape::Rect => rect(node, units),
        Shape::Circle => units
            .attr(node, "r", Axis::Diagonal)
            .and_then(|r| ellipse(at("cx", Axis::X), at("cy", Axis::Y), r, r)),
        Shape::Ellipse => {
            let rx = units.attr(node, "rx", Axis::X).filter(|r| *r >= 0.0);
            let ry = units.attr(node, "ry", Axis::Y).filter(|r| *r >= 0.0);
            match (rx.or(ry), ry.or(rx)) {
                (Some(rx), Some(ry)) => ellipse(at("cx", Axis::X), at("cy", Axis::Y), rx, ry),
                _ => None,
            }
        }
        Shape::Line => {
            let mut b = PathBuilder::new();
            b.move_to(at("x1", Axis::X) as f32, at("y1", Axis::Y) as f32);
            b.line_to(at("x2", Axis::X) as f32, at("y2", Axis::Y) as f32);
            b.finish()
        }
        Shape::Polyline => points(node, false, left)?,
        Shape::Polygon => points(node, true, left)?,
        Shape::Path => match node.attribute("d") {
            Some(d) => path_data(d, left)?,
            None => None,
        },
    })
}
