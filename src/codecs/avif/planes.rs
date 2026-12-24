//! Pixels to the planes of the AVIF encoder: YCbCr conversion, chroma subsampling and what happens to the colour of
//! transparent pixels.

use super::enc::Options;
use crate::{AvifAlpha, ColorType, Image, Pixels, Subsampling, threading};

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
        let mut planes = coded_planes(image, options);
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
    fn any_below<T: Copy + Into<u16>>(samples: &[T], channels: usize, max: u16) -> bool {
        samples
            .iter()
            .skip(channels - 1)
            .step_by(channels)
            .any(|&a| a.into() != max)
    }
    let has_alpha = matches!(image.color(), ColorType::GrayAlpha | ColorType::Rgba);
    has_alpha
        && match image.pixels() {
            Pixels::U8(samples) => any_below(samples, image.channels(), image.max_value()),
            Pixels::U16(samples) => any_below(samples, image.channels(), image.max_value()),
        }
}

/// Horizontal and vertical chroma decimation.
const fn decimation(subsampling: Subsampling) -> (usize, usize) {
    match subsampling {
        Subsampling::S444 => (1, 1),
        Subsampling::S422 => (COLUMNS, 1),
        Subsampling::S420 => (COLUMNS, 2),
    }
}

/// Rows converted at a time, a multiple of what subsampled chroma takes together.
const BAND_ROWS: usize = 64;

/// Planes at the coded depth. Bands of rows keep the many passes of the conversion inside of the cache.
pub(super) fn coded_planes(image: &Image, options: &Options) -> CodedPlanes {
    let transparent = has_transparency(image);
    // the filling of hidden pixels reads the whole picture
    if transparent && options.alpha == AvifAlpha::Cleaned || image.height() as usize <= BAND_ROWS {
        return coded_band(image, options, transparent);
    }
    let starts: Vec<usize> = (0..image.height() as usize).step_by(BAND_ROWS).collect();
    let bytes = image.width() as usize * image.height() as usize * image.channels();
    let threads = if bytes < threading::MIN_PARALLEL_BYTES {
        1
    } else {
        options.threads
    };
    let bands = threading::map_parallel(&starts, threads, |&start| {
        coded_band(&rows_of(image, start, BAND_ROWS), options, transparent)
    });
    joined(bands)
}

fn joined(bands: Vec<CodedPlanes>) -> CodedPlanes {
    let mut bands = bands.into_iter();
    let Some(mut all) = bands.next() else {
        return CodedPlanes {
            color: Vec::new(),
            alpha: None,
        };
    };
    for band in bands {
        for (all, plane) in all.color.iter_mut().zip(band.color) {
            all.samples.extend(plane.samples);
        }
        if let (Some(all), Some(plane)) = (&mut all.alpha, band.alpha) {
            all.samples.extend(plane.samples);
        }
    }
    all
}

/// The rows from `start`, at most `count` and at least one.
fn rows_of(image: &Image, start: usize, count: usize) -> Image {
    let row = image.width() as usize * image.channels();
    let end = (start + count).min(image.height() as usize);
    let samples = start * row..end * row;
    let pixels = match image.pixels() {
        Pixels::U8(all) => Pixels::U8(all[samples].to_vec()),
        Pixels::U16(all) => Pixels::U16(all[samples].to_vec()),
    };
    Image::new(image.width(), (end - start) as u32, image.bits(), image.color(), pixels)
        .expect("rows of an image are an image")
}

fn coded_band(image: &Image, options: &Options, transparent: bool) -> CodedPlanes {
    let (bits, subsampling, handling) = (options.bits, options.subsampling, options.alpha);
    let max = f32::from(image.max_value().max(1));
    let target = ((1u32 << bits) - 1) as f32;
    let scale = target / max;
    let (width, height) = (image.width() as usize, image.height() as usize);
    let mut channels = image.planes();
    let alpha = match image.color() {
        ColorType::GrayAlpha | ColorType::Rgba => channels.pop(),
        ColorType::Gray | ColorType::Rgb | ColorType::Cmyk => None,
    }
    .filter(|_| transparent);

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
            .map(|v| {
                // `round` is a function call per sample on x86-64
                let v = v.clamp(0.0, target);
                let whole = v as i32;
                (whole + i32::from(v - whole as f32 >= 0.5)) as u16
            })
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

/// The columns subsampled chroma takes together.
const COLUMNS: usize = 2;

/// Averages blocks of `step` samples; blocks cut by the right or bottom edge average the samples they have.
fn shrink(plane: Vec<f32>, width: usize, step: (usize, usize)) -> Vec<f32> {
    if step == (1, 1) {
        return plane;
    }
    let mut out = vec![0.0; width.div_ceil(COLUMNS) * (plane.len() / width).div_ceil(step.1)];
    for (rows, cells) in plane
        .chunks(width * step.1)
        .zip(out.chunks_exact_mut(width.div_ceil(COLUMNS)))
    {
        for row in rows.chunks_exact(width) {
            let (blocks, rest) = row.as_chunks::<COLUMNS>();
            for (cell, [left, right]) in cells.iter_mut().zip(blocks) {
                *cell = *cell + left + right;
            }
            for (cell, value) in cells.iter_mut().skip(blocks.len()).zip(rest) {
                *cell += value;
            }
        }
        let rows = rows.len() / width;
        let (whole, cut) = cells.split_at_mut(width / COLUMNS);
        for cell in whole {
            *cell /= (rows * COLUMNS) as f32;
        }
        for cell in cut {
            *cell /= rows as f32;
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

    #[test]
    fn bands_give_the_planes_of_the_whole_picture() {
        let (width, height) = (37, 2 * BAND_ROWS as u32 + 3);
        // only the last band has transparent pixels
        let samples = (0..width * height).flat_map(|i| {
            let alpha = if i / width > height - 3 { 90 } else { 255 };
            [i * 7, i * 31 / 5, i * i / 9, alpha].map(|v| v as u8)
        });
        let image = Image::from_u8(width, height, ColorType::Rgba, samples.collect()).unwrap();
        for alpha in [AvifAlpha::Straight, AvifAlpha::Premultiplied] {
            let how = crate::Encode::AvifWith {
                quality: 50,
                speed: 10,
                alpha_quality: 50,
                bits: 10,
                subsampling: Subsampling::S420,
                alpha,
            };
            let options = Options::new(how, 3).unwrap();
            let planes = |planes: CodedPlanes| {
                let all = planes.color.into_iter().chain(planes.alpha);
                all.map(|plane| (plane.width, plane.samples)).collect::<Vec<_>>()
            };
            let banded = planes(coded_planes(&image, &options));
            assert_eq!(banded.len(), 4);
            assert_eq!(banded, planes(coded_band(&image, &options, true)));
        }
    }
}
