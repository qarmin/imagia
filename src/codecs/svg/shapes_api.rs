//! The geometry of a document as flat shapes in user space (text as glyph outlines).

use core::fmt::Write as _;

use super::{
    raster::{FillRule, Segment, Transform},
    tree::{Group, Node, Paint, PathNode},
};

/// One step of a path in user space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SvgSegment {
    Move(f32, f32),
    Line(f32, f32),
    Quad([f32; 2], [f32; 2]),
    Cubic([f32; 2], [f32; 2], [f32; 2]),
    Close,
}

/// How a shape is filled or stroked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SvgPaint {
    /// Straight RGBA, with the opacity of the paint and of the ancestors multiplied into the alpha.
    Color([u8; 4]),
    /// A gradient, pattern or image; only the shape is reported.
    Complex,
}

/// A filled and/or stroked path.
#[derive(Debug, Clone, PartialEq)]
pub struct SvgShape {
    /// The `id` of the nearest element above it that has one.
    pub id: Option<String>,
    pub path: Vec<SvgSegment>,
    pub even_odd: bool,
    pub fill: Option<SvgPaint>,
    pub stroke: Option<SvgPaint>,
    /// The stroke width in user space (scaled by the transform of the shape).
    pub stroke_width: f32,
}

impl SvgShape {
    /// The path as SVG path data (`d` attribute).
    pub fn path_data(&self) -> String {
        let mut out = String::new();
        for (i, s) in self.path.iter().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            let _ = match *s {
                SvgSegment::Move(x, y) => write!(out, "M {x} {y}"),
                SvgSegment::Line(x, y) => write!(out, "L {x} {y}"),
                SvgSegment::Quad(a, b) => write!(out, "Q {} {} {} {}", a[0], a[1], b[0], b[1]),
                SvgSegment::Cubic(a, b, c) => write!(out, "C {} {} {} {} {} {}", a[0], a[1], b[0], b[1], c[0], c[1]),
                SvgSegment::Close => write!(out, "Z"),
            };
        }
        out
    }
}

pub(super) fn collect(root: &Group) -> Vec<SvgShape> {
    let mut out = Vec::new();
    visit(root, Transform::identity(), 1.0, None, &mut out);
    out
}

fn visit<'t>(group: &'t Group, parent: Transform, opacity: f32, id: Option<&'t str>, out: &mut Vec<SvgShape>) {
    let ts = parent.pre_concat(group.transform);
    let opacity = opacity * group.opacity;
    let id = group.id.as_deref().or(id);
    for node in &group.children {
        match node {
            Node::Group(g) => visit(g, ts, opacity, id, out),
            Node::Path(p) => out.extend(shape(p, ts, opacity, id)),
            Node::Unpainted(_) => {}
        }
    }
}

fn paint(paint: &Paint, opacity: f32) -> SvgPaint {
    match paint {
        Paint::Color(c) => {
            let [r, g, b, a] = c.rgba();
            let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            SvgPaint::Color([byte(r), byte(g), byte(b), byte(a * opacity)])
        }
        Paint::Context(inner) => self::paint(inner, opacity),
        _ => SvgPaint::Complex,
    }
}

fn shape(node: &PathNode, ts: Transform, opacity: f32, id: Option<&str>) -> Option<SvgShape> {
    if node.fill.is_none() && node.stroke.is_none() {
        return None;
    }
    let path = node.path.clone().transform(ts)?;
    let to = |p: super::raster::Point| [p.x, p.y];
    let segments = path
        .segments()
        .map(|s| match s {
            Segment::Move(p) => SvgSegment::Move(p.x, p.y),
            Segment::Line(p) => SvgSegment::Line(p.x, p.y),
            Segment::Quad(a, b) => SvgSegment::Quad(to(a), to(b)),
            Segment::Cubic(a, b, c) => SvgSegment::Cubic(to(a), to(b), to(c)),
            Segment::Close => SvgSegment::Close,
        })
        .collect();
    let scale = (ts.sx * ts.sy - ts.kx * ts.ky).abs().sqrt();
    Some(SvgShape {
        id: id.map(str::to_owned),
        path: segments,
        even_odd: node.fill.as_ref().is_some_and(|f| f.rule == FillRule::EvenOdd),
        fill: node.fill.as_ref().map(|f| paint(&f.paint, f.opacity * opacity)),
        stroke: node.stroke.as_ref().map(|s| paint(&s.paint, s.opacity * opacity)),
        stroke_width: node
            .stroke
            .as_ref()
            .map_or(0.0, |s| if s.non_scaling { s.width } else { s.width * scale }),
    })
}
