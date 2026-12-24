//! From the XML tree to the render tree: structure (`g`, `use`, `symbol`, nested `svg`, `switch`) and shapes.

use alloc::sync::Arc;
use std::collections::HashMap;

use roxmltree::{Document, Node, NodeId};

use super::{
    CODEC,
    attr::{
        AspectRatio, Color as CssColor, PaintFallback, ViewBox, parse_aspect_ratio, parse_color, parse_transform,
        parse_transform_origin, parse_view_box as parse_view_box_text,
    },
    css::StyleSheet,
    pictures::Pictures,
    props::{self, Props},
    raster::{BlendMode, Color, MaskType, Path, Transform},
    refs::Slot,
    shapes::{self, Shape},
    style::{self, ContextPaint, PaintItem, PaintSpec, Style},
    transform_box::{self, TransformBox},
    tree::{self, ClipPath, Fill, Group, Mask, Paint, PathNode, Stroke},
    units::{Axis, Metrics, Units, Viewport},
    viewbox,
};
use crate::{Error, Limits, Result};

const SVG_NS: &str = "http://www.w3.org/2000/svg";
/// usvg also accepts elements without any namespace.
pub(super) fn in_svg_namespace(namespace: Option<&str>) -> bool {
    matches!(namespace, None | Some(SVG_NS))
}

pub(super) const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
/// Shapes and groups produced for one document, against `use` bombs.
const MAX_ELEMENTS: usize = 1 << 20;
const MAX_DEPTH: usize = 256;
/// The CSS initial origin of the root element; other elements default to 0 0.
const ROOT_TRANSFORM_ORIGIN: &str = "50% 50%";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tag {
    Svg,
    G,
    Switch,
    Symbol,
    Use,
    Shape(Shape),
    LinearGradient,
    RadialGradient,
    ClipPath,
    Mask,
    Pattern,
    Marker,
    Filter,
    Image,
    Text,
    Other,
}

impl Tag {
    pub(super) fn of(node: Node) -> Self {
        let tag = node.tag_name();
        if !in_svg_namespace(tag.namespace()) {
            return Self::Other;
        }
        match tag.name() {
            "svg" => Self::Svg,
            "g" | "a" => Self::G,
            "switch" => Self::Switch,
            "symbol" => Self::Symbol,
            "use" => Self::Use,
            "rect" => Self::Shape(Shape::Rect),
            "circle" => Self::Shape(Shape::Circle),
            "ellipse" => Self::Shape(Shape::Ellipse),
            "line" => Self::Shape(Shape::Line),
            "polyline" => Self::Shape(Shape::Polyline),
            "polygon" => Self::Shape(Shape::Polygon),
            "path" => Self::Shape(Shape::Path),
            "linearGradient" => Self::LinearGradient,
            "radialGradient" => Self::RadialGradient,
            "clipPath" => Self::ClipPath,
            "mask" => Self::Mask,
            "pattern" => Self::Pattern,
            "marker" => Self::Marker,
            "filter" => Self::Filter,
            "image" => Self::Image,
            "text" => Self::Text,
            _ => Self::Other,
        }
    }
}

#[derive(Clone)]
pub(super) struct Scope {
    pub style: Style,
    pub viewport: Viewport,
}

impl Scope {
    pub(super) fn units(&self) -> Units {
        Units {
            viewport: self.viewport,
            font_size: self.style.font_size,
            document: self.style.document,
        }
    }
}

/// Size given by a `use` to the `svg` or `symbol` it instantiates.
#[derive(Clone, Copy, Default)]
struct Instance {
    width: Option<f64>,
    height: Option<f64>,
}

pub(super) struct Builder<'a> {
    pub ids: HashMap<&'a str, Node<'a, 'a>>,
    pub sheet: StyleSheet<'a>,
    pub gradients: HashMap<&'a str, Option<Paint>>,
    pub clips: HashMap<&'a str, Option<Arc<ClipPath>>>,
    pub masks: HashMap<(&'a str, Option<MaskType>), Option<Arc<Mask>>>,
    pub patterns: HashMap<&'a str, Option<Arc<tree::Pattern>>>,
    pub cuts: Option<std::collections::HashSet<super::refs::PaintSlot>>,
    pub resolving: Vec<&'a str>,
    pub in_clip: bool,
    pub allow_svg_images: bool,
    /// The directory files named by `image` and `feImage` are read from.
    pub base_dir: Option<&'static std::path::Path>,
    pub metrics: Metrics,
    elements_left: usize,
    pub max_elements: usize,
    pub max_depth: usize,
    pub max_text_chars: usize,
    pub segments_left: usize,
    pub text_chars_left: usize,
    depth: usize,
    use_stack: Vec<NodeId>,
    pub fe_images: Vec<NodeId>,
    pub font_set: Option<super::text::SvgFonts>,
    pub font_cache: Option<super::text::FontCache>,
    pub pictures: Pictures,
}

/// The size of a document with neither a size nor content, as in resvg.
const EMPTY_SIZE: f64 = 100.0;

pub(super) fn transform(text: &str, units: Units) -> Option<Transform> {
    let t = parse_transform(text, units)?;
    Some(Transform::from_row(
        t.a as f32, t.b as f32, t.c as f32, t.d as f32, t.e as f32, t.f as f32,
    ))
}

/// `transform` moved to the `transform-origin` (a length, percentage or keyword pair; the z offset is ignored).
pub(super) fn transform_at_origin(text: Option<&str>, origin: Option<&str>, units: Units) -> Transform {
    let ts = text.and_then(|t| transform(t, units)).unwrap_or_default();
    let Some((dx, dy)) = origin.and_then(|o| parse_transform_origin(o, units)) else {
        return ts;
    };
    let (dx, dy) = (dx as f32, dy as f32);
    Transform::from_translate(dx, dy).pre_concat(ts).pre_translate(-dx, -dy)
}

fn is_drawable(ts: Transform) -> bool {
    ts.is_valid()
}

pub(super) fn href<'a>(node: Node<'a, 'a>) -> Option<&'a str> {
    let find = |namespace: Option<&str>| {
        node.attributes()
            .find(|a| a.name() == "href" && a.namespace() == namespace)
            .map(|a| a.value())
    };
    find(None)
        .or_else(|| find(Some(XLINK_NS)))
        .and_then(|v| v.trim().strip_prefix('#'))
}

/// The id in `url(#id)`.
pub(super) fn func_iri(text: &str) -> Option<&str> {
    let inner = text.trim().strip_prefix("url(")?.split_once(')')?.0.trim();
    inner.trim_matches(['"', '\'']).trim().strip_prefix('#')
}

fn black() -> Paint {
    Paint::Color(Color::BLACK)
}

pub(super) fn color(c: CssColor, opacity: f32) -> Color {
    Color::from_rgba8(c.red, c.green, c.blue, (f32::from(c.alpha) * opacity).round() as u8)
}

impl<'a> Builder<'a> {
    pub(super) fn new(doc: &'a Document<'a>) -> Self {
        let mut ids = HashMap::new();
        for node in doc.descendants().filter(Node::is_element) {
            if let Some(id) = node.attribute("id") {
                ids.entry(id).or_insert(node);
            }
        }
        Self {
            ids,
            sheet: props::parse_stylesheets(doc.root()),
            gradients: HashMap::new(),
            clips: HashMap::new(),
            masks: HashMap::new(),
            patterns: HashMap::new(),
            cuts: None,
            resolving: Vec::new(),
            in_clip: false,
            allow_svg_images: true,
            base_dir: None,
            metrics: Metrics::default(),
            elements_left: MAX_ELEMENTS,
            max_elements: MAX_ELEMENTS,
            max_depth: MAX_DEPTH,
            max_text_chars: super::text::MAX_CHARS,
            segments_left: shapes::MAX_SEGMENTS,
            text_chars_left: super::text::MAX_CHARS,
            depth: 0,
            use_stack: Vec::new(),
            fe_images: Vec::new(),
            font_set: None,
            font_cache: None,
            pictures: Pictures::new(Limits::default().max_bytes),
        }
    }

    /// The path of a `path` attribute or of a shape element (the geometry text follows).
    pub(super) fn geometry_path(
        &mut self,
        data: Option<&str>,
        node: Option<Node<'a, 'a>>,
        scope: &Scope,
    ) -> Result<Option<Path>> {
        if let Some(data) = data {
            return shapes::path_data(data, &mut self.segments_left);
        }
        match node.map(|n| (Tag::of(n), n)) {
            Some((Tag::Shape(shape), n)) => shapes::build(shape, n, scope.units(), &mut self.segments_left),
            _ => Ok(None),
        }
    }

    pub(super) fn props(&self, node: Node<'a, 'a>) -> Props<'a> {
        props::collect(node, &self.sheet, self.metrics.time)
    }

    /// The root style and the `width`/`height` the root states itself (a percentage needs the `viewBox`).
    fn intrinsic(
        root: Node<'a, 'a>,
        props: &Props<'a>,
        metrics: Metrics,
    ) -> (Scope, Option<ViewBox>, Option<f64>, Option<f64>) {
        let view_box = parse_view_box(root);
        let mut scope = Scope {
            style: Style::new(metrics),
            viewport: style::UNKNOWN_SIZE,
        };
        if let Some(v) = view_box {
            scope.style.document.size = Viewport {
                width: v.w,
                height: v.h,
            };
        }
        scope.style.apply(props, scope.viewport);
        let intrinsic = |name, axis, boxed: Option<f64>| {
            let whole = boxed.unwrap_or(scope.viewport.extent(axis));
            root.attribute(name)
                .and_then(|v| scope.units().text_against(v, whole))
                .or(boxed)
        };
        let width = intrinsic("width", Axis::X, view_box.map(|v| v.w));
        let height = intrinsic("height", Axis::Y, view_box.map(|v| v.h));
        (scope, view_box, width, height)
    }

    /// The size when `width` and `height` are both given, without building the tree.
    pub(super) fn stated_size(&self, root: Node<'a, 'a>) -> Option<(f64, f64)> {
        let props = self.props(root);
        let (_, _, width, height) = Self::intrinsic(root, &props, self.metrics);
        let (width, height) = (width?, height?);
        (width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite()).then_some((width, height))
    }

    pub(super) fn root(&mut self, root: Node<'a, 'a>) -> Result<tree::Tree> {
        let faces = super::text::font_faces(&self.sheet);
        if !faces.is_empty() {
            self.font_set = Some(self.font_set.clone().unwrap_or_default().with_faces(faces));
        }
        let props = self.props(root);
        let (scope, view_box, width, height) = Self::intrinsic(root, &props, self.metrics);
        let mut scope = scope;
        let mut group = Group::new(Transform::identity());
        let (width, height) = if let (Some(w), Some(h)) = (width, height) {
            (w, h)
        } else {
            scope.viewport = view_box.map_or(scope.viewport, |v| Viewport {
                width: v.w,
                height: v.h,
            });
            let size = self.content_size(root, &scope)?;
            (width.unwrap_or(size.0), height.unwrap_or(size.1))
        };
        if !(width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite()) {
            return Err(Error::corrupt(CODEC, "no usable size"));
        }
        let mut style = Style::new(self.metrics);
        style.document.size = Viewport { width, height };
        style.apply(&props, style::UNKNOWN_SIZE);
        scope.style = style;
        scope.viewport = view_box.map_or(Viewport { width, height }, |v| Viewport {
            width: v.w,
            height: v.h,
        });
        let mut inner = Group::new(match view_box {
            Some(vb) => viewbox::transform(vb, aspect_ratio(root), width, height),
            None => Transform::identity(),
        });
        let units = Units {
            viewport: Viewport { width, height },
            font_size: scope.style.font_size,
            document: scope.style.document,
        };
        if props
            .get("transform")
            .and_then(|t| transform(t, units))
            .is_some_and(is_drawable)
        {
            let origin = props.get("transform-origin").unwrap_or(ROOT_TRANSFORM_ORIGIN);
            group.transform = transform_at_origin(props.get("transform"), Some(origin), units);
        }
        if props.get("display") != Some("none") && conditions_pass(root, self.metrics.options) {
            if let Some(background) = props.get("background-color").and_then(parse_color)
                && let Some(rect) = super::raster::Rect::from_xywh(0.0, 0.0, width as f32, height as f32)
            {
                group.children.push(tree::Node::Path(PathNode {
                    path: super::raster::PathBuilder::from_rect(rect),
                    fill: Some(Fill {
                        paint: Paint::Color(color(background, 1.0)),
                        opacity: 1.0,
                        rule: super::raster::FillRule::Winding,
                    }),
                    stroke: None,
                    anti_alias: true,
                    stroke_first: false,
                    paint_box: None,
                    pointer: tree::Hit::default(),
                }));
            }
            self.children(root, &scope, &mut inner.children)?;
            self.effects(root, &mut group, &props, &scope)?;
            group.children.push(tree::Node::Group(inner));
            if let Some(ts) = transform_box::transform_in_box(
                &group,
                TransformBox::parse(props.get("transform-box")),
                props.get("transform"),
                Some(props.get("transform-origin").unwrap_or(ROOT_TRANSFORM_ORIGIN)),
                units,
            )
            .filter(|ts| is_drawable(*ts))
            {
                group.transform = ts;
            }
            if props.get("filter").is_some() {
                let bbox = super::render::object_bbox(&group.children);
                match self.filters(&props, &scope, bbox) {
                    Some(filters) => group.filters = filters,
                    None => group.children.clear(),
                }
            }
        }
        self.pictures.budget.check()?;
        Ok(tree::Tree {
            width,
            height,
            root: group,
        })
    }

    /// No `width`, `height` or `viewBox`: the extent of the drawing from the origin, as browsers and resvg do.
    fn content_size(&mut self, root: Node<'a, 'a>, scope: &Scope) -> Result<(f64, f64)> {
        let mut probe = Vec::new();
        self.children(root, scope, &mut probe)?;
        let bounds = probe
            .iter()
            .filter_map(|n| super::render::bounds(n, Transform::identity()))
            .fold(None, |acc: Option<super::raster::Rect>, b| match acc {
                None => Some(b),
                Some(a) => super::raster::Rect::from_ltrb(
                    a.left().min(b.left()),
                    a.top().min(b.top()),
                    a.right().max(b.right()),
                    a.bottom().max(b.bottom()),
                ),
            });
        let fallback = self.metrics.options.default_size.unwrap_or((EMPTY_SIZE, EMPTY_SIZE));
        Ok(bounds.map_or(fallback, |b| {
            (f64::from(b.right()).max(1.0), f64::from(b.bottom()).max(1.0))
        }))
    }

    pub(super) fn children(&mut self, node: Node<'a, 'a>, scope: &Scope, out: &mut Vec<tree::Node>) -> Result<()> {
        for child in node.children().filter(Node::is_element) {
            self.element(child, scope, out)?;
        }
        Ok(())
    }

    pub(super) fn element(&mut self, node: Node<'a, 'a>, parent: &Scope, out: &mut Vec<tree::Node>) -> Result<()> {
        self.element_as(node, parent, out, None)
    }

    fn element_as(
        &mut self,
        node: Node<'a, 'a>,
        parent: &Scope,
        out: &mut Vec<tree::Node>,
        instance: Option<Instance>,
    ) -> Result<()> {
        let tag = Tag::of(node);
        let allowed = match tag {
            Tag::Symbol => instance.is_some(),
            Tag::Svg | Tag::G | Tag::Switch | Tag::Image => !self.in_clip,
            Tag::Text | Tag::Use | Tag::Shape(_) => true,
            _ => false,
        };
        if !allowed {
            return Ok(());
        }
        if self.depth >= self.max_depth || self.elements_left == 0 {
            return Err(Error::LimitExceeded {
                what: "svg elements",
                value: self.max_elements as u64,
                limit: self.max_elements as u64,
            });
        }
        self.depth += 1;
        self.elements_left -= 1;
        let result = self.element_body(node, tag, parent, out, instance);
        self.depth -= 1;
        result
    }

    /// Lets an embedded document use up the limits of this one: it starts with what is left here.
    pub(super) fn share_limits(&mut self, inner: &mut Builder<'_>) {
        core::mem::swap(&mut self.pictures.budget, &mut inner.pictures.budget);
        core::mem::swap(&mut self.elements_left, &mut inner.elements_left);
        core::mem::swap(&mut self.segments_left, &mut inner.segments_left);
        core::mem::swap(&mut self.text_chars_left, &mut inner.text_chars_left);
    }

    /// Applies the per-call limits of the options; those of [`super::options::SvgOptions`] may only lower the built-in ones.
    pub(super) fn apply_limits(&mut self, options: &super::options::SvgOptions, limits: Limits) {
        self.pictures = Pictures::new(limits.max_bytes);
        if let Some(max) = options.max_elements.filter(|m| *m < self.max_elements) {
            self.max_elements = max;
            self.elements_left = max;
        }
        if let Some(max) = options.max_depth.filter(|m| *m < self.max_depth) {
            self.max_depth = max;
        }
        if let Some(max) = options.max_text_chars.filter(|m| *m < self.max_text_chars) {
            self.max_text_chars = max;
            self.text_chars_left = max;
        }
    }

    fn element_body(
        &mut self,
        node: Node<'a, 'a>,
        tag: Tag,
        parent: &Scope,
        out: &mut Vec<tree::Node>,
        instance: Option<Instance>,
    ) -> Result<()> {
        let props = self.props(node);
        if props.get("display") == Some("none") || !conditions_pass(node, parent.style.options) {
            return Ok(());
        }
        let mut scope = parent.clone();
        scope.style.apply(&props, scope.viewport);
        // SVG 1.1 has no transform on symbol
        let ts = match tag {
            Tag::Symbol => Transform::identity(),
            _ => transform_at_origin(props.get("transform"), props.get("transform-origin"), scope.units()),
        };
        if !is_drawable(ts) {
            return Ok(());
        }
        let mut group = Group::new(ts);
        if self.use_stack.is_empty() {
            group.id = node.attribute("id").filter(|id| !id.is_empty()).map(Arc::from);
        }
        match tag {
            Tag::Shape(shape) => self.shape(shape, node, &scope, &mut group.children)?,
            Tag::G => self.children(node, &scope, &mut group.children)?,
            Tag::Switch => {
                if let Some(child) = node
                    .children()
                    .filter(Node::is_element)
                    .find(|c| Tag::of(*c) != Tag::Other && conditions_pass(*c, scope.style.options))
                {
                    self.element(child, &scope, &mut group.children)?;
                }
            }
            Tag::Use => self.use_element(node, &scope, &mut group.children)?,
            Tag::Image => self.image_element(node, &scope, &mut group.children),
            Tag::Text => self.text_element(node, &props, &scope, &mut group)?,
            Tag::Svg | Tag::Symbol => {
                self.viewport_element(node, &props, &scope, instance.unwrap_or_default(), &mut group)?;
            }
            _ => {}
        }
        if tag != Tag::Symbol
            && let Some(ts) = transform_box::transform_in_box(
                &group,
                TransformBox::parse(props.get("transform-box")),
                props.get("transform"),
                props.get("transform-origin"),
                scope.units(),
            )
            && is_drawable(ts)
        {
            group.transform = ts;
        }
        // `x` and `y` of a `use` belong to its own transform, so its clip path, mask and filter move with them
        if tag == Tag::Use
            && let [tree::Node::Group(content)] = group.children.as_mut_slice()
        {
            group.transform = group.transform.pre_concat(core::mem::take(&mut content.transform));
        }
        if !self.in_clip && props.get("filter").is_some() && !self.cycle_cuts().contains(&(node.id(), Slot::Filter)) {
            let bbox = super::render::object_bbox(&group.children);
            match self.filters(&props, &scope, bbox) {
                Some(filters) => group.filters = filters,
                None => return Ok(()),
            }
        }
        if group.children.is_empty() && group.filters.is_empty() {
            return Ok(());
        }
        self.effects(node, &mut group, &props, &scope)?;
        out.push(tree::Node::Group(group));
        Ok(())
    }

    /// `opacity`, `clip-path` and `mask` of an element (a clip path child takes only the clip).
    pub(super) fn effects(
        &mut self,
        node: Node<'a, 'a>,
        group: &mut Group,
        props: &Props<'a>,
        scope: &Scope,
    ) -> Result<()> {
        if let Some(id) = props.get("clip-path").and_then(func_iri)
            && !self.cycle_cuts().contains(&(node.id(), Slot::Clip))
        {
            group.clip = self.clip_path(id, scope)?;
        } else if let Some(value) = props.get("clip-path").filter(|v| !v.starts_with("url(")) {
            group.clip = Self::shape_clip(group, value, scope);
        }
        if self.in_clip {
            return Ok(());
        }
        if let Some(o) = props.get("opacity").and_then(style::opacity) {
            group.opacity = o;
        }
        if let Some(id) = props.get("mask").and_then(func_iri)
            && !self.cycle_cuts().contains(&(node.id(), Slot::Mask))
        {
            group.mask = self.mask(id, scope, super::refs::mask_mode(props.get("mask-mode")))?;
        }
        group.blend = props.get("mix-blend-mode").map_or(BlendMode::Normal, style::blend_mode);
        group.isolate = props.get("isolation") == Some("isolate");
        Ok(())
    }

    /// `clip-path` with a CSS basic shape; a value that is not one leaves the element unclipped.
    fn shape_clip(group: &Group, value: &str, scope: &Scope) -> Option<Arc<ClipPath>> {
        use super::css_shape::ReferenceBox;
        let bbox = match super::css_shape::reference_box(value) {
            ReferenceBox::Fill => super::render::object_bbox(&group.children)
                .and_then(|b| super::raster::Rect::from_xywh(b.x, b.y, b.width, b.height)),
            ReferenceBox::Stroke => {
                let half_stroke = group
                    .children
                    .iter()
                    .filter_map(|n| match n {
                        tree::Node::Path(p) => p.stroke.as_ref().map(|s| s.width / 2.0),
                        tree::Node::Group(_) | tree::Node::Unpainted(_) => None,
                    })
                    .fold(0.0, f32::max);
                super::render::object_bbox(&group.children)
                    .and_then(|b| super::raster::Rect::from_xywh(b.x, b.y, b.width, b.height))
                    .and_then(|b| b.inflate(half_stroke))
            }
            ReferenceBox::View => {
                super::raster::Rect::from_xywh(0.0, 0.0, scope.viewport.width as f32, scope.viewport.height as f32)
            }
        };
        let Some(bbox) = bbox else {
            return Some(Arc::new(super::viewbox::clip_of_path(
                None,
                super::raster::FillRule::Winding,
            )));
        };
        let (path, rule) = super::css_shape::parse(value, bbox, scope.units())?;
        Some(Arc::new(super::viewbox::clip_of_path(path, rule)))
    }

    fn use_element(&mut self, node: Node<'a, 'a>, scope: &Scope, out: &mut Vec<tree::Node>) -> Result<()> {
        let Some(target) = href(node).and_then(|id| self.ids.get(id).copied()) else {
            return Ok(());
        };
        if node.ancestors().any(|a| a == target) || self.use_stack.contains(&target.id()) {
            return Ok(());
        }
        if self.in_clip && !matches!(Tag::of(target), Tag::Shape(_)) {
            return Ok(());
        }
        let units = scope.units();
        let (x, y) = (
            units.attr_or(node, "x", Axis::X, 0.0),
            units.attr_or(node, "y", Axis::Y, 0.0),
        );
        let mut group = Group::new(Transform::from_translate(x as f32, y as f32));
        let context = ContextPaint {
            fill: self.context_paint(&scope.style.fill, scope, node, Slot::Fill)?,
            stroke: self.context_paint(&scope.style.stroke, scope, node, Slot::Stroke)?,
        };
        if [&context.fill, &context.stroke]
            .into_iter()
            .any(|p| matches!(p, Some(Paint::Context(_))))
        {
            group.context = Some(tree::ContextFrame::Own);
        }
        let mut scope = scope.clone();
        scope.style.context = Some(Arc::new(context));
        let scope = &scope;
        let instance = Instance {
            width: units.attr(node, "width", Axis::X),
            height: units.attr(node, "height", Axis::Y),
        };
        self.use_stack.push(target.id());
        let result = self.element_as(target, scope, &mut group.children, Some(instance));
        self.use_stack.pop();
        result?;
        if !group.children.is_empty() {
            out.push(tree::Node::Group(group));
        }
        Ok(())
    }

    /// Nested `svg` and instantiated `symbol`: own viewport, `viewBox` and a clip to the viewport.
    fn viewport_element(
        &mut self,
        node: Node<'a, 'a>,
        props: &Props<'a>,
        scope: &Scope,
        instance: Instance,
        group: &mut Group,
    ) -> Result<()> {
        let units = scope.units();
        let (x, y) = (
            units.attr_or(node, "x", Axis::X, 0.0),
            units.attr_or(node, "y", Axis::Y, 0.0),
        );
        let width = instance
            .width
            .or_else(|| units.attr(node, "width", Axis::X))
            .unwrap_or(scope.viewport.width);
        let height = instance
            .height
            .or_else(|| units.attr(node, "height", Axis::Y))
            .unwrap_or(scope.viewport.height);
        if width <= 0.0 || height <= 0.0 {
            return Ok(());
        }
        let view_box = parse_view_box(node);
        let mut inner_scope = scope.clone();
        inner_scope.viewport = view_box.map_or(Viewport { width, height }, |v| Viewport {
            width: v.w,
            height: v.h,
        });
        let mut inner = Group::new(Transform::from_translate(x as f32, y as f32).pre_concat(
            view_box.map_or(Transform::identity(), |vb| {
                viewbox::transform(vb, aspect_ratio(node), width, height)
            }),
        ));
        self.children(node, &inner_scope, &mut inner.children)?;
        let mut clipped = Group::new(Transform::identity());
        if props.get("overflow").is_none_or(|o| !matches!(o, "visible" | "auto")) {
            clipped.clip = Some(Arc::new(viewbox::rect_clip(x, y, width, height)));
        }
        clipped.children.push(tree::Node::Group(inner));
        group.children.push(tree::Node::Group(clipped));
        Ok(())
    }

    fn shape(&mut self, shape: Shape, node: Node<'a, 'a>, scope: &Scope, out: &mut Vec<tree::Node>) -> Result<()> {
        let style = &scope.style;
        let Some(path) = shapes::build(shape, node, scope.units(), &mut self.segments_left)? else {
            return Ok(());
        };
        if !style.visible {
            out.push(tree::Node::Path(PathNode {
                path,
                fill: None,
                stroke: None,
                anti_alias: style.anti_alias,
                stroke_first: style.stroke_first(),
                paint_box: None,
                pointer: style.pointer.hit(style.visible, style.stroke_width as f32),
            }));
            return Ok(());
        }
        let (fill, stroke) = if self.in_clip {
            (
                Some(Fill {
                    paint: black(),
                    opacity: 1.0,
                    rule: style.clip_rule,
                }),
                None,
            )
        } else {
            (
                self.paint(&style.fill, scope, (node.id(), Slot::Fill))?
                    .map(|paint| Fill {
                        paint,
                        opacity: style.fill_opacity,
                        rule: style.fill_rule,
                    }),
                self.stroke(scope, node, Some(&path))?,
            )
        };
        let markers = self.markers(node, scope, &path, fill.as_ref(), stroke.as_ref())?;
        let node_for = |path: Path, fill: Option<Fill>, stroke: Option<Stroke>| {
            tree::Node::Path(PathNode {
                path,
                fill,
                stroke,
                anti_alias: style.anti_alias,
                stroke_first: style.stroke_first(),
                paint_box: None,
                pointer: style.pointer.hit(style.visible, style.stroke_width as f32),
            })
        };
        let marker_group = |markers: Vec<tree::Node>| {
            let mut group = Group::new(Transform::identity());
            group.children = markers;
            group.markers = true;
            tree::Node::Group(group)
        };
        if markers.is_empty() {
            if fill.is_some() || stroke.is_some() || style.pointer.hit(style.visible, 0.0).needs_geometry() {
                out.push(node_for(path, fill, stroke));
            } else {
                out.extend(path.compute_tight_bounds().map(tree::Node::Unpainted));
            }
            return Ok(());
        }
        match style.paint_order {
            [PaintItem::Markers, ..] => {
                out.push(marker_group(markers));
                out.push(node_for(path, fill, stroke));
            }
            [first, PaintItem::Markers, last] => {
                let only = |item: PaintItem| match item {
                    PaintItem::Fill => (fill.clone(), None),
                    _ => (None, stroke.clone()),
                };
                let (fill_first, stroke_first) = only(first);
                out.push(node_for(path.clone(), fill_first, stroke_first));
                out.push(marker_group(markers));
                let (fill_last, stroke_last) = only(last);
                out.push(node_for(path, fill_last, stroke_last));
            }
            _ => {
                out.push(node_for(path, fill, stroke));
                out.push(marker_group(markers));
            }
        }
        Ok(())
    }

    pub(super) fn stroke(&mut self, scope: &Scope, node: Node<'a, 'a>, path: Option<&Path>) -> Result<Option<Stroke>> {
        let style = &scope.style;
        if style.stroke_width <= 0.0 {
            return Ok(None);
        }
        let Some(paint) = self.paint(&style.stroke, scope, (node.id(), Slot::Stroke))? else {
            return Ok(None);
        };
        let dash = (!style.dashes.is_empty()).then(|| {
            (
                style.dashes.iter().map(|d| *d as f32).collect::<Vec<f32>>(),
                style.dash_offset as f32,
            )
        });
        let dash = match path {
            Some(path) => dash.and_then(|dash| calibrate_dashes(dash, node, path)),
            None => dash,
        };
        Ok(Some(Stroke {
            paint,
            opacity: style.stroke_opacity,
            width: style.stroke_width as f32,
            non_scaling: style.non_scaling_stroke,
            cap: style.line_cap,
            join: style.line_join,
            miter_limit: style.miter_limit,
            dash,
        }))
    }

    /// The colour a `use` hands to `context-fill` and `context-stroke`; its alpha is not carried (like usvg).
    fn context_paint(
        &mut self,
        spec: &PaintSpec,
        scope: &Scope,
        node: Node<'a, 'a>,
        slot: Slot,
    ) -> Result<Option<Paint>> {
        Ok(match self.paint(spec, scope, (node.id(), slot))? {
            Some(Paint::Color(mut c)) => {
                c.set_alpha(1.0);
                Some(Paint::Color(c))
            }
            Some(server @ (Paint::Gradient(..) | Paint::Pattern(_))) => Some(Paint::Context(Arc::new(server))),
            Some(context @ Paint::Context(_)) => Some(context),
            Some(Paint::Image(_)) | None => None,
        })
    }

    pub(super) fn paint(
        &mut self,
        spec: &PaintSpec,
        scope: &Scope,
        slot: super::refs::PaintSlot,
    ) -> Result<Option<Paint>> {
        Ok(match spec {
            PaintSpec::None => None,
            PaintSpec::Color(c) => Some(Paint::Color(color(*c, 1.0))),
            PaintSpec::CurrentColor => Some(Paint::Color(color(scope.style.color, 1.0))),
            PaintSpec::ContextFill => scope.style.context.as_ref().and_then(|c| c.fill.clone()),
            PaintSpec::ContextStroke => scope.style.context.as_ref().and_then(|c| c.stroke.clone()),
            PaintSpec::Server { id, fallback } => {
                let fallback = match fallback {
                    Some(PaintFallback::Color(c)) => Some(color(*c, 1.0)),
                    Some(PaintFallback::CurrentColor) => Some(color(scope.style.color, 1.0)),
                    Some(PaintFallback::None) | None => None,
                };
                if self.ids.get(id.as_str()).is_some_and(|n| Tag::of(*n) == Tag::Pattern) {
                    if self.cycle_cuts().contains(&slot) {
                        return Ok(None);
                    }
                    return Ok(self
                        .pattern(id, scope)?
                        .map(Paint::Pattern)
                        .or(fallback.map(Paint::Color)));
                }
                match self.gradient(id, scope) {
                    Some(Paint::Gradient(g, _)) => Some(Paint::Gradient(g, fallback)),
                    Some(solid) => Some(solid),
                    None => fallback.map(Paint::Color),
                }
            }
        })
    }
}

/// Rescales a dash pattern to the author's `pathLength` (resvg semantics, including a zero length).
fn calibrate_dashes((mut array, mut offset): (Vec<f32>, f32), node: Node, path: &Path) -> Option<(Vec<f32>, f32)> {
    let Some(author) = node
        .attribute("pathLength")
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|l| l.is_finite() && *l >= 0.0)
    else {
        return Some((array, offset));
    };
    let length = path.length();
    if author == 0.0 {
        // every non-zero dash and gap becomes infinite: a gap longer than the path stands in for the first one
        let first_is_gap = array.iter().position(|d| *d > 0.0).is_some_and(|i| i % 2 == 1);
        return first_is_gap.then(|| (vec![0.0, length + 1.0], 0.0));
    }
    let scale = length / author;
    for d in &mut array {
        *d *= scale;
    }
    offset *= scale;
    Some((array, offset))
}

pub(super) fn aspect_ratio(node: Node) -> AspectRatio {
    node.attribute("preserveAspectRatio")
        .and_then(parse_aspect_ratio)
        .unwrap_or_default()
}

/// `systemLanguage`, `requiredExtensions` of a `switch` child.
pub(super) fn conditions_pass(node: Node, options: &super::options::SvgOptions) -> bool {
    if let Some(required) = node.attribute("requiredExtensions") {
        let mut uris = required.split_ascii_whitespace().peekable();
        if uris.peek().is_none() || !uris.all(|uri| options.extensions.iter().any(|known| known == uri)) {
            return false;
        }
    }
    node.attribute("systemLanguage")
        .is_none_or(|langs| langs.split(',').map(str::trim).any(|l| options.language_matches(l)))
}

pub(super) fn parse_view_box(node: Node) -> Option<ViewBox> {
    parse_view_box_text(node.attribute("viewBox")?)
}
