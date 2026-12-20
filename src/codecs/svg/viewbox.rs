//! `viewBox` with `preserveAspectRatio`, and a rectangular clip for viewports.

use super::{
    attr::{Align, AspectRatio, ViewBox},
    raster::{FillRule, PathBuilder, Transform},
    tree::{ClipPath, Fill, Group, Node, Paint, PathNode, Pointer},
};

/// Maps the view box into a viewport of `width` x `height` (the viewport starts at the origin).
pub(super) fn transform(vb: ViewBox, aspect: AspectRatio, width: f64, height: f64) -> Transform {
    let (sx, sy) = (width / vb.w, height / vb.h);
    if aspect.align == Align::None {
        return Transform::from_row(sx as f32, 0.0, 0.0, sy as f32, (-vb.x * sx) as f32, (-vb.y * sy) as f32);
    }
    let scale = if aspect.slice { sx.max(sy) } else { sx.min(sy) };
    let (free_x, free_y) = (width - vb.w * scale, height - vb.h * scale);
    let (fx, fy) = match aspect.align {
        Align::XMinYMin => (0.0, 0.0),
        Align::XMidYMin => (0.5, 0.0),
        Align::XMaxYMin => (1.0, 0.0),
        Align::XMinYMid => (0.0, 0.5),
        Align::XMidYMid | Align::None => (0.5, 0.5),
        Align::XMaxYMid => (1.0, 0.5),
        Align::XMinYMax => (0.0, 1.0),
        Align::XMidYMax => (0.5, 1.0),
        Align::XMaxYMax => (1.0, 1.0),
    };
    Transform::from_row(
        scale as f32,
        0.0,
        0.0,
        scale as f32,
        (free_x * fx - vb.x * scale) as f32,
        (free_y * fy - vb.y * scale) as f32,
    )
}

pub(super) fn rect_clip(x: f64, y: f64, width: f64, height: f64) -> ClipPath {
    let mut children = Group::new(Transform::identity());
    let rect = super::raster::Rect::from_xywh(x as f32, y as f32, width as f32, height as f32);
    if let Some(rect) = rect {
        children.children.push(Node::Path(PathNode {
            path: PathBuilder::from_rect(rect),
            fill: Some(Fill {
                paint: Paint::Color(super::raster::Color::BLACK),
                opacity: 1.0,
                rule: FillRule::Winding,
            }),
            stroke: None,
            anti_alias: true,
            stroke_first: false,
            paint_box: None,
            pointer: Pointer::default(),
        }));
    }
    ClipPath {
        transform: Transform::identity(),
        bbox_units: false,
        children,
        clip: None,
        rect,
    }
}

/// A clip path made of one shape (none clips everything away).
pub(super) fn clip_of_path(path: Option<super::raster::Path>, rule: FillRule) -> ClipPath {
    let mut children = Group::new(Transform::identity());
    if let Some(path) = path {
        children.children.push(Node::Path(PathNode {
            path,
            fill: Some(Fill {
                paint: Paint::Color(super::raster::Color::BLACK),
                opacity: 1.0,
                rule,
            }),
            stroke: None,
            anti_alias: true,
            stroke_first: false,
            paint_box: None,
            pointer: Pointer::default(),
        }));
    }
    ClipPath {
        transform: Transform::identity(),
        bbox_units: false,
        children,
        clip: None,
        rect: None,
    }
}
