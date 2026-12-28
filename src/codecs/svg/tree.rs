//! The simplified render tree: groups and paths with every style resolved (the counterpart of usvg's tree).

use alloc::sync::Arc;

use super::{
    attr::{AspectRatio, ViewBox},
    filter::Filter,
    raster::{
        BlendMode, Color, FillRule, Filter as ImageFilter, LineCap, LineJoin, MaskType, Path, Pixmap, SpreadMode,
        Transform,
    },
};

pub(super) struct Tree {
    pub width: f64,
    pub height: f64,
    pub root: Group,
}

pub(super) enum Node {
    Group(Group),
    Path(PathNode),
    /// The bounds of a shape without fill and stroke: it counts for the bounding boxes of the elements around it only.
    Unpainted(super::raster::Rect),
}

pub(super) struct Group {
    pub transform: Transform,
    pub opacity: f32,
    pub clip: Option<Arc<ClipPath>>,
    pub mask: Option<Arc<Mask>>,
    pub blend: BlendMode,
    pub isolate: bool,
    pub filters: Vec<Arc<Filter>>,
    /// The object box when it is not the union of the children (a cropped image).
    pub bounds: Option<Rect>,
    /// The object bounding box used by `objectBoundingBox` units when it is not the union of the children (text).
    pub object_box: Option<Rect>,
    pub context: Option<ContextFrame>,
    /// The markers of a shape: drawn, but not part of the object bounding box.
    pub markers: bool,
    pub children: Vec<Node>,
    /// The `id` of the element, unless it was drawn through a `use`.
    pub id: Option<Arc<str>>,
    /// The laid out characters of a `text` element, in the space of the group's parent.
    pub text: Option<Arc<Vec<TextCluster>>>,
}

/// One character cell of laid out text: the box `0, -ascent` to `advance, descent` under `transform`.
#[derive(Clone, Copy)]
pub(super) struct TextCluster {
    pub ch: char,
    /// Index of the character among the characters of the text element, in source order.
    pub index: usize,
    pub transform: super::raster::Transform,
    pub advance: f32,
    pub ascent: f32,
    pub descent: f32,
}

/// The element `context-fill` and `context-stroke` paint servers of the descendants refer to.
#[derive(Clone, Copy)]
pub(super) enum ContextFrame {
    /// A `use`: its own space and the box of its children.
    Own,
    /// The shape of a marker: the space of the group that holds the marker and the box of the shape.
    Parent(Option<super::raster::Rect>),
}

impl Group {
    pub(super) fn new(transform: Transform) -> Self {
        Self {
            transform,
            opacity: 1.0,
            clip: None,
            mask: None,
            blend: BlendMode::Normal,
            isolate: false,
            filters: Vec::new(),
            bounds: None,
            object_box: None,
            context: None,
            markers: false,
            children: Vec::new(),
            id: None,
            text: None,
        }
    }

    /// A clip path or mask without content hides everything the group draws.
    pub(super) fn hidden_by_effects(&self) -> bool {
        self.clip.as_ref().is_some_and(|c| c.children.draws_nothing())
            || self.mask.as_ref().is_some_and(|m| m.children.draws_nothing())
    }

    fn draws_nothing(&self) -> bool {
        self.hidden_by_effects()
            || self.filters.is_empty()
                && self.children.iter().all(|node| match node {
                    Node::Group(group) => group.draws_nothing(),
                    Node::Path(path) => path.fill.is_none() && path.stroke.is_none(),
                    Node::Unpainted(_) => true,
                })
    }

    pub(super) fn needs_layer(&self) -> bool {
        self.clip.is_some() || self.needs_layer_besides_clip()
    }

    pub(super) fn needs_layer_besides_clip(&self) -> bool {
        self.opacity < 1.0
            || self.mask.is_some()
            || self.blend != BlendMode::Normal
            || self.isolate
            || !self.filters.is_empty()
    }
}

pub(super) struct PathNode {
    pub path: Path,
    pub fill: Option<Fill>,
    pub stroke: Option<Stroke>,
    pub anti_alias: bool,
    pub stroke_first: bool,
    /// The box that `objectBoundingBox` paint servers refer to, when it is not the box of the path (text).
    pub paint_box: Option<super::raster::Rect>,
    pub pointer: Hit,
}

/// The `pointer-events` values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Pointer {
    #[default]
    VisiblePainted,
    VisibleFill,
    VisibleStroke,
    Visible,
    Painted,
    Fill,
    Stroke,
    All,
    None,
}

/// What of a shape takes part in hit testing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HitMode {
    Never,
    /// Only where the shape has paint.
    Painted,
    /// Whatever the paint.
    Always,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Hit {
    pub fill: HitMode,
    pub stroke: HitMode,
    /// The stroke width to use when the stroke has no paint.
    pub stroke_width: f32,
}

impl Default for Hit {
    fn default() -> Self {
        Self {
            fill: HitMode::Painted,
            stroke: HitMode::Painted,
            stroke_width: 0.0,
        }
    }
}

impl Hit {
    pub(super) fn needs_geometry(self) -> bool {
        self.fill == HitMode::Always || self.stroke == HitMode::Always
    }
}

impl Pointer {
    pub(super) fn hit(self, visible: bool, stroke_width: f32) -> Hit {
        use HitMode::{Always, Never, Painted};
        let (fill, stroke) = match self {
            Self::None => (Never, Never),
            Self::Fill => (Always, Never),
            Self::Stroke => (Never, Always),
            Self::All => (Always, Always),
            Self::Painted => (Painted, Painted),
            _ if !visible => (Never, Never),
            Self::VisiblePainted => (Painted, Painted),
            Self::VisibleFill => (Always, Never),
            Self::VisibleStroke => (Never, Always),
            Self::Visible => (Always, Always),
        };
        Hit {
            fill,
            stroke,
            stroke_width,
        }
    }
}

#[derive(Clone)]
pub(super) struct Fill {
    pub paint: Paint,
    pub opacity: f32,
    pub rule: FillRule,
}

#[derive(Clone)]
pub(super) struct Stroke {
    pub paint: Paint,
    pub opacity: f32,
    pub width: f32,
    pub non_scaling: bool,
    pub cap: LineCap,
    pub join: LineJoin,
    pub miter_limit: f32,
    pub dash: Option<(Vec<f32>, f32)>,
}

#[derive(Clone)]
pub(super) enum Paint {
    Color(Color),
    /// With the colour to use when the box of the shape is empty.
    Gradient(Arc<Gradient>, Option<Color>),
    Pattern(Arc<Pattern>),
    Image(Arc<ImagePaint>),
    /// A gradient or pattern taken over from a `use` or a marked shape with `context-fill` or `context-stroke`.
    Context(Arc<Self>),
}

pub(super) struct ImagePaint {
    pub pixmap: Arc<Pixmap>,
    pub filter: ImageFilter,
}

pub(super) enum GradientKind {
    Linear {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    },
    Radial {
        cx: f32,
        cy: f32,
        r: f32,
        fx: f32,
        fy: f32,
        fr: f32,
    },
    /// Angles in degrees, clockwise on the page.
    Sweep {
        cx: f32,
        cy: f32,
        start: f32,
        end: f32,
    },
}

pub(super) struct Gradient {
    pub kind: GradientKind,
    pub bbox_units: bool,
    pub transform: Transform,
    pub spread: SpreadMode,
    pub linear_rgb: bool,
    /// Offsets are ascending in 0..=1; the colour carries the stop opacity.
    pub stops: Vec<(f32, Color)>,
}

pub(super) struct Pattern {
    pub region: Region,
    pub content_bbox_units: bool,
    pub view_box: Option<(ViewBox, AspectRatio)>,
    pub transform: Transform,
    pub children: Group,
}

#[derive(Clone, Copy)]
pub(super) struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// A rectangle that is either in user units or a fraction of the bounding box of the clipped element.
#[derive(Clone, Copy)]
pub(super) struct Region {
    pub rect: Rect,
    pub bbox_units: bool,
}

pub(super) struct ClipPath {
    pub transform: Transform,
    pub bbox_units: bool,
    pub children: Group,
    pub clip: Option<Arc<Self>>,
    /// Set when the clip is exactly this rectangle in the group's own space (nested `svg` viewports).
    pub rect: Option<super::raster::Rect>,
}

pub(super) struct Mask {
    pub region: Region,
    pub content_bbox_units: bool,
    pub kind: MaskType,
    pub linear_rgb: bool,
    pub children: Group,
    pub mask: Option<Arc<Self>>,
}
