//! Drawing the render tree. Groups with opacity, clip or mask are drawn on a layer cropped to their bounds.

use alloc::sync::Arc;
use std::collections::HashMap;

use super::{
    linear_rgb,
    raster::{
        Budget, Dash, FillRule, GradientStop, IRect, LimitError, LineJoin, Mask, MaskType, Paint as SkPaint,
        PathBuilder, Pixmap, Point, Rect, Shader, Stroke as SkStroke, Transform, fill_mask, fill_path, stroke_path,
    },
    tree::{self, ClipPath, Gradient, GradientKind, Group, Node, PathNode, Pattern, Stroke},
    viewbox,
};
use crate::{Error, Result};

const BYTES_PER_PIXEL: u64 = 4;
/// Strokes reach out of the geometry by half the width, a square cap by 1.5 times that.
const CAP_REACH: f32 = 1.5;

pub(super) fn union(a: Option<Rect>, b: Option<Rect>) -> Option<Rect> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.union(&b)),
        (a, b) => a.or(b),
    }
}

/// Geometry bounds (no stroke) of a node under `ts`.
pub(super) fn bounds(node: &Node, ts: Transform) -> Option<Rect> {
    match node {
        Node::Path(p) => p.path.clone().transform(ts)?.compute_tight_bounds(),
        Node::Group(g) => group_bounds(g, ts, false),
        Node::Unpainted(_) => None,
    }
}

/// The object bounding box of children in their parent's space; `None` when it has no area. Like usvg a nested group
/// contributes the transformed bounding box of its own box, not the tight bounds of its content.
pub(super) fn object_bbox(children: &[Node]) -> Option<tree::Rect> {
    effect_box(children).map(|b| tree::Rect {
        x: b.x(),
        y: b.y(),
        width: b.width(),
        height: b.height(),
    })
}

/// [`object_bbox`] as the rectangle that clips, masks and filters of a group with these children refer to.
pub(super) fn effect_box(children: &[Node]) -> Option<Rect> {
    children_box(children).filter(|b| b.width() > 0.0 && b.height() > 0.0)
}

/// The geometry bounds of `children` in their parent's space.
pub(super) fn fill_extent(children: &[Node]) -> Option<Rect> {
    children_box(children)
}

/// The bounds of `children` with the reach of their strokes in their parent's space.
pub(super) fn stroke_extent(children: &[Node]) -> Option<Rect> {
    children.iter().fold(None, |acc, n| match n {
        Node::Group(g) => union(acc, group_bounds(g, Transform::identity(), true)),
        Node::Path(p) => union(acc, stroked_bounds(p, Transform::identity())),
        Node::Unpainted(r) => union(acc, Some(*r)),
    })
}

fn children_box(children: &[Node]) -> Option<Rect> {
    children.iter().fold(None, |acc, node| {
        let own = match node {
            Node::Path(p) => p.path.compute_tight_bounds(),
            Node::Unpainted(r) => Some(*r),
            Node::Group(g) if g.markers => None,
            Node::Group(g) => g
                .object_box
                .or(g.bounds)
                .and_then(|r| Rect::from_xywh(r.x, r.y, r.width, r.height))
                .or_else(|| children_box(&g.children))
                .and_then(|r| r.transform(g.transform)),
        };
        union(acc, own)
    })
}

/// Bounds of a node under `ts`, with the reach of its strokes when `with_strokes` is set.
pub(super) fn group_bounds(group: &Group, ts: Transform, with_strokes: bool) -> Option<Rect> {
    let ts = ts.pre_concat(group.transform);
    if with_strokes && !group.filters.is_empty() {
        return group.filters.iter().fold(None, |acc, f| {
            let r = f.region;
            union(
                acc,
                Rect::from_xywh(r.x, r.y, r.width, r.height).and_then(|r| r.transform(ts)),
            )
        });
    }
    if let Some(r) = group.bounds {
        return Rect::from_xywh(r.x, r.y, r.width, r.height).and_then(|r| r.transform(ts));
    }
    group.children.iter().fold(None, |acc, n| match n {
        Node::Group(g) => union(acc, group_bounds(g, ts, with_strokes)),
        Node::Path(p) if with_strokes => union(acc, stroked_bounds(p, ts)),
        Node::Path(_) | Node::Unpainted(_) => union(acc, bounds(n, ts)),
    })
}

/// Where a clip path can let anything through, in the space of `ts` (the group's own); `None` when nowhere.
fn clip_reach(clip: &ClipPath, ts: Transform, bbox: Option<Rect>) -> Option<Rect> {
    let mut clip_ts = ts.pre_concat(clip.transform);
    if clip.bbox_units {
        clip_ts = clip_ts.pre_concat(bbox_transform(bbox?));
    }
    let own = group_bounds(&clip.children, clip_ts, false)?;
    match &clip.clip {
        Some(nested) => own.intersect(&clip_reach(nested, ts, bbox)?),
        None => Some(own),
    }
}

fn stroked_bounds(p: &PathNode, ts: Transform) -> Option<Rect> {
    let geometry = p.path.compute_tight_bounds()?;
    let reach = p.stroke.as_ref().map_or(0.0, |s| {
        let miter = if matches!(s.join, LineJoin::Miter | LineJoin::MiterClip) {
            s.miter_limit
        } else {
            1.0
        };
        let width = if s.non_scaling {
            s.width / ts.min_scale().max(f32::MIN_POSITIVE)
        } else {
            s.width
        };
        width / 2.0 * miter.max(CAP_REACH)
    });
    geometry.inflate(reach)?.transform(ts)
}

pub(super) fn bbox_transform(b: Rect) -> Transform {
    Transform::from_row(b.width(), 0.0, 0.0, b.height(), b.x(), b.y())
}

pub(super) fn limit_error(e: LimitError) -> Error {
    Error::LimitExceeded {
        what: e.what,
        value: e.limit,
        limit: e.limit,
    }
}

/// What a rendered tile depends on: the pattern, its size in pixels and in user units, the object size when
/// the content is scaled by it.
type TileKey = (*const Pattern, u32, u32, u32, u32, u32, u32);

/// Rendered tiles kept for shapes that share a pattern; they hold layer budget until evicted.
const MAX_CACHED_TILES: usize = 32;

pub(super) struct Renderer {
    /// Bytes still allowed for layers.
    pub(super) layer_budget: u64,
    pub(super) work: Budget,
    tiles: HashMap<TileKey, (Arc<Pixmap>, u64)>,
    /// The context elements around the shape that is drawn, innermost last, in the space of the current target.
    pub(super) frames: Vec<Frame>,
    pub(super) recolor: Option<Recolor>,
    focus: Option<Focus>,
}

/// Draws only one element of the tree but with the effects of the groups around it.
pub(super) struct Focus {
    /// The groups from below the root down to the element.
    pub chain: Vec<*const Group>,
    inside: bool,
}

impl Focus {
    pub(super) fn new(chain: Vec<*const Group>) -> Self {
        Self { chain, inside: false }
    }
}

/// Maps every solid colour and gradient stop before it is painted.
pub(super) type Recolor = Arc<dyn Fn(super::raster::Color) -> super::raster::Color>;

#[derive(Clone, Copy)]
pub(super) struct Frame {
    ts: Transform,
    bbox: Option<Rect>,
}

pub(super) fn render(tree: &tree::Tree, width: u32, height: u32, scale: (f32, f32), budget: u64) -> Result<Pixmap> {
    render_with(tree, width, height, Transform::from_scale(scale.0, scale.1), budget)
}

pub(super) fn render_with(tree: &tree::Tree, width: u32, height: u32, ts: Transform, budget: u64) -> Result<Pixmap> {
    render_group(&tree.root, width, height, ts, budget)
}

/// Draws `group` under `ts` (the space of its parent, as the group applies its own transform).
pub(super) fn render_group(group: &Group, width: u32, height: u32, ts: Transform, budget: u64) -> Result<Pixmap> {
    render_group_recoloured(group, width, height, ts, budget, None)
}

pub(super) fn render_group_recoloured(
    group: &Group,
    width: u32,
    height: u32,
    ts: Transform,
    budget: u64,
    recolor: Option<Recolor>,
) -> Result<Pixmap> {
    render_group_focused(group, width, height, ts, budget, recolor, None)
}

pub(super) fn render_group_focused(
    group: &Group,
    width: u32,
    height: u32,
    ts: Transform,
    budget: u64,
    recolor: Option<Recolor>,
    focus: Option<Focus>,
) -> Result<Pixmap> {
    let mut canvas = Pixmap::new(width, height).ok_or_else(|| Error::InvalidArgument("empty svg canvas".into()))?;
    let canvas_bytes = u64::from(width) * u64::from(height) * BYTES_PER_PIXEL;
    let mut renderer = Renderer {
        layer_budget: budget.saturating_sub(canvas_bytes),
        work: Budget::default(),
        tiles: HashMap::new(),
        frames: Vec::new(),
        recolor,
        focus,
    };
    renderer.group(group, ts, &mut canvas)?;
    Ok(canvas)
}

impl Renderer {
    pub(super) fn layer(&mut self, width: u32, height: u32) -> Result<Pixmap> {
        let bytes = u64::from(width) * u64::from(height) * BYTES_PER_PIXEL;
        if bytes > self.layer_budget {
            return Err(Error::LimitExceeded {
                what: "svg layer bytes",
                value: bytes,
                limit: self.layer_budget,
            });
        }
        self.layer_budget -= bytes;
        Pixmap::new(width, height).ok_or_else(|| Error::InvalidArgument("empty svg layer".into()))
    }

    pub(super) fn release(&mut self, layer: &Pixmap) {
        self.layer_budget += layer.data().len() as u64;
    }

    /// Moves the frames to the layer space `adjust` leads to and adds the one the group stands for; returns the
    /// frames to restore.
    pub(super) fn enter_context(
        &mut self,
        group: &Group,
        adjust: Transform,
        parent: Transform,
        own: Transform,
    ) -> Vec<Frame> {
        let saved = self.frames.clone();
        for frame in &mut self.frames {
            frame.ts = adjust.pre_concat(frame.ts);
        }
        match group.context {
            None => {}
            Some(tree::ContextFrame::Own) => {
                let bbox = effect_box(&group.children);
                self.frames.push(Frame { ts: own, bbox });
            }
            Some(tree::ContextFrame::Parent(bbox)) => self.frames.push(Frame {
                ts: adjust.pre_concat(parent),
                bbox,
            }),
        }
        saved
    }

    pub(super) fn node(&mut self, node: &Node, ts: Transform, target: &mut Pixmap) -> Result<()> {
        match node {
            Node::Group(g) => {
                let Some(focus) = &mut self.focus else {
                    return self.group(g, ts, target);
                };
                let this = core::ptr::from_ref(g);
                if !focus.inside && !focus.chain.contains(&this) {
                    return Ok(());
                }
                let entered = !focus.inside && focus.chain.last() == Some(&this);
                focus.inside |= entered;
                let result = self.group(g, ts, target);
                if entered && let Some(focus) = &mut self.focus {
                    focus.inside = false;
                }
                result
            }
            Node::Path(_) if self.focus.as_ref().is_some_and(|f| !f.inside) => Ok(()),
            Node::Path(p) => self.draw_path(p, ts, target),
            Node::Unpainted(_) => Ok(()),
        }
    }

    pub(super) fn group(&mut self, group: &Group, ts: Transform, target: &mut Pixmap) -> Result<()> {
        if !group.filters.is_empty() {
            return self.filtered_group(group, ts, target);
        }
        if group.hidden_by_effects() {
            return Ok(());
        }
        if !group.needs_layer() || (!group.needs_layer_besides_clip() && Self::clip_is_redundant(group, ts)) {
            let local = ts.pre_concat(group.transform);
            let saved = self.enter_context(group, Transform::identity(), ts, local);
            let result = group.children.iter().try_for_each(|c| self.node(c, local, target));
            self.frames = saved;
            return result;
        }
        let local = ts.pre_concat(group.transform);
        let bbox = effect_box(&group.children);
        let reach = group_bounds(group, ts, true)
            .map(|r| match &group.clip {
                Some(clip) => clip_reach(clip, local, bbox).and_then(|c| r.intersect(&c)),
                None => Some(r),
            })
            .and_then(|r| r.and_then(|r| IRect::enclosing(&r)));
        let region = if group.blend.affects_empty_source() {
            Some(target.bounds())
        } else {
            reach.and_then(|r| r.intersect(&target.bounds()))
        };
        let Some(region) = region else {
            return Ok(());
        };
        let mut layer = self.layer(region.width, region.height)?;
        let layer_ts = local.post_translate(-region.x as f32, -region.y as f32);
        let shift = Transform::from_translate(-region.x as f32, -region.y as f32);
        let saved = self.enter_context(group, shift, ts, layer_ts);
        let drawn = group
            .children
            .iter()
            .try_for_each(|c| self.node(c, layer_ts, &mut layer));
        self.frames = saved;
        drawn?;
        let mask = self.effect_mask(group, layer_ts, bbox, region.width, region.height)?;
        self.release(&layer);
        if let Some(mask) = mask {
            target.draw_pixmap(region.x, region.y, &layer, group.opacity, mask.as_ref(), group.blend);
        }
        Ok(())
    }

    /// A rectangular clip that no content of the group reaches (with a pixel of margin for anti-aliasing).
    fn clip_is_redundant(group: &Group, ts: Transform) -> bool {
        let Some(rect) = group.clip.as_ref().and_then(|c| c.rect) else {
            return false;
        };
        let local = ts.pre_concat(group.transform);
        if local.kx != 0.0 || local.ky != 0.0 {
            return false;
        }
        let (Some(clip), Some(content)) = (rect.transform(local), group_bounds(group, ts, true)) else {
            return false;
        };
        content.left() - 1.0 >= clip.left()
            && content.top() - 1.0 >= clip.top()
            && content.right() + 1.0 <= clip.right()
            && content.bottom() + 1.0 <= clip.bottom()
    }

    /// The combined clip and mask of a group; the outer `None` when the group draws nothing (a bounding box unit
    /// reference to an empty element), the inner one when there is neither.
    pub(super) fn effect_mask(
        &mut self,
        group: &Group,
        ts: Transform,
        bbox: Option<Rect>,
        width: u32,
        height: u32,
    ) -> Result<Option<Option<Mask>>> {
        let mut result: Option<Mask> = None;
        let mut add = |m: Mask| match &mut result {
            Some(existing) => existing.multiply(&m),
            None => result = Some(m),
        };
        if let Some(clip) = &group.clip {
            match self.clip_mask(clip, ts, bbox, width, height)? {
                Some(m) => add(m),
                None => return Ok(None),
            }
        }
        if let Some(mask) = &group.mask {
            match self.mask(mask, ts, bbox, width, height)? {
                Some(m) => add(m),
                None => return Ok(None),
            }
        }
        Ok(Some(result))
    }

    fn clip_mask(
        &mut self,
        clip: &ClipPath,
        ts: Transform,
        bbox: Option<Rect>,
        w: u32,
        h: u32,
    ) -> Result<Option<Mask>> {
        let mut clip_ts = ts.pre_concat(clip.transform);
        if clip.bbox_units {
            let Some(b) = bbox else { return Ok(None) };
            clip_ts = clip_ts.pre_concat(bbox_transform(b));
        }
        let mut layer = self.layer(w, h)?;
        let outer = core::mem::take(&mut self.frames);
        let drawn = self.group(&clip.children, clip_ts, &mut layer);
        self.frames = outer;
        drawn?;
        let mut mask = Mask::from_pixmap(&layer, MaskType::Alpha);
        self.release(&layer);
        if let Some(nested) = &clip.clip {
            match self.clip_mask(nested, ts, bbox, w, h)? {
                Some(other) => mask.multiply(&other),
                None => return Ok(None),
            }
        }
        Ok(Some(mask))
    }

    fn mask(&mut self, mask: &tree::Mask, ts: Transform, bbox: Option<Rect>, w: u32, h: u32) -> Result<Option<Mask>> {
        let r = mask.region.rect;
        let region = if mask.region.bbox_units {
            let Some(b) = bbox else { return Ok(None) };
            Rect::from_xywh(
                b.x() + r.x * b.width(),
                b.y() + r.y * b.height(),
                r.width * b.width(),
                r.height * b.height(),
            )
        } else {
            Rect::from_xywh(r.x, r.y, r.width, r.height)
        };
        let Some(region) = region else { return Ok(None) };
        let mut content_ts = ts;
        if mask.content_bbox_units {
            let Some(b) = bbox else { return Ok(None) };
            content_ts = content_ts.pre_concat(bbox_transform(b));
        }
        let mut layer = self.layer(w, h)?;
        let outer = core::mem::take(&mut self.frames);
        let drawn = self.group(&mask.children, content_ts, &mut layer);
        self.frames = outer;
        drawn?;
        if mask.linear_rgb && mask.kind == MaskType::Luminance {
            linear_rgb::mask_to_linear(layer.data_mut());
        }
        let mut result = Mask::from_pixmap(&layer, mask.kind);
        self.release(&layer);
        let mut region_mask = Mask::new(w, h).ok_or_else(|| Error::InvalidArgument("empty svg mask".into()))?;
        fill_mask(
            &mut region_mask,
            &PathBuilder::from_rect(region),
            FillRule::Winding,
            ts,
            &mut self.work,
        )
        .map_err(limit_error)?;
        result.multiply(&region_mask);
        if let Some(nested) = &mask.mask {
            match self.mask(nested, ts, bbox, w, h)? {
                Some(other) => result.multiply(&other),
                None => return Ok(None),
            }
        }
        Ok(Some(result))
    }

    fn draw_path(&mut self, node: &PathNode, ts: Transform, target: &mut Pixmap) -> Result<()> {
        let bbox = node.paint_box.or_else(|| node.path.compute_tight_bounds());
        if node.stroke_first {
            self.stroke_path(node, bbox, ts, target)?;
            self.fill_path(node, bbox, ts, target)
        } else {
            self.fill_path(node, bbox, ts, target)?;
            self.stroke_path(node, bbox, ts, target)
        }
    }

    fn fill_path(&mut self, node: &PathNode, bbox: Option<Rect>, ts: Transform, target: &mut Pixmap) -> Result<()> {
        if let Some(fill) = &node.fill
            && let Some((paint, held)) = self.paint(&fill.paint, fill.opacity, bbox, node.anti_alias, ts)?
        {
            let result = fill_path(target, &node.path, &paint, fill.rule, ts, None, &mut self.work);
            self.layer_budget += held;
            result.map_err(limit_error)?;
        }
        Ok(())
    }

    fn stroke_path(&mut self, node: &PathNode, bbox: Option<Rect>, ts: Transform, target: &mut Pixmap) -> Result<()> {
        if let Some(stroke) = &node.stroke
            && let Some((paint, held)) = self.paint(&stroke.paint, stroke.opacity, bbox, node.anti_alias, ts)?
        {
            let result = stroke_path(target, &node.path, &paint, &sk_stroke(stroke), ts, None, &mut self.work);
            self.layer_budget += held;
            result.map_err(limit_error)?;
        }
        Ok(())
    }

    /// The paint and the layer bytes it holds until the shape is drawn (a pattern tile).
    fn paint(
        &mut self,
        paint: &tree::Paint,
        opacity: f32,
        bbox: Option<Rect>,
        anti_alias: bool,
        ts: Transform,
    ) -> Result<Option<(SkPaint, u64)>> {
        if let tree::Paint::Context(server) = paint {
            let Some(frame) = self.frames.last().copied() else {
                return Ok(None);
            };
            let Some(rebase) = ts.invert().map(|inverse| inverse.pre_concat(frame.ts)) else {
                return Ok(None);
            };
            return self.server_paint(server, opacity, frame.bbox, anti_alias, frame.ts, rebase);
        }
        self.server_paint(paint, opacity, bbox, anti_alias, ts, Transform::identity())
    }

    /// `rebase` leads from the space of the shape to the space of the paint server.
    fn server_paint(
        &mut self,
        paint: &tree::Paint,
        opacity: f32,
        bbox: Option<Rect>,
        anti_alias: bool,
        ts: Transform,
        rebase: Transform,
    ) -> Result<Option<(SkPaint, u64)>> {
        match paint {
            tree::Paint::Pattern(pattern) => self.pattern_paint(pattern, opacity, bbox, anti_alias, ts, rebase),
            _ => Ok(shader_paint(paint, opacity, bbox, anti_alias, rebase, self.recolor.as_deref()).map(|p| (p, 0))),
        }
    }

    /// Renders one tile at the device resolution (as resvg does) and repeats it.
    fn pattern_paint(
        &mut self,
        pattern: &Pattern,
        opacity: f32,
        bbox: Option<Rect>,
        anti_alias: bool,
        ts: Transform,
        rebase: Transform,
    ) -> Result<Option<(SkPaint, u64)>> {
        let bbox = bbox.filter(|b| b.width() > 0.0 && b.height() > 0.0);
        let r = pattern.region.rect;
        let rect = if pattern.region.bbox_units {
            let Some(b) = bbox else { return Ok(None) };
            Rect::from_xywh(
                b.x() + r.x * b.width(),
                b.y() + r.y * b.height(),
                r.width * b.width(),
                r.height * b.height(),
            )
        } else {
            Rect::from_xywh(r.x, r.y, r.width, r.height)
        };
        let Some(rect) = rect.filter(|r| r.width() > 0.0 && r.height() > 0.0) else {
            return Ok(None);
        };
        let full = ts.pre_concat(pattern.transform);
        let scale_x = full.sx.hypot(full.kx);
        let scale_y = full.ky.hypot(full.sy);
        let (width, height) = ((rect.width() * scale_x).round(), (rect.height() * scale_y).round());
        if !(width >= 1.0 && height >= 1.0) {
            return Ok(None);
        }
        let (sx, sy) = (width / rect.width(), height / rect.height());
        let object = if pattern.view_box.is_none() && pattern.content_bbox_units {
            let Some(b) = bbox else { return Ok(None) };
            Some((b.width(), b.height()))
        } else {
            None
        };
        let key: TileKey = (
            core::ptr::from_ref(pattern),
            width as u32,
            height as u32,
            rect.width().to_bits(),
            rect.height().to_bits(),
            object.map_or(0, |o| o.0.to_bits()),
            object.map_or(0, |o| o.1.to_bits()),
        );
        let tile = if let Some((tile, _)) = self.tiles.get(&key) {
            Arc::clone(tile)
        } else {
            let mut tile = self.layer(width as u32, height as u32)?;
            let held = tile.data().len() as u64;
            let mut content = Transform::from_scale(sx, sy);
            if let Some((view_box, aspect)) = pattern.view_box {
                content = content.pre_concat(viewbox::transform(
                    view_box,
                    aspect,
                    f64::from(rect.width()),
                    f64::from(rect.height()),
                ));
            } else if let Some((w, h)) = object {
                content = content.pre_concat(Transform::from_scale(w, h));
            }
            let outer = core::mem::take(&mut self.frames);
            let drawn = self.group(&pattern.children, content, &mut tile);
            self.frames = outer;
            if let Err(e) = drawn {
                self.layer_budget += held;
                return Err(e);
            }
            if self.tiles.len() >= MAX_CACHED_TILES {
                let freed: u64 = self.tiles.values().map(|(_, bytes)| bytes).sum();
                self.layer_budget += freed;
                self.tiles.clear();
            }
            let tile = Arc::new(tile);
            self.tiles.insert(key, (Arc::clone(&tile), held));
            tile
        };
        let tile_ts = rebase
            .pre_concat(pattern.transform)
            .pre_translate(rect.x(), rect.y())
            .pre_concat(Transform::from_scale(1.0 / sx, 1.0 / sy));
        Ok(Shader::tile(tile, opacity, tile_ts).map(|shader| (SkPaint { shader, anti_alias }, 0)))
    }
}

fn shader_paint(
    paint: &tree::Paint,
    opacity: f32,
    bbox: Option<Rect>,
    anti_alias: bool,
    rebase: Transform,
    recolor: Option<&dyn Fn(super::raster::Color) -> super::raster::Color>,
) -> Option<SkPaint> {
    let mut out = SkPaint {
        anti_alias,
        ..SkPaint::default()
    };
    let faded = |c: super::raster::Color| {
        let mut c = recolor.map_or(c, |map| map(c));
        c.set_alpha(c.alpha() * opacity);
        c
    };
    match paint {
        tree::Paint::Color(c) => out.set_color(faded(*c)),
        tree::Paint::Gradient(g, fallback) => match gradient_shader(g, opacity, bbox, rebase, recolor) {
            Some(shader) => out.shader = shader,
            None => out.set_color(faded((*fallback)?)),
        },
        tree::Paint::Image(image) => {
            out.shader = Shader::image(Arc::clone(&image.pixmap), opacity, image.filter, Transform::identity())?;
        }
        tree::Paint::Pattern(_) | tree::Paint::Context(_) => return None,
    }
    Some(out)
}

fn gradient_shader(
    g: &Gradient,
    opacity: f32,
    bbox: Option<Rect>,
    rebase: Transform,
    recolor: Option<&dyn Fn(super::raster::Color) -> super::raster::Color>,
) -> Option<Shader> {
    let mut ts = g.transform;
    if g.bbox_units {
        let b = bbox.filter(|b| b.width() > 0.0 && b.height() > 0.0)?;
        ts = bbox_transform(b).pre_concat(ts);
    }
    ts = rebase.pre_concat(ts);
    let faded: Vec<(f32, super::raster::Color)> = g
        .stops
        .iter()
        .map(|(offset, c)| {
            let mut c = recolor.map_or(*c, |map| map(*c));
            c.set_alpha(c.alpha() * opacity);
            (*offset, c)
        })
        .collect();
    let faded = if g.linear_rgb {
        linear_rgb::gradient_stops(&faded)
    } else {
        faded
    };
    let stops = faded
        .into_iter()
        .map(|(offset, c)| GradientStop::new(offset, c))
        .collect();
    match g.kind {
        GradientKind::Linear { x1, y1, x2, y2 } => {
            Shader::linear(Point::new(x1, y1), Point::new(x2, y2), stops, g.spread, ts)
        }
        GradientKind::Radial { cx, cy, r, fx, fy, fr } => {
            Shader::radial(Point::new(fx, fy), fr, Point::new(cx, cy), r, stops, g.spread, ts)
        }
        GradientKind::Sweep { cx, cy, start, end } => {
            Shader::sweep(Point::new(cx, cy), start, end, stops, g.spread, ts)
        }
    }
}

fn sk_stroke(s: &Stroke) -> SkStroke {
    SkStroke {
        width: s.width,
        non_scaling: s.non_scaling,
        miter_limit: s.miter_limit,
        line_cap: s.cap,
        line_join: s.join,
        dash: s
            .dash
            .as_ref()
            .and_then(|(array, offset)| Dash::new(array.clone(), *offset)),
    }
}
