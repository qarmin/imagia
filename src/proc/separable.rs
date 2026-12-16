use crate::{Error, Image, Result};

/// Convolves every channel with the 1D kernel `horizontal` along rows and `vertical` along columns (odd lengths,
/// edges replicated). The kernels are used as given, so normalise them yourself; results are clamped to the bit depth.
pub fn separable_filter(image: &Image, horizontal: &[f32], vertical: &[f32]) -> Result<Image> {
    separable_filter_parallel(image, horizontal, vertical, 1)
}

/// [`separable_filter`] with the rows of both passes spread over up to `threads` threads (0 means all CPUs, 1 spawns nothing).
pub fn separable_filter_parallel(image: &Image, horizontal: &[f32], vertical: &[f32], threads: usize) -> Result<Image> {
    if horizontal.is_empty()
        || vertical.is_empty()
        || horizontal.len().is_multiple_of(2)
        || vertical.len().is_multiple_of(2)
    {
        return Err(Error::InvalidArgument(
            "separable_filter: kernels must have an odd, non-zero length".into(),
        ));
    }
    let (w, h, c) = (image.width() as usize, image.height() as usize, image.channels());
    let src: Vec<f32> = image.samples_u16().into_iter().map(f32::from).collect();
    let row_ids: Vec<usize> = (0..h).collect();
    let half = horizontal.len() / 2;
    let rows: Vec<f32> = crate::threading::map_parallel(&row_ids, threads, |&y| {
        let mut row = Vec::with_capacity(w * c);
        for x in 0..w {
            for k in 0..c {
                row.push(
                    horizontal
                        .iter()
                        .enumerate()
                        .map(|(i, wt)| wt * src[(y * w + (x + i).saturating_sub(half).min(w - 1)) * c + k])
                        .sum::<f32>(),
                );
            }
        }
        row
    })
    .concat();
    let half = vertical.len() / 2;
    let max = f32::from(image.max_value());
    let out: Vec<u16> = crate::threading::map_parallel(&row_ids, threads, |&y| {
        let mut row = Vec::with_capacity(w * c);
        for x in 0..w {
            for k in 0..c {
                let sum: f32 = vertical
                    .iter()
                    .enumerate()
                    .map(|(i, wt)| wt * rows[((y + i).saturating_sub(half).min(h - 1) * w + x) * c + k])
                    .sum();
                row.push(sum.round().clamp(0.0, max) as u16);
            }
        }
        row
    })
    .concat();
    Image::from_samples(image.width(), image.height(), image.bits(), image.color(), out)
}
