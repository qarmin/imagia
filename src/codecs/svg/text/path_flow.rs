//! Text on a path: the geometry of a `textPath` and the position and angle of each cluster along it.

use alloc::sync::Arc;

use kurbo::{ParamCurve, ParamCurveArclen, ParamCurveDeriv};
use roxmltree::Node;

use super::{
    fonts::FontCache,
    layout::{Cluster, is_zero, process_anchor, relative_shifts, resolve_baseline},
    model::{Chunk, Flow, Layout, PathFlow},
};
use crate::{
    Result,
    codecs::svg::{
        attr::LengthUnit,
        build::{self, Builder, Scope, href},
        raster::{Path, Point, Segment, Transform},
        units,
    },
};

const LINE_HANDLE_NEAR: f32 = 0.33;
const LINE_HANDLE_FAR: f32 = 0.66;

impl<'a> Builder<'a> {
    pub(super) fn text_flow(&mut self, node: Node<'a, 'a>, scope: &Scope) -> Result<Option<Flow>> {
        let from_data = match node.attribute("path") {
            Some(data) => self.geometry_path(Some(data), None, scope)?,
            None => None,
        };
        let (path, author_length) = if let Some(path) = from_data {
            (path, None)
        } else {
            let Some(target) = href(node).and_then(|id| self.ids.get(id).copied()) else {
                return Ok(None);
            };
            let Some(path) = self.geometry_path(None, Some(target), scope)? else {
                return Ok(None);
            };
            let transform = build::transform_at_origin(
                target.attribute("transform"),
                target.attribute("transform-origin"),
                scope.units(),
            );
            let path = if transform == Transform::identity() {
                path
            } else {
                match path.transform(transform) {
                    Some(p) => p,
                    None => return Ok(None),
                }
            };
            let author = target
                .attribute("pathLength")
                .and_then(|v| v.trim().parse::<f32>().ok())
                .filter(|l| l.is_finite() && *l >= 0.0);
            (path, author)
        };
        let length = path.length();
        let start = node.attribute("startOffset").unwrap_or_default();
        let whole = author_length.filter(|l| *l > 0.0).unwrap_or(length);
        let offset = match (units::parse(start), scope.units().text_against(start, f64::from(whole))) {
            (Some(l), _) if l.unit == LengthUnit::Percent => length * (l.number as f32 / 100.0),
            (_, Some(offset)) => {
                let offset = offset as f32;
                match author_length {
                    Some(author) if author > 0.0 => offset * length / author,
                    Some(_) if offset != 0.0 => f32::MAX.copysign(offset),
                    _ => offset,
                }
            }
            _ => 0.0,
        };
        Ok(Some(Flow::Path(Arc::new(PathFlow {
            path,
            start_offset: offset,
        }))))
    }
}

struct Normal {
    x: f32,
    y: f32,
    angle: f32,
}

fn point(p: Point) -> kurbo::Point {
    kurbo::Point::new(f64::from(p.x), f64::from(p.y))
}

fn line_curve(from: Point, to: Point) -> kurbo::CubicBez {
    let line = kurbo::Line::new(point(from), point(to));
    kurbo::CubicBez {
        p0: line.p0,
        p1: line.eval(f64::from(LINE_HANDLE_NEAR)),
        p2: line.eval(f64::from(LINE_HANDLE_FAR)),
        p3: line.p1,
    }
}

fn curves_of(path: &Path) -> Vec<kurbo::CubicBez> {
    let mut curves = Vec::new();
    let (mut start, mut at) = (Point::default(), Point::default());
    for segment in path.segments() {
        match segment {
            Segment::Move(p) => {
                start = p;
                at = p;
            }
            Segment::Line(p) => {
                curves.push(line_curve(at, p));
                at = p;
            }
            Segment::Quad(c, p) => {
                curves.push(
                    kurbo::QuadBez {
                        p0: point(at),
                        p1: point(c),
                        p2: point(p),
                    }
                    .raise(),
                );
                at = p;
            }
            Segment::Cubic(c1, c2, p) => {
                curves.push(kurbo::CubicBez {
                    p0: point(at),
                    p1: point(c1),
                    p2: point(c2),
                    p3: point(p),
                });
                at = p;
            }
            Segment::Close => {
                curves.push(line_curve(at, start));
                at = start;
            }
        }
    }
    curves
}

// kurbo shifts by log2(length / accuracy) bits and panics beyond 63
const MIN_RELATIVE_ACCURACY: f64 = 1.0 / (1u64 << 40) as f64;

fn normals(
    clusters: &[Cluster],
    shifts: &[(f32, f32)],
    path: &Path,
    offset: f32,
    accuracy: f64,
) -> Vec<Option<Normal>> {
    let mut offsets = Vec::with_capacity(clusters.len());
    let mut result: Vec<Option<Normal>> = Vec::with_capacity(clusters.len());
    let mut advance = offset;
    for (cluster, (shift_x, _)) in clusters.iter().zip(shifts) {
        let position = advance + shift_x + cluster.width / 2.0;
        if position < 0.0 {
            result.push(None);
        }
        offsets.push(f64::from(position));
        advance += cluster.advance;
    }
    let mut length = 0.0f64;
    for curve in curves_of(path) {
        let curve_length = curve.arclen(accuracy);
        for position in &offsets[result.len()..] {
            if *position >= length && *position <= length + curve_length {
                let t = curve
                    .inv_arclen(position - length, accuracy.max(curve_length * MIN_RELATIVE_ACCURACY))
                    .clamp(0.0, 1.0);
                let at = curve.eval(t);
                let d = curve.deriv().eval(t);
                let angle = f64::atan2(d.x, -d.y).to_degrees() - 90.0;
                result.push(Some(Normal {
                    x: at.x as f32,
                    y: at.y as f32,
                    angle: angle as f32,
                }));
                if result.len() == offsets.len() {
                    break;
                }
            }
        }
        length += curve_length;
    }
    while result.len() < offsets.len() {
        result.push(None);
    }
    result
}

pub(super) fn place(
    layout: &Layout,
    chunk: &Chunk,
    char_offset: usize,
    flow: &PathFlow,
    fonts: &mut FontCache,
    clusters: &mut [Cluster],
) -> (f32, f32) {
    let (shifts, _) = relative_shifts(layout, chunk, char_offset, clusters);
    let chunk_offset = match layout.writing_mode {
        super::model::WritingMode::LeftToRight => chunk.x.unwrap_or(0.0),
        super::model::WritingMode::TopToBottom => chunk.y.unwrap_or(0.0),
    };
    let total: f32 = clusters.iter().map(|c| c.advance).sum();
    let start = chunk_offset + flow.start_offset + process_anchor(chunk.anchor, total);
    let (mut last_x, mut last_y) = (0.0, 0.0);
    let found = normals(clusters, &shifts, &flow.path, start, layout.arclen_accuracy);
    for ((cluster, normal), (_, dy)) in clusters.iter_mut().zip(found).zip(shifts) {
        let Some(normal) = normal else {
            cluster.visible = false;
            continue;
        };
        cluster.has_relative_shift = true;
        let original = cluster.transform;
        let half = cluster.width / 2.0;
        cluster.transform = super::layout::rotate_at(
            Transform::from_translate(normal.x - half, normal.y),
            normal.angle,
            half,
            0.0,
        );
        let cp = char_offset
            + chunk
                .text
                .char_indices()
                .take_while(|(i, _)| *i != cluster.byte_idx)
                .count();
        let baseline = shape_baseline(chunk, cluster.byte_idx, layout, fonts);
        if !is_zero(dy) || !is_zero(baseline) {
            cluster.transform = cluster.transform.pre_translate(0.0, dy - baseline);
        }
        if let Some(angle) = layout.rotate.get(cp).copied()
            && !is_zero(angle)
        {
            cluster.transform = cluster.transform.pre_concat(Transform::from_rotate(angle));
        }
        cluster.transform = cluster.transform.pre_concat(original);
        last_x = normal.x + cluster.advance;
        last_y = normal.y;
    }
    (last_x, last_y)
}

fn shape_baseline(chunk: &Chunk, byte: usize, layout: &Layout, fonts: &mut FontCache) -> f32 {
    chunk
        .span_at(byte)
        .and_then(|span| {
            let font = fonts.select(&span.style.font)?;
            Some(-resolve_baseline(&span.style, &font.metrics, layout.writing_mode))
        })
        .unwrap_or(0.0)
}
