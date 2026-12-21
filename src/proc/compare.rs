use super::{Rect, filters::invalid, stats::same_shape};
use crate::{ColorType, Image, Result};

const RGBA: usize = 4;
const DIFFERENCE_MARK: [u8; RGBA] = [255, 0, 0, 255];
const WASHED_FLOOR: u8 = 191;
const WASH_DIVISOR: u8 = 4;

/// How two images of the same shape differ; a pixel differs when any of its samples differs by more than the
/// tolerance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comparison {
    pub total: usize,
    pub differing: usize,
    /// The largest difference of one sample anywhere, pixels within the tolerance included.
    pub max_delta: u16,
    /// The smallest rectangle holding every differing pixel.
    pub bounds: Option<Rect>,
}

impl Comparison {
    pub fn is_identical(&self) -> bool {
        self.differing == 0
    }

    /// Differing pixels as a percentage of all pixels (0 for an empty image).
    pub fn percent(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            self.differing as f64 * 100.0 / self.total as f64
        }
    }
}

fn pixel_delta<T: Copy + Into<u16>>(a: &[T], b: &[T]) -> u16 {
    a.iter()
        .zip(b)
        .map(|(&left, &right)| left.into().abs_diff(right.into()))
        .max()
        .unwrap_or(0)
}

fn compare_samples<T: Copy + Into<u16>>(width: usize, channels: usize, a: &[T], b: &[T], tolerance: u16) -> Comparison {
    let mut result = Comparison {
        total: a.len() / channels,
        differing: 0,
        max_delta: 0,
        bounds: None,
    };
    let mut extent: Option<(usize, usize, usize, usize)> = None;
    for (index, (left, right)) in a.chunks_exact(channels).zip(b.chunks_exact(channels)).enumerate() {
        let delta = pixel_delta(left, right);
        result.max_delta = result.max_delta.max(delta);
        if delta > tolerance {
            result.differing += 1;
            let (x, y) = (index % width, index / width);
            extent = Some(extent.map_or((x, y, x, y), |(x0, y0, x1, y1)| {
                (x0.min(x), y0.min(y), x1.max(x), y1.max(y))
            }));
        }
    }
    result.bounds =
        extent.map(|(x0, y0, x1, y1)| Rect::new(x0 as i32, y0 as i32, (x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32));
    result
}

fn check_buffers(width: u32, channels: usize, a: &[u8], b: &[u8]) -> Result<()> {
    if channels == 0 {
        return Err(invalid("compare: a pixel needs at least one channel"));
    }
    if a.len() != b.len() {
        return Err(invalid("compare: the buffers differ in length"));
    }
    let row = width as usize * channels;
    if (row == 0 && !a.is_empty()) || (row != 0 && !a.len().is_multiple_of(row)) {
        return Err(invalid("compare: the buffer length is not a whole number of rows"));
    }
    Ok(())
}

/// Compares two images of the same size, colour type and bit depth sample by sample, in the images' own units.
pub fn compare(a: &Image, b: &Image, tolerance: u16) -> Result<Comparison> {
    same_shape(a, b)?;
    let (width, channels) = (a.width() as usize, a.channels());
    Ok(match (a.as_u8(), b.as_u8()) {
        (Some(left), Some(right)) => compare_samples(width, channels, left, right, tolerance),
        _ => compare_samples(width, channels, &a.samples_u16(), &b.samples_u16(), tolerance),
    })
}

/// [`compare`] on borrowed interleaved 8-bit buffers of `channels` samples per pixel and `width` pixels per row, for
/// pixels that live outside an [`Image`] (a frame buffer, a pixmap).
pub fn compare_u8(width: u32, channels: usize, a: &[u8], b: &[u8], tolerance: u8) -> Result<Comparison> {
    check_buffers(width, channels, a, b)?;
    Ok(compare_samples(width as usize, channels, a, b, u16::from(tolerance)))
}

fn washed(sample: u8) -> u8 {
    sample / WASH_DIVISOR + WASHED_FLOOR
}

fn paint_differences(out: &mut [u8], differing: impl Iterator<Item = bool>) {
    for (pixel, differs) in out.as_chunks_mut::<RGBA>().0.iter_mut().zip(differing) {
        *pixel = if differs {
            DIFFERENCE_MARK
        } else {
            [washed(pixel[0]), washed(pixel[1]), washed(pixel[2]), u8::MAX]
        };
    }
}

fn differing_pixels<'a, T: Copy + Into<u16>>(
    channels: usize,
    a: &'a [T],
    b: &'a [T],
    tolerance: u16,
) -> impl Iterator<Item = bool> + 'a {
    a.chunks_exact(channels)
        .zip(b.chunks_exact(channels))
        .map(move |(left, right)| pixel_delta(left, right) > tolerance)
}

/// A picture of where two images (same shape) differ as 8-bit RGBA: `a` washed out to a quarter of its contrast
/// towards white, opaque, with every pixel differing by more than `tolerance` in solid red.
pub fn diff_image(a: &Image, b: &Image, tolerance: u16) -> Result<Image> {
    same_shape(a, b)?;
    let mut out = a.clone().into_rgba8();
    let channels = a.channels();
    if let (Some(left), Some(right)) = (a.as_u8(), b.as_u8()) {
        paint_differences(&mut out, differing_pixels(channels, left, right, tolerance));
    } else {
        let (left, right) = (a.samples_u16(), b.samples_u16());
        paint_differences(&mut out, differing_pixels(channels, &left, &right, tolerance));
    }
    Image::from_u8(a.width(), a.height(), ColorType::Rgba, out)
}

/// [`diff_image`] of borrowed 8-bit buffers into `out` (RGBA8, four bytes per pixel); 1 or 2 channels are gray (with
/// alpha), 3 or 4 are RGB (with alpha), and the colour of `a` is taken as stored, so premultiplied pixels stay so.
pub fn write_diff_u8(width: u32, channels: usize, a: &[u8], b: &[u8], tolerance: u8, out: &mut [u8]) -> Result<()> {
    check_buffers(width, channels, a, b)?;
    if channels > RGBA {
        return Err(invalid("write_diff_u8: at most four channels"));
    }
    if out.len() != a.len() / channels * RGBA {
        return Err(invalid("write_diff_u8: the output needs four bytes per pixel"));
    }
    let gray = channels < 3;
    for (target, source) in out.as_chunks_mut::<RGBA>().0.iter_mut().zip(a.chunks_exact(channels)) {
        let rgb = if gray {
            [source[0]; 3]
        } else {
            [source[0], source[1], source[2]]
        };
        target[..3].copy_from_slice(&rgb);
    }
    paint_differences(out, differing_pixels(channels, a, b, u16::from(tolerance)));
    Ok(())
}
