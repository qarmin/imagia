//! SVG `text`: the content is laid out with fonts (shaping, spacing, anchors, baselines, decorations, text on a path)
//! and turned into filled and stroked paths of glyph outlines, like resvg does.

mod chunks;
mod colr;
mod decoration;
mod features;
mod font_face;
mod fonts;
mod layout;
mod model;
mod path_flow;
mod resolve;
mod shape;
mod source;
mod spec;
mod transform;
mod woff;

use alloc::sync::Arc;

pub(super) use font_face::from_sheet as font_faces;
pub use fonts::{FontCache, GlyphBitmap, SvgFonts};
use layout::LaidSpan;
use model::{Line, SpanStyle};
use roxmltree::Node;
use source::TextTree;

use super::{
    build::{Builder, Scope},
    props::Props,
    raster::{Color, FillRule, Filter, Path, PathBuilder, Rect, Transform},
    shapes,
    tree::{self, Group, PathNode},
};
use crate::{Error, Result};

/// Characters of all `text` elements of one document.
pub(super) const MAX_CHARS: usize = 1 << 20;

impl<'a> Builder<'a> {
    pub(super) fn text_element(
        &mut self,
        node: Node<'a, 'a>,
        _props: &Props<'a>,
        scope: &Scope,
        group: &mut Group,
    ) -> Result<()> {
        let ids = |id: &str| self.ids.get(id).copied();
        let white_space = |n: Node| {
            super::props::collect(n, &self.sheet, None)
                .get("white-space")
                .map(str::to_owned)
        };
        let tree = TextTree::new(node, &ids, &white_space);
        let chars = tree.char_count(0);
        self.text_chars_left = self.text_chars_left.checked_sub(chars).ok_or(Error::LimitExceeded {
            what: "svg text characters",
            value: self.max_text_chars as u64,
            limit: self.max_text_chars as u64,
        })?;
        let layout = self.text_layout(node, scope, &tree)?;
        if layout.chunks.is_empty() {
            return Ok(());
        }
        let mut cache = self
            .font_cache
            .take()
            .unwrap_or_else(|| FontCache::new(self.font_set.clone().unwrap_or_default()));
        let laid = layout::layout_text(&layout, &mut cache);
        let Some(bbox) = laid.bbox.filter(|b| b.width() > 0.0 && b.height() > 0.0) else {
            self.font_cache = Some(cache);
            return Ok(());
        };
        let mut inner = Group::new(super::raster::Transform::identity());
        inner.object_box = Some(tree::Rect {
            x: bbox.x(),
            y: bbox.y(),
            width: bbox.width(),
            height: bbox.height(),
        });
        inner.text = Some(Arc::new(laid.clusters));
        for span in &laid.spans {
            emit_span(
                span,
                &mut cache,
                bbox,
                layout.anti_alias,
                &mut self.segments_left,
                &mut inner.children,
            )?;
        }
        self.font_cache = Some(cache);
        group.children.push(if inner.children.is_empty() {
            tree::Node::Unpainted(bbox)
        } else {
            tree::Node::Group(inner)
        });
        Ok(())
    }
}

fn emit_span(
    span: &LaidSpan,
    fonts: &mut FontCache,
    bbox: Rect,
    anti_alias: bool,
    segments_left: &mut usize,
    out: &mut Vec<tree::Node>,
) -> Result<()> {
    let style = &span.style;
    if !style.visible {
        return Ok(());
    }
    let line_node = |line: Line, path: &Option<Path>| {
        let (path, decoration) = (path.as_ref()?, style.decoration(line)?);
        Some(tree::Node::Path(PathNode {
            path: path.clone(),
            fill: decoration.fill.clone(),
            stroke: decoration.stroke.clone(),
            anti_alias,
            stroke_first: decoration.stroke_first,
            paint_box: Some(bbox),
            pointer: crate::codecs::svg::tree::Hit::default(),
        }))
    };
    out.extend(line_node(Line::Overline, &span.overline));
    out.extend(line_node(Line::Underline, &span.underline));
    let variations = shape::variations_for(style);
    let mut outline = Path::empty();
    let flush = |outline: &mut Path, out: &mut Vec<tree::Node>| {
        if !outline.is_empty() && (style.fill.is_some() || style.stroke.is_some()) {
            out.push(tree::Node::Path(PathNode {
                path: core::mem::replace(outline, Path::empty()),
                fill: style.fill.clone(),
                stroke: style.stroke.clone(),
                anti_alias,
                stroke_first: style.stroke_first,
                paint_box: Some(bbox),
                pointer: crate::codecs::svg::tree::Hit::default(),
            }));
        }
        *outline = Path::empty();
    };
    for glyph in &span.glyphs {
        if let Some(group) = color_glyph(fonts, glyph, &variations, style) {
            flush(&mut outline, out);
            out.push(tree::Node::Group(group));
            continue;
        }
        if let Some(bitmap) = fonts.bitmap(glyph.font.id, &variations, glyph.id) {
            flush(&mut outline, out);
            out.push(tree::Node::Group(bitmap_group(&bitmap, glyph.transform)));
            continue;
        }
        if let Some(group) = svg_glyph_group(fonts, glyph, &variations) {
            flush(&mut outline, out);
            out.push(tree::Node::Group(group));
            continue;
        }
        if let Some(path) = fonts
            .outline(glyph.font.id, &variations, glyph.id)
            .and_then(|p| p.transform(glyph.transform))
        {
            shapes::spend(segments_left, path.len())?;
            outline.extend(&path);
        }
    }
    flush(&mut outline, out);
    out.extend(line_node(Line::LineThrough, &span.line_through));
    Ok(())
}

/// The picture of a glyph as a rectangle with an image fill, placed in the font units of the glyph.
fn bitmap_group(bitmap: &GlyphBitmap, glyph: Transform) -> Group {
    let (width, height) = (bitmap.pixmap.width() as f32, bitmap.pixmap.height() as f32);
    let size = bitmap.pixel_size;
    let to_font = Transform::from_row(
        size,
        0.0,
        0.0,
        -size,
        bitmap.left * size,
        (bitmap.bottom + height) * size,
    );
    let mut group = Group::new(glyph.pre_concat(to_font));
    if let Some(rect) = Rect::from_xywh(0.0, 0.0, width, height) {
        group.children.push(tree::Node::Path(PathNode {
            path: PathBuilder::from_rect(rect),
            fill: Some(tree::Fill {
                paint: tree::Paint::Image(Arc::new(tree::ImagePaint {
                    pixmap: bitmap.pixmap.clone(),
                    filter: Filter::Bicubic,
                })),
                opacity: 1.0,
                rule: FillRule::Winding,
            }),
            stroke: None,
            anti_alias: true,
            stroke_first: false,
            paint_box: None,
            pointer: crate::codecs::svg::tree::Hit::default(),
        }));
    }
    group
}

fn svg_glyph_group(
    fonts: &mut FontCache,
    glyph: &layout::DrawnGlyph,
    variations: &[spec::VariationSetting],
) -> Option<Group> {
    let document = fonts.svg_document(glyph.font.id, variations, glyph.id)?;
    let mut group = super::glyph_group(&document, glyph.id, &mut fonts.pictures)?;
    group.transform = glyph.transform.pre_concat(Transform::from_scale(1.0, -1.0));
    Some(group)
}

fn color_glyph(
    fonts: &mut FontCache,
    glyph: &layout::DrawnGlyph,
    variations: &[spec::VariationSetting],
    style: &SpanStyle,
) -> Option<Group> {
    let foreground = match style.fill.as_ref().map(|f| &f.paint) {
        Some(tree::Paint::Color(color)) => *color,
        _ => Color::BLACK,
    };
    let instance = fonts.instance(glyph.font.id, variations).filter(|i| i.colorful)?;
    let mut group = colr::color_glyph_group(&instance.font, glyph.id, foreground)?;
    group.transform = glyph.transform;
    Some(group)
}
