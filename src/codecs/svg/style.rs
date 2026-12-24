//! Inherited presentation properties (fill, stroke, colour, font size) of the element being built.

use alloc::sync::Arc;
use core::str::FromStr;

use super::{
    attr::{Color, Paint, PaintFallback, parse_color, parse_paint},
    props::Props,
    raster::{BlendMode, FillRule, LineCap, LineJoin},
    tree::Pointer,
    units::{self, Axis, Document, Metrics, Units, Viewport},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum MarkerKind {
    Start,
    Mid,
    End,
}

impl MarkerKind {
    pub(super) const ALL: [Self; 3] = [Self::Start, Self::Mid, Self::End];

    pub(super) fn property(self) -> &'static str {
        match self {
            Self::Start => "marker-start",
            Self::Mid => "marker-mid",
            Self::End => "marker-end",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum PaintItem {
    Fill,
    Stroke,
    Markers,
}

const DEFAULT_PAINT_ORDER: [PaintItem; 3] = [PaintItem::Fill, PaintItem::Stroke, PaintItem::Markers];

/// What percentages and `vw` refer to in a root element without a `viewBox`, before its size is known.
pub(super) const UNKNOWN_SIZE: Viewport = Viewport {
    width: 100.0,
    height: 100.0,
};

pub(super) const DEFAULT_MITER_LIMIT: f32 = 4.0;
const OPAQUE_BLACK: Color = Color {
    red: 0,
    green: 0,
    blue: 0,
    alpha: 255,
};

#[derive(Clone, PartialEq, Debug)]
pub(super) enum PaintSpec {
    None,
    Color(Color),
    /// Resolved against the `color` of the element that is drawn.
    CurrentColor,
    ContextFill,
    ContextStroke,
    /// `url(#id)` with what to use when the server is missing or invalid.
    Server {
        id: String,
        fallback: Option<PaintFallback>,
    },
}

impl PaintSpec {
    /// `None` for `inherit` and garbage: the inherited value stays.
    pub(super) fn parse(text: &str) -> Option<Self> {
        Some(match parse_paint(text)? {
            Paint::None => Self::None,
            Paint::CurrentColor => Self::CurrentColor,
            Paint::Color(c) => Self::Color(c),
            Paint::FuncIri(id, fallback) => Self::Server {
                id: id.to_owned(),
                fallback,
            },
            Paint::ContextFill => Self::ContextFill,
            Paint::ContextStroke => Self::ContextStroke,
            Paint::Inherit => return None,
        })
    }
}

/// The fill and stroke of the `use` or the shape whose markers are built (colours without alpha).
#[derive(Default)]
pub(super) struct ContextPaint {
    pub fill: Option<super::tree::Paint>,
    pub stroke: Option<super::tree::Paint>,
}

#[derive(Clone)]
pub(super) struct Style {
    pub context: Option<Arc<ContextPaint>>,
    pub fill: PaintSpec,
    pub fill_opacity: f32,
    pub fill_rule: FillRule,
    pub stroke: PaintSpec,
    pub stroke_opacity: f32,
    pub stroke_width: f64,
    pub non_scaling_stroke: bool,
    pub line_cap: LineCap,
    pub line_join: LineJoin,
    pub miter_limit: f32,
    pub dashes: Vec<f64>,
    pub dash_offset: f64,
    pub visible: bool,
    pub pointer: Pointer,
    pub color: Color,
    pub font_size: f64,
    pub clip_rule: FillRule,
    pub anti_alias: bool,
    pub image_filter: super::raster::Filter,
    pub options: &'static super::options::SvgOptions,
    pub paint_order: [PaintItem; 3],
    pub markers: [Option<Arc<str>>; 3],
    pub document: Document,
}

impl Default for Style {
    fn default() -> Self {
        Self::new(Metrics::default())
    }
}

impl Style {
    pub(super) fn new(metrics: Metrics) -> Self {
        Self {
            document: Document {
                dpi: metrics.dpi,
                size: UNKNOWN_SIZE,
                font_size: None,
            },
            context: None,
            fill: PaintSpec::Color(OPAQUE_BLACK),
            fill_opacity: 1.0,
            fill_rule: FillRule::Winding,
            stroke: PaintSpec::None,
            stroke_opacity: 1.0,
            stroke_width: 1.0,
            non_scaling_stroke: false,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            miter_limit: DEFAULT_MITER_LIMIT,
            dashes: Vec::new(),
            dash_offset: 0.0,
            visible: true,
            pointer: Pointer::default(),
            color: metrics
                .options
                .current_color
                .map_or(OPAQUE_BLACK, |[red, green, blue]| Color {
                    red,
                    green,
                    blue,
                    alpha: u8::MAX,
                }),
            font_size: metrics.font_size,
            clip_rule: FillRule::Winding,
            anti_alias: !metrics.options.aliased_shapes,
            image_filter: if metrics.options.pixelated_images {
                super::raster::Filter::Nearest
            } else {
                super::raster::Filter::Bicubic
            },
            options: metrics.options,
            paint_order: DEFAULT_PAINT_ORDER,
            markers: [None, None, None],
        }
    }
}

/// Adjacent named sizes differ by this factor (CSS Fonts, suggested for screens).
const FONT_SIZE_STEP: f64 = 1.2;

/// The only `vector-effect` value that changes the picture; it is not inherited.
const NON_SCALING_STROKE: &str = "non-scaling-stroke";

fn named_font_size(name: &str, parent: f64) -> Option<f64> {
    let steps = match name {
        "xx-small" => -3,
        "x-small" => -2,
        "small" | "smaller" => -1,
        "medium" => 0,
        "large" | "larger" => 1,
        "x-large" => 2,
        "xx-large" => 3,
        _ => return None,
    };
    Some(parent * FONT_SIZE_STEP.powi(steps))
}

pub(super) fn opacity(text: &str) -> Option<f32> {
    units::fraction(text).map(|v| v.clamp(0.0, 1.0) as f32)
}

pub(super) fn blend_mode(text: &str) -> BlendMode {
    match text {
        "multiply" => BlendMode::Multiply,
        "screen" => BlendMode::Screen,
        "overlay" => BlendMode::Overlay,
        "darken" => BlendMode::Darken,
        "lighten" => BlendMode::Lighten,
        "color-dodge" => BlendMode::ColorDodge,
        "color-burn" => BlendMode::ColorBurn,
        "hard-light" => BlendMode::HardLight,
        "soft-light" => BlendMode::SoftLight,
        "difference" => BlendMode::Difference,
        "exclusion" => BlendMode::Exclusion,
        "hue" => BlendMode::Hue,
        "saturation" => BlendMode::Saturation,
        "color" => BlendMode::Color,
        "luminosity" => BlendMode::Luminosity,
        "plus-lighter" => BlendMode::PlusLighter,
        _ => BlendMode::Normal,
    }
}

fn fill_rule(text: &str) -> Option<FillRule> {
    match text {
        "nonzero" => Some(FillRule::Winding),
        "evenodd" => Some(FillRule::EvenOdd),
        _ => None,
    }
}

impl Style {
    pub(super) fn apply(&mut self, props: &Props, viewport: Viewport) {
        if let Some(c) = props.get("color").and_then(parse_color) {
            self.color = c;
        }
        if let Some(text) = props.get("font-size") {
            let parent = Units {
                viewport,
                font_size: self.font_size,
                document: self.document,
            };
            let size = parent
                .text_against(text, self.font_size)
                .or_else(|| named_font_size(text, self.font_size));
            if let Some(size) = size {
                self.font_size = size.max(0.0);
            }
        }
        self.document.font_size.get_or_insert(self.font_size);
        let units = Units {
            viewport,
            font_size: self.font_size,
            document: self.document,
        };
        if let Some(p) = props.get("fill").and_then(PaintSpec::parse) {
            self.fill = p;
        }
        if let Some(p) = props.get("stroke").and_then(PaintSpec::parse) {
            self.stroke = p;
        }
        if let Some(v) = props.get("fill-opacity").and_then(opacity) {
            self.fill_opacity = v;
        }
        if let Some(v) = props.get("stroke-opacity").and_then(opacity) {
            self.stroke_opacity = v;
        }
        if let Some(v) = props.get("fill-rule").and_then(fill_rule) {
            self.fill_rule = v;
        }
        if let Some(v) = props.get("clip-rule").and_then(fill_rule) {
            self.clip_rule = v;
        }
        if let Some(v) = props.get("stroke-width").and_then(|v| units.text(v, Axis::Diagonal)) {
            self.stroke_width = v;
        }
        self.non_scaling_stroke = props.get("vector-effect") == Some(NON_SCALING_STROKE);
        self.line_cap = match props.get("stroke-linecap") {
            Some("butt") => LineCap::Butt,
            Some("round") => LineCap::Round,
            Some("square") => LineCap::Square,
            _ => self.line_cap,
        };
        self.line_join = match props.get("stroke-linejoin") {
            Some("miter") => LineJoin::Miter,
            Some("miter-clip") => LineJoin::MiterClip,
            Some("round") => LineJoin::Round,
            Some("bevel") => LineJoin::Bevel,
            _ => self.line_join,
        };
        if let Some(v) = props.get("stroke-miterlimit").and_then(|v| f32::from_str(v).ok())
            && v >= 1.0
        {
            self.miter_limit = v;
        }
        if let Some(v) = props.get("stroke-dasharray") {
            self.dashes = dash_array(v, units).unwrap_or_default();
        }
        if let Some(v) = props
            .get("stroke-dashoffset")
            .and_then(|v| units.text(v, Axis::Diagonal))
        {
            self.dash_offset = v;
        }
        match props.get("visibility") {
            Some("visible") => self.visible = true,
            Some("hidden" | "collapse") => self.visible = false,
            _ => {}
        }
        self.pointer = match props.get("pointer-events") {
            Some("none") => Pointer::None,
            Some("all") => Pointer::All,
            Some("fill") => Pointer::Fill,
            Some("stroke") => Pointer::Stroke,
            Some("visible") => Pointer::Visible,
            Some("visibleFill") => Pointer::VisibleFill,
            Some("visibleStroke") => Pointer::VisibleStroke,
            Some("painted") => Pointer::Painted,
            Some("auto" | "visiblePainted") => Pointer::VisiblePainted,
            _ => self.pointer,
        };
        if let Some(v) = props.get("paint-order").and_then(paint_order) {
            self.paint_order = v;
        }
        for kind in MarkerKind::ALL {
            if let Some(v) = props.get(kind.property()) {
                self.markers[kind as usize] = super::build::func_iri(v).map(Arc::from);
            }
        }
        if let Some(filter) = props.get("image-rendering").and_then(super::image::filter_of) {
            self.image_filter = filter;
        }
        match props.get("shape-rendering") {
            Some("optimizeSpeed" | "crispEdges") => self.anti_alias = false,
            Some("auto" | "geometricPrecision") => self.anti_alias = true,
            _ => {}
        }
        let options = self.options;
        if let Some(anti_alias) = options.force_shape_antialias {
            self.anti_alias = anti_alias;
        }
        if let Some(pixelated) = options.force_pixelated_images {
            self.image_filter = if pixelated {
                super::raster::Filter::Nearest
            } else {
                super::raster::Filter::Bicubic
            };
        }
    }
}

/// The `paint-order` list; `None` for garbage. Listed items come first, the missing ones follow in the order fill,
/// stroke, markers.
fn paint_order(text: &str) -> Option<[PaintItem; 3]> {
    let mut order = Vec::new();
    for word in text.split_ascii_whitespace() {
        let item = match word {
            "normal" if text.trim() == "normal" => return Some(DEFAULT_PAINT_ORDER),
            "fill" => PaintItem::Fill,
            "stroke" => PaintItem::Stroke,
            "markers" => PaintItem::Markers,
            _ => return None,
        };
        if order.contains(&item) {
            return None;
        }
        order.push(item);
    }
    let missing: Vec<_> = DEFAULT_PAINT_ORDER.into_iter().filter(|i| !order.contains(i)).collect();
    order.extend(missing);
    order.try_into().ok()
}

impl Style {
    pub(super) fn stroke_first(&self) -> bool {
        let position = |item| self.paint_order.iter().position(|o| *o == item);
        position(PaintItem::Stroke) < position(PaintItem::Fill)
    }
}

/// `None` for `none` and for lists with negative values or a zero sum; an odd list is repeated.
fn dash_array(text: &str, units: Units) -> Option<Vec<f64>> {
    if text == "none" {
        return None;
    }
    let mut values = Vec::new();
    for item in units.list(text, Axis::Diagonal) {
        values.push(item?);
    }
    if values.is_empty() || values.iter().any(|v| *v < 0.0 || !v.is_finite()) || values.iter().sum::<f64>() <= 0.0 {
        return None;
    }
    if values.len() % 2 == 1 {
        values.extend_from_within(..);
    }
    Some(values)
}
