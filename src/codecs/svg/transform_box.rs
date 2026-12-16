//! `transform-box`: the reference box of `transform-origin` percentages and offsets (`fill-box`, `stroke-box`).

use super::{
    attr::parse_transform_origin,
    build::transform,
    raster::Transform,
    render,
    tree::Group,
    units::{Axis, Units, Viewport},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TransformBox {
    ViewBox,
    FillBox,
    StrokeBox,
}

impl TransformBox {
    /// `content-box` and `border-box` of CSS act as `fill-box` and `stroke-box` of SVG elements.
    pub(super) fn parse(text: Option<&str>) -> Self {
        match text.map(str::trim) {
            Some("fill-box" | "content-box") => Self::FillBox,
            Some("stroke-box" | "border-box") => Self::StrokeBox,
            _ => Self::ViewBox,
        }
    }
}

/// The transform of `group` with its origin resolved against the box of its children; `None` when the box is the view
/// box (already handled) or the children have no area.
pub(super) fn transform_in_box(
    group: &Group,
    mode: TransformBox,
    text: Option<&str>,
    origin: Option<&str>,
    units: Units,
) -> Option<Transform> {
    let (x_offset, y_offset) = parse_transform_origin(origin?)?;
    let bbox = match mode {
        TransformBox::ViewBox => return None,
        TransformBox::FillBox => group
            .object_box
            .and_then(|r| super::raster::Rect::from_xywh(r.x, r.y, r.width, r.height))
            .or_else(|| render::fill_extent(&group.children)),
        TransformBox::StrokeBox => render::stroke_extent(&group.children),
    }?;
    let units = Units {
        viewport: Viewport {
            width: f64::from(bbox.width()),
            height: f64::from(bbox.height()),
        },
        ..units
    };
    let dx = units.resolve(x_offset, Axis::X) as f32 + bbox.x();
    let dy = units.resolve(y_offset, Axis::Y) as f32 + bbox.y();
    let ts = text.and_then(transform).unwrap_or_default();
    Some(Transform::from_translate(dx, dy).pre_concat(ts).pre_translate(-dx, -dy))
}
