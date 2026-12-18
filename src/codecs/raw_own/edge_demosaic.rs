//! Edge directed demosaicing of a 2x2 Bayer mosaic: green along the direction of the smaller gradient (Hamilton and
//! Adams, "Adaptive color plane interpolation in single sensor color electronic camera", US 5629734), red and blue
//! from interpolated colour differences, across the diagonal of the smaller gradient at the opposite colour.

use super::bayer::{BLUE, GREEN, RED};

/// Edge strength below which the plain gradient corrected filters are used, and above which the edge directed ones.
const EDGE_START: f64 = 0.3;
const EDGE_FULL: f64 = 0.8;
/// Keeps flat areas, where both gradients are noise, on the linear filters.
const FLAT_FLOOR: f64 = 0.004;

/// How much of the edge directed result to use at `(x, y)`: 0 in flat or textured areas, 1 along a clear edge (the
/// ratio of the horizontal and vertical gradients of same colour samples two sites apart).
pub(super) fn edge_weight(plane: &[f32], w: usize, h: usize, x: usize, y: usize) -> f64 {
    if x < 2 || y < 2 || x + 2 >= w || y + 2 >= h {
        return 0.0;
    }
    let p = |dx: isize, dy: isize| f64::from(plane[(y as isize + dy) as usize * w + (x as isize + dx) as usize]);
    let centre = p(0, 0);
    let horizontal = (p(-2, 0) - centre).abs() + (p(2, 0) - centre).abs();
    let vertical = (p(0, -2) - centre).abs() + (p(0, 2) - centre).abs();
    let strength = (horizontal - vertical).abs() / (horizontal + vertical + FLAT_FLOOR);
    ((strength - EDGE_START) / (EDGE_FULL - EDGE_START)).clamp(0.0, 1.0)
}

pub(super) struct EdgeBayer {
    pattern: [u8; 4],
}

fn mirror(v: i64, n: usize) -> usize {
    let n = n as i64;
    let v = v.abs();
    (if v >= n { 2 * (n - 1) - v } else { v }).clamp(0, n - 1) as usize
}

impl EdgeBayer {
    pub(super) fn new(pattern: [u8; 4]) -> Self {
        Self { pattern }
    }

    fn colour(&self, x: usize, y: usize) -> u8 {
        self.pattern[(y % 2) * 2 + x % 2]
    }

    /// Interleaved red, green, blue of every sample of the `w x h` plane (both at least 3).
    pub(super) fn demosaic(&self, plane: &[f32], w: usize, h: usize, threads: usize) -> Vec<f32> {
        let sample = |x: i64, y: i64| plane[mirror(y, h) * w + mirror(x, w)];
        let mut green = vec![0.0_f32; w * h];
        crate::threading::for_each_chunk_mut(&mut green, w * 32, threads, |band, rows| {
            for (r, row) in rows.chunks_exact_mut(w).enumerate() {
                let y = band * 32 + r;
                for (x, g) in row.iter_mut().enumerate() {
                    *g = if self.colour(x, y) == GREEN {
                        plane[y * w + x]
                    } else {
                        let (xi, yi) = (x as i64, y as i64);
                        let c = sample(xi, yi);
                        let (l, r) = (sample(xi - 1, yi), sample(xi + 1, yi));
                        let (u, d) = (sample(xi, yi - 1), sample(xi, yi + 1));
                        let h_second = 2.0 * c - sample(xi - 2, yi) - sample(xi + 2, yi);
                        let v_second = 2.0 * c - sample(xi, yi - 2) - sample(xi, yi + 2);
                        let horizontal = l.midpoint(r) + h_second / 4.0;
                        let vertical = u.midpoint(d) + v_second / 4.0;
                        let gradient_h = (l - r).abs() + h_second.abs();
                        let gradient_v = (u - d).abs() + v_second.abs();
                        if gradient_h < gradient_v {
                            horizontal
                        } else if gradient_v < gradient_h {
                            vertical
                        } else {
                            horizontal.midpoint(vertical)
                        }
                    };
                }
            }
        });
        // Colour minus green where the sensor has the colour, zero elsewhere.
        let difference = |colour: u8| -> Vec<f32> {
            (0..w * h)
                .map(|i| {
                    let (x, y) = (i % w, i / w);
                    if self.colour(x, y) == colour {
                        plane[i] - green[i]
                    } else {
                        0.0
                    }
                })
                .collect()
        };
        let (red_minus, blue_minus) = (difference(RED), difference(BLUE));
        let at = |plane: &[f32], x: i64, y: i64| plane[mirror(y, h) * w + mirror(x, w)];
        let mut out = vec![0.0_f32; w * h * 3];
        crate::threading::for_each_chunk_mut(&mut out, w * 3 * 32, threads, |band, rows| {
            for (r, row) in rows.chunks_exact_mut(w * 3).enumerate() {
                let y = band * 32 + r;
                for (x, px) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                    let (xi, yi) = (x as i64, y as i64);
                    let g = green[y * w + x];
                    let colour = self.colour(x, y);
                    let diagonal = |d: &[f32]| {
                        let (nw, ne) = (at(d, xi - 1, yi - 1), at(d, xi + 1, yi - 1));
                        let (sw, se) = (at(d, xi - 1, yi + 1), at(d, xi + 1, yi + 1));
                        let (rising, falling) = ((ne - sw).abs(), (nw - se).abs());
                        if rising < falling {
                            ne.midpoint(sw)
                        } else if falling < rising {
                            nw.midpoint(se)
                        } else {
                            (nw + ne + sw + se) / 4.0
                        }
                    };
                    let across = |d: &[f32]| at(d, xi - 1, yi).midpoint(at(d, xi + 1, yi));
                    let along = |d: &[f32]| at(d, xi, yi - 1).midpoint(at(d, xi, yi + 1));
                    let (red, blue) = match colour {
                        RED => (plane[y * w + x], g + diagonal(&blue_minus)),
                        BLUE => (g + diagonal(&red_minus), plane[y * w + x]),
                        _ if self.colour(x + 1, y) == RED => (g + across(&red_minus), g + along(&blue_minus)),
                        _ => (g + along(&red_minus), g + across(&blue_minus)),
                    };
                    px.copy_from_slice(&[red, g, blue]);
                }
            }
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vertical_edge_does_not_leak_further_than_two_columns() {
        let (w, h) = (24, 24);
        let truth = |x: usize| if x < 11 { [0.9_f32, 0.2, 0.1] } else { [0.1, 0.7, 0.9] };
        let pattern = [0u8, 1, 1, 2];
        let plane: Vec<f32> = (0..w * h)
            .map(|i| truth(i % w)[usize::from(pattern[(i / w % 2) * 2 + i % w % 2])])
            .collect();
        let out = EdgeBayer::new(pattern).demosaic(&plane, w, h, 1);
        for y in 3..h - 3 {
            for x in (3..w - 3).filter(|&x| x.abs_diff(10) > 2 && x.abs_diff(11) > 2) {
                for c in 0..3 {
                    assert!((out[(y * w + x) * 3 + c] - truth(x)[c]).abs() < 1e-4, "{x},{y},{c}");
                }
            }
        }
    }

    #[test]
    fn a_grey_ramp_is_reproduced_exactly() {
        let (w, h) = (16, 12);
        let plane: Vec<f32> = (0..w * h).map(|i| ((i % w) * 3 + (i / w) * 5) as f32 / 100.0).collect();
        let out = EdgeBayer::new([0, 1, 1, 2]).demosaic(&plane, w, h, 1);
        for y in 2..h - 2 {
            for x in 2..w - 2 {
                for c in 0..3 {
                    assert!(
                        (out[(y * w + x) * 3 + c] - plane[y * w + x]).abs() < 1e-4,
                        "{x},{y},{c}"
                    );
                }
            }
        }
    }
}
