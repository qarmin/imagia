//! `COLR` colour glyphs (version 0 layers and version 1 paint graphs) as groups of clipped fills in font units, y up.

use alloc::sync::Arc;

use skrifa::{
    GlyphId,
    font::Font,
    raw::model::glyph::color::{Brush, ColorStop, CompositeMode, Extend, PaintSink},
};

use super::fonts::draw_outline;
use crate::codecs::svg::{
    raster::{BlendMode, Color, FillRule, Path, PathBuilder, Rect, SpreadMode, Transform},
    tree::{ClipPath, Fill, Gradient, GradientKind, Group, Node, Paint, PathNode},
};

/// The palette index that stands for the text colour.
const FOREGROUND_INDEX: u16 = 0xFFFF;
/// Half the side of the area the first frame can paint, in font units.
const ROOT_EXTENT: f32 = 1.0e5;

/// A fill goes past its clip by this part of an em, or the anti-aliasing of both would thin out the edges they share.
const EM_PER_MARGIN: f32 = 4.0;

struct Frame {
    group: Group,
    /// What a fill inside the frame has to cover (the clips so far, with the margin) in the space of the frame; `None` when empty.
    reach: Option<Rect>,
    /// The margin around clips in the space of the frame.
    margin: f32,
}

struct Painter<'a> {
    font: &'a Font,
    palette: &'a [skrifa::raw::model::glyph::color::Color],
    foreground: Color,
    frames: Vec<Frame>,
}

pub(super) fn color_glyph_group(font: &Font, glyph: u32, foreground: Color) -> Option<Group> {
    let color_glyph = font.color_glyphs().get(GlyphId::new(glyph))?;
    let palette = font.palettes().get(0).map_or(&[][..], |p| p.colors());
    let root = Rect::from_ltrb(-ROOT_EXTENT, -ROOT_EXTENT, ROOT_EXTENT, ROOT_EXTENT)?;
    let mut painter = Painter {
        font,
        palette,
        foreground,
        frames: vec![Frame {
            group: Group::new(Transform::identity()),
            reach: Some(root),
            margin: f32::from(font.metrics().raw_units_per_em) / EM_PER_MARGIN,
        }],
    };
    color_glyph.paint(&mut painter).ok()?;
    let root = painter.frames.pop()?;
    (!root.group.children.is_empty()).then_some(root.group)
}

fn blend_of(mode: CompositeMode) -> BlendMode {
    match mode {
        CompositeMode::Screen => BlendMode::Screen,
        CompositeMode::Overlay => BlendMode::Overlay,
        CompositeMode::Darken => BlendMode::Darken,
        CompositeMode::Lighten => BlendMode::Lighten,
        CompositeMode::ColorDodge => BlendMode::ColorDodge,
        CompositeMode::ColorBurn => BlendMode::ColorBurn,
        CompositeMode::HardLight => BlendMode::HardLight,
        CompositeMode::SoftLight => BlendMode::SoftLight,
        CompositeMode::Difference => BlendMode::Difference,
        CompositeMode::Exclusion => BlendMode::Exclusion,
        CompositeMode::Multiply => BlendMode::Multiply,
        CompositeMode::HslHue => BlendMode::Hue,
        CompositeMode::HslSaturation => BlendMode::Saturation,
        CompositeMode::HslColor => BlendMode::Color,
        CompositeMode::HslLuminosity => BlendMode::Luminosity,
        CompositeMode::Plus => BlendMode::PlusLighter,
        CompositeMode::Clear => BlendMode::Clear,
        CompositeMode::Src => BlendMode::Source,
        CompositeMode::Dest => BlendMode::Destination,
        CompositeMode::DestOver => BlendMode::DestOver,
        CompositeMode::SrcIn => BlendMode::SourceIn,
        CompositeMode::DestIn => BlendMode::DestIn,
        CompositeMode::SrcOut => BlendMode::SourceOut,
        CompositeMode::DestOut => BlendMode::DestOut,
        CompositeMode::SrcAtop => BlendMode::SourceAtop,
        CompositeMode::DestAtop => BlendMode::DestAtop,
        CompositeMode::Xor => BlendMode::Xor,
        _ => BlendMode::Normal,
    }
}

fn spread_of(extend: Extend) -> SpreadMode {
    match extend {
        Extend::Repeat => SpreadMode::Repeat,
        Extend::Reflect => SpreadMode::Reflect,
        _ => SpreadMode::Pad,
    }
}

fn scaled(mut color: Color, alpha: f32) -> Color {
    color.set_alpha(color.alpha() * alpha);
    color
}

fn intersection(a: Rect, b: Rect) -> Option<Rect> {
    Rect::from_ltrb(
        a.left().max(b.left()),
        a.top().max(b.top()),
        a.right().min(b.right()),
        a.bottom().min(b.bottom()),
    )
}

fn outset(rect: Rect, by: f32) -> Option<Rect> {
    Rect::from_ltrb(rect.left() - by, rect.top() - by, rect.right() + by, rect.bottom() + by)
}

fn from_matrix(m: skrifa::raw::types::Matrix<f32>) -> Transform {
    Transform::from_row(m.xx, m.yx, m.xy, m.yy, m.dx, m.dy)
}

fn filled(path: Path, paint: Paint) -> Node {
    Node::Path(PathNode {
        path,
        fill: Some(Fill {
            paint,
            opacity: 1.0,
            rule: FillRule::Winding,
        }),
        stroke: None,
        anti_alias: true,
        stroke_first: false,
        paint_box: None,
        pointer: crate::codecs::svg::tree::Hit::default(),
    })
}

impl Painter<'_> {
    fn top(&mut self) -> &mut Frame {
        self.frames.last_mut().expect("the root frame stays")
    }

    fn color(&self, index: u16, alpha: f32) -> Color {
        let (r, g, b, a) = if index == FOREGROUND_INDEX {
            return scaled(self.foreground, alpha);
        } else {
            match self.palette.get(usize::from(index)) {
                Some(c) => (c.red, c.green, c.blue, c.alpha),
                None => (0, 0, 0, u8::MAX),
            }
        };
        scaled(Color::from_rgba8(r, g, b, a), alpha)
    }

    fn stops(&self, stops: &[ColorStop]) -> Vec<(f32, Color)> {
        stops
            .iter()
            .map(|s| (s.offset, self.color(s.palette_index, s.alpha)))
            .collect()
    }

    fn gradient(&self, kind: GradientKind, stops: &[ColorStop], extend: Extend) -> Paint {
        let stops = self.stops(stops);
        let fallback = stops.first().map(|s| s.1);
        Paint::Gradient(
            Arc::new(Gradient {
                kind,
                bbox_units: false,
                transform: Transform::identity(),
                spread: spread_of(extend),
                linear_rgb: false,
                stops,
            }),
            fallback,
        )
    }

    fn push(&mut self, group: Group, reach: Option<Rect>) {
        let margin = self.top().margin;
        self.frames.push(Frame { group, reach, margin });
    }

    fn clipped(&mut self, path: Path) {
        let Frame { reach, margin, .. } = *self.top();
        let bounds = path.compute_tight_bounds().and_then(|b| outset(b, margin));
        let reach = reach.zip(bounds).and_then(|(a, b)| intersection(a, b));
        let mut group = Group::new(Transform::identity());
        let mut children = Group::new(Transform::identity());
        children.children.push(filled(path, Paint::Color(Color::BLACK)));
        group.clip = Some(Arc::new(ClipPath {
            transform: Transform::identity(),
            bbox_units: false,
            children,
            clip: None,
            rect: None,
        }));
        self.push(group, reach);
    }

    fn pop(&mut self) {
        if self.frames.len() > 1
            && let Some(frame) = self.frames.pop()
        {
            self.top().group.children.push(Node::Group(frame.group));
        }
    }
}

impl PaintSink for Painter<'_> {
    fn push_transform(&mut self, transform: skrifa::raw::types::Matrix<f32>) {
        let ts = from_matrix(transform);
        let inverse = ts.invert();
        let Frame { reach, margin, .. } = *self.top();
        let inside = |outer: Rect| inverse.and_then(|inverse| outer.transform(inverse));
        self.push(Group::new(ts), reach.and_then(inside));
        if let Some(scaled) = Rect::from_xywh(0.0, 0.0, margin, margin).and_then(inside) {
            self.top().margin = scaled.width().max(scaled.height());
        }
    }

    fn pop_transform(&mut self) {
        self.pop();
    }

    fn push_clip_glyph(&mut self, glyph: GlyphId) {
        let path = draw_outline(self.font, glyph.to_u32()).unwrap_or_else(Path::empty);
        self.clipped(path);
    }

    fn push_clip_box(&mut self, clip_box: skrifa::raw::types::BoundingBox<f32>) {
        let path = Rect::from_ltrb(clip_box.x_min, clip_box.y_min, clip_box.x_max, clip_box.y_max)
            .map_or_else(Path::empty, PathBuilder::from_rect);
        self.clipped(path);
    }

    fn pop_clip(&mut self) {
        self.pop();
    }

    fn fill(&mut self, brush: Brush<'_>) {
        let paint = match brush {
            Brush::Solid { palette_index, alpha } => Paint::Color(self.color(palette_index, alpha)),
            Brush::LinearGradient {
                p0,
                p1,
                color_stops,
                extend,
            } => self.gradient(
                GradientKind::Linear {
                    x1: p0.x,
                    y1: p0.y,
                    x2: p1.x,
                    y2: p1.y,
                },
                color_stops,
                extend,
            ),
            Brush::RadialGradient {
                c0,
                r0,
                c1,
                r1,
                color_stops,
                extend,
            } => self.gradient(
                GradientKind::Radial {
                    cx: c1.x,
                    cy: c1.y,
                    r: r1.max(0.0),
                    fx: c0.x,
                    fy: c0.y,
                    fr: r0.max(0.0),
                },
                color_stops,
                extend,
            ),
            Brush::SweepGradient {
                c0,
                start_angle,
                end_angle,
                color_stops,
                extend,
            } => self.gradient(
                GradientKind::Sweep {
                    cx: c0.x,
                    cy: c0.y,
                    start: start_angle,
                    end: end_angle,
                },
                color_stops,
                extend,
            ),
        };
        let Some(reach) = self.top().reach else { return };
        self.top()
            .group
            .children
            .push(filled(PathBuilder::from_rect(reach), paint));
    }

    fn push_layer(&mut self, composite_mode: CompositeMode) {
        let reach = self.top().reach;
        let mut group = Group::new(Transform::identity());
        group.isolate = true;
        group.blend = blend_of(composite_mode);
        self.push(group, reach);
    }

    fn pop_layer(&mut self) {
        self.pop();
    }
}
