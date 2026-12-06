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

fn pass(src: &[u16], w: usize, h: usize, c: usize, offs: &[(isize, isize)], max: bool) -> Vec<u16> {
    let mut out = vec![0_u16; src.len()];
    for y in 0..h {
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
                out[(y * w + x) * c + k] = best;
            }
        }
    }
    out
}

fn apply(image: &Image, shape: Shape, radius: usize, max: bool) -> Result<Image> {
    if radius == 0 {
        return Ok(image.clone());
    }
    let (w, h, c) = (image.width() as usize, image.height() as usize, image.channels());
    let src = image.samples_u16();
    let out = if shape == Shape::Square {
        let horizontal: Vec<_> = (-(radius as isize)..=radius as isize).map(|d| (d, 0)).collect();
        let vertical: Vec<_> = horizontal.iter().map(|&(d, _)| (0, d)).collect();
        pass(&pass(&src, w, h, c, &horizontal, max), w, h, c, &vertical, max)
    } else {
        pass(&src, w, h, c, &offsets(shape, radius), max)
    };
    Image::from_samples(image.width(), image.height(), image.bits(), image.color(), out)
}

/// Grayscale dilation: every sample becomes the maximum over the structuring element (per channel).
pub fn dilate(image: &Image, shape: Shape, radius: usize) -> Result<Image> {
    apply(image, shape, radius, true)
}

/// Grayscale erosion: every sample becomes the minimum over the structuring element (per channel).
pub fn erode(image: &Image, shape: Shape, radius: usize) -> Result<Image> {
    apply(image, shape, radius, false)
}

/// Erosion followed by dilation: removes bright specks smaller than the element.
pub fn open(image: &Image, shape: Shape, radius: usize) -> Result<Image> {
    dilate(&erode(image, shape, radius)?, shape, radius)
}

/// Dilation followed by erosion: fills dark gaps smaller than the element.
pub fn close(image: &Image, shape: Shape, radius: usize) -> Result<Image> {
    erode(&dilate(image, shape, radius)?, shape, radius)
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
    difference(&dilate(image, shape, radius)?, &erode(image, shape, radius)?)
}

/// The image minus its opening: bright details smaller than the element.
pub fn top_hat(image: &Image, shape: Shape, radius: usize) -> Result<Image> {
    difference(image, &open(image, shape, radius)?)
}

/// The closing minus the image: dark details smaller than the element.
pub fn black_hat(image: &Image, shape: Shape, radius: usize) -> Result<Image> {
    difference(&close(image, shape, radius)?, image)
}
