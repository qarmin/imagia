use core::f32::consts::PI;

use super::Gray;
use crate::{Error, Image, Result};

const L2_HYS_CLIP: f32 = 0.2;
const NORM_EPSILON: f32 = 1e-6;

/// Parameters of [`hog`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HogOptions {
    /// Side of a square cell in pixels.
    pub cell_size: usize,
    /// Side of a normalisation block in cells (blocks slide by one cell).
    pub block_cells: usize,
    /// Orientation bins per cell.
    pub bins: usize,
    /// Use the full 0..360 degree range instead of unsigned gradients (0..180).
    pub signed: bool,
}

impl Default for HogOptions {
    fn default() -> Self {
        Self {
            cell_size: 8,
            block_cells: 2,
            bins: 9,
            signed: false,
        }
    }
}

fn cell_histograms(gray: &Gray, options: &HogOptions, cells_x: usize, cells_y: usize, threads: usize) -> Vec<f32> {
    let values = gray.to_f32_255();
    let span = if options.signed { 2.0 * PI } else { PI };
    let bin_width = span / options.bins as f32;
    let at = |x: isize, y: isize| {
        let xx = x.clamp(0, gray.w as isize - 1) as usize;
        let yy = y.clamp(0, gray.h as isize - 1) as usize;
        values[yy * gray.w + xx]
    };
    let cell_rows: Vec<usize> = (0..cells_y).collect();
    let per_row = crate::threading::map_parallel(&cell_rows, threads, |&cell_y| {
        let mut hist = vec![0.0_f32; cells_x * options.bins];
        for y in cell_y * options.cell_size..(cell_y + 1) * options.cell_size {
            for x in 0..cells_x * options.cell_size {
                let (xi, yi) = (x as isize, y as isize);
                let gx = at(xi + 1, yi) - at(xi - 1, yi);
                let gy = at(xi, yi + 1) - at(xi, yi - 1);
                let magnitude = gx.hypot(gy);
                let angle = gy.atan2(gx).rem_euclid(2.0 * PI) % span;
                let position = angle / bin_width - 0.5;
                let low = position.floor();
                let weight_high = position - low;
                let low_bin = (low as isize).rem_euclid(options.bins as isize) as usize;
                let high_bin = (low_bin + 1) % options.bins;
                let base = (x / options.cell_size) * options.bins;
                hist[base + low_bin] += magnitude * (1.0 - weight_high);
                hist[base + high_bin] += magnitude * weight_high;
            }
        }
        hist
    });
    per_row.concat()
}

fn l2_normalise(block: &mut [f32]) {
    let norm = block.iter().map(|v| v * v).sum::<f32>().sqrt() + NORM_EPSILON;
    for v in block.iter_mut() {
        *v /= norm;
    }
}

/// Histogram of oriented gradients descriptor of the luminance: per-cell orientation histograms (magnitude weighted, linearly shared between neighbouring bins, central differences with replicated edges) grouped in overlapping blocks normalised with L2-Hys. Pixels beyond the last whole cell are ignored. The result is block by block (row-major), cell by cell, bin by bin.
pub fn hog(image: &Image, options: &HogOptions) -> Result<Vec<f32>> {
    hog_parallel(image, options, 1)
}

/// [`hog`] with the cell histograms computed on `threads` threads (same result).
pub fn hog_parallel(image: &Image, options: &HogOptions, threads: usize) -> Result<Vec<f32>> {
    if options.cell_size == 0 || options.block_cells == 0 || options.bins == 0 {
        return Err(Error::InvalidArgument(
            "hog: cell_size, block_cells and bins must be positive".into(),
        ));
    }
    let gray = Gray::of(image);
    let (cells_x, cells_y) = (gray.w / options.cell_size, gray.h / options.cell_size);
    if cells_x < options.block_cells || cells_y < options.block_cells {
        return Err(Error::InvalidArgument("hog: image smaller than one block".into()));
    }
    let hist = cell_histograms(&gray, options, cells_x, cells_y, threads);
    let block_len = options.block_cells * options.block_cells * options.bins;
    let mut out =
        Vec::with_capacity((cells_x - options.block_cells + 1) * (cells_y - options.block_cells + 1) * block_len);
    for by in 0..=cells_y - options.block_cells {
        for bx in 0..=cells_x - options.block_cells {
            let mut block = Vec::with_capacity(block_len);
            for cy in by..by + options.block_cells {
                let start = (cy * cells_x + bx) * options.bins;
                block.extend_from_slice(&hist[start..start + options.block_cells * options.bins]);
            }
            l2_normalise(&mut block);
            for v in &mut block {
                *v = v.min(L2_HYS_CLIP);
            }
            l2_normalise(&mut block);
            out.extend(block);
        }
    }
    Ok(out)
}

/// Kind of a Haar-like rectangle feature (see [`haar_feature`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HaarKind {
    /// Left half minus right half.
    TwoHorizontal,
    /// Top half minus bottom half.
    TwoVertical,
    /// Outer thirds minus the middle third, left to right.
    ThreeHorizontal,
    /// Outer thirds minus the middle third, top to bottom.
    ThreeVertical,
    /// Diagonal quadrants (top left and bottom right) minus the other two.
    Four,
}

/// Value of a Haar-like feature on the `w` x `h` rectangle at (`x`, `y`) of an integral image (white region sum minus black region sum). The width (and height) must be divisible by the number of parts the kind needs, otherwise the remainder is ignored.
pub fn haar_feature(integral: &super::IntegralImage, kind: HaarKind, x: usize, y: usize, w: usize, h: usize) -> i64 {
    let sum = |rx: usize, ry: usize, rw: usize, rh: usize| integral.sum(rx, ry, rw, rh) as i64;
    match kind {
        HaarKind::TwoHorizontal => {
            let half = w / 2;
            sum(x, y, half, h) - sum(x + half, y, half, h)
        }
        HaarKind::TwoVertical => {
            let half = h / 2;
            sum(x, y, w, half) - sum(x, y + half, w, half)
        }
        HaarKind::ThreeHorizontal => {
            let third = w / 3;
            sum(x, y, third, h) - sum(x + third, y, third, h) + sum(x + 2 * third, y, third, h)
        }
        HaarKind::ThreeVertical => {
            let third = h / 3;
            sum(x, y, w, third) - sum(x, y + third, w, third) + sum(x, y + 2 * third, w, third)
        }
        HaarKind::Four => {
            let (hw, hh) = (w / 2, h / 2);
            sum(x, y, hw, hh) + sum(x + hw, y + hh, hw, hh) - sum(x + hw, y, hw, hh) - sum(x, y + hh, hw, hh)
        }
    }
}
