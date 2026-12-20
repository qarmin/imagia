//! Which element is under a point (hit testing on the render tree).

use super::{
    raster::{Budget, FillRule, Point, Transform, flatten},
    render::{bbox_transform, bounds},
    tree::{ClipPath, Group, HitMode, Node, PathNode},
};

const FLATNESS: f32 = 0.1;

/// The element with an `id` that owns the topmost shape painted at `point` (user space), with the transform of its parent; clip paths, `pointer-events` and zero opacity are honoured, masks and filters are not.
pub(super) fn element_at(root: &Group, point: Point) -> Option<(&Group, Transform)> {
    visit(root, Transform::identity(), point, None)
}

/// Every element with an `id` that owns a shape painted at `point`, topmost first (an element once, however many shapes it owns there).
pub(super) fn elements_at(root: &Group, point: Point) -> Vec<(&Group, Transform)> {
    let mut out: Vec<(&Group, Transform)> = Vec::new();
    collect(root, Transform::identity(), point, None, &mut out);
    out
}

fn collect<'t>(
    group: &'t Group,
    parent: Transform,
    point: Point,
    owner: Option<(&'t Group, Transform)>,
    out: &mut Vec<(&'t Group, Transform)>,
) {
    let own = parent.pre_concat(group.transform);
    if group.opacity <= 0.0 || group.hidden_by_effects() || !passes_clip(group, own, point) {
        return;
    }
    let owner = if group.id.is_some() {
        Some((group, parent))
    } else {
        owner
    };
    for node in group.children.iter().rev() {
        match node {
            Node::Group(g) => collect(g, own, point, owner, out),
            Node::Path(p) => {
                if let Some(found) = owner.filter(|_| hits(p, own, point))
                    && !out.iter().any(|(g, _)| core::ptr::eq(*g, found.0))
                {
                    out.push(found);
                }
            }
        }
    }
}

fn visit<'t>(
    group: &'t Group,
    parent: Transform,
    point: Point,
    owner: Option<(&'t Group, Transform)>,
) -> Option<(&'t Group, Transform)> {
    let own = parent.pre_concat(group.transform);
    if group.opacity <= 0.0 || group.hidden_by_effects() || !passes_clip(group, own, point) {
        return None;
    }
    let owner = if group.id.is_some() {
        Some((group, parent))
    } else {
        owner
    };
    group.children.iter().rev().find_map(|node| match node {
        Node::Group(g) => visit(g, own, point, owner),
        Node::Path(p) => hits(p, own, point).then_some(owner).flatten(),
    })
}

fn passes_clip(group: &Group, own: Transform, point: Point) -> bool {
    let Some(clip) = &group.clip else { return true };
    let bbox = group
        .children
        .iter()
        .fold(None, |acc, n| {
            super::render::union(acc, bounds(n, Transform::identity()))
        })
        .filter(|b| b.width() > 0.0 && b.height() > 0.0);
    clip_contains(clip, own, bbox, point)
}

fn clip_contains(clip: &ClipPath, own: Transform, bbox: Option<super::raster::Rect>, point: Point) -> bool {
    let mut ts = own.pre_concat(clip.transform);
    if clip.bbox_units {
        let Some(b) = bbox else { return false };
        ts = ts.pre_concat(bbox_transform(b));
    }
    fills_point(&clip.children, ts, point) && clip.clip.as_ref().is_none_or(|n| clip_contains(n, own, bbox, point))
}

fn fills_point(group: &Group, parent: Transform, point: Point) -> bool {
    let own = parent.pre_concat(group.transform);
    group.children.iter().any(|node| match node {
        Node::Group(g) => fills_point(g, own, point),
        Node::Path(p) => p
            .fill
            .as_ref()
            .is_some_and(|f| shape_contains(&p.path, own, point, f.rule)),
    })
}

fn shape_contains(path: &super::raster::Path, ts: Transform, point: Point, rule: FillRule) -> bool {
    let Some(local) = ts.invert().map(|inverse| inverse.map(point)) else {
        return false;
    };
    flatten(path, FLATNESS, None, &mut Budget::default()).is_ok_and(|contours| winding_contains(&contours, local, rule))
}

fn hits(node: &PathNode, ts: Transform, point: Point) -> bool {
    let hit = node.pointer;
    let counts = |mode: HitMode, painted: bool| match mode {
        HitMode::Never => false,
        HitMode::Painted => painted,
        HitMode::Always => true,
    };
    let (fill_counts, stroke_counts) = (
        counts(hit.fill, node.fill.is_some()),
        counts(hit.stroke, node.stroke.is_some()),
    );
    if !fill_counts && !stroke_counts {
        return false;
    }
    let Some(local) = ts.invert().map(|inverse| inverse.map(point)) else {
        return false;
    };
    let Ok(contours) = flatten(&node.path, FLATNESS, None, &mut Budget::default()) else {
        return false;
    };
    if fill_counts
        && winding_contains(
            &contours,
            local,
            node.fill.as_ref().map_or(FillRule::Winding, |f| f.rule),
        )
    {
        return true;
    }
    if !stroke_counts {
        return false;
    }
    let (width, non_scaling) = node
        .stroke
        .as_ref()
        .map_or((hit.stroke_width, false), |s| (s.width, s.non_scaling));
    let reach = if non_scaling {
        width / ts.min_scale().max(f32::MIN_POSITIVE)
    } else {
        width
    } / 2.0;
    contours.iter().any(|c| {
        let closing = c.closed.then(|| (c.points.last().copied(), c.points.first().copied()));
        c.points
            .windows(2)
            .map(|w| (Some(w[0]), Some(w[1])))
            .chain(closing)
            .any(|(a, b)| a.zip(b).is_some_and(|(a, b)| distance_to_segment(local, a, b) <= reach))
    })
}

fn winding_contains(contours: &[super::raster::Contour], p: Point, rule: FillRule) -> bool {
    let mut winding = 0i32;
    for contour in contours {
        let n = contour.points.len();
        for i in 0..n {
            let (a, b) = (contour.points[i], contour.points[(i + 1) % n]);
            if (a.y <= p.y) == (b.y <= p.y) {
                continue;
            }
            let t = (p.y - a.y) / (b.y - a.y);
            if a.x + t * (b.x - a.x) > p.x {
                winding += if b.y > a.y { 1 } else { -1 };
            }
        }
    }
    match rule {
        FillRule::Winding => winding != 0,
        FillRule::EvenOdd => winding % 2 != 0,
    }
}

fn distance_to_segment(p: Point, a: Point, b: Point) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length_squared = dx * dx + dy * dy;
    let t = if length_squared > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length_squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
}
