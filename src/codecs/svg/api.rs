use super::{DecodeOptions, parse_tree, raster::Transform, render, tree};
use crate::{ColorType, Error, Image, Limits, Pixels, Result};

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

    /// Draws the whole document stretched to fill `width` x `height` exactly.
    pub fn render_stretched(&self, width: u32, height: u32) -> Result<Image> {
        let (w, h) = self.size();
        let sx = width as f32 / w as f32;
        let sy = height as f32 / h as f32;
        self.render_with(width, height, [sx, 0.0, 0.0, sy, 0.0, 0.0])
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
}
