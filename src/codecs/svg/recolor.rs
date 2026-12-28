//! The colours a document paints with, and drawing it with other colours.

use alloc::sync::Arc;

use super::{
    filter::Primitive,
    raster::Color,
    tree::{Group, Node, Paint},
};

const CHANNEL_MAX: f32 = 255.0;

pub(super) fn to_rgba8(color: Color) -> [u8; 4] {
    color.rgba().map(|v| (v * CHANNEL_MAX + 0.5) as u8)
}

pub(super) fn from_rgba8([r, g, b, a]: [u8; 4]) -> Color {
    Color::from_rgba8(r, g, b, a)
}

/// Solid paints and gradient stops of fills and strokes and the colours of `feFlood`, `feDropShadow` and lighting filters (patterns included, clip paths and masks not), distinct, in order of first use.
pub(super) fn colors(root: &Group) -> Vec<[u8; 4]> {
    let mut out = Vec::new();
    let mut patterns = Vec::new();
    walk(root, &mut out, &mut patterns);
    out
}

fn push(out: &mut Vec<[u8; 4]>, color: Color) {
    let rgba = to_rgba8(color);
    if !out.contains(&rgba) {
        out.push(rgba);
    }
}

fn walk(group: &Group, out: &mut Vec<[u8; 4]>, patterns: &mut Vec<*const super::tree::Pattern>) {
    for filter in &group.filters {
        for node in &filter.nodes {
            match &node.primitive {
                Primitive::Flood { color } | Primitive::DropShadow { color, .. } => push(out, Color::from_rgba(*color)),
                Primitive::Lighting(l) => push(out, Color::from_rgba([l.color[0], l.color[1], l.color[2], 1.0])),
                _ => {}
            }
        }
    }
    for node in &group.children {
        match node {
            Node::Group(g) => walk(g, out, patterns),
            Node::Path(path) => {
                let paints = [
                    path.fill.as_ref().map(|f| &f.paint),
                    path.stroke.as_ref().map(|s| &s.paint),
                ];
                for paint in paints.into_iter().flatten() {
                    paint_colors(paint, out, patterns);
                }
            }
            Node::Unpainted(_) => {}
        }
    }
}

fn paint_colors(paint: &Paint, out: &mut Vec<[u8; 4]>, patterns: &mut Vec<*const super::tree::Pattern>) {
    match paint {
        Paint::Color(c) => push(out, *c),
        Paint::Gradient(g, _) => g.stops.iter().for_each(|(_, c)| push(out, *c)),
        Paint::Context(inner) => paint_colors(inner, out, patterns),
        Paint::Pattern(pattern) => {
            let id = Arc::as_ptr(pattern);
            if !patterns.contains(&id) {
                patterns.push(id);
                walk(&pattern.children, out, patterns);
            }
        }
        Paint::Image(_) => {}
    }
}
