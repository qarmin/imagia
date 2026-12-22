//! Image processing beyond the basic operations of [`crate::ops`]: morphology, geometric warps, connected components
//! and contours, drawing, edge and corner detection, Hough lines, template matching, distance transform, integral
//! images, thresholding and comparison of two images. The names and ideas follow `imageproc`, the types are the crate's
//! own [`Image`].
//!
//! Functions that analyse an image look at its luminance (BT.601 gray, any bit depth); "foreground" means a non-zero
//! sample. [`compare`] and [`diff_image`] look at every sample, and have `_u8` forms for borrowed buffers. Masks come back as 8-bit gray images with 0 and 255.

mod bilateral;
mod binary;
mod brief;
mod compare;
mod components;
mod distance;
mod draw;
mod draw_aa;
mod edges;
mod features;
mod fill;
mod filters;
mod geometry;
mod hash;
mod hog;
mod hough;
mod lbp;
mod map;
mod matching;
mod matching_fft;
mod morphology;
mod orb;
mod peaks;
mod polygon;
mod rect;
mod rotate;
mod seam;
mod separable;
mod stats;
mod threshold;

pub use bilateral::{bilateral_filter, bilateral_filter_parallel};
pub use binary::{
    adaptive_threshold, adaptive_threshold_parallel, otsu_level, threshold_otsu, threshold_otsu_parallel,
    threshold_value, threshold_value_parallel,
};
pub use brief::{BriefOptions, brief_descriptors, descriptor_distance, match_descriptors};
pub use compare::{Comparison, compare, compare_u8, diff_image, write_diff_u8};
pub use components::{
    ComponentStats, Components, Connectivity, Contour, connected_components, convex_hull, find_contours,
    find_hole_contours,
};
pub use distance::{
    DistanceMap, IntegralImage, distance_transform, distance_transform_parallel, squared_distance_transform,
    squared_distance_transform_parallel,
};
pub use draw::Canvas;
pub use edges::{canny, canny_parallel};
pub use features::{Corner, fast_corners, fast_corners_parallel, harris_corners, harris_corners_parallel};
pub use fill::flood_fill;
pub use filters::{
    GradientKernel, Gradients, Plane, gradients, gradients_parallel, laplacian_filter, laplacian_filter_parallel,
    sharpen3x3, sharpen3x3_parallel, translate, translate_parallel,
};
pub use geometry::{Interpolation, Projection, warp, warp_parallel, warp_with, warp_with_parallel};
pub use hash::{average_hash, difference_hash, hash_distance, perceptual_hash};
pub use hog::{HaarKind, HogOptions, haar_feature, hog, hog_parallel};
pub use hough::{HoughLine, hough_lines};
pub use lbp::{lbp_histogram, lbp_histogram_parallel, local_binary_patterns, local_binary_patterns_parallel};
pub use map::{map_pixels, map_pixels_parallel, map_samples, map_samples_parallel, zip_samples, zip_samples_parallel};
pub use matching::{
    ScoreMap, TemplateMethod, match_template, match_template_parallel, match_template_with_mask,
    match_template_with_mask_parallel,
};
pub use matching_fft::match_template_fft;
pub use morphology::{
    Element, Norm, Shape, black_hat, black_hat_parallel, close, close_parallel, dilate, dilate_parallel, dilate_with,
    dilate_with_parallel, erode, erode_parallel, erode_with, erode_with_parallel, morphological_gradient,
    morphological_gradient_parallel, open, open_parallel, top_hat, top_hat_parallel,
};
pub use orb::{OrientedDescriptor, oriented_brief_descriptors};
pub use peaks::{Peak, local_maxima, suppress_non_maximum};
pub use polygon::{RotatedRect, arc_length, contour_area, min_area_rect};
pub use rect::{Point, Rect};
pub use rotate::{rotate_about_center_no_crop, rotate_about_center_no_crop_parallel};
pub use seam::{find_horizontal_seam, find_vertical_seam, remove_horizontal_seam, remove_vertical_seam, seam_carve};
pub use separable::{separable_filter, separable_filter_parallel};
pub use stats::{
    PixelDiff, cumulative_histogram, gaussian_noise, percentile, pixel_diffs, psnr, rmse, salt_and_pepper_noise,
    stretch_contrast, stretch_contrast_parallel,
};
pub use threshold::{
    ThresholdType, kapur_level, match_histogram, match_histogram_parallel, threshold, threshold_parallel,
};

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
