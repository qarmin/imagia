use crate::{Error, Image, Result};

/// The structuring element: all offsets within `radius` that belong to the shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// The `(2 * radius + 1)` square.
    Square,
    /// The plus sign: the row and the column through the centre.
    Cross,
    /// The filled circle (offsets with `dx^2 + dy^2 <= radius^2`).
    Disk,
}

/// A custom structuring element: a list of offsets from the centre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    offsets: Vec<(isize, isize)>,
}

/// The distance used to decide which offsets within a radius belong to an [`Element`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Norm {
    /// `|dx| + |dy| <= radius`: a diamond.
    L1,
    /// `dx^2 + dy^2 <= radius^2`: a disk.
    L2,
    /// `max(|dx|, |dy|) <= radius`: a square.
    LInf,
}

impl Element {
    /// All offsets within `radius` under `norm`.
    pub fn from_norm(norm: Norm, radius: usize) -> Self {
        let r = radius as isize;
        let offsets = (-r..=r)
            .flat_map(|dy| (-r..=r).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| match norm {
                Norm::L1 => dx.abs() + dy.abs() <= r,
                Norm::L2 => dx * dx + dy * dy <= r * r,
                Norm::LInf => true,
            })
            .collect();
        Self { offsets }
    }

    /// The offsets of a `width` x `height` mask where `on` is true; the centre is at `(width / 2, height / 2)`.
    pub fn from_mask(width: usize, height: usize, on: &[bool]) -> Result<Self> {
        if on.len() != width * height || width == 0 || height == 0 {
            return Err(Error::InvalidArgument("mask size does not match its data".into()));
        }
        let (cx, cy) = ((width / 2) as isize, (height / 2) as isize);
        let offsets = on
            .iter()
            .enumerate()
            .filter(|&(_, &v)| v)
            .map(|(i, _)| ((i % width) as isize - cx, (i / width) as isize - cy))
            .collect();
        Ok(Self { offsets })
    }
}

/// [`dilate_with`] with the rows spread over up to `threads` threads (0 means all CPUs).
pub fn dilate_with_parallel(image: &Image, element: &Element, threads: usize) -> Result<Image> {
    apply_offsets(image, &element.offsets, true, threads)
}

/// [`erode_with`] with the rows spread over up to `threads` threads (0 means all CPUs).
pub fn erode_with_parallel(image: &Image, element: &Element, threads: usize) -> Result<Image> {
    apply_offsets(image, &element.offsets, false, threads)
}

/// Dilation with a custom structuring element.
pub fn dilate_with(image: &Image, element: &Element) -> Result<Image> {
    apply_offsets(image, &element.offsets, true, 1)
}

/// Erosion with a custom structuring element.
pub fn erode_with(image: &Image, element: &Element) -> Result<Image> {
    apply_offsets(image, &element.offsets, false, 1)
}

fn apply_offsets(image: &Image, offs: &[(isize, isize)], max: bool, threads: usize) -> Result<Image> {
    let (w, h, c) = (image.width() as usize, image.height() as usize, image.channels());
    let out = pass(&image.samples_u16(), w, h, c, offs, max, threads);
    Image::from_samples(image.width(), image.height(), image.bits(), image.color(), out)
}

fn offsets(shape: Shape, radius: usize) -> Vec<(isize, isize)> {
    let r = radius as isize;
    let mut out = Vec::new();
    for dy in -r..=r {
        for dx in -r..=r {
            let keep = match shape {
                Shape::Square => true,
                Shape::Cross => dx == 0 || dy == 0,
                Shape::Disk => dx * dx + dy * dy <= r * r,
            };
            if keep {
                out.push((dx, dy));
            }
        }
    }
    out
}

fn pass(src: &[u16], w: usize, h: usize, c: usize, offs: &[(isize, isize)], max: bool, threads: usize) -> Vec<u16> {
    let rows: Vec<usize> = (0..h).collect();
    let row = |&y: &usize| {
        let mut out = vec![0_u16; w * c];
        for x in 0..w {
            for k in 0..c {
                let mut best = if max { 0 } else { u16::MAX };
                for &(dx, dy) in offs {
                    let (sx, sy) = (x as isize + dx, y as isize + dy);
                    if sx < 0 || sy < 0 || sx >= w as isize || sy >= h as isize {
                        continue;
                    }
                    let v = src[(sy as usize * w + sx as usize) * c + k];
                    best = if max { best.max(v) } else { best.min(v) };
                }
                out[x * c + k] = best;
            }
        }
        out
    };
    crate::threading::map_parallel(&rows, threads, row).concat()
}

fn apply(image: &Image, shape: Shape, radius: usize, max: bool, threads: usize) -> Result<Image> {
    if radius == 0 {
        return Ok(image.clone());
    }
    let (w, h, c) = (image.width() as usize, image.height() as usize, image.channels());
    let src = image.samples_u16();
    let out = if shape == Shape::Square {
        let horizontal: Vec<_> = (-(radius as isize)..=radius as isize).map(|d| (d, 0)).collect();
        let vertical: Vec<_> = horizontal.iter().map(|&(d, _)| (0, d)).collect();
        pass(
            &pass(&src, w, h, c, &horizontal, max, threads),
            w,
            h,
            c,
            &vertical,
            max,
            threads,
        )
    } else {
        pass(&src, w, h, c, &offsets(shape, radius), max, threads)
    };
    Image::from_samples(image.width(), image.height(), image.bits(), image.color(), out)
}

/// [`dilate`] with the rows spread over up to `threads` threads (0 means all CPUs).
pub fn dilate_parallel(image: &Image, shape: Shape, radius: usize, threads: usize) -> Result<Image> {
    apply(image, shape, radius, true, threads)
}

/// [`erode`] with the rows spread over up to `threads` threads (0 means all CPUs).
pub fn erode_parallel(image: &Image, shape: Shape, radius: usize, threads: usize) -> Result<Image> {
    apply(image, shape, radius, false, threads)
}

/// Grayscale dilation: every sample becomes the maximum over the structuring element (per channel).
pub fn dilate(image: &Image, shape: Shape, radius: usize) -> Result<Image> {
    apply(image, shape, radius, true, 1)
}

/// Grayscale erosion: every sample becomes the minimum over the structuring element (per channel).
pub fn erode(image: &Image, shape: Shape, radius: usize) -> Result<Image> {
    apply(image, shape, radius, false, 1)
}

/// Erosion followed by dilation: removes bright specks smaller than the element.
pub fn open(image: &Image, shape: Shape, radius: usize) -> Result<Image> {
    open_parallel(image, shape, radius, 1)
}

/// [`open`] with the rows spread over up to `threads` threads (0 means all CPUs).
pub fn open_parallel(image: &Image, shape: Shape, radius: usize, threads: usize) -> Result<Image> {
    dilate_parallel(&erode_parallel(image, shape, radius, threads)?, shape, radius, threads)
}

/// Dilation followed by erosion: fills dark gaps smaller than the element.
pub fn close(image: &Image, shape: Shape, radius: usize) -> Result<Image> {
    close_parallel(image, shape, radius, 1)
}

/// [`close`] with the rows spread over up to `threads` threads (0 means all CPUs).
pub fn close_parallel(image: &Image, shape: Shape, radius: usize, threads: usize) -> Result<Image> {
    erode_parallel(&dilate_parallel(image, shape, radius, threads)?, shape, radius, threads)
}

fn difference(a: &Image, b: &Image) -> Result<Image> {
    if (a.width(), a.height(), a.channels()) != (b.width(), b.height(), b.channels()) {
        return Err(Error::InvalidArgument("images differ in size".into()));
    }
    let out = a
        .samples_u16()
        .iter()
        .zip(b.samples_u16())
        .map(|(&p, q)| p.saturating_sub(q))
        .collect();
    Image::from_samples(a.width(), a.height(), a.bits(), a.color(), out)
}

/// Dilation minus erosion: the outlines of bright regions.
pub fn morphological_gradient(image: &Image, shape: Shape, radius: usize) -> Result<Image> {
    morphological_gradient_parallel(image, shape, radius, 1)
}

/// [`morphological_gradient`] with the rows spread over up to `threads` threads (0 means all CPUs).
pub fn morphological_gradient_parallel(image: &Image, shape: Shape, radius: usize, threads: usize) -> Result<Image> {
    difference(
        &dilate_parallel(image, shape, radius, threads)?,
        &erode_parallel(image, shape, radius, threads)?,
    )
}

/// The image minus its opening: bright details smaller than the element.
pub fn top_hat(image: &Image, shape: Shape, radius: usize) -> Result<Image> {
    top_hat_parallel(image, shape, radius, 1)
}

/// [`top_hat`] with the rows spread over up to `threads` threads (0 means all CPUs).
pub fn top_hat_parallel(image: &Image, shape: Shape, radius: usize, threads: usize) -> Result<Image> {
    difference(image, &open_parallel(image, shape, radius, threads)?)
}

/// The closing minus the image: dark details smaller than the element.
pub fn black_hat(image: &Image, shape: Shape, radius: usize) -> Result<Image> {
    black_hat_parallel(image, shape, radius, 1)
}

/// [`black_hat`] with the rows spread over up to `threads` threads (0 means all CPUs).
pub fn black_hat_parallel(image: &Image, shape: Shape, radius: usize, threads: usize) -> Result<Image> {
    difference(&close_parallel(image, shape, radius, threads)?, image)
}
