use crate::{Error, Image, Result};

/// Applies `f` to every sample of every channel (values in the range of the image's bit depth, results are clamped).
pub fn map_samples(image: &Image, f: impl Fn(u16) -> u16) -> Result<Image> {
    let max = image.max_value();
    let samples = image.samples_u16().into_iter().map(|v| f(v).min(max)).collect();
    Image::from_samples(image.width(), image.height(), image.bits(), image.color(), samples)
}

/// Calls `f(x, y, input, output)` for every pixel with its channel samples; the output image has the same type.
pub fn map_pixels(image: &Image, mut f: impl FnMut(u32, u32, &[u16], &mut [u16])) -> Result<Image> {
    let (w, c, max) = (image.width() as usize, image.channels(), image.max_value());
    let src = image.samples_u16();
    let mut out = vec![0_u16; src.len()];
    for (i, (input, output)) in src.chunks_exact(c).zip(out.chunks_exact_mut(c)).enumerate() {
        f((i % w) as u32, (i / w) as u32, input, output);
        for v in output.iter_mut() {
            *v = (*v).min(max);
        }
    }
    Image::from_samples(image.width(), image.height(), image.bits(), image.color(), out)
}

/// [`map_pixels`] with the rows spread over up to `threads` threads (0 means all CPUs, 1 spawns nothing); `f` must not depend on the order of the calls.
pub fn map_pixels_parallel(
    image: &Image,
    threads: usize,
    f: impl Fn(u32, u32, &[u16], &mut [u16]) + Sync,
) -> Result<Image> {
    let (w, c, max) = (image.width() as usize, image.channels(), image.max_value());
    let src = image.samples_u16();
    let rows: Vec<u32> = (0..image.height()).collect();
    let out_rows = crate::threading::map_parallel(&rows, threads, |&y| {
        let row = &src[y as usize * w * c..][..w * c];
        let mut out = vec![0_u16; w * c];
        for (x, (input, output)) in row.chunks_exact(c).zip(out.chunks_exact_mut(c)).enumerate() {
            f(x as u32, y, input, output);
            for v in output.iter_mut() {
                *v = (*v).min(max);
            }
        }
        out
    });
    Image::from_samples(
        image.width(),
        image.height(),
        image.bits(),
        image.color(),
        out_rows.concat(),
    )
}

/// Combines two images of the same size and type sample by sample.
pub fn zip_samples(a: &Image, b: &Image, f: impl Fn(u16, u16) -> u16) -> Result<Image> {
    if a.width() != b.width() || a.height() != b.height() || a.color() != b.color() || a.bits() != b.bits() {
        return Err(Error::InvalidArgument(
            "zip_samples: the images differ in size or type".into(),
        ));
    }
    let max = a.max_value();
    let samples = a
        .samples_u16()
        .into_iter()
        .zip(b.samples_u16())
        .map(|(x, y)| f(x, y).min(max))
        .collect();
    Image::from_samples(a.width(), a.height(), a.bits(), a.color(), samples)
}

/// [`map_samples`] with the rows spread over up to `threads` threads (0 means all CPUs, 1 spawns nothing).
pub fn map_samples_parallel(image: &Image, threads: usize, f: impl Fn(u16) -> u16 + Sync) -> Result<Image> {
    let (row_len, max) = (image.width() as usize * image.channels(), image.max_value());
    let src = image.samples_u16();
    let rows: Vec<&[u16]> = src.chunks_exact(row_len.max(1)).collect();
    let out_rows = crate::threading::map_parallel(&rows, threads, |row| {
        row.iter().map(|&v| f(v).min(max)).collect::<Vec<u16>>()
    });
    Image::from_samples(
        image.width(),
        image.height(),
        image.bits(),
        image.color(),
        out_rows.concat(),
    )
}

/// [`zip_samples`] with the rows spread over up to `threads` threads (0 means all CPUs, 1 spawns nothing).
pub fn zip_samples_parallel(a: &Image, b: &Image, threads: usize, f: impl Fn(u16, u16) -> u16 + Sync) -> Result<Image> {
    if a.width() != b.width() || a.height() != b.height() || a.color() != b.color() || a.bits() != b.bits() {
        return Err(Error::InvalidArgument(
            "zip_samples_parallel: the images differ in size or type".into(),
        ));
    }
    let (row_len, max) = (a.width() as usize * a.channels(), a.max_value());
    let (sa, sb) = (a.samples_u16(), b.samples_u16());
    let rows: Vec<(&[u16], &[u16])> = sa
        .chunks_exact(row_len.max(1))
        .zip(sb.chunks_exact(row_len.max(1)))
        .collect();
    let out_rows = crate::threading::map_parallel(&rows, threads, |&(ra, rb)| {
        ra.iter().zip(rb).map(|(&x, &y)| f(x, y).min(max)).collect::<Vec<u16>>()
    });
    Image::from_samples(a.width(), a.height(), a.bits(), a.color(), out_rows.concat())
}
