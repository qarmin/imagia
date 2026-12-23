//! The `image` element: raster pictures and nested SVG documents from `data:` URLs.

use alloc::sync::Arc;

use roxmltree::Node;

use super::{
    attr::{AspectRatio, ViewBox, parse_aspect_ratio},
    build::{Builder, Scope, XLINK_NS},
    raster::{FillRule, Filter, PathBuilder, Pixmap, Rect, Transform},
    refs::Slot,
    tree::{self, Fill, Group, Hit, ImagePaint, Paint, PathNode},
    units::{Axis, Viewport},
    viewbox,
};

const DATA_SCHEME: &str = "data:";
const BASE64_MARK: &str = ";base64";
/// Percentages in a glyph document refer to this (a typical em square).
const GLYPH_VIEWPORT: f64 = 1000.0;
const BASE64_PAD: u8 = b'=';

/// One decoded picture: its size and either pixels or a vector tree.
enum Source {
    Raster(Arc<Pixmap>),
    Vector(Box<tree::Tree>),
}

impl Source {
    fn size(&self) -> (f64, f64) {
        match self {
            Self::Raster(p) => (f64::from(p.width()), f64::from(p.height())),
            Self::Vector(t) => (t.width, t.height),
        }
    }
}

impl<'a> Builder<'a> {
    pub(super) fn image_element(&self, node: Node<'a, 'a>, scope: &Scope, out: &mut Vec<tree::Node>) {
        let Some(source) = raw_href(node)
            .and_then(|href| self.href_bytes(href))
            .and_then(|bytes| self.load(&bytes))
        else {
            return;
        };
        let (iw, ih) = source.size();
        let units = scope.units();
        let (x, y) = (
            units.attr_or(node, "x", Axis::X, 0.0),
            units.attr_or(node, "y", Axis::Y, 0.0),
        );
        let (width, height) = match (units.attr(node, "width", Axis::X), units.attr(node, "height", Axis::Y)) {
            (Some(w), Some(h)) => (w, h),
            (Some(w), None) => (w, w * ih / iw),
            (None, Some(h)) => (h * iw / ih, h),
            (None, None) => (iw, ih),
        };
        if !(width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite()) {
            return;
        }
        if !scope.style.visible {
            let area = Rect::from_xywh(x as f32, y as f32, width as f32, height as f32);
            out.extend(area.map(tree::Node::Unpainted));
            return;
        }
        let aspect = node
            .attribute("preserveAspectRatio")
            .and_then(parse_aspect_ratio)
            .unwrap_or_default();
        if let Some(group) = place(source, (x, y, width, height), aspect, scope.style.image_filter) {
            out.push(tree::Node::Group(group));
        }
    }

    /// The `feImage` primitive: a group in the user space of the subregion origin, or `None` for a transparent result.
    pub(super) fn fe_image_root(&mut self, fe: Node<'a, 'a>, scope: &Scope, size: (f32, f32)) -> Option<Group> {
        let link = super::build::href(fe).and_then(|id| self.ids.get(id).copied());
        if let Some(target) = link {
            return self.fe_image_target(fe, target, scope);
        }
        let source = raw_href(fe)
            .and_then(|href| self.href_bytes(href))
            .and_then(|bytes| self.load(&bytes))?;
        let aspect = fe
            .attribute("preserveAspectRatio")
            .and_then(parse_aspect_ratio)
            .unwrap_or_default();
        let filter = fe
            .ancestors()
            .find_map(|a| self.props(a).get("image-rendering").and_then(filter_of))
            .unwrap_or(Filter::Bicubic);
        let (width, height) = (f64::from(size.0), f64::from(size.1));
        let group = place(source, (0.0, 0.0, width, height), aspect, filter)?;
        let mut root = Group::new(Transform::identity());
        root.children.push(tree::Node::Group(group));
        Some(root)
    }

    /// The element with `id` (or the children of `root`) drawn on its own, like an SVG glyph of a font.
    pub(super) fn glyph_group(&mut self, root: Node<'a, 'a>, id: &str) -> Option<Group> {
        let viewport = Viewport {
            width: GLYPH_VIEWPORT,
            height: GLYPH_VIEWPORT,
        };
        let scope = Scope {
            style: super::style::Style::default(),
            viewport,
        };
        let mut group = Group::new(Transform::identity());
        match self.ids.get(id).copied() {
            Some(target) if target != root => {
                let inner = target
                    .parent_element()
                    .map_or_else(|| scope.clone(), |parent| self.ancestors_scope(parent, &scope));
                self.element(target, &inner, &mut group.children).ok()?;
            }
            _ => {
                let inner = self.ancestors_scope(root, &scope);
                self.children(root, &inner, &mut group.children).ok()?;
            }
        }
        (!group.children.is_empty()).then_some(group)
    }

    fn fe_image_target(&mut self, fe: Node<'a, 'a>, target: Node<'a, 'a>, scope: &Scope) -> Option<Group> {
        if self.fe_images.contains(&fe.id()) || self.cycle_cuts().contains(&(fe.id(), Slot::FeImage)) {
            return None;
        }
        let inner = target
            .parent_element()
            .map_or_else(|| scope.clone(), |parent| self.ancestors_scope(parent, scope));
        let mut root = Group::new(Transform::identity());
        self.fe_images.push(fe.id());
        let result = self.element(target, &inner, &mut root.children);
        self.fe_images.pop();
        result.ok()?;
        (!root.children.is_empty()).then_some(root)
    }

    fn href_bytes(&self, href: &str) -> Option<Vec<u8>> {
        decode_data_url(href)
            .or_else(|| {
                self.metrics
                    .options
                    .image_resolver
                    .as_ref()
                    .and_then(|r| r.resolve(href))
            })
            .or_else(|| self.base_dir.and_then(|base| super::resources::load(base, href)))
    }

    fn load(&self, bytes: &[u8]) -> Option<Source> {
        if super::looks_like_svg_bytes(bytes) {
            if !self.allow_svg_images {
                return None;
            }
            return super::parse_tree_without_images(bytes, self.font_set.clone())
                .ok()
                .map(|t| Source::Vector(Box::new(t)));
        }
        decode_raster(bytes).map(|pixmap| Source::Raster(Arc::new(pixmap)))
    }
}

/// A picture in any raster format of the crate as a premultiplied pixmap.
pub(super) fn decode_raster(bytes: &[u8]) -> Option<Pixmap> {
    let image = crate::Decode::new(bytes).run().ok()?;
    let mut pixmap = Pixmap::new(image.width(), image.height())?;
    let rgba = image.into_rgba8();
    for (dst, src) in pixmap
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(rgba.as_chunks::<4>().0)
    {
        let a = u16::from(src[3]);
        let scale = |c: u8| ((u16::from(c) * a + 127) / 255) as u8;
        dst.copy_from_slice(&[scale(src[0]), scale(src[1]), scale(src[2]), src[3]]);
    }
    Some(pixmap)
}

/// The picture laid into the viewport `(x, y, width, height)` by `preserveAspectRatio`.
fn place(
    source: Source,
    (x, y, width, height): (f64, f64, f64, f64),
    aspect: AspectRatio,
    filter: Filter,
) -> Option<Group> {
    let (iw, ih) = source.size();
    let placement = viewbox::transform(
        ViewBox {
            x: 0.0,
            y: 0.0,
            w: iw,
            h: ih,
        },
        aspect,
        width,
        height,
    )
    .post_translate(x as f32, y as f32);
    let raster = matches!(source, Source::Raster(_));
    let mut inner = Group::new(placement);
    match source {
        Source::Raster(pixmap) => {
            let rect = visible_part(placement, (x, y, width, height), (iw, ih))?;
            inner.children.push(tree::Node::Path(PathNode {
                path: PathBuilder::from_rect(rect),
                fill: Some(Fill {
                    paint: Paint::Image(Arc::new(ImagePaint { pixmap, filter })),
                    opacity: 1.0,
                    rule: FillRule::Winding,
                }),
                stroke: None,
                anti_alias: true,
                stroke_first: false,
                paint_box: None,
                pointer: Hit::default(),
            }));
        }
        Source::Vector(tree) => {
            inner.clip = Some(Arc::new(viewbox::rect_clip(0.0, 0.0, iw, ih)));
            inner.children.push(tree::Node::Group(tree.root));
        }
    }
    if aspect.slice && !raster {
        let mut outer = Group::new(Transform::identity());
        outer.clip = Some(Arc::new(viewbox::rect_clip(x, y, width, height)));
        outer.children.push(tree::Node::Group(inner));
        outer.bounds = Some(tree::Rect {
            x: x as f32,
            y: y as f32,
            width: width as f32,
            height: height as f32,
        });
        Some(outer)
    } else {
        Some(inner)
    }
}

/// The part of the picture inside the viewport, in picture pixels (a slice crops the picture).
fn visible_part(
    placement: Transform,
    (x, y, width, height): (f64, f64, f64, f64),
    (iw, ih): (f64, f64),
) -> Option<Rect> {
    let view = Rect::from_xywh(x as f32, y as f32, width as f32, height as f32)?.transform(placement.invert()?)?;
    Rect::from_ltrb(
        view.left().max(0.0),
        view.top().max(0.0),
        view.right().min(iw as f32),
        view.bottom().min(ih as f32),
    )
}

pub(super) fn filter_of(value: &str) -> Option<Filter> {
    match value {
        "optimizeQuality" | "high-quality" | "auto" => Some(Filter::Bicubic),
        "smooth" => Some(Filter::Bilinear),
        "optimizeSpeed" | "crisp-edges" | "pixelated" => Some(Filter::Nearest),
        _ => None,
    }
}

fn raw_href<'a>(node: Node<'a, 'a>) -> Option<&'a str> {
    let find = |namespace: Option<&str>| {
        node.attributes()
            .find(|a| a.name() == "href" && a.namespace() == namespace)
            .map(|a| a.value())
    };
    find(None).or_else(|| find(Some(XLINK_NS))).map(str::trim)
}

pub(super) fn decode_data_url(url: &str) -> Option<Vec<u8>> {
    let head = url.get(..DATA_SCHEME.len())?;
    if !head.eq_ignore_ascii_case(DATA_SCHEME) {
        return None;
    }
    let (meta, payload) = url.get(DATA_SCHEME.len()..)?.split_once(',')?;
    if meta.to_ascii_lowercase().ends_with(BASE64_MARK) {
        base64(payload)
    } else {
        Some(percent(payload))
    }
}

pub(super) fn percent(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| char::from(b).to_digit(16);
        match (
            bytes[i],
            bytes.get(i + 1).and_then(|b| hex(*b)),
            bytes.get(i + 2).and_then(|b| hex(*b)),
        ) {
            (b'%', Some(hi), Some(lo)) => {
                out.push((hi * 16 + lo) as u8);
                i += 3;
            }
            (b, ..) => {
                out.push(b);
                i += 1;
            }
        }
    }
    out
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for b in text.bytes() {
        let value = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            BASE64_PAD => break,
            _ if b.is_ascii_whitespace() => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}
