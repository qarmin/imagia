//! `transform-box`: the reference box of `transform-origin` percentages and offsets (`fill-box`, `stroke-box`).

use super::{
    attr::parse_transform_origin,
    build::transform,
    raster::Transform,
    render,
    tree::Group,
    units::{Units, Viewport},
};

/// The initial `transform-origin` of elements in SVG, which refers to the box too.
const BOX_CORNER: &str = "0 0";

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
    let text = text?;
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
    let (x_offset, y_offset) = parse_transform_origin(origin.unwrap_or(BOX_CORNER), units)?;
    let (dx, dy) = (x_offset as f32 + bbox.x(), y_offset as f32 + bbox.y());
    let ts = transform(text, units).unwrap_or_default();
    Some(Transform::from_translate(dx, dy).pre_concat(ts).pre_translate(-dx, -dy))
}
