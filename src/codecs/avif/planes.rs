//! Pixels to the planes of the AVIF encoder: YCbCr conversion, chroma subsampling and what happens to the colour of
//! transparent pixels.

use super::enc::Options;
use crate::{AvifAlpha, ColorType, Image, Subsampling};

const BT601_KR: f32 = 0.299;
const BT601_KB: f32 = 0.114;

pub(super) struct Plane {
    pub width: usize,
    pub samples: Vec<u16>,
}

pub(super) struct CodedPlanes {
    /// Y, or Y, Cb and Cr.
    pub color: Vec<Plane>,
    /// `None` when the picture is opaque.
    pub alpha: Option<Plane>,
}

/// Which planes a set of pictures shares: streams of one file agree on them.
#[derive(Clone, Copy)]
pub(super) struct SharedPlanes {
    pub gray: bool,
    pub alpha: bool,
}

impl SharedPlanes {
    pub fn of<'a>(images: impl Iterator<Item = &'a Image> + Clone) -> Self {
        Self {
            gray: images
                .clone()
                .all(|image| matches!(image.color(), ColorType::Gray | ColorType::GrayAlpha)),
            alpha: images.into_iter().any(has_transparency),
        }
    }

    pub fn coded(self, image: &Image, options: &Options) -> CodedPlanes {
        let converted;
        let image = match image.color() {
            ColorType::Rgb | ColorType::Rgba => image,
            ColorType::Gray | ColorType::GrayAlpha if self.gray => image,
            ColorType::GrayAlpha => {
                converted = image.to_color(ColorType::Rgba);
                &converted
            }
            ColorType::Gray | ColorType::Cmyk => {
                converted = image.to_color(ColorType::Rgb);
                &converted
            }
        };
        let mut planes = coded_planes(image, options.bits, options.subsampling, options.alpha);
        if self.alpha && planes.alpha.is_none() {
            planes.alpha = Some(Plane {
                width: image.width() as usize,
                samples: vec![(1 << options.bits) - 1; image.width() as usize * image.height() as usize],
            });
        }
        planes
    }
}

fn has_transparency(image: &Image) -> bool {
    match image.color() {
        ColorType::GrayAlpha | ColorType::Rgba => image
            .planes()
            .pop()
            .is_some_and(|alpha| alpha.iter().any(|&a| a != image.max_value())),
        ColorType::Gray | ColorType::Rgb | ColorType::Cmyk => false,
    }
}

/// Horizontal and vertical chroma decimation.
const fn decimation(subsampling: Subsampling) -> (usize, usize) {
    match subsampling {
        Subsampling::S444 => (1, 1),
        Subsampling::S422 => (2, 1),
        Subsampling::S420 => (2, 2),
    }
}

/// Planes at the coded depth `bits`.
pub(super) fn coded_planes(image: &Image, bits: u8, subsampling: Subsampling, handling: AvifAlpha) -> CodedPlanes {
    let max = f32::from(image.max_value().max(1));
    let target = ((1u32 << bits) - 1) as f32;
    let scale = target / max;
    let (width, height) = (image.width() as usize, image.height() as usize);
    let mut channels = image.planes();
    let alpha = match image.color() {
        ColorType::GrayAlpha | ColorType::Rgba => channels.pop(),
        ColorType::Gray | ColorType::Rgb | ColorType::Cmyk => None,
    }
    .filter(|plane| plane.iter().any(|&v| v != image.max_value()));

    let mut color: Vec<Vec<f32>> = channels
        .into_iter()
        .map(|plane| plane.into_iter().map(|v| f32::from(v) * scale).collect())
        .collect();
    if let Some(alpha) = &alpha {
        match handling {
            AvifAlpha::Straight => {}
            AvifAlpha::Cleaned => {
                let visible: Vec<bool> = alpha.iter().map(|&a| a != 0).collect();
                for plane in &mut color {
                    fill_hidden(plane, &visible, width, height);
                }
            }
            AvifAlpha::Premultiplied => {
                for plane in &mut color {
                    for (value, &a) in plane.iter_mut().zip(alpha) {
                        *value *= f32::from(a) / max;
                    }
                }
            }
        }
    }

    let rounded = |samples: Vec<f32>, width: usize| Plane {
        width,
        samples: samples
            .into_iter()
            .map(|v| v.round().clamp(0.0, target) as u16)
            .collect(),
    };
    let alpha = alpha.map(|plane| rounded(plane.iter().map(|&a| f32::from(a) * scale).collect(), width));
    let color = match <[Vec<f32>; 3]>::try_from(color) {
        Ok(rgb) => {
            let [y, cb, cr] = ycbcr(rgb, (target / 2.0).round());
            let step = decimation(subsampling);
            let chroma = |plane: Vec<f32>| rounded(shrink(plane, width, step), width.div_ceil(step.0));
            vec![rounded(y, width), chroma(cb), chroma(cr)]
        }
        Err(gray) => gray.into_iter().map(|plane| rounded(plane, width)).collect(),
    };
    CodedPlanes { color, alpha }
}

fn ycbcr([mut r, mut g, mut b]: [Vec<f32>; 3], half: f32) -> [Vec<f32>; 3] {
    let kg = 1.0 - BT601_KR - BT601_KB;
    for ((r, g), b) in r.iter_mut().zip(&mut g).zip(&mut b) {
        let luma = BT601_KR * *r + kg * *g + BT601_KB * *b;
        let cb = (*b - luma) * (0.5 / (1.0 - BT601_KB)) + half;
        let cr = (*r - luma) * (0.5 / (1.0 - BT601_KR)) + half;
        (*r, *g, *b) = (luma, cb, cr);
    }
    [r, g, b]
}

/// Averages blocks of `step` samples; blocks cut by the right or bottom edge average the samples they have.
fn shrink(plane: Vec<f32>, width: usize, step: (usize, usize)) -> Vec<f32> {
    if step == (1, 1) {
        return plane;
    }
    let mut out = Vec::with_capacity(width.div_ceil(step.0) * (plane.len() / width).div_ceil(step.1));
    for rows in plane.chunks(width * step.1) {
        for x in (0..width).step_by(step.0) {
            let block = rows
                .chunks_exact(width)
                .flat_map(|row| &row[x..(x + step.0).min(width)]);
            let (sum, count) = block.fold((0.0, 0.0), |(sum, count), v| (sum + v, count + 1.0));
            out.push(sum / count);
        }
    }
    out
}

/// Replaces the samples that are not `visible` by a smooth continuation of the visible ones (pull-push over a pyramid of
/// half sizes), which costs the encoder next to nothing; the visible samples stay.
fn fill_hidden(plane: &mut [f32], visible: &[bool], width: usize, height: usize) {
    if visible.iter().all(|&v| v) {
        return;
    }
    if (width, height) == (1, 1) {
        plane[0] = 0.0;
        return;
    }
    let (half_width, half_height) = (width.div_ceil(2), height.div_ceil(2));
    let mut sums = vec![(0.0f32, 0u8); half_width * half_height];
    for (y, (row, shown)) in plane.chunks_exact(width).zip(visible.chunks_exact(width)).enumerate() {
        for (x, (&value, _)) in row.iter().zip(shown).enumerate().filter(|(_, (_, shown))| **shown) {
            let cell = &mut sums[y / 2 * half_width + x / 2];
            *cell = (cell.0 + value, cell.1 + 1);
        }
    }
    let half_visible: Vec<bool> = sums.iter().map(|&(_, count)| count > 0).collect();
    let mut half: Vec<f32> = sums
        .into_iter()
        .map(|(sum, count)| sum / f32::from(count.max(1)))
        .collect();
    fill_hidden(&mut half, &half_visible, half_width, half_height);

    // each sample lies a quarter of a coarse sample away from the nearest coarse centre
    let neighbour = |i: usize, len: usize| {
        if i.is_multiple_of(2) {
            (i / 2).saturating_sub(1)
        } else {
            (i / 2 + 1).min(len - 1)
        }
    };
    for (y, (row, shown)) in plane
        .chunks_exact_mut(width)
        .zip(visible.chunks_exact(width))
        .enumerate()
    {
        let near = &half[y / 2 * half_width..][..half_width];
        let far = &half[neighbour(y, half_height) * half_width..][..half_width];
        for (x, (value, _)) in row.iter_mut().zip(shown).enumerate().filter(|(_, (_, shown))| !**shown) {
            let (x0, x1) = (x / 2, neighbour(x, half_width));
            *value = (near[x0] * 9.0 + (near[x1] + far[x0]) * 3.0 + far[x1]) / 16.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_samples_continue_the_visible_ones() {
        let (width, height) = (13, 9);
        let mut plane = vec![200.0; width * height];
        let visible: Vec<bool> = (0..width * height).map(|i| i % width < 4).collect();
        for (value, _) in plane.iter_mut().zip(&visible).filter(|(_, shown)| **shown) {
            *value = 80.0;
        }
        fill_hidden(&mut plane, &visible, width, height);
        assert!(plane.iter().all(|v| (v - 80.0).abs() < 0.01), "{plane:?}");
    }

    #[test]
    fn a_wholly_hidden_plane_becomes_zero() {
        let mut plane = vec![200.0; 35];
        fill_hidden(&mut plane, &[false; 35], 7, 5);
        assert_eq!(plane, vec![0.0; 35]);
    }

    #[test]
    fn chroma_blocks_at_the_edge_average_what_is_there() {
        let plane = vec![0.0, 2.0, 7.0, 4.0, 6.0, 9.0, 10.0, 20.0, 30.0];
        assert_eq!(shrink(plane.clone(), 3, (2, 2)), [3.0, 8.0, 15.0, 30.0]);
        assert_eq!(shrink(plane, 3, (2, 1)), [1.0, 7.0, 5.0, 9.0, 15.0, 30.0]);
    }
}
