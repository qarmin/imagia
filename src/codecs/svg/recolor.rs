//! The colours a document paints with, and drawing it with other colours.

use std::rc::Rc;

use super::{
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

/// Solid paints and gradient stops of fills and strokes (patterns included, clip paths, masks and filters not), distinct, in order of first use.
pub(super) fn colors(root: &Group) -> Vec<[u8; 4]> {
    let mut out = Vec::new();
    let mut patterns = Vec::new();
    walk(root, &mut out, &mut patterns);
    out
}

fn walk(group: &Group, out: &mut Vec<[u8; 4]>, patterns: &mut Vec<*const super::tree::Pattern>) {
    for node in &group.children {
        match node {
            Node::Group(g) => walk(g, out, patterns),
            Node::Path(path) => {
                let paints = [path.fill.as_ref().map(|f| &f.paint), path.stroke.as_ref().map(|s| &s.paint)];
                for paint in paints.into_iter().flatten() {
                    paint_colors(paint, out, patterns);
                }
            }
        }
    }
}

fn paint_colors(paint: &Paint, out: &mut Vec<[u8; 4]>, patterns: &mut Vec<*const super::tree::Pattern>) {
    let mut push = |color: Color| {
        let rgba = to_rgba8(color);
        if !out.contains(&rgba) {
            out.push(rgba);
        }
    };
    match paint {
        Paint::Color(c) => push(*c),
        Paint::Gradient(g, _) => g.stops.iter().for_each(|(_, c)| push(*c)),
        Paint::Context(inner) => paint_colors(inner, out, patterns),
        Paint::Pattern(pattern) => {
            let id = Rc::as_ptr(pattern);
            if !patterns.contains(&id) {
                patterns.push(id);
                walk(&pattern.children, out, patterns);
            }
        }
        Paint::Image(_) => {}
    }
}
