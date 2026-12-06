use super::{Gray, mask_image};
use crate::{Error, Image, Result};

/// Sobel gradients of an f32 plane (values 0..=255), edge pixels replicated: `(gx, gy)`.
pub(crate) fn sobel_gradients(p: &[f32], w: usize, h: usize) -> (Vec<f32>, Vec<f32>) {
    let at = |x: isize, y: isize| p[y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize];
    let (mut gx, mut gy) = (vec![0.0; w * h], vec![0.0; w * h]);
    for y in 0..h as isize {
        for x in 0..w as isize {
            let i = y as usize * w + x as usize;
            gx[i] = at(x + 1, y - 1) + 2.0 * at(x + 1, y) + at(x + 1, y + 1)
                - at(x - 1, y - 1)
                - 2.0 * at(x - 1, y)
                - at(x - 1, y + 1);
            gy[i] = at(x - 1, y + 1) + 2.0 * at(x, y + 1) + at(x + 1, y + 1)
                - at(x - 1, y - 1)
                - 2.0 * at(x, y - 1)
                - at(x + 1, y - 1);
        }
    }
    (gx, gy)
}

/// Canny edge detector: Gaussian blur of `sigma`, Sobel gradients, non-maximum suppression and hysteresis. `low` and
/// `high` are Sobel magnitudes of the luminance scaled to 0..=255 (a step from black to white gives 1020); pixels
/// above `high` are edges, pixels above `low` are edges when connected to one. Returns a 0/255 mask.
pub fn canny(image: &Image, low: f32, high: f32, sigma: f32) -> Result<Image> {
    if low > high || low < 0.0 {
        return Err(Error::InvalidArgument("canny: needs 0 <= low <= high".into()));
    }
    let blurred = if sigma > 0.0 {
        image.to_color(crate::ColorType::Gray).gaussian_blur(sigma)?
    } else {
        image.clone()
    };
    let gray = Gray::of(&blurred);
    let (w, h) = (gray.w, gray.h);
    let plane = gray.to_f32_255();
    let (gx, gy) = sobel_gradients(&plane, w, h);
    let mag: Vec<f32> = gx.iter().zip(&gy).map(|(a, b)| a.hypot(*b)).collect();
    let mut thin = vec![0.0_f32; w * h];
    for y in 1..h.saturating_sub(1) {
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
                thin[i] = m;
            }
        }
    }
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
