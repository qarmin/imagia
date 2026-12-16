use crate::{Error, Image, Result};

/// Replaces the 4-connected region around (`x`, `y`) whose pixels differ from the seed pixel by at most `tolerance` in
/// every channel with `color` (one sample per channel, in the image's bit depth).
pub fn flood_fill(image: &Image, x: u32, y: u32, color: &[u16], tolerance: u16) -> Result<Image> {
    let (w, h, c) = (image.width() as usize, image.height() as usize, image.channels());
    if x as usize >= w || y as usize >= h {
        return Err(Error::InvalidArgument(
            "flood_fill: the seed is outside the image".into(),
        ));
    }
    if color.len() != c {
        return Err(Error::InvalidArgument(format!(
            "flood_fill: the colour needs {c} samples, got {}",
            color.len()
        )));
    }
    let mut samples = image.samples_u16();
    let seed = (y as usize * w + x as usize) * c;
    let reference: Vec<u16> = samples[seed..seed + c].to_vec();
    let similar = |samples: &[u16], p: usize| {
        samples[p * c..(p + 1) * c]
            .iter()
            .zip(&reference)
            .all(|(&a, &b)| a.abs_diff(b) <= tolerance)
    };
    let mut visited = vec![false; w * h];
    let mut region = Vec::new();
    let mut stack = vec![y as usize * w + x as usize];
    visited[stack[0]] = true;
    while let Some(p) = stack.pop() {
        region.push(p);
        let (px, py) = (p % w, p / w);
        let neighbours = [
            (px > 0).then(|| p - 1),
            (px + 1 < w).then(|| p + 1),
            (py > 0).then(|| p - w),
            (py + 1 < h).then(|| p + w),
        ];
        for n in neighbours.into_iter().flatten() {
            if !visited[n] && similar(&samples, n) {
                visited[n] = true;
                stack.push(n);
            }
        }
    }
    let max = image.max_value();
    for p in region {
        for (dst, &v) in samples[p * c..(p + 1) * c].iter_mut().zip(color) {
            *dst = v.min(max);
        }
    }
    Image::from_samples(image.width(), image.height(), image.bits(), image.color(), samples)
}
