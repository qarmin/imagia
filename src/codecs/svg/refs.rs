//! Elements referenced by id: gradients, clip paths and masks.

use alloc::sync::Arc;
use std::collections::{HashMap, HashSet};

use roxmltree::{Node, NodeId};

use super::{
    attr::{Color, Length, LengthUnit, parse_aspect_ratio, parse_color},
    build::{self, Builder, Scope, Tag, func_iri, href},
    raster::{MaskType, SpreadMode, Transform},
    style::{self, MarkerKind, PaintSpec, Style},
    tree::{ClipPath, Gradient, GradientKind, Group, Mask, Paint, Pattern, Rect, Region},
    units::{Axis, DEFAULT_FONT_SIZE, Metrics, bbox_fraction, fraction},
};
use crate::Result;

const MAX_HREF_CHAIN: usize = 16;
/// Patterns inside patterns; deeper ones are left out so the recursion fits a small thread stack (a level takes about 15 KB in a debug build).
const MAX_PATTERN_NESTING: usize = 32;
/// Elements examined while looking for pattern cycles; a larger document falls back to the recursion guard.
const MAX_CYCLE_SCAN: usize = 1 << 16;
const MASK_MARGIN: f64 = 0.1;
const USER_SPACE: &str = "userSpaceOnUse";
const LINEAR_RGB: &str = "linearRGB";
const BOUNDING_BOX: &str = "objectBoundingBox";

impl<'a> Builder<'a> {
    pub(super) fn gradient(&mut self, id: &str, scope: &Scope) -> Option<Paint> {
        let (&key, &node) = self.ids.get_key_value(id)?;
        if let Some(cached) = self.gradients.get(key) {
            return cached.clone();
        }
        let built = self.build_gradient(node, scope);
        self.gradients.insert(key, built.clone());
        built
    }

    /// `color-interpolation` is inherited: the element or its nearest ancestor that sets it.
    pub(super) fn linear_rgb(&self, node: Node<'a, 'a>) -> bool {
        node.ancestors()
            .find_map(|a| self.props(a).get("color-interpolation").map(str::to_owned))
            .as_deref()
            == Some(LINEAR_RGB)
    }

    fn href_chain(&self, node: Node<'a, 'a>) -> Vec<Node<'a, 'a>> {
        let kind = if Tag::of(node) == Tag::Pattern {
            &[Tag::Pattern][..]
        } else if Tag::of(node) == Tag::Filter {
            &[Tag::Filter][..]
        } else {
            &[Tag::LinearGradient, Tag::RadialGradient][..]
        };
        let mut chain = vec![node];
        while chain.len() < MAX_HREF_CHAIN {
            let last = chain[chain.len() - 1];
            let Some(next) = href(last).and_then(|id| self.ids.get(id).copied()) else {
                break;
            };
            if chain.contains(&next) || !kind.contains(&Tag::of(next)) {
                break;
            }
            chain.push(next);
        }
        chain
    }

    fn stops(&self, node: Node<'a, 'a>) -> Vec<(f32, super::raster::Color)> {
        let mut stops: Vec<(f32, super::raster::Color)> = Vec::new();
        for stop in node
            .children()
            .filter(|c| c.is_element() && c.tag_name().name() == "stop")
        {
            let props = self.props(stop);
            let offset = stop
                .attribute("offset")
                .and_then(fraction)
                .map_or(0.0, |o| o.clamp(0.0, 1.0) as f32);
            let offset = stops.last().map_or(offset, |(prev, _)| offset.max(*prev));
            let current = || {
                stop.ancestors()
                    .find_map(|a| self.props(a).get("color").and_then(parse_color))
            };
            let base = props.get("stop-color").and_then(|v| match v {
                "currentColor" => current(),
                "inherit" => stop
                    .parent_element()
                    .and_then(|p| self.props(p).get("stop-color").and_then(parse_color)),
                v => parse_color(v),
            });
            let opacity = props.get("stop-opacity").and_then(style::opacity).unwrap_or(1.0);
            stops.push((offset, build::color(base.unwrap_or(Color::BLACK), opacity)));
        }
        stops
    }

    fn build_gradient(&self, node: Node<'a, 'a>, scope: &Scope) -> Option<Paint> {
        let tag = Tag::of(node);
        if !matches!(tag, Tag::LinearGradient | Tag::RadialGradient) {
            return None;
        }
        let chain = self.href_chain(node);
        let attr = |name: &str, typed: bool| {
            chain
                .iter()
                .filter(|n| !typed || Tag::of(**n) == tag)
                .find_map(|n| n.attribute(name))
        };
        let parsed = |name: &str, typed: bool, parse: &dyn Fn(&str) -> bool| {
            chain
                .iter()
                .filter(|n| !typed || Tag::of(**n) == tag)
                .filter_map(|n| n.attribute(name))
                .find(|v| parse(v))
        };
        let stops = chain.iter().map(|n| self.stops(*n)).find(|s| !s.is_empty())?;
        let solid_last = || Some(Paint::Color(stops[stops.len() - 1].1));
        if stops.len() == 1 {
            return solid_last();
        }
        let bbox_units = attr("gradientUnits", false) != Some("userSpaceOnUse");
        let units = scope.units();
        let transform = parsed("gradientTransform", false, &|v| build::transform(v, units).is_some());
        let origin = parsed("transform-origin", false, &|_| true);
        let transform = transform
            .map(|text| build::transform_at_origin(Some(text), origin, units))
            .filter(Transform::is_valid)
            .unwrap_or_else(Transform::identity);
        let spread = match attr("spreadMethod", false) {
            Some("reflect") => SpreadMode::Reflect,
            Some("repeat") => SpreadMode::Repeat,
            _ => SpreadMode::Pad,
        };
        let value = |name: &str, axis: Axis, percent: f64| -> f64 {
            let found = parsed(name, true, &|v| {
                if bbox_units {
                    bbox_fraction(v).is_some()
                } else {
                    units.text(v, axis).is_some()
                }
            })
            .and_then(|v| {
                if bbox_units {
                    bbox_fraction(v)
                } else {
                    units.text(v, axis)
                }
            });
            found.unwrap_or_else(|| {
                if bbox_units {
                    percent / 100.0
                } else {
                    units.resolve(Length::new(percent, LengthUnit::Percent), axis)
                }
            })
        };
        let kind = if tag == Tag::LinearGradient {
            let (x1, y1) = (value("x1", Axis::X, 0.0), value("y1", Axis::Y, 0.0));
            let (x2, y2) = (value("x2", Axis::X, 100.0), value("y2", Axis::Y, 0.0));
            if (x1 - x2).abs() < f64::EPSILON && (y1 - y2).abs() < f64::EPSILON {
                return solid_last();
            }
            GradientKind::Linear {
                x1: x1 as f32,
                y1: y1 as f32,
                x2: x2 as f32,
                y2: y2 as f32,
            }
        } else {
            let (cx, cy) = (value("cx", Axis::X, 50.0), value("cy", Axis::Y, 50.0));
            let r = value("r", Axis::Diagonal, 50.0);
            if r <= 0.0 {
                return solid_last();
            }
            let fx = attr("fx", true).map_or(cx, |_| value("fx", Axis::X, 50.0));
            let fy = attr("fy", true).map_or(cy, |_| value("fy", Axis::Y, 50.0));
            let fr = value("fr", Axis::Diagonal, 0.0).max(0.0);
            GradientKind::Radial {
                cx: cx as f32,
                cy: cy as f32,
                r: r as f32,
                fx: fx as f32,
                fy: fy as f32,
                fr: fr as f32,
            }
        };
        Some(Paint::Gradient(
            Arc::new(Gradient {
                kind,
                bbox_units,
                transform,
                spread,
                linear_rgb: self.linear_rgb(node),
                stops,
            }),
            None,
        ))
    }

    pub(super) fn pattern(&mut self, id: &str, scope: &Scope) -> Result<Option<Arc<Pattern>>> {
        let Some((&key, &node)) = self.ids.get_key_value(id) else {
            return Ok(None);
        };
        if let Some(cached) = self.patterns.get(key) {
            return Ok(cached.clone());
        }
        if self.resolving.contains(&key) || self.resolving.len() >= MAX_PATTERN_NESTING {
            return Ok(None);
        }
        self.resolving.push(key);
        let built = self.build_pattern(node, scope);
        self.resolving.pop();
        let pattern = built?;
        if self.resolving.is_empty() {
            self.patterns.insert(key, pattern.clone());
        }
        Ok(pattern)
    }

    fn build_pattern(&mut self, node: Node<'a, 'a>, scope: &Scope) -> Result<Option<Arc<Pattern>>> {
        let chain = self.href_chain(node);
        // an attribute with an invalid value counts as not given, the next pattern of the chain supplies it
        let attr_if = |name: &str, valid: &dyn Fn(&str) -> bool| {
            chain.iter().filter_map(|n| n.attribute(name)).find(|v| valid(v))
        };
        let unit_kind = |v: &str| v == USER_SPACE || v == BOUNDING_BOX;
        let Some(content) = chain.iter().copied().find(|n| n.children().any(|c| c.is_element())) else {
            return Ok(None);
        };
        let bbox_units = attr_if("patternUnits", &unit_kind) != Some(USER_SPACE);
        let units = scope.units();
        let value = |name: &str, axis: Axis| -> f64 {
            let parse = |v: &str| {
                if bbox_units {
                    bbox_fraction(v)
                } else {
                    units.text(v, axis)
                }
            };
            attr_if(name, &|v| parse(v).is_some()).and_then(parse).unwrap_or(0.0)
        };
        let rect = Rect {
            x: value("x", Axis::X) as f32,
            y: value("y", Axis::Y) as f32,
            width: value("width", Axis::X) as f32,
            height: value("height", Axis::Y) as f32,
        };
        if !(rect.width > 0.0 && rect.height > 0.0 && rect.width.is_finite() && rect.height.is_finite()) {
            return Ok(None);
        }
        let transform = attr_if("patternTransform", &|v| build::transform(v, units).is_some())
            .map(|text| build::transform_at_origin(Some(text), attr_if("transform-origin", &|_| true), units))
            .filter(Transform::is_valid)
            .unwrap_or_else(Transform::identity);
        let view_box = chain.iter().find_map(|n| build::parse_view_box(*n)).map(|vb| {
            let aspect = chain.iter().find(|n| {
                n.attribute("preserveAspectRatio")
                    .is_some_and(|v| parse_aspect_ratio(v).is_some())
            });
            (vb, aspect.map_or_else(Default::default, |n| build::aspect_ratio(*n)))
        });
        let inner = self.ancestors_scope(content, scope);
        let mut children = Group::new(Transform::identity());
        let saved = core::mem::replace(&mut self.in_clip, false);
        let result = self.children(content, &inner, &mut children.children);
        self.in_clip = saved;
        result?;
        if children.children.is_empty() {
            return Ok(None);
        }
        Ok(Some(Arc::new(Pattern {
            region: Region { rect, bbox_units },
            content_bbox_units: attr_if("patternContentUnits", &unit_kind) == Some(BOUNDING_BOX),
            view_box,
            transform,
            children,
        })))
    }

    /// A mask that refers to itself through other masks is drawn without the reference.
    fn mask_chain_loops(&self, start: Node<'a, 'a>) -> bool {
        let mut seen = vec![start.id()];
        let mut current = start;
        loop {
            let next = self
                .props(current)
                .get("mask")
                .and_then(func_iri)
                .and_then(|id| self.ids.get(id).copied());
            let Some(next) = next else { return false };
            if seen.contains(&next.id()) || seen.len() > MAX_HREF_CHAIN {
                return true;
            }
            seen.push(next.id());
            current = next;
        }
    }

    /// Referenced content inherits from the document ancestors of the element, not from the element that refers to it.
    pub(super) fn ancestors_scope(&self, node: Node<'a, 'a>, scope: &Scope) -> Scope {
        let mut inner = Scope {
            style: Style::new(Metrics {
                dpi: scope.style.document.dpi,
                font_size: DEFAULT_FONT_SIZE,
                options: scope.style.options,
                time: None,
            }),
            viewport: scope.viewport,
        };
        inner.style.document = scope.style.document;
        let mut chain: Vec<_> = node.ancestors().filter(Node::is_element).collect();
        chain.reverse();
        for ancestor in chain {
            let props = self.props(ancestor);
            inner.style.apply(&props, inner.viewport);
        }
        inner
    }

    pub(super) fn clip_path(&mut self, id: &str, scope: &Scope) -> Result<Option<Arc<ClipPath>>> {
        let Some((&key, &node)) = self.ids.get_key_value(id) else {
            return Ok(None);
        };
        if let Some(cached) = self.clips.get(key) {
            return Ok(cached.clone());
        }
        if self.resolving.contains(&key) || Tag::of(node) != Tag::ClipPath {
            return Ok(None);
        }
        self.resolving.push(key);
        let built = self.build_clip(node, scope);
        self.resolving.pop();
        let clip = built?;
        self.clips.insert(key, clip.clone());
        Ok(clip)
    }

    fn build_clip(&mut self, node: Node<'a, 'a>, scope: &Scope) -> Result<Option<Arc<ClipPath>>> {
        let transform = build::transform_at_origin(
            node.attribute("transform"),
            node.attribute("transform-origin"),
            scope.units(),
        );
        if !transform.is_valid() {
            // an unusable transform clips everything away
            return Ok(Some(Arc::new(ClipPath {
                transform: Transform::identity(),
                bbox_units: false,
                children: Group::new(Transform::identity()),
                clip: None,
                rect: None,
            })));
        }
        let props = self.props(node);
        let inner = self.ancestors_scope(node, scope);
        let mut children = Group::new(Transform::identity());
        let saved = core::mem::replace(&mut self.in_clip, true);
        let result = self.children(node, &inner, &mut children.children);
        self.in_clip = saved;
        result?;
        let transform = super::transform_box::transform_in_box(
            &children,
            super::transform_box::TransformBox::parse(props.get("transform-box")),
            node.attribute("transform"),
            node.attribute("transform-origin"),
            scope.units(),
        )
        .filter(Transform::is_valid)
        .unwrap_or(transform);
        let nested = match props.get("clip-path").and_then(func_iri) {
            Some(id) if !self.cycle_cuts().contains(&(node.id(), Slot::Clip)) => self.clip_path(id, scope)?,
            _ => None,
        };
        Ok(Some(Arc::new(ClipPath {
            transform,
            bbox_units: node.attribute("clipPathUnits") == Some("objectBoundingBox"),
            children,
            clip: nested,
            rect: None,
        })))
    }

    pub(super) fn mask(&mut self, id: &str, scope: &Scope, mode: Option<MaskType>) -> Result<Option<Arc<Mask>>> {
        let Some((&key, &node)) = self.ids.get_key_value(id) else {
            return Ok(None);
        };
        if let Some(cached) = self.masks.get(&(key, mode)) {
            return Ok(cached.clone());
        }
        if self.resolving.contains(&key) || Tag::of(node) != Tag::Mask {
            return Ok(None);
        }
        self.resolving.push(key);
        let built = self.build_mask(node, scope, mode);
        self.resolving.pop();
        let mask = built?;
        self.masks.insert((key, mode), mask.clone());
        Ok(mask)
    }

    fn build_mask(&mut self, node: Node<'a, 'a>, scope: &Scope, mode: Option<MaskType>) -> Result<Option<Arc<Mask>>> {
        let bbox_units = node.attribute("maskUnits") != Some("userSpaceOnUse");
        let units = scope.units();
        let value = |name: &str, axis: Axis, bbox_default: f64| -> f64 {
            let parsed = node.attribute(name).and_then(|v| {
                if bbox_units {
                    bbox_fraction(v)
                } else {
                    units.text(v, axis)
                }
            });
            parsed.unwrap_or_else(|| {
                if bbox_units {
                    bbox_default
                } else {
                    units.resolve(Length::new(bbox_default * 100.0, LengthUnit::Percent), axis)
                }
            })
        };
        let rect = Rect {
            x: value("x", Axis::X, -MASK_MARGIN) as f32,
            y: value("y", Axis::Y, -MASK_MARGIN) as f32,
            width: value("width", Axis::X, 1.0 + 2.0 * MASK_MARGIN) as f32,
            height: value("height", Axis::Y, 1.0 + 2.0 * MASK_MARGIN) as f32,
        };
        if !(rect.width > 0.0 && rect.height > 0.0) {
            return Ok(None);
        }
        let props = self.props(node);
        let inner = self.ancestors_scope(node, scope);
        let mut children = Group::new(Transform::identity());
        let saved = core::mem::replace(&mut self.in_clip, false);
        let result = self.children(node, &inner, &mut children.children);
        self.in_clip = saved;
        result?;
        let nested = match props.get("mask").and_then(func_iri) {
            Some(id) if !self.mask_chain_loops(node) && !self.cycle_cuts().contains(&(node.id(), Slot::Mask)) => {
                self.mask(id, scope, mask_mode(props.get("mask-mode")))?
            }
            _ => None,
        };
        Ok(Some(Arc::new(Mask {
            region: Region { rect, bbox_units },
            content_bbox_units: node.attribute("maskContentUnits") == Some("objectBoundingBox"),
            linear_rgb: self.linear_rgb(node),
            kind: mode.unwrap_or(if props.get("mask-type") == Some("alpha") {
                MaskType::Alpha
            } else {
                MaskType::Luminance
            }),
            children,
            mask: nested,
        })))
    }
}

/// The first item of a `mask-mode` list; `None` for `match-source` and when any item is invalid.
pub(super) fn mask_mode(value: Option<&str>) -> Option<MaskType> {
    let modes: Option<Vec<Option<MaskType>>> = value?
        .split(',')
        .map(|item| match item.trim() {
            "alpha" => Some(Some(MaskType::Alpha)),
            "luminance" => Some(Some(MaskType::Luminance)),
            "match-source" => Some(None),
            _ => None,
        })
        .collect();
    *modes?.first()?
}

/// Which reference of an element: a paint or one of the markers.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Slot {
    Fill,
    Stroke,
    Marker(MarkerKind),
    Clip,
    Mask,
    Filter,
    FeImage,
}

pub(super) type PaintSlot = (NodeId, Slot);

enum Visit {
    InProgress,
    Done,
}

impl<'a> Builder<'a> {
    /// References of shapes that close a cycle of patterns or markers; they are drawn as `none`, like usvg does: the first
    /// pattern in document order is walked depth first and the reference that comes back to it is cut.
    pub(super) fn cycle_cuts(&mut self) -> &HashSet<PaintSlot> {
        if self.cuts.is_none() {
            let cuts = self.find_cycles();
            self.cuts = Some(cuts);
        }
        self.cuts.as_ref().expect("filled above")
    }

    fn find_cycles(&self) -> HashSet<PaintSlot> {
        let mut cuts = HashSet::new();
        let mut visits: HashMap<NodeId, Visit> = HashMap::new();
        let mut scanned = 0usize;
        let patterns = self.ids.values().filter(|n| {
            matches!(
                Tag::of(**n),
                Tag::Pattern | Tag::Marker | Tag::Mask | Tag::ClipPath | Tag::Filter
            )
        });
        let mut patterns: Vec<_> = patterns.copied().collect();
        patterns.sort_by_key(|n| n.id().get_usize());
        for start in patterns {
            let start = self.resource_content(start);
            if visits.contains_key(&start.id()) {
                continue;
            }
            visits.insert(start.id(), Visit::InProgress);
            let mut stack = vec![(start, self.references(start, &mut scanned).into_iter())];
            while let Some((current, left)) = stack.last_mut() {
                let current = *current;
                if let Some((user, slot, target)) = left.next() {
                    let content = self.resource_content(target);
                    match visits.get(&content.id()) {
                        Some(Visit::InProgress) => {
                            cuts.insert((user, slot));
                        }
                        Some(Visit::Done) => {}
                        None => {
                            visits.insert(content.id(), Visit::InProgress);
                            let refs = self.references(content, &mut scanned);
                            stack.push((content, refs.into_iter()));
                        }
                    }
                } else {
                    visits.insert(current.id(), Visit::Done);
                    stack.pop();
                }
            }
        }
        cuts
    }

    /// The pattern of the `href` chain whose children are used; other resources are their own content.
    fn resource_content(&self, node: Node<'a, 'a>) -> Node<'a, 'a> {
        if !matches!(Tag::of(node), Tag::Pattern | Tag::Filter) {
            return node;
        }
        self.href_chain(node)
            .into_iter()
            .find(|n| n.children().any(|c| c.is_element()))
            .unwrap_or(node)
    }

    /// The patterns and markers that the content of a resource uses: (element, reference, target).
    fn references(&self, pattern: Node<'a, 'a>, scanned: &mut usize) -> Vec<(NodeId, Slot, Node<'a, 'a>)> {
        let mut found = Vec::new();
        let resource = Tag::of(pattern);
        let link = |node: Node<'a, 'a>, name: &str, wanted: Tag| {
            self.props(node)
                .get(name)
                .and_then(build::func_iri)
                .and_then(|id| self.ids.get(id).copied())
                .filter(|t| Tag::of(*t) == wanted)
        };
        if resource == Tag::ClipPath
            && let Some(target) = link(pattern, "clip-path", Tag::ClipPath)
        {
            found.push((pattern.id(), Slot::Clip, target));
        }
        if resource == Tag::Mask
            && let Some(target) = link(pattern, "mask", Tag::Mask)
        {
            found.push((pattern.id(), Slot::Mask, target));
        }
        if resource == Tag::Filter {
            for fe in pattern.descendants().filter(|n| n.tag_name().name() == "feImage") {
                let target = href(fe).and_then(|id| self.ids.get(id).copied()).filter(|t| {
                    matches!(
                        Tag::of(*t),
                        Tag::Shape(_) | Tag::G | Tag::Switch | Tag::Svg | Tag::Use | Tag::Image
                    )
                });
                if let Some(target) = target {
                    found.push((fe.id(), Slot::FeImage, target));
                }
            }
            return found;
        }
        let mut pending: Vec<Node<'a, 'a>> = pattern.children().filter(Node::is_element).collect();
        if !matches!(resource, Tag::Pattern | Tag::Marker | Tag::ClipPath | Tag::Mask) {
            pending.push(pattern);
        }
        while let Some(node) = pending.pop() {
            if *scanned >= MAX_CYCLE_SCAN {
                break;
            }
            *scanned += 1;
            if matches!(
                Tag::of(node),
                Tag::Pattern | Tag::Marker | Tag::ClipPath | Tag::Mask | Tag::Symbol
            ) || node.tag_name().name() == "defs"
                || self.props(node).get("display") == Some("none")
            {
                continue;
            }
            if let Some(target) = link(node, "clip-path", Tag::ClipPath) {
                found.push((node.id(), Slot::Clip, target));
            }
            if resource == Tag::ClipPath {
                pending.extend(node.children().filter(Node::is_element));
                continue;
            }
            if let Some(target) = link(node, "mask", Tag::Mask) {
                found.push((node.id(), Slot::Mask, target));
            }
            for id in props_filter_urls(self.props(node).get("filter")) {
                if let Some(target) = self.ids.get(id).copied().filter(|t| Tag::of(*t) == Tag::Filter) {
                    found.push((node.id(), Slot::Filter, target));
                }
            }
            let inherited = |name: &str| {
                node.ancestors()
                    .find_map(|a| self.props(a).get(name).map(str::to_owned))
            };
            let target_of = |value: Option<&str>, wanted: Tag| {
                value
                    .and_then(PaintSpec::parse)
                    .and_then(|spec| match spec {
                        PaintSpec::Server { id, .. } => Some(id),
                        _ => None,
                    })
                    .and_then(|id| self.ids.get(id.as_str()).copied())
                    .filter(|t| Tag::of(*t) == wanted)
            };
            for slot in [Slot::Fill, Slot::Stroke] {
                let name = if slot == Slot::Fill { "fill" } else { "stroke" };
                if let Some(target) = target_of(inherited(name).as_deref(), Tag::Pattern) {
                    found.push((node.id(), slot, target));
                }
            }
            if matches!(Tag::of(node), Tag::Shape(_)) {
                for kind in MarkerKind::ALL {
                    let target = inherited(kind.property())
                        .as_deref()
                        .and_then(build::func_iri)
                        .and_then(|id| self.ids.get(id).copied())
                        .filter(|t| Tag::of(*t) == Tag::Marker);
                    if let Some(target) = target {
                        found.push((node.id(), Slot::Marker(kind), target));
                    }
                }
            }
            pending.extend(node.children().filter(Node::is_element));
        }
        found
    }
}

fn props_filter_urls(value: Option<&str>) -> Vec<&str> {
    value.map_or_else(Vec::new, super::filter::urls)
}
