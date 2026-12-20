//! `marker-start`, `marker-mid` and `marker-end`: the marker content is instantiated at the vertices of a shape,
//! like usvg does (one group per vertex with the clip of the marker viewport).

use alloc::sync::Arc;

use roxmltree::Node;

use super::{
    attr::parse_angle,
    build::{self, Builder, Scope, Tag},
    marker_angles::{self, Segment, vertex_angles},
    raster::{Path, Point, Rect, Transform},
    refs::Slot,
    shapes::{self, Shape},
    style::{ContextPaint, MarkerKind},
    tree::{self, ClipPath, Fill, Group, Paint, Stroke},
    units::Axis,
    viewbox,
};
use crate::Result;

const DEFAULT_MARKER_SIZE: f64 = 3.0;
const MARKER_UNITS_USER_SPACE: &str = "userSpaceOnUse";
const ORIENT_AUTO: &str = "auto";
const ORIENT_AUTO_START_REVERSE: &str = "auto-start-reverse";

fn opaque_color(paint: &Paint) -> Option<Paint> {
    match paint {
        Paint::Color(c) => {
            let mut c = *c;
            c.set_alpha(1.0);
            Some(Paint::Color(c))
        }
        Paint::Gradient(..) | Paint::Pattern(_) => Some(Paint::Context(Arc::new(paint.clone()))),
        Paint::Context(_) => Some(paint.clone()),
        Paint::Image(_) => None,
    }
}

#[derive(Clone, Copy)]
enum Orientation {
    Auto,
    AutoStartReverse,
    Angle(f32),
}

fn orientation(marker: Node) -> Orientation {
    match marker.attribute("orient").map(str::trim) {
        Some(ORIENT_AUTO) => Orientation::Auto,
        Some(ORIENT_AUTO_START_REVERSE) => Orientation::AutoStartReverse,
        Some(text) => Orientation::Angle(parse_angle(text).map_or(0.0, |a| a as f32)),
        None => Orientation::Angle(0.0),
    }
}

/// Where the markers of one kind go: the segment index and the point.
fn anchors(segments: &[Segment], joints: &[usize], kind: MarkerKind) -> Vec<(usize, Point)> {
    let end_point = |s: &Segment| match s {
        Segment::Move(p) | Segment::Line(p) | Segment::Cubic(_, _, p) => Some(*p),
        Segment::Close => None,
    };
    match kind {
        MarkerKind::Start => match segments.first() {
            Some(Segment::Move(p)) => vec![(0, *p)],
            _ => Vec::new(),
        },
        MarkerKind::Mid => (1..segments.len().saturating_sub(1))
            .filter(|i| joints.binary_search(i).is_err())
            .filter_map(|i| end_point(&segments[i]).map(|p| (i, p)))
            .collect(),
        MarkerKind::End => {
            let idx = segments.len().saturating_sub(1);
            match segments.last() {
                Some(Segment::Line(p) | Segment::Cubic(_, _, p)) => vec![(idx, *p)],
                Some(Segment::Close) => vec![(idx, marker_angles::subpath_start(segments, idx))],
                _ => Vec::new(),
            }
        }
    }
}

impl<'a> Builder<'a> {
    /// The marker groups of a shape, in the order start, mid, end.
    pub(super) fn markers(
        &mut self,
        node: Node<'a, 'a>,
        scope: &Scope,
        path: &Path,
        fill: Option<&Fill>,
        stroke: Option<&Stroke>,
    ) -> Result<Vec<tree::Node>> {
        let mut out = Vec::new();
        if self.in_clip || scope.style.markers.iter().all(Option::is_none) {
            return Ok(out);
        }
        let segments = marker_angles::segments(path.segments());
        let joints = match (Tag::of(node), node.attribute("d")) {
            (Tag::Shape(Shape::Path), Some(d)) if d.contains(['a', 'A']) => shapes::arc_joints(d),
            _ => Vec::new(),
        };
        let bbox = path
            .compute_tight_bounds()
            .filter(|b| b.width() > 0.0 && b.height() > 0.0);
        let context = Arc::new(ContextPaint {
            fill: fill.and_then(|f| opaque_color(&f.paint)),
            stroke: stroke.and_then(|s| opaque_color(&s.paint)),
        });
        for kind in MarkerKind::ALL {
            let Some(id) = scope.style.markers[kind as usize].as_deref() else {
                continue;
            };
            let Some((&key, &marker)) = self.ids.get_key_value(id) else {
                continue;
            };
            if Tag::of(marker) != Tag::Marker
                || self.resolving.contains(&key)
                || self.cycle_cuts().contains(&(node.id(), Slot::Marker(kind)))
            {
                continue;
            }
            self.resolving.push(key);
            let built = self.marker_instances(marker, scope, &context, bbox, &segments, &joints, kind, &mut out);
            self.resolving.pop();
            built?;
        }
        Ok(out)
    }

    fn marker_instances(
        &mut self,
        marker: Node<'a, 'a>,
        scope: &Scope,
        context: &Arc<ContextPaint>,
        bbox: Option<Rect>,
        segments: &[Segment],
        joints: &[usize],
        kind: MarkerKind,
        out: &mut Vec<tree::Node>,
    ) -> Result<()> {
        let stroke_scale = if marker.attribute("markerUnits") == Some(MARKER_UNITS_USER_SPACE) {
            1.0
        } else {
            scope.style.stroke_width as f32
        };
        let units = scope.units();
        let size = |name: &str, axis: Axis| units.attr_or(marker, name, axis, DEFAULT_MARKER_SIZE) as f32;
        let (ref_x, ref_y) = (
            units.attr_or(marker, "refX", Axis::X, 0.0) as f32,
            units.attr_or(marker, "refY", Axis::Y, 0.0) as f32,
        );
        let (width, height) = (size("markerWidth", Axis::X), size("markerHeight", Axis::Y));
        if !(stroke_scale > 0.0
            && stroke_scale.is_finite()
            && width > 0.0
            && height > 0.0
            && width.is_finite()
            && height.is_finite())
        {
            return Ok(());
        }
        let view_box_ts = build::parse_view_box(marker).map_or_else(Transform::identity, |vb| {
            viewbox::transform(vb, build::aspect_ratio(marker), f64::from(width), f64::from(height))
        });
        let clip = match marker.attribute("overflow") {
            None | Some("hidden" | "scroll") => {
                let Some(content_rect) = view_box_ts
                    .invert()
                    .and_then(|inverse| Rect::from_xywh(0.0, 0.0, width, height)?.transform(inverse))
                else {
                    return Ok(());
                };
                Some(Arc::new(viewbox::rect_clip(
                    f64::from(content_rect.x()),
                    f64::from(content_rect.y()),
                    f64::from(content_rect.width()),
                    f64::from(content_rect.height()),
                )))
            }
            Some(_) => None,
        };
        let orient = orientation(marker);
        let angles = match orient {
            Orientation::Auto | Orientation::AutoStartReverse => vertex_angles(segments),
            Orientation::Angle(_) => Vec::new(),
        };
        let mut inner = self.ancestors_scope(marker, scope);
        inner.style.context = Some(Arc::clone(context));
        let (scale_x, scale_y) = (
            view_box_ts.sx.hypot(view_box_ts.kx),
            view_box_ts.ky.hypot(view_box_ts.sy),
        );
        for (idx, p) in anchors(segments, joints, kind) {
            let angle = match orient {
                Orientation::AutoStartReverse if idx == 0 => (angles[idx] + 180.0) % 360.0,
                Orientation::Auto | Orientation::AutoStartReverse => angles[idx],
                Orientation::Angle(a) => a,
            };
            let mut ts = Transform::from_translate(p.x, p.y);
            if angle != 0.0 {
                ts = ts.pre_concat(Transform::from_rotate(angle));
            }
            ts = ts
                .pre_concat(Transform::from_scale(scale_x * stroke_scale, scale_y * stroke_scale))
                .pre_translate(-ref_x, -ref_y);
            let mut group = Group::new(ts);
            group.clip = clip.clone().map(|c: Arc<ClipPath>| c);
            group.context = Some(tree::ContextFrame::Parent(bbox));
            let saved = core::mem::replace(&mut self.in_clip, false);
            let built = self.children(marker, &inner, &mut group.children);
            self.in_clip = saved;
            built?;
            if !group.children.is_empty() {
                out.push(tree::Node::Group(group));
            }
        }
        Ok(())
    }
}
