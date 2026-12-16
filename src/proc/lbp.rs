use super::Gray;
use crate::{ColorType, Image, Result};

const NEIGHBOURS: [(isize, isize); 8] = [(-1, -1), (0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0)];
const PATTERNS: usize = 256;

fn pattern(gray: &Gray, x: usize, y: usize) -> u8 {
    let at = |dx: isize, dy: isize| {
        let xx = (x as isize + dx).clamp(0, gray.w as isize - 1) as usize;
        let yy = (y as isize + dy).clamp(0, gray.h as isize - 1) as usize;
        gray.data[yy * gray.w + xx]
    };
    let center = gray.data[y * gray.w + x];
    NEIGHBOURS.iter().enumerate().fold(0_u8, |code, (bit, &(dx, dy))| {
        code | (u8::from(at(dx, dy) >= center) << bit)
    })
}

/// The 3x3 local binary pattern code of every pixel of the luminance (bit `i` is set when the `i`-th neighbour, clockwise from the top left, is at least the centre; edges replicate) as an 8-bit gray image.
pub fn local_binary_patterns(image: &Image) -> Result<Image> {
    local_binary_patterns_parallel(image, 1)
}

/// [`local_binary_patterns`] with the rows spread over `threads` threads (same result).
pub fn local_binary_patterns_parallel(image: &Image, threads: usize) -> Result<Image> {
    let gray = Gray::of(image);
    let rows: Vec<usize> = (0..gray.h).collect();
    let lines = crate::threading::map_parallel(&rows, threads, |&y| {
        (0..gray.w).map(|x| pattern(&gray, x, y)).collect::<Vec<u8>>()
    });
    Image::from_u8(image.width(), image.height(), ColorType::Gray, lines.concat())
}

/// The 256 bin histogram of [`local_binary_patterns`], a texture descriptor.
pub fn lbp_histogram(image: &Image) -> Vec<u32> {
    lbp_histogram_parallel(image, 1)
}

/// [`lbp_histogram`] with the rows spread over `threads` threads (same result).
pub fn lbp_histogram_parallel(image: &Image, threads: usize) -> Vec<u32> {
    let gray = Gray::of(image);
    let rows: Vec<usize> = (0..gray.h).collect();
    let partial = crate::threading::map_parallel(&rows, threads, |&y| {
        let mut bins = vec![0_u32; PATTERNS];
        for x in 0..gray.w {
            bins[usize::from(pattern(&gray, x, y))] += 1;
        }
        bins
    });
    partial.iter().fold(vec![0_u32; PATTERNS], |mut total, bins| {
        total.iter_mut().zip(bins).for_each(|(t, b)| *t += b);
        total
    })
}
