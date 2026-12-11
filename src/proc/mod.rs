//! Image processing beyond the basic operations of [`crate::ops`]: morphology, geometric warps, connected components
//! and contours, drawing, edge and corner detection, Hough lines, template matching, distance transform, integral
//! images and thresholding. The names and ideas follow `imageproc`, the types are the crate's own [`Image`].
//!
//! Functions that analyse an image look at its luminance (BT.601 gray, any bit depth); "foreground" means a non-zero
//! sample. Masks come back as 8-bit gray images with 0 and 255.

mod binary;
mod components;
mod distance;
mod draw;
mod edges;
mod features;
mod geometry;
mod hough;
mod matching;
mod morphology;

pub use binary::{adaptive_threshold, otsu_level, threshold_otsu, threshold_value};
pub use components::{
    ComponentStats, Components, Connectivity, Contour, connected_components, convex_hull, find_contours,
};
pub use distance::{DistanceMap, IntegralImage, distance_transform};
pub use draw::Canvas;
pub use edges::canny;
pub use features::{Corner, fast_corners, harris_corners};
pub use geometry::{Interpolation, Projection, warp};
pub use hough::{HoughLine, hough_lines};
pub use matching::{ScoreMap, TemplateMethod, match_template};
pub use morphology::{Shape, black_hat, close, dilate, erode, morphological_gradient, open, top_hat};

use crate::{ColorType, Image, Result};

/// The luminance of an image as `u16` samples.
pub(crate) struct Gray {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u16>,
    pub max: u16,
}

impl Gray {
    pub fn of(image: &Image) -> Self {
        let gray = image.to_color(ColorType::Gray);
        Self {
            w: image.width() as usize,
            h: image.height() as usize,
            data: gray.samples_u16(),
            max: image.max_value(),
        }
    }

    pub fn at(&self, x: usize, y: usize) -> u16 {
        self.data[y * self.w + x]
    }

    /// Samples scaled to 0..=255 as floats.
    pub fn to_f32_255(&self) -> Vec<f32> {
        let scale = 255.0 / f32::from(self.max.max(1));
        self.data.iter().map(|&v| f32::from(v) * scale).collect()
    }
}

/// An 8-bit gray image with 255 where `on` is true.
pub(crate) fn mask_image(w: usize, h: usize, on: impl Iterator<Item = bool>) -> Result<Image> {
    Image::from_u8(
        w as u32,
        h as u32,
        ColorType::Gray,
        on.map(|b| if b { 255 } else { 0 }).collect(),
    )
}
