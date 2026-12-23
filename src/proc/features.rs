use super::{Gray, edges::sobel_gradients};
use crate::{Error, Image, Result};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub x: u32,
    pub y: u32,
    pub score: f32,
}

/// Harris corners: response `det(M) - k * trace(M)^2` of the structure tensor summed over a `(2 * radius + 1)` window
/// (`k` is usually 0.04), local maxima of the 3x3 neighbourhood above `threshold` times the strongest response.
/// Strongest first.
pub fn harris_corners(image: &Image, k: f32, radius: usize, threshold: f32) -> Vec<Corner> {
    harris_corners_parallel(image, k, radius, threshold, 1)
}

/// [`harris_corners`] with the window sums and the response computed on `threads` threads (same result).
pub fn harris_corners_parallel(image: &Image, k: f32, radius: usize, threshold: f32, threads: usize) -> Vec<Corner> {
    let gray = Gray::of(image);
    let (w, h) = (gray.w, gray.h);
    if w < 3 || h < 3 {
        return Vec::new();
    }
    let (gx, gy) = sobel_gradients(&gray.to_f32_255(), w, h);
    let line_ids: Vec<usize> = (0..h).collect();
    let tensor = |f: &(dyn Fn(usize) -> f32 + Sync)| -> Vec<f32> {
        let rows: Vec<f32> = crate::threading::map_parallel(&line_ids, threads, |&y| {
            (0..w)
                .map(|x| {
                    let (x0, x1) = (x.saturating_sub(radius), x.saturating_add(radius).min(w - 1) + 1);
                    (x0..x1).map(|sx| f(y * w + sx)).sum::<f32>()
                })
                .collect::<Vec<f32>>()
        })
        .concat();
        crate::threading::map_parallel(&line_ids, threads, |&y| {
            let (y0, y1) = (y.saturating_sub(radius), y.saturating_add(radius).min(h - 1) + 1);
            (0..w)
                .map(|x| (y0..y1).map(|sy| rows[sy * w + x]).sum::<f32>())
                .collect::<Vec<f32>>()
        })
        .concat()
    };
    let (a, b, c) = (
        tensor(&|i| gx[i] * gx[i]),
        tensor(&|i| gy[i] * gy[i]),
        tensor(&|i| gx[i] * gy[i]),
    );
    #[allow(clippy::suspicious_operation_groupings, reason = "determinant: Ixx * Iyy - Ixy^2")]
    let response: Vec<f32> = crate::threading::map_parallel(&line_ids, threads, |&y| {
        (y * w..(y + 1) * w)
            .map(|i| (a[i] * b[i] - c[i] * c[i]) - k * (a[i] + b[i]).powi(2))
            .collect::<Vec<f32>>()
    })
    .concat();
    let peak = response.iter().copied().fold(0.0_f32, f32::max);
    let mut corners = Vec::new();
    if peak <= 0.0 {
        return corners;
    }
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let r = response[y * w + x];
            if r <= threshold * peak {
                continue;
            }
            let is_max = (y - 1..=y + 1).all(|ny| (x - 1..=x + 1).all(|nx| response[ny * w + nx] <= r));
            if is_max {
                corners.push(Corner {
                    x: x as u32,
                    y: y as u32,
                    score: r,
                });
            }
        }
    }
    corners.sort_by(|p, q| q.score.total_cmp(&p.score));
    corners
}

const CIRCLE: [(isize, isize); 16] = [
    (0, -3),
    (1, -3),
    (2, -2),
    (3, -1),
    (3, 0),
    (3, 1),
    (2, 2),
    (1, 3),
    (0, 3),
    (-1, 3),
    (-2, 2),
    (-3, 1),
    (-3, 0),
    (-3, -1),
    (-2, -2),
    (-1, -3),
];

/// FAST-9 corners: a pixel is a corner when nine contiguous pixels of the radius 3 circle are all brighter than it
/// plus `threshold` or all darker than it minus `threshold` (in 0..=255 luminance). With `non_max` only the strongest
/// corner of every 3x3 neighbourhood stays. Strongest first.
pub fn fast_corners(image: &Image, threshold: u8, non_max: bool) -> Result<Vec<Corner>> {
    fast_corners_parallel(image, threshold, non_max, 1)
}

/// [`fast_corners`] with the corner test of the rows spread over `threads` threads (same result).
pub fn fast_corners_parallel(image: &Image, threshold: u8, non_max: bool, threads: usize) -> Result<Vec<Corner>> {
    if threshold == 0 {
        return Err(Error::InvalidArgument("fast_corners: threshold 0".into()));
    }
    let gray = Gray::of(image);
    let (w, h) = (gray.w, gray.h);
    if w < 7 || h < 7 {
        return Ok(Vec::new());
    }
    let plane: Vec<i32> = gray.to_f32_255().iter().map(|&v| v.round() as i32).collect();
    let t = i32::from(threshold);
    let rows: Vec<usize> = (3..h - 3).collect();
    let mut score = vec![0_i32; 3 * w];
    score.extend(
        crate::threading::map_parallel(&rows, threads, |&y| {
            let mut row = vec![0_i32; w];
            for x in 3..w - 3 {
                let p = plane[y * w + x];
                let ring: [i32; 16] = core::array::from_fn(|i| {
                    let (dx, dy) = CIRCLE[i];
                    plane[(y as isize + dy) as usize * w + (x as isize + dx) as usize] - p
                });
                let run = |sign: i32| {
                    let flags = ring.map(|d| d * sign > t);
                    (0..16).any(|s| (0..9).all(|k| flags[(s + k) % 16]))
                };
                if run(1) || run(-1) {
                    row[x] = ring.iter().map(|d| (d.abs() - t).max(0)).sum::<i32>().max(1);
                }
            }
            row
        })
        .concat(),
    );
    score.resize(w * h, 0);
    let mut corners = Vec::new();
    for y in 3..h - 3 {
        for x in 3..w - 3 {
            let s = score[y * w + x];
            if s == 0 {
                continue;
            }
            if non_max
                && (y - 1..=y + 1).any(|ny| (x - 1..=x + 1).any(|nx| (nx, ny) != (x, y) && score[ny * w + nx] > s))
            {
                continue;
            }
            corners.push(Corner {
                x: x as u32,
                y: y as u32,
                score: s as f32,
            });
        }
    }
    corners.sort_by(|p, q| q.score.total_cmp(&p.score));
    Ok(corners)
}
