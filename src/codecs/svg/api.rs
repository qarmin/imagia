use super::{
    DecodeOptions, parse_tree,
    raster::{self, Rect, Transform},
    recolor, render, tree,
};
use crate::{ColorType, Error, Image, Limits, Pixels, Result};

/// How [`SvgTree::render_fit`] places the document in the picture; all modes centre it and leave the rest transparent or cut it off.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SvgFit {
    /// The whole document, aspect ratio kept, as large as fits.
    Contain,
    /// Aspect ratio kept, as small as covers the picture.
    Cover,
    /// Fills the picture, aspect ratio not kept.
    Stretch,
    /// The width of the document matches the picture.
    Width,
    /// The height of the document matches the picture.
    Height,
    /// A fixed scale, 1.0 is the intrinsic size.
    Zoom(f32),
}

/// A rectangle in the user space of the document (pixels at the document dpi, before any render transform).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SvgBox {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl SvgBox {
    fn from_rect(r: Rect) -> Self {
        Self {
            x: r.x(),
            y: r.y(),
            width: r.width(),
            height: r.height(),
        }
    }
}

/// The cell of one laid out character: the box from `(0, -ascent)` to `(advance, descent)` under `transform`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SvgGlyphBox {
    /// The character; a ligature or a base with combining marks gives one cell per character that share the advance equally (not in vertical text).
    pub ch: char,
    /// Position of the character in the text of the element (white space as the layout collapsed it is not renumbered), in source order; the list is in layout order, so a right to left run has descending indices.
    pub index: usize,
    /// SVG `matrix(a b c d e f)` from the cell to the user space of the document: its origin is the start of the baseline, so a rotated or path text is rotated too.
    pub transform: [f32; 6],
    pub advance: f32,
    pub ascent: f32,
    pub descent: f32,
    /// The axis aligned box of the cell in user space.
    pub bounds: SvgBox,
}

/// An element with an `id` and where it is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct SvgElement {
    pub id: String,
    /// The object bounding box with the transforms of the element and its ancestors, without strokes; `None` for an element that draws nothing.
    pub bounds: Option<SvgBox>,
    /// The same with the reach of strokes and filter regions.
    pub stroke_bounds: Option<SvgBox>,
    /// The object bounding box in the element's own user space (its `transform` and those of its ancestors not applied), what `objectBoundingBox` units refer to.
    pub object_box: Option<SvgBox>,
}

/// A parsed SVG document that can be drawn many times (at several sizes, with a transform) without parsing again.
///
/// Fonts, the dpi and the base directory are bound when it is parsed. It is `Send` and `Sync`: parse once, draw from several threads.
pub struct SvgTree {
    tree: tree::Tree,
    limits: Limits,
    background: Option<[u8; 4]>,
    animation_end: Option<f64>,
}

impl std::fmt::Debug for SvgTree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SvgTree").field("size", &self.size()).finish()
    }
}

impl SvgTree {
    pub(crate) fn parse(bytes: &[u8], options: &DecodeOptions) -> Result<Self> {
        Ok(Self {
            tree: parse_tree(bytes, options)?,
            limits: options.limits,
            background: options.svg_metrics.options.background,
            animation_end: super::animation_duration(bytes),
        })
    }

    /// The time in seconds after which SMIL animations no longer change the picture (see [`crate::Decode::svg_time`]): `None` for a document without animation, infinite when one repeats or has no end.
    pub fn animation_duration(&self) -> Option<f64> {
        self.animation_end
    }

    /// The intrinsic size in user units (pixels at the document dpi), not rounded.
    pub fn size(&self) -> (f64, f64) {
        (self.tree.width, self.tree.height)
    }

    /// Draws the document scaled by `transform` (SVG `matrix(a b c d e f)`: user units to output pixels) into a transparent picture of `width` x `height`; what falls outside is cut off.
    pub fn render_with(&self, width: u32, height: u32, transform: [f32; 6]) -> Result<Image> {
        self.draw(width, height, transform, self.tree.root.blend, |ts, budget| {
            render::render_with(&self.tree, width, height, ts, budget)
        })
    }

    fn draw(
        &self,
        width: u32,
        height: u32,
        transform: [f32; 6],
        blend: raster::BlendMode,
        render: impl FnOnce(Transform, u64) -> Result<raster::Pixmap>,
    ) -> Result<Image> {
        if width == 0 || height == 0 {
            return Err(Error::InvalidArgument("empty svg canvas".into()));
        }
        if transform.iter().any(|v| !v.is_finite()) {
            return Err(Error::InvalidArgument("svg transform is not finite".into()));
        }
        self.limits.check(width, height, 4, 1)?;
        let [a, b, c, d, e, f] = transform;
        let mut canvas = render(Transform::from_row(a, b, c, d, e, f), self.limits.max_bytes)?;
        if let Some(background) = self.background {
            canvas.put_blended(background, blend);
        }
        Image::new(width, height, 8, ColorType::Rgba, Pixels::U8(canvas.into_straight()))
    }

    /// Draws the document like [`SvgTree::render_with`] into a tile of `width` x `height` and composites it (source over) onto an 8-bit RGBA `canvas` with the top left corner of the tile at (`x`, `y`); the part outside the canvas is dropped. Only the tile is allocated, so sprite sheets and tiled renders never need the whole picture of the document.
    pub fn render_onto(
        &self,
        canvas: &mut Image,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        transform: [f32; 6],
    ) -> Result<()> {
        let (canvas_w, canvas_h) = (canvas.width(), canvas.height());
        let channels = canvas.channels();
        if canvas.color() != ColorType::Rgba || canvas.bits() != 8 {
            return Err(Error::InvalidArgument("svg canvas must be 8-bit RGBA".into()));
        }
        let tile = self.render_with(width, height, transform)?;
        let tile = tile
            .as_u8()
            .ok_or_else(|| Error::InvalidArgument("svg tile is not 8-bit".into()))?;
        let pixels = canvas
            .as_u8_mut()
            .ok_or_else(|| Error::InvalidArgument("svg canvas must be 8-bit RGBA".into()))?;
        let (x, y) = (i64::from(x), i64::from(y));
        for row in 0..i64::from(height) {
            let cy = y + row;
            if cy < 0 || cy >= i64::from(canvas_h) {
                continue;
            }
            for col in 0..i64::from(width) {
                let cx = x + col;
                if cx < 0 || cx >= i64::from(canvas_w) {
                    continue;
                }
                let src = (row as usize * width as usize + col as usize) * channels;
                let dst = (cy as usize * canvas_w as usize + cx as usize) * channels;
                blend_over(&mut pixels[dst..dst + channels], &tile[src..src + channels]);
            }
        }
        Ok(())
    }

    /// The colours of fills and strokes (solid paints, gradient stops, pattern content; not clip paths, masks, filters or images) as straight RGBA, distinct, in order of first use. Stop opacity is the alpha; `fill-opacity` is not.
    pub fn colors(&self) -> Vec<[u8; 4]> {
        recolor::colors(&self.tree.root)
    }

    /// Draws the document like [`SvgTree::render_with`] with `map` applied to every colour of [`SvgTree::colors`] before it is painted (recolouring icons, dark mode, grayscale). Colours of filters, masks and clip paths are left as they are.
    pub fn render_recoloured(
        &self,
        width: u32,
        height: u32,
        transform: [f32; 6],
        map: impl Fn([u8; 4]) -> [u8; 4] + 'static,
    ) -> Result<Image> {
        let recolor: render::Recolor = std::sync::Arc::new(move |c| recolor::from_rgba8(map(recolor::to_rgba8(c))));
        self.draw(width, height, transform, self.tree.root.blend, |ts, budget| {
            render::render_group_recoloured(&self.tree.root, width, height, ts, budget, Some(recolor))
        })
    }

    /// Draws the document at its intrinsic size rounded up, like [`crate::Decode::run`].
    pub fn render(&self) -> Result<Image> {
        let (w, h) = self.size();
        self.render_with(
            (w.ceil() as u32).max(1),
            (h.ceil() as u32).max(1),
            [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        )
    }

    /// Draws the document into a picture of exactly `width` x `height` placed by `fit`.
    pub fn render_fit(&self, width: u32, height: u32, fit: SvgFit) -> Result<Image> {
        let (w, h) = self.size();
        let (ratio_x, ratio_y) = (f64::from(width) / w, f64::from(height) / h);
        let (sx, sy) = match fit {
            SvgFit::Contain => (ratio_x.min(ratio_y), ratio_x.min(ratio_y)),
            SvgFit::Cover => (ratio_x.max(ratio_y), ratio_x.max(ratio_y)),
            SvgFit::Stretch => (ratio_x, ratio_y),
            SvgFit::Width => (ratio_x, ratio_x),
            SvgFit::Height => (ratio_y, ratio_y),
            SvgFit::Zoom(zoom) => (f64::from(zoom), f64::from(zoom)),
        };
        let (tx, ty) = ((f64::from(width) - w * sx) / 2.0, (f64::from(height) - h * sy) / 2.0);
        self.render_with(width, height, [sx as f32, 0.0, 0.0, sy as f32, tx as f32, ty as f32])
    }

    /// The box of the geometry of everything the document draws, without strokes and filter regions (the object bounding box of the root); `None` for an empty document.
    pub fn object_bounds(&self) -> Option<SvgBox> {
        render::group_bounds(&self.tree.root, Transform::identity(), false).map(SvgBox::from_rect)
    }

    /// The box of everything the document draws (strokes and filter regions included), the "drawing area"; `None` for an empty document.
    pub fn drawing_box(&self) -> Option<SvgBox> {
        render::group_bounds(&self.tree.root, Transform::identity(), true).map(SvgBox::from_rect)
    }

    /// Every element with an `id`, in document order. Elements drawn through `use` and elements that draw nothing (`display: none`, empty groups, `defs`) are not listed.
    pub fn elements(&self) -> Vec<SvgElement> {
        let mut out = Vec::new();
        collect(&self.tree.root, Transform::identity(), &mut out);
        out
    }

    /// The element with an `id` that owns the topmost shape painted at the point (user space, like [`SvgElement::bounds`]), for hit testing. Fill and stroke geometry count (also transparent paint); clip paths, `pointer-events` and zero opacity are honoured, masks and filters are not.
    pub fn element_at(&self, x: f32, y: f32) -> Option<SvgElement> {
        let (group, parent) = super::hit::element_at(&self.tree.root, raster::Point::new(x, y))?;
        Some(describe(group, parent))
    }

    /// All elements with an `id` that are painted at the point, topmost first, with the same rules as [`SvgTree::element_at`].
    pub fn elements_at(&self, x: f32, y: f32) -> Vec<SvgElement> {
        super::hit::elements_at(&self.tree.root, raster::Point::new(x, y))
            .into_iter()
            .map(|(group, parent)| describe(group, parent))
            .collect()
    }

    /// Every filled or stroked path of the document in user space, in paint order, with `use`, transforms and markers resolved and text as glyph outlines (with the fonts of this tree), for export, hit tests of your own or a conversion to another vector format. Clip paths, masks, filters and blend modes are not applied.
    pub fn shapes(&self) -> Vec<super::shapes_api::SvgShape> {
        super::shapes_api::collect(&self.tree.root)
    }

    /// The character cells of the `text` elements inside the element with this `id` (the element itself when it is a `text`), in layout order grouped by span, with the fonts of this tree; invisible characters (`visibility`, clipped by `x`/`y` lists) are left out. `None` for an unknown id, empty when it holds no text.
    pub fn text_layout(&self, id: &str) -> Option<Vec<SvgGlyphBox>> {
        let (group, parent) = find(&self.tree.root, Transform::identity(), id)?;
        let mut out = Vec::new();
        collect_text(group, parent, &mut out);
        Some(out)
    }

    /// One box per line of the text of element `id`: the union of the bounds of the cells that share a baseline (same direction and distance from the origin), in layout order, for a selection or a caret per line. SVG text does not wrap, so lines come from absolute `x`/`y` on a `tspan` or `text`; on a curved path every cell is its own line.
    pub fn text_lines(&self, id: &str) -> Option<Vec<SvgBox>> {
        const TOLERANCE: f32 = 0.01;
        let mut lines: Vec<([f32; 3], Rect)> = Vec::new();
        for cell in self.text_layout(id)? {
            let [a, b, _, _, e, f] = cell.transform;
            let key = [a, b, a * f - b * e];
            let Some(bounds) = Rect::from_xywh(cell.bounds.x, cell.bounds.y, cell.bounds.width, cell.bounds.height)
            else {
                continue;
            };
            match lines
                .iter_mut()
                .find(|(k, _)| k.iter().zip(key).all(|(x, y)| (x - y).abs() <= TOLERANCE))
            {
                Some((_, rect)) => *rect = rect.union(&bounds),
                None => lines.push((key, bounds)),
            }
        }
        Some(lines.into_iter().map(|(_, r)| SvgBox::from_rect(r)).collect())
    }

    /// The index (see [`SvgGlyphBox::index`]) of the character cell of the text of element `id` that contains the point (user space), for a caret or a selection start; see [`SvgTree::text_caret_at`] for points between cells. `None` when no cell contains it.
    pub fn text_index_at(&self, id: &str, x: f32, y: f32) -> Option<usize> {
        let point = raster::Point::new(x, y);
        self.text_layout(id)?.into_iter().find_map(|cell| {
            let [a, b, c, d, e, f] = cell.transform;
            let local = Transform::from_row(a, b, c, d, e, f).invert()?.map(point);
            let inside =
                local.x >= 0.0 && local.x <= cell.advance && local.y >= -cell.ascent && local.y <= cell.descent;
            inside.then_some(cell.index)
        })
    }

    /// The caret position (a character index, `0` before the first character) nearest to the point (user space) in the text of element `id`: the cell with the smallest distance to the point is taken, and the caret goes after it when the point is in its right half (in the cell's own direction of writing, so also for rotated text) and before it otherwise. `None` when the element has no visible characters.
    pub fn text_caret_at(&self, id: &str, x: f32, y: f32) -> Option<usize> {
        let point = raster::Point::new(x, y);
        let cells = self.text_layout(id)?;
        let (cell, local) = cells
            .iter()
            .filter_map(|cell| {
                let [a, b, c, d, e, f] = cell.transform;
                let local = Transform::from_row(a, b, c, d, e, f).invert()?.map(point);
                let dx = (cell.advance.min(local.x.max(0.0)) - local.x).abs();
                let dy = ((-cell.ascent).max(local.y.min(cell.descent)) - local.y).abs();
                Some((dx.hypot(dy), cell, local))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, cell, local)| (cell, local))?;
        if local.x <= cell.advance / 2.0 {
            return Some(cell.index);
        }
        let next = cells.iter().map(|c| c.index).filter(|i| *i > cell.index).min();
        Some(next.unwrap_or(cell.index + 1))
    }

    /// The cells of the characters with an index in `range`, for drawing a selection.
    pub fn text_range(&self, id: &str, range: std::ops::Range<usize>) -> Option<Vec<SvgGlyphBox>> {
        Some(
            self.text_layout(id)?
                .into_iter()
                .filter(|c| range.contains(&c.index))
                .collect(),
        )
    }

    /// The first element with this `id`.
    pub fn element(&self, id: &str) -> Option<SvgElement> {
        let (group, parent) = find(&self.tree.root, Transform::identity(), id)?;
        Some(describe(group, parent))
    }

    /// Like [`SvgTree::render_element`] but the groups around the element keep their opacity, clip paths, masks, filters and blend modes (what a browser shows when the other children are hidden); `objectBoundingBox` units of those groups still refer to all their children.
    pub fn render_element_in_context(&self, id: &str, width: u32, height: u32, transform: [f32; 6]) -> Result<Image> {
        let mut chain = Vec::new();
        if !find_chain(&self.tree.root, id, &mut chain) {
            return Err(Error::InvalidArgument(format!("no svg element with id {id:?}")));
        }
        self.draw(width, height, transform, raster::BlendMode::Normal, |ts, budget| {
            render::render_group_focused(
                &self.tree.root,
                width,
                height,
                ts,
                budget,
                None,
                Some(render::Focus::new(chain)),
            )
        })
    }

    /// Draws only the element with this `id` (and its descendants), at the place and with the transforms it has in the document, then `transform` as in [`SvgTree::render_with`]. Opacity, clip paths and masks of its ancestors are not applied (see [`SvgTree::render_element_in_context`]).
    pub fn render_element(&self, id: &str, width: u32, height: u32, transform: [f32; 6]) -> Result<Image> {
        let (group, parent) = find(&self.tree.root, Transform::identity(), id)
            .ok_or_else(|| Error::InvalidArgument(format!("no svg element with id {id:?}")))?;
        self.draw(width, height, transform, raster::BlendMode::Normal, |ts, budget| {
            render::render_group(group, width, height, ts.pre_concat(parent), budget)
        })
    }
}

fn describe(group: &tree::Group, parent: Transform) -> SvgElement {
    let id = group.id.as_deref().unwrap_or_default().to_owned();
    SvgElement {
        id,
        bounds: render::group_bounds(group, parent, false).map(SvgBox::from_rect),
        stroke_bounds: render::group_bounds(group, parent, true).map(SvgBox::from_rect),
        object_box: render::object_bbox(&group.children).map(|b| SvgBox {
            x: b.x,
            y: b.y,
            width: b.width,
            height: b.height,
        }),
    }
}

fn child_groups(group: &tree::Group) -> impl Iterator<Item = &tree::Group> {
    group.children.iter().filter_map(|n| match n {
        tree::Node::Group(g) => Some(g),
        tree::Node::Path(_) => None,
    })
}

fn collect(group: &tree::Group, parent: Transform, out: &mut Vec<SvgElement>) {
    let own = parent.pre_concat(group.transform);
    for child in child_groups(group) {
        if child.id.is_some() && render::group_bounds(child, own, true).is_some() {
            out.push(describe(child, own));
        }
        collect(child, own, out);
    }
}

fn find<'t>(group: &'t tree::Group, parent: Transform, id: &str) -> Option<(&'t tree::Group, Transform)> {
    let own = parent.pre_concat(group.transform);
    for child in child_groups(group) {
        if child.id.as_deref() == Some(id) {
            return Some((child, own));
        }
        if let Some(found) = find(child, own, id) {
            return Some(found);
        }
    }
    None
}

fn blend_over(dst: &mut [u8], src: &[u8]) {
    const MAX: u32 = 255;
    let (sa, da) = (u32::from(src[3]), u32::from(dst[3]));
    if sa == MAX || da == 0 {
        dst.copy_from_slice(src);
        return;
    }
    if sa == 0 {
        return;
    }
    let out_a = sa * MAX + da * (MAX - sa);
    for i in 0..3 {
        let value = (u32::from(src[i]) * sa * MAX + u32::from(dst[i]) * da * (MAX - sa) + out_a / 2) / out_a;
        dst[i] = value.min(MAX) as u8;
    }
    dst[3] = ((out_a + MAX / 2) / MAX) as u8;
}

fn collect_text(group: &tree::Group, parent: Transform, out: &mut Vec<SvgGlyphBox>) {
    let own = parent.pre_concat(group.transform);
    for cell in group.text.iter().flat_map(|cells| cells.iter()) {
        let transform = own.pre_concat(cell.transform);
        let rect = Rect::from_xywh(0.0, -cell.ascent, cell.advance, cell.ascent + cell.descent)
            .and_then(|r| r.transform(transform));
        let (a, b, c, d, e, f) = (
            transform.sx,
            transform.ky,
            transform.kx,
            transform.sy,
            transform.tx,
            transform.ty,
        );
        out.push(SvgGlyphBox {
            ch: cell.ch,
            index: cell.index,
            transform: [a, b, c, d, e, f],
            advance: cell.advance,
            ascent: cell.ascent,
            descent: cell.descent,
            bounds: rect.map_or(
                SvgBox {
                    x: e,
                    y: f,
                    width: 0.0,
                    height: 0.0,
                },
                SvgBox::from_rect,
            ),
        });
    }
    for child in child_groups(group) {
        collect_text(child, own, out);
    }
}

fn find_chain(group: &tree::Group, id: &str, chain: &mut Vec<*const tree::Group>) -> bool {
    for child in child_groups(group) {
        chain.push(std::ptr::from_ref(child));
        if child.id.as_deref() == Some(id) || find_chain(child, id, chain) {
            return true;
        }
        chain.pop();
    }
    false
}
