use super::{Gray, mask_image};
use crate::{Error, Image, Result};

fn sobel_at(at: &impl Fn(isize, isize) -> f32, x: isize, y: isize) -> (f32, f32) {
    let gx = at(x + 1, y - 1) + 2.0 * at(x + 1, y) + at(x + 1, y + 1)
        - at(x - 1, y - 1)
        - 2.0 * at(x - 1, y)
        - at(x - 1, y + 1);
    let gy = at(x - 1, y + 1) + 2.0 * at(x, y + 1) + at(x + 1, y + 1)
        - at(x - 1, y - 1)
        - 2.0 * at(x, y - 1)
        - at(x + 1, y - 1);
    (gx, gy)
}

/// Sobel gradients of an f32 plane (values 0..=255), edge pixels replicated: `(gx, gy)`.
pub(crate) fn sobel_gradients(p: &[f32], w: usize, h: usize) -> (Vec<f32>, Vec<f32>) {
    let at = |x: isize, y: isize| p[y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize];
    (0..h as isize)
        .flat_map(|y| (0..w as isize).map(move |x| (x, y)))
        .map(|(x, y)| sobel_at(&at, x, y))
        .unzip()
}

/// Canny edge detector: Gaussian blur of `sigma`, Sobel gradients, non-maximum suppression and hysteresis. `low` and
/// `high` are Sobel magnitudes of the luminance scaled to 0..=255 (a step from black to white gives 1020); pixels
/// above `high` are edges, pixels above `low` are edges when connected to one. Returns a 0/255 mask.
pub fn canny(image: &Image, low: f32, high: f32, sigma: f32) -> Result<Image> {
    canny_parallel(image, low, high, sigma, 1)
}

/// [`canny`] with the blur and the gradient and suppression rows spread over `threads` threads (same result).
pub fn canny_parallel(image: &Image, low: f32, high: f32, sigma: f32, threads: usize) -> Result<Image> {
    if low > high || low < 0.0 {
        return Err(Error::InvalidArgument("canny: needs 0 <= low <= high".into()));
    }
    let blurred = if sigma > 0.0 {
        image
            .to_color(crate::ColorType::Gray)
            .gaussian_blur_threads(sigma, threads)?
    } else {
        image.clone()
    };
    let gray = Gray::of(&blurred);
    let (w, h) = (gray.w, gray.h);
    let plane = gray.to_f32_255();
    let rows: Vec<usize> = (0..h).collect();
    let at = |x: isize, y: isize| plane[y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize];
    let grad_rows: Vec<Vec<(f32, f32)>> = crate::threading::map_parallel(&rows, threads, |&y| {
        let y = y as isize;
        (0..w as isize).map(|x| sobel_at(&at, x, y)).collect()
    });
    let (gx, gy): (Vec<f32>, Vec<f32>) = grad_rows.into_iter().flatten().unzip();
    let mag: Vec<f32> = gx.iter().zip(&gy).map(|(a, b)| a.hypot(*b)).collect();
    let thin_rows: Vec<Vec<f32>> = crate::threading::map_parallel(&rows, threads, |&y| {
        let mut row = vec![0.0_f32; w];
        if y == 0 || y + 1 >= h {
            return row;
        }
        for x in 1..w.saturating_sub(1) {
            let i = y * w + x;
            let m = mag[i];
            if m <= low {
                continue;
            }
            let (ax, ay) = (gx[i].abs(), gy[i].abs());
            let (a, b) = if ay <= ax * 0.414_213_57 {
                (mag[i - 1], mag[i + 1])
            } else if ay >= ax * 2.414_213_6 {
                (mag[i - w], mag[i + w])
            } else if (gx[i] > 0.0) == (gy[i] > 0.0) {
                (mag[i - w - 1], mag[i + w + 1])
            } else {
                (mag[i - w + 1], mag[i + w - 1])
            };
            if m >= a && m >= b {
                row[x] = m;
            }
        }
        row
    });
    let thin: Vec<f32> = thin_rows.into_iter().flatten().collect();
    let mut edge = vec![false; w * h];
    let mut stack: Vec<usize> = (0..w * h).filter(|&i| thin[i] > high).collect();
    for &i in &stack {
        edge[i] = true;
    }
    while let Some(i) = stack.pop() {
        let (x, y) = ((i % w) as isize, (i / w) as isize);
        for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                continue;
            }
            let j = ny as usize * w + nx as usize;
            if !edge[j] && thin[j] > low {
                edge[j] = true;
                stack.push(j);
            }
        }
    }
    mask_image(w, h, edge.into_iter())
}
