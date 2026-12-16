use super::Gray;
use crate::{ColorType, Error, Image, Result};

const SHARPEN_3X3: [f32; 9] = [0.0, -1.0, 0.0, -1.0, 5.0, -1.0, 0.0, -1.0, 0.0];
const LAPLACIAN_3X3: [f32; 9] = [0.0, 1.0, 0.0, 1.0, -4.0, 1.0, 0.0, 1.0, 0.0];

/// A plane of signed values, one per pixel, in units of the image's samples.
#[derive(Debug, Clone, PartialEq)]
pub struct Plane {
    pub width: u32,
    pub height: u32,
    pub data: Vec<f32>,
}

impl Plane {
    /// The absolute values clamped to the range of `bits` as a gray image.
    pub fn abs_to_image(&self, bits: u8) -> Result<Image> {
        let max = f32::from(crate::image::max_value(bits));
        let samples = self.data.iter().map(|v| v.abs().round().min(max) as u16).collect();
        Image::from_samples(self.width, self.height, bits, ColorType::Gray, samples)
    }
}

/// The 3x3 gradient operators of [`gradients`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GradientKernel {
    Sobel,
    Scharr,
    Prewitt,
}

impl GradientKernel {
    const fn smoothing(self) -> [f32; 3] {
        match self {
            Self::Sobel => [1.0, 2.0, 1.0],
            Self::Scharr => [3.0, 10.0, 3.0],
            Self::Prewitt => [1.0, 1.0, 1.0],
        }
    }
}

/// Horizontal and vertical gradients of the luminance (not normalised: a step of `d` gives `d` times the sum of the
/// smoothing weights, 4 for Sobel and 16 for Scharr), edge pixels replicated.
#[derive(Debug, Clone, PartialEq)]
pub struct Gradients {
    pub gx: Plane,
    pub gy: Plane,
}

impl Gradients {
    pub fn magnitude(&self) -> Plane {
        Plane {
            width: self.gx.width,
            height: self.gx.height,
            data: self
                .gx
                .data
                .iter()
                .zip(&self.gy.data)
                .map(|(a, b)| a.hypot(*b))
                .collect(),
        }
    }
}

pub fn gradients(image: &Image, kernel: GradientKernel) -> Gradients {
    gradients_parallel(image, kernel, 1)
}

/// [`gradients`] with the rows spread over `threads` threads (same result).
pub fn gradients_parallel(image: &Image, kernel: GradientKernel, threads: usize) -> Gradients {
    let gray = Gray::of(image);
    let (w, h) = (gray.w, gray.h);
    let weights = kernel.smoothing();
    let at = |x: isize, y: isize| {
        f32::from(gray.at(x.clamp(0, w as isize - 1) as usize, y.clamp(0, h as isize - 1) as usize))
    };
    let rows: Vec<isize> = (0..h as isize).collect();
    let lines: Vec<Vec<(f32, f32)>> = crate::threading::map_parallel(&rows, threads, |&y| {
        (0..w as isize)
            .map(|x| {
                let (mut sx, mut sy) = (0.0, 0.0);
                for (k, weight) in weights.iter().enumerate() {
                    let o = k as isize - 1;
                    sx += weight * (at(x + 1, y + o) - at(x - 1, y + o));
                    sy += weight * (at(x + o, y + 1) - at(x + o, y - 1));
                }
                (sx, sy)
            })
            .collect()
    });
    let (gx, gy): (Vec<f32>, Vec<f32>) = lines.into_iter().flatten().unzip();
    let plane = |data| Plane {
        width: image.width(),
        height: image.height(),
        data,
    };
    Gradients {
        gx: plane(gx),
        gy: plane(gy),
    }
}

/// Sharpening with the 3x3 kernel `[0 -1 0; -1 5 -1; 0 -1 0]`; alpha is kept.
pub fn sharpen3x3(image: &Image) -> Result<Image> {
    sharpen3x3_parallel(image, 1)
}

/// [`sharpen3x3`] with the rows spread over `threads` threads (same result).
pub fn sharpen3x3_parallel(image: &Image, threads: usize) -> Result<Image> {
    image.convolve_threads(&SHARPEN_3X3, 3, 1.0, threads)
}

/// The 3x3 Laplacian `[0 1 0; 1 -4 1; 0 1 0]` of the luminance, edge pixels replicated.
pub fn laplacian_filter(image: &Image) -> Plane {
    laplacian_filter_parallel(image, 1)
}

/// [`laplacian_filter`] with the rows spread over `threads` threads (same result).
pub fn laplacian_filter_parallel(image: &Image, threads: usize) -> Plane {
    let gray = Gray::of(image);
    let (w, h) = (gray.w, gray.h);
    let at = |x: isize, y: isize| {
        f32::from(gray.at(x.clamp(0, w as isize - 1) as usize, y.clamp(0, h as isize - 1) as usize))
    };
    let rows: Vec<isize> = (0..h as isize).collect();
    let data: Vec<f32> = crate::threading::map_parallel(&rows, threads, |&y| {
        (0..w as isize)
            .map(|x| {
                let mut sum = 0.0;
                for (k, weight) in LAPLACIAN_3X3.iter().enumerate() {
                    if *weight != 0.0 {
                        sum += weight * at(x + (k % 3) as isize - 1, y + (k / 3) as isize - 1);
                    }
                }
                sum
            })
            .collect::<Vec<f32>>()
    })
    .concat();
    Plane {
        width: image.width(),
        height: image.height(),
        data,
    }
}

/// Moves the picture by `dx` and `dy` pixels (positive is right and down) on a canvas of the same size; uncovered
/// pixels are zero (black, transparent with alpha).
pub fn translate(image: &Image, dx: i32, dy: i32) -> Result<Image> {
    translate_parallel(image, dx, dy, 1)
}

/// [`translate`] with the rows spread over up to `threads` threads (0 means all CPUs, 1 spawns nothing).
pub fn translate_parallel(image: &Image, dx: i32, dy: i32, threads: usize) -> Result<Image> {
    let (w, h, c) = (image.width() as usize, image.height() as usize, image.channels());
    let source = image.samples_u16();
    let rows: Vec<usize> = (0..h).collect();
    let out_rows = crate::threading::map_parallel(&rows, threads, |&ty| {
        let mut row = vec![0u16; w * c];
        let Some(y) = ty.checked_add_signed(-(dy as isize)).filter(|&s| s < h) else {
            return row;
        };
        for tx in 0..w {
            if let Some(x) = tx.checked_add_signed(-(dx as isize)).filter(|&s| s < w) {
                row[tx * c..][..c].copy_from_slice(&source[(y * w + x) * c..][..c]);
            }
        }
        row
    });
    Image::from_samples(
        image.width(),
        image.height(),
        image.bits(),
        image.color(),
        out_rows.concat(),
    )
}

pub(super) fn invalid(message: &str) -> Error {
    Error::InvalidArgument(message.into())
}
