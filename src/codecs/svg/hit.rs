//! Which element is under a point (hit testing on the render tree).

use super::{
    raster::{Budget, FillRule, Point, Transform, flatten},
    tree::{Group, Node, PathNode},
};

const FLATNESS: f32 = 0.1;

/// The element with an `id` that owns the topmost shape painted at `point` (user space), with the transform of its parent; clip paths, masks and opacity are not considered.
pub(super) fn element_at(root: &Group, point: Point) -> Option<(&Group, Transform)> {
    visit(root, Transform::identity(), point, None)
}

fn visit<'t>(
    group: &'t Group,
    parent: Transform,
    point: Point,
    owner: Option<(&'t Group, Transform)>,
) -> Option<(&'t Group, Transform)> {
    let own = parent.pre_concat(group.transform);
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

fn hits(node: &PathNode, ts: Transform, point: Point) -> bool {
    let Some(local) = ts.invert().map(|inverse| inverse.map(point)) else {
        return false;
    };
    let Ok(contours) = flatten(&node.path, FLATNESS, None, &mut Budget::default()) else {
        return false;
    };
    if let Some(fill) = &node.fill
        && winding_contains(&contours, local, fill.rule)
    {
        return true;
    }
    node.stroke.as_ref().is_some_and(|stroke| {
        let reach = if stroke.non_scaling {
            stroke.width / ts.min_scale().max(f32::MIN_POSITIVE)
        } else {
            stroke.width
        } / 2.0;
        contours.iter().any(|c| {
            let closing = c.closed.then(|| (c.points.last().copied(), c.points.first().copied()));
            c.points
                .windows(2)
                .map(|w| (Some(w[0]), Some(w[1])))
                .chain(closing)
                .any(|(a, b)| a.zip(b).is_some_and(|(a, b)| distance_to_segment(local, a, b) <= reach))
        })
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
