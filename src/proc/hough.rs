use super::Gray;
use crate::{Error, Image, Result};

/// A line `x * cos(theta) + y * sin(theta) = rho` (pixel coordinates, origin at the top left corner).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoughLine {
    pub rho: f32,
    pub theta: f32,
    pub votes: u32,
}

/// Hough transform for lines over the non-zero pixels (typically a [`canny`](super::canny) mask): `angles` steps over
/// 0..pi, lines with at least `min_votes` votes that are maxima of their 3x3 accumulator neighbourhood, most votes first.
pub fn hough_lines(image: &Image, angles: usize, min_votes: u32) -> Result<Vec<HoughLine>> {
    if angles < 2 {
        return Err(Error::InvalidArgument("hough_lines: needs at least 2 angles".into()));
    }
    let gray = Gray::of(image);
    let (w, h) = (gray.w, gray.h);
    let diagonal = ((w * w + h * h) as f64).sqrt().ceil() as usize;
    let rows = 2 * diagonal + 1;
    let trig: Vec<(f64, f64)> = (0..angles)
        .map(|a| (a as f64 * core::f64::consts::PI / angles as f64).sin_cos())
        .collect();
    let mut acc = vec![0_u32; rows * angles];
    for y in 0..h {
        for x in 0..w {
            if gray.at(x, y) == 0 {
                continue;
            }
            for (a, &(s, c)) in trig.iter().enumerate() {
                let rho = (x as f64 * c + y as f64 * s).round() as isize + diagonal as isize;
                acc[rho as usize * angles + a] += 1;
            }
        }
    }
    let mut lines = Vec::new();
    for r in 0..rows {
        for a in 0..angles {
            let v = acc[r * angles + a];
            if v < min_votes.max(1) {
                continue;
            }
            let local_max = (r.saturating_sub(1)..=(r + 1).min(rows - 1))
                .all(|nr| (a.saturating_sub(1)..=(a + 1).min(angles - 1)).all(|na| acc[nr * angles + na] <= v));
            if local_max {
                lines.push(HoughLine {
                    rho: r as f32 - diagonal as f32,
                    theta: (a as f64 * core::f64::consts::PI / angles as f64) as f32,
                    votes: v,
                });
            }
        }
    }
    lines.sort_by_key(|l| core::cmp::Reverse(l.votes));
    Ok(lines)
}
