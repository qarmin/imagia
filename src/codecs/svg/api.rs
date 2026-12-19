use super::{DecodeOptions, parse_tree, raster::Transform, render, tree};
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

/// A parsed SVG document that can be drawn many times (at several sizes, with a transform) without parsing again.
///
/// Fonts, the dpi and the base directory are bound when it is parsed. It is not `Send`: the document keeps shared references.
pub struct SvgTree {
    tree: tree::Tree,
    limits: Limits,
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
        })
    }

    /// The intrinsic size in user units (pixels at the document dpi), not rounded.
    pub fn size(&self) -> (f64, f64) {
        (self.tree.width, self.tree.height)
    }

    /// Draws the document scaled by `transform` (SVG `matrix(a b c d e f)`: user units to output pixels) into a transparent picture of `width` x `height`; what falls outside is cut off.
    pub fn render_with(&self, width: u32, height: u32, transform: [f32; 6]) -> Result<Image> {
        if width == 0 || height == 0 {
            return Err(Error::InvalidArgument("empty svg canvas".into()));
        }
        if transform.iter().any(|v| !v.is_finite()) {
            return Err(Error::InvalidArgument("svg transform is not finite".into()));
        }
        self.limits.check(width, height, 4, 1)?;
        let [a, b, c, d, e, f] = transform;
        let canvas = render::render_with(
            &self.tree,
            width,
            height,
            Transform::from_row(a, b, c, d, e, f),
            self.limits.max_bytes,
        )?;
        Image::new(width, height, 8, ColorType::Rgba, Pixels::U8(canvas.into_straight()))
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
}
