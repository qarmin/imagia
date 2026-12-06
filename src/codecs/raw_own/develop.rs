//! Raw samples to a 16-bit RGB picture: levels, bilinear demosaicing for any repeat pattern of red, green and blue
//! filters, camera colour to sRGB, optional gamma. Written from the DNG processing model.

use super::color::{self, Matrix};
use super::{Cfa, RawMosaic, unsupported};
use crate::{ColorType, Image, Result};

/// How the developed picture is encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    /// The sRGB transfer curve, ready to display.
    #[default]
    Srgb,
    /// Linear light, for comparisons with other converters and further processing.
    Linear,
}

const MAX_RADIUS: i32 = 3;

/// For every pattern position and output colour the offsets of the nearest same-colour sites (own site for the colour
/// the position has itself); a window of growing radius is searched until it holds at least one.
fn taps(cfa: &Cfa) -> Vec<Vec<(i32, i32)>> {
    let mut table = Vec::with_capacity(cfa.rows * cfa.cols * 3);
    for py in 0..cfa.rows {
        for px in 0..cfa.cols {
            for colour in 0..3_u8 {
                let at = |dx: i32, dy: i32| {
                    let x = (px as i32 + dx).rem_euclid(cfa.cols as i32) as usize;
                    let y = (py as i32 + dy).rem_euclid(cfa.rows as i32) as usize;
                    cfa.pattern[y * cfa.cols + x]
                };
                let mut found = Vec::new();
                if at(0, 0) == colour {
                    found.push((0, 0));
                } else {
                    for radius in 1..=MAX_RADIUS {
                        for dy in -radius..=radius {
                            for dx in -radius..=radius {
                                if (dx != 0 || dy != 0) && at(dx, dy) == colour {
                                    found.push((dx, dy));
                                }
                            }
                        }
                        if !found.is_empty() {
                            break;
                        }
                    }
                }
                table.push(found);
            }
        }
    }
    table
}

fn srgb_encode(linear: f64) -> f64 {
    if linear <= 0.003_130_8 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// Maps a linear value quantised to 16 bits to the output encoding.
fn output_table(tone: Tone) -> Vec<u16> {
    (0..=65535_u32)
        .map(|i| {
            let linear = f64::from(i) / 65535.0;
            let v = match tone {
                Tone::Srgb => srgb_encode(linear),
                Tone::Linear => linear,
            };
            (v * 65535.0 + 0.5) as u16
        })
        .collect()
}

fn plane_scale(mosaic: &RawMosaic, plane: usize) -> f64 {
    let [rows, cols] = mosaic.black_repeat;
    let black_max = (0..rows * cols)
        .filter_map(|i| mosaic.black.get(i * mosaic.planes + plane))
        .fold(0.0_f64, |a, &b| a.max(b));
    let span = mosaic.white.get(plane).copied().unwrap_or(65535.0) - black_max;
    if span > 0.0 { 1.0 / span } else { 1.0 }
}

/// Levels applied to the active area of a single plane mosaic: `(sample - black) / (white - black)`.
fn normalise_mosaic(mosaic: &RawMosaic, threads: usize) -> (Vec<f32>, usize, usize) {
    let [top, left, bottom, right] = mosaic.active_area.map(|v| v as usize);
    let (w, h) = (right - left, bottom - top);
    let scale = plane_scale(mosaic, 0);
    let mut out = vec![0.0_f32; w * h];
    crate::threading::for_each_chunk_mut(&mut out, w * 64, threads, |band, rows| {
        for (r, row) in rows.chunks_exact_mut(w).enumerate() {
            let y = top + band * 64 + r;
            let source = &mosaic.samples[y * mosaic.width as usize + left..y * mosaic.width as usize + right];
            for (x, (o, &s)) in row.iter_mut().zip(source).enumerate() {
                *o = ((f64::from(s) - mosaic.black_at(left + x, y, 0)) * scale) as f32;
            }
        }
    });
    (out, w, h)
}

pub(super) fn develop(mosaic: &RawMosaic, tone: Tone, threads: usize) -> Result<Image> {
    let [cx, cy, cw, ch] = mosaic.crop.map(|v| v as usize);
    let [top, left, ..] = mosaic.active_area.map(|v| v as usize);
    let table = output_table(tone);
    let mut out = vec![0_u16; cw * ch * 3];
    match (mosaic.planes, &mosaic.cfa) {
        (1, Some(cfa)) => {
            if !cfa.is_rgb() {
                return Err(unsupported("colour filters other than red, green and blue"));
            }
            let matrix = color::camera_to_srgb(mosaic)?;
            let (plane, aw, ah) = normalise_mosaic(mosaic, threads);
            let taps = taps(cfa);
            crate::threading::for_each_chunk_mut(&mut out, cw * 3 * 32, threads, |band, rows| {
                for (r, row) in rows.chunks_exact_mut(cw * 3).enumerate() {
                    let y = cy + band * 32 + r;
                    for (x, px) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                        let x = cx + x;
                        let position = (y % cfa.rows) * cfa.cols + x % cfa.cols;
                        let mut rgb = [0.0_f64; 3];
                        for (colour, v) in rgb.iter_mut().enumerate() {
                            let (mut sum, mut n) = (0.0_f32, 0_u32);
                            for &(dx, dy) in &taps[position * 3 + colour] {
                                let (sx, sy) = (x as i32 + dx, y as i32 + dy);
                                if sx >= 0 && sy >= 0 && (sx as usize) < aw && (sy as usize) < ah {
                                    sum += plane[sy as usize * aw + sx as usize];
                                    n += 1;
                                }
                            }
                            *v = if n > 0 { f64::from(sum) / f64::from(n) } else { 0.0 };
                        }
                        write_pixel(px, &matrix, rgb, &table);
                    }
                }
            });
        }
        (3, _) => {
            let matrix = color::camera_to_srgb(mosaic)?;
            let scales = [0, 1, 2].map(|p| plane_scale(mosaic, p));
            crate::threading::for_each_chunk_mut(&mut out, cw * 3 * 32, threads, |band, rows| {
                for (r, row) in rows.chunks_exact_mut(cw * 3).enumerate() {
                    let y = top + cy + band * 32 + r;
                    for (x, px) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                        let x = left + cx + x;
                        let base = (y * mosaic.width as usize + x) * 3;
                        let rgb = [0, 1, 2]
                            .map(|p| (f64::from(mosaic.samples[base + p]) - mosaic.black_at(x, y, p)) * scales[p]);
                        write_pixel(px, &matrix, rgb, &table);
                    }
                }
            });
        }
        (1, None) => {
            let scale = plane_scale(mosaic, 0);
            for (r, row) in out.chunks_exact_mut(cw * 3).enumerate() {
                let y = top + cy + r;
                for (x, px) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                    let x = left + cx + x;
                    let v =
                        (f64::from(mosaic.samples[y * mosaic.width as usize + x]) - mosaic.black_at(x, y, 0)) * scale;
                    let q = table[(v.clamp(0.0, 1.0) * 65535.0 + 0.5) as usize];
                    px.fill(q);
                }
            }
        }
        (n, _) => return Err(unsupported(format!("{n} sample planes"))),
    }
    Image::from_u16(cw as u32, ch as u32, 16, ColorType::Rgb, out)
}

fn write_pixel(px: &mut [u16], matrix: &Matrix, rgb: [f64; 3], table: &[u16]) {
    for (c, out) in px.iter_mut().enumerate() {
        let v: f64 = (0..3).map(|k| matrix[c][k] * rgb[k]).sum();
        *out = table[(v.clamp(0.0, 1.0) * 65535.0 + 0.5) as usize];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bayer_taps_are_bilinear() {
        let cfa = Cfa {
            rows: 2,
            cols: 2,
            pattern: vec![0, 1, 1, 2],
        };
        let t = taps(&cfa);
        let at = |px: usize, py: usize, colour: usize| &t[(py * 2 + px) * 3 + colour];
        assert_eq!(at(0, 0, 0), &vec![(0, 0)]);
        assert_eq!(at(0, 0, 1).len(), 4);
        assert_eq!(at(0, 0, 2).len(), 4);
        assert_eq!(at(1, 0, 0).len(), 2);
        assert_eq!(at(1, 0, 2).len(), 2);
    }

    #[test]
    fn x_trans_style_pattern_finds_every_colour() {
        let cfa = Cfa {
            rows: 6,
            cols: 6,
            pattern: vec![
                1, 2, 1, 1, 0, 1, 0, 1, 0, 2, 1, 2, 1, 2, 1, 1, 0, 1, 1, 0, 1, 1, 2, 1, 2, 1, 2, 0, 1, 0, 1, 0, 1, 2,
                1, 2,
            ],
        };
        assert!(taps(&cfa).iter().all(|t| !t.is_empty()));
    }

    #[test]
    fn srgb_curve_endpoints() {
        let t = output_table(Tone::Srgb);
        assert_eq!((t[0], t[65535]), (0, 65535));
        assert!(t[10000] > 10000);
        assert_eq!(output_table(Tone::Linear)[30000], 30000);
    }
}
