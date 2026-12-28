use crate::{Error, Image, Result};

/// Edge preserving smoothing: every sample becomes the average of its `(2 * radius + 1)^2` neighbourhood weighted by
/// the spatial distance (`sigma_space`, pixels) and by the colour distance over all channels (`sigma_color`, in 8-bit
/// units whatever the bit depth). The border is clamped.
pub fn bilateral_filter(image: &Image, radius: u32, sigma_color: f32, sigma_space: f32) -> Result<Image> {
    bilateral_filter_parallel(image, radius, sigma_color, sigma_space, 1)
}

/// [`bilateral_filter`] with the rows spread over `threads` threads (same result).
pub fn bilateral_filter_parallel(
    image: &Image,
    radius: u32,
    sigma_color: f32,
    sigma_space: f32,
    threads: usize,
) -> Result<Image> {
    if [sigma_color, sigma_space].iter().any(|s| s.is_nan() || *s <= 0.0) {
        return Err(Error::InvalidArgument(
            "bilateral_filter: the sigmas must be positive".into(),
        ));
    }
    let (w, h, c) = (image.width() as usize, image.height() as usize, image.channels());
    let r = radius as isize;
    let side = 2 * radius as usize + 1;
    let space: Vec<f32> = (0..side * side)
        .map(|i| {
            let (dx, dy) = ((i % side) as f32 - radius as f32, (i / side) as f32 - radius as f32);
            (-(dx * dx + dy * dy) / (2.0 * sigma_space * sigma_space)).exp()
        })
        .collect();
    let to_8bit = 255.0 / f32::from(image.max_value().max(1));
    let color_scale = -1.0 / (2.0 * sigma_color * sigma_color);
    let src = image.samples_u16();
    let max = f32::from(image.max_value());
    let rows: Vec<usize> = (0..h).collect();
    let out: Vec<u16> = crate::threading::map_parallel(&rows, threads, |&y| {
        let mut line = vec![0_u16; w * c];
        let mut sum = vec![0.0_f32; c];
        for x in 0..w {
            let centre = &src[(y * w + x) * c..(y * w + x + 1) * c];
            sum.fill(0.0);
            let mut weight_sum = 0.0_f32;
            for dy in -r..=r {
                let ny = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                for dx in -r..=r {
                    let nx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                    let sample = &src[(ny * w + nx) * c..(ny * w + nx + 1) * c];
                    let distance: f32 = sample
                        .iter()
                        .zip(centre)
                        .map(|(&a, &b)| ((f32::from(a) - f32::from(b)) * to_8bit).powi(2))
                        .sum();
                    let weight = space[(dy + r) as usize * side + (dx + r) as usize] * (distance * color_scale).exp();
                    weight_sum += weight;
                    for (s, &v) in sum.iter_mut().zip(sample) {
                        *s += weight * f32::from(v);
                    }
                }
            }
            for (o, s) in line[x * c..(x + 1) * c].iter_mut().zip(&sum) {
                *o = (s / weight_sum).round().clamp(0.0, max) as u16;
            }
        }
        line
    })
    .concat();
    Image::from_samples(image.width(), image.height(), image.bits(), image.color(), out)
}
