//! SVG: an own interpreter of the static subset (shapes, paths, gradients, clip paths, masks, `use`, CSS) that
//! renders to RGBA8. Only XML and CSS parsing are crates; the attribute grammar (`attr/`), the path data, what the file
//! means (the render tree in `tree.rs`) and the 2D rasteriser are ours. Text is laid out in `text/` (fonts from `fontdb`, `HarfRust` shaping, skrifa outlines).

mod api;
mod attr;
mod build;
mod css;
mod css_animation;
mod css_calc;
mod css_geometry;
mod css_initial;
mod css_media;
mod css_shape;
mod css_var;
mod css_words;
mod filter;
mod fit;
mod font_shorthand;
mod hit;
mod image;
mod linear_rgb;
mod marker_angles;
mod markers;
mod options;
mod pathdata;
mod pictures;
mod props;
mod raster;
mod recolor;
mod refs;
mod render;
mod render_filter;
pub(crate) mod resources;
mod shapes;
mod shapes_api;
mod smil;
mod style;
mod text;
mod transform_box;
mod tree;
mod units;
pub(crate) use units::Metrics;
mod viewbox;
mod xml_element;

pub use api::{SvgBox, SvgElement, SvgFit, SvgGlyphBox, SvgTree};
pub use options::{SvgOptions, SvgResolver};
use roxmltree::{Document, ParsingOptions};
pub use shapes_api::{SvgPaint, SvgSegment, SvgShape};
pub use text::SvgFonts;

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

pub(super) const CODEC: &str = "svg";
const MAX_XML_NODES: u32 = 1 << 22;
const UTF8_BOM: &str = "\u{feff}";

const DETECT_HEAD: usize = 4096;
const MAX_INFLATED: usize = 1 << 27;

pub(crate) fn looks_like_svgz(bytes: &[u8]) -> bool {
    super::gzip::has_magic(bytes)
        && super::gzip::gunzip_prefix(bytes, DETECT_HEAD).is_some_and(|head| crate::format::looks_like_svg(&head))
}

fn with_document<T>(bytes: &[u8], f: impl FnOnce(&Document, roxmltree::Node) -> Result<T>) -> Result<T> {
    if super::gzip::has_magic(bytes) {
        let inflated = super::gzip::gunzip(bytes, MAX_INFLATED).map_err(|why| Error::corrupt(CODEC, why))?;
        return parse_text(&inflated, f);
    }
    parse_text(bytes, f)
}

fn parse_text<T>(bytes: &[u8], f: impl FnOnce(&Document, roxmltree::Node) -> Result<T>) -> Result<T> {
    let text = core::str::from_utf8(bytes).map_err(|_| Error::corrupt(CODEC, "not UTF-8 text"))?;
    let text = text.strip_prefix(UTF8_BOM).unwrap_or(text);
    let options = ParsingOptions {
        allow_dtd: true,
        nodes_limit: MAX_XML_NODES,
        ..ParsingOptions::default()
    };
    let doc = Document::parse_with_options(text, options).map_err(|e| Error::corrupt(CODEC, e))?;
    let root = doc.root_element();
    if build::Tag::of(root) != build::Tag::Svg {
        return Err(Error::corrupt(CODEC, "root element is not svg"));
    }
    f(&doc, root)
}

fn parse_tree(bytes: &[u8], options: &DecodeOptions) -> Result<tree::Tree> {
    with_document(bytes, |doc, root| {
        let time = options.svg_metrics.time;
        if let Some(xml) = time.and_then(|t| smil::animated_source(doc, t)) {
            return parse_text(xml.as_bytes(), |doc, root| build_with_css_geometry(doc, root, options));
        }
        build_with_css_geometry(doc, root, options)
    })
}

fn build_with_css_geometry(doc: &Document, root: roxmltree::Node, options: &DecodeOptions) -> Result<tree::Tree> {
    match css_geometry::rewritten(doc, options) {
        Some(xml) => parse_text(xml.as_bytes(), |doc, root| build_tree(doc, root, options)),
        None => build_tree(doc, root, options),
    }
}

fn build_tree(doc: &Document, root: roxmltree::Node, options: &DecodeOptions) -> Result<tree::Tree> {
    let mut builder = build::Builder::new(doc);
    builder.font_set = options.svg_fonts.cloned();
    builder.base_dir = options.svg_base_dir;
    builder.metrics = options.svg_metrics;
    builder.apply_limits(options.svg_metrics.options, options.limits);
    if let Some(css) = &options.svg_metrics.options.stylesheet {
        builder.sheet.parse_more(css);
    }
    builder.root(root)
}

/// See [`crate::SvgTree::animation_duration`].
fn animation_duration(bytes: &[u8]) -> Option<f64> {
    with_document(bytes, |doc, root| {
        let sheet = props::parse_stylesheets(root);
        let css = doc
            .descendants()
            .filter(roxmltree::Node::is_element)
            .filter_map(|node| props::collect(node, &sheet, None).animation_end(&sheet))
            .reduce(f64::max);
        Ok(match (smil::end_time(doc), css) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        })
    })
    .ok()
    .flatten()
}

/// A document used as an `image` of `outer`: it cannot embed SVG images itself, so nesting is bounded.
fn parse_embedded_tree(bytes: &[u8], outer: &mut build::Builder) -> Result<tree::Tree> {
    with_document(bytes, |doc, root| {
        let mut builder = build::Builder::new(doc);
        builder.font_set.clone_from(&outer.font_set);
        builder.allow_svg_images = false;
        outer.share_limits(&mut builder);
        let tree = builder.root(root);
        outer.share_limits(&mut builder);
        tree
    })
}

/// The element `glyph<id>` (or the whole document without one) of an SVG-in-OpenType document as a group in font
/// units, y down.
fn glyph_group(bytes: &[u8], glyph: u32, budget: &mut pictures::Budget) -> Option<tree::Group> {
    with_document(bytes, |doc, root| {
        let mut builder = build::Builder::new(doc);
        builder.allow_svg_images = false;
        core::mem::swap(budget, &mut builder.pictures.budget);
        let group = builder.glyph_group(root, &format!("glyph{glyph}"));
        core::mem::swap(budget, &mut builder.pictures.budget);
        Ok(group)
    })
    .ok()
    .flatten()
}

fn looks_like_svg_bytes(bytes: &[u8]) -> bool {
    looks_like_svgz(bytes) || crate::format::looks_like_svg(bytes)
}

/// The pixel size of the picture: the intrinsic size rounded up, shrunk by the scale or fitted into the requested box.
fn output_size(width: f64, height: f64, options: &DecodeOptions) -> (u32, u32) {
    let ceil = |v: f64| (v.ceil() as u32).max(1);
    if let Some((box_w, box_h)) = options.render_size {
        let (box_w, box_h) = (f64::from(box_w.max(1)), f64::from(box_h.max(1)));
        // resvg fits the box on the intrinsic size rounded to whole pixels
        let (width, height) = (width.round().max(1.0), height.round().max(1.0));
        return if box_w / width <= box_h / height {
            (box_w as u32, ceil(height * box_w / width))
        } else {
            (ceil(width * box_h / height), box_h as u32)
        };
    }
    (options.scale.scaled(ceil(width)), options.scale.scaled(ceil(height)))
}

pub(crate) fn info(bytes: &[u8], options: &DecodeOptions) -> Result<(u32, u32)> {
    let stated = with_document(bytes, |doc, root| Ok(build::Builder::new(doc).stated_size(root)))?;
    if let Some((width, height)) = stated {
        Ok(output_size(width, height, options))
    } else {
        let tree = parse_tree(bytes, options)?;
        Ok(output_size(tree.width, tree.height, options))
    }
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let tree = parse_tree(bytes, options)?;
    let (width, height) = output_size(tree.width, tree.height, options);
    options.limits.check(width, height, 4, 1)?;
    let scale = if options.render_size.is_some() {
        (width as f32 / tree.width as f32, height as f32 / tree.height as f32)
    } else {
        let ratio = options.scale.ratio();
        (ratio, ratio)
    };
    let mut canvas = render::render(&tree, width, height, scale, options.limits.max_bytes)?;
    if let Some(background) = options.svg_metrics.options.background {
        canvas.put_blended(background, tree.root.blend);
    }
    let rgba = canvas.into_straight();
    Image::new(width, height, 8, ColorType::Rgba, Pixels::U8(rgba))
}
