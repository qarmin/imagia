//! Raw samples to a 16-bit RGB picture: levels, demosaicing (Malvar-He-Cutler for 2x2 Bayer, blended with an edge directed
//! interpolation along clear edges, bilinear green and colour
//! differences for any other repeat pattern of red, green and blue filters), camera colour to sRGB, optional gamma.
//! Written from the DNG processing model.

use super::{
    Cfa, RawMosaic, SensorLayout,
    color::{self, Matrix},
    edge_demosaic::{EdgeBayer, edge_weight},
    opcodes, unsupported,
};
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
/// The edge directed planes take 12 bytes per sample; larger mosaics use the linear filters only.
const MAX_EDGE_PIXELS: usize = 48_000_000;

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

pub(super) fn srgb_encode(linear: f64) -> f64 {
    if linear <= 0.003_130_8 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// Maps a linear value quantised to 16 bits to the output encoding.
pub(super) fn output_table(tone: Tone) -> Vec<u16> {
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
    // The largest delta of the rows (columns) that share a row (column) of the black pattern.
    let highest = |deltas: &[f64], at: usize, period: usize| {
        deltas
            .iter()
            .skip(at)
            .step_by(period)
            .copied()
            .reduce(f64::max)
            .unwrap_or(0.0)
    };
    let black_max = (0..rows * cols)
        .filter_map(|i| {
            let base = mosaic.black.get(i * mosaic.planes + plane)?;
            Some(base + highest(&mosaic.black_delta_h, i % cols, cols) + highest(&mosaic.black_delta_v, i / cols, rows))
        })
        .fold(0.0_f64, f64::max);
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
                let v = (f64::from(s) - mosaic.black_at(left + x, y, 0)) * scale;
                *o = if mosaic.opcode_list2.is_empty() {
                    v as f32
                } else {
                    opcodes::apply(&mosaic.opcode_list2, x, y - top, w, h, 0, v) as f32
                };
            }
        }
    });
    (out, w, h)
}

pub(super) fn develop(mosaic: &RawMosaic, tone: Tone, threads: usize) -> Result<Image> {
    let mut image = develop_square(mosaic, tone, threads)?;
    for op in &mosaic.opcode_list3 {
        match op {
            opcodes::Opcode::WarpRectilinear { planes, centre } => {
                image = super::warp::warp_rectilinear(&image, planes, *centre)?;
            }
            opcodes::Opcode::WarpFisheye { planes, centre } => {
                image = super::warp::warp_fisheye(&image, planes, *centre)?;
            }
            opcodes::Opcode::TrimBounds {
                rect: [top, left, bottom, right],
            } => {
                let (bottom, right) = ((*bottom).min(image.height()), (*right).min(image.width()));
                if *top < bottom && *left < right {
                    image = image.crop(*left, *top, right - left, bottom - top)?;
                }
            }
            _ => {}
        }
    }
    let [sx, sy] = mosaic.default_scale;
    if (sx - 1.0).abs() < 1e-9 && (sy - 1.0).abs() < 1e-9 {
        return Ok(image);
    }
    let scaled = |n: u32, s: f64| ((f64::from(n) * s).round() as u32).max(1);
    image.resize(
        scaled(image.width(), sx),
        scaled(image.height(), sy),
        crate::ops::Filter::Lanczos3,
    )
}

pub(super) fn develop_square(mosaic: &RawMosaic, tone: Tone, threads: usize) -> Result<Image> {
    let fixed;
    let mosaic = if mosaic.planes == 1 && !mosaic.opcode_list1.is_empty() {
        let mut copy = mosaic.clone();
        let [top, left, ..] = mosaic.active_area.map(|v| v as usize);
        let cfa = mosaic.cfa.as_ref();
        opcodes::fix_bad_pixels(
            &mosaic.opcode_list1,
            &mut copy.samples,
            mosaic.width as usize,
            |x, y| {
                cfa.map_or(0, |c| {
                    c.colour_at(x + left * c.cols.saturating_sub(1), y + top * c.rows.saturating_sub(1))
                })
            },
        );
        fixed = copy;
        &fixed
    } else {
        mosaic
    };
    if let SensorLayout::Diagonal { interleaved } = mosaic.layout {
        return super::superccd::develop(mosaic, interleaved, tone, threads);
    }
    let [cx, cy, cw, ch] = mosaic.crop.map(|v| v as usize);
    let [top, left, ..] = mosaic.active_area.map(|v| v as usize);
    let table = output_table(tone);
    let mut out = vec![0_u16; cw * ch * 3];
    match (mosaic.planes, &mosaic.cfa) {
        (1, Some(cfa)) => {
            if !cfa.is_rgb() {
                return Err(unsupported("colour filters other than red, green and blue"));
            }
            let matrix = Colour::new(mosaic)?;
            let (plane, aw, ah) = normalise_mosaic(mosaic, threads);
            if let Some(bayer) = Bayer::of(cfa)
                && aw >= 3
                && ah >= 3
            {
                let edge = if aw * ah <= MAX_EDGE_PIXELS {
                    EdgeBayer::new(bayer.pattern).demosaic(&plane, aw, ah, threads)
                } else {
                    Vec::new()
                };
                crate::threading::for_each_chunk_mut(&mut out, cw * 3 * 32, threads, |band, rows| {
                    for (r, row) in rows.chunks_exact_mut(cw * 3).enumerate() {
                        let y = cy + band * 32 + r;
                        for (x, px) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                            let mut rgb = bayer.interpolate(&plane, aw, ah, cx + x, y);
                            let weight = if edge.is_empty() {
                                0.0
                            } else {
                                edge_weight(&plane, aw, ah, cx + x, y)
                            };
                            if weight > 0.0 {
                                let at = ((y * aw) + cx + x) * 3;
                                for (c, v) in rgb.iter_mut().enumerate() {
                                    *v += weight * (f64::from(edge[at + c]) - *v);
                                }
                            }
                            let rgb = demosaiced_opcodes(mosaic, rgb, cx + x, y, aw, ah);
                            write_pixel(px, &matrix, rgb, &table);
                        }
                    }
                });
                return Image::from_u16(cw as u32, ch as u32, 16, ColorType::Rgb, out);
            }
            let taps = taps(cfa);
            let green = green_plane(&plane, aw, ah, cfa, &taps, threads);
            crate::threading::for_each_chunk_mut(&mut out, cw * 3 * 32, threads, |band, rows| {
                for (r, row) in rows.chunks_exact_mut(cw * 3).enumerate() {
                    let y = cy + band * 32 + r;
                    for (x, px) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                        let x = cx + x;
                        let rgb = colour_difference(&plane, &green, aw, ah, cfa, &taps, x, y);
                        let rgb = demosaiced_opcodes(mosaic, rgb, x, y, aw, ah);
                        write_pixel(px, &matrix, rgb, &table);
                    }
                }
            });
        }
        (3, _) => {
            let matrix = Colour::new(mosaic)?;
            let scales = [0, 1, 2].map(|p| plane_scale(mosaic, p));
            let [_, _, bottom, right] = mosaic.active_area.map(|v| v as usize);
            let (aw, ah) = (right - left, bottom - top);
            crate::threading::for_each_chunk_mut(&mut out, cw * 3 * 32, threads, |band, rows| {
                for (r, row) in rows.chunks_exact_mut(cw * 3).enumerate() {
                    let y = top + cy + band * 32 + r;
                    for (x, px) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                        let x = left + cx + x;
                        let base = (y * mosaic.width as usize + x) * 3;
                        let (ax, ay) = (x - left, y - top);
                        let rgb = [0, 1, 2].map(|p| {
                            let v = (f64::from(mosaic.samples[base + p]) - mosaic.black_at(x, y, p)) * scales[p];
                            if mosaic.opcode_list2.is_empty() {
                                v
                            } else {
                                opcodes::apply(&mosaic.opcode_list2, ax, ay, aw, ah, p, v)
                            }
                        });
                        let rgb = demosaiced_opcodes(mosaic, rgb, ax, ay, aw, ah);
                        write_pixel(px, &matrix, rgb, &table);
                    }
                }
            });
        }
        (1, None) => {
            let (plane, aw, ah) = normalise_mosaic(mosaic, threads);
            for (r, row) in out.chunks_exact_mut(cw * 3).enumerate() {
                let y = cy + r;
                for (x, px) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                    let x = cx + x;
                    let v = opcodes::apply(&mosaic.opcode_list3, x, y, aw, ah, 0, f64::from(plane[y * aw + x]));
                    px.fill(table[(v.clamp(0.0, 1.0) * 65535.0 + 0.5) as usize]);
                }
            }
        }
        (n, _) => return Err(unsupported(format!("{n} sample planes"))),
    }
    Image::from_u16(cw as u32, ch as u32, 16, ColorType::Rgb, out)
}

/// A 2x2 red, green, green, blue pattern, demosaiced with the gradient-corrected linear filters of Malvar, He and Cutler
/// ("High-quality linear interpolation for demosaicing of Bayer-patterned color images", ICASSP 2004).
struct Bayer {
    pattern: [u8; 4],
}

impl Bayer {
    fn of(cfa: &Cfa) -> Option<Self> {
        let pattern: [u8; 4] = cfa.pattern.as_slice().try_into().ok()?;
        let count = |c| pattern.iter().filter(|&&p| p == c).count();
        (cfa.rows == 2 && cfa.cols == 2 && count(0) == 1 && count(1) == 2 && count(2) == 1).then_some(Self { pattern })
    }

    fn colour(&self, x: usize, y: usize) -> u8 {
        self.pattern[(y % 2) * 2 + x % 2]
    }

    /// Red, green and blue at `(x, y)` of the plane; outside samples are mirrored, which keeps their colour.
    fn interpolate(&self, plane: &[f32], w: usize, h: usize, x: usize, y: usize) -> [f64; 3] {
        let colour = self.colour(x, y);
        let row_colour = self.colour(x + 1, y);
        if x >= 2 && y >= 2 && x + 2 < w && y + 2 < h {
            let at = |dx: i32, dy: i32| f64::from(plane[(y as i32 + dy) as usize * w + (x as i32 + dx) as usize]);
            Self::filters(at, colour, row_colour)
        } else {
            let mirror = |v: i32, n: usize| {
                let n = n as i32;
                let v = v.abs();
                (if v >= n { 2 * (n - 1) - v } else { v }).clamp(0, n - 1) as usize
            };
            let at = |dx: i32, dy: i32| f64::from(plane[mirror(y as i32 + dy, h) * w + mirror(x as i32 + dx, w)]);
            Self::filters(at, colour, row_colour)
        }
    }

    #[inline(always)]
    fn filters(at: impl Fn(i32, i32) -> f64, colour: u8, row_colour: u8) -> [f64; 3] {
        let centre = at(0, 0);
        let diagonal = || at(-1, -1) + at(1, -1) + at(-1, 1) + at(1, 1);
        let (row_near, row_far) = (at(-1, 0) + at(1, 0), at(-2, 0) + at(2, 0));
        let (column_near, column_far) = (at(0, -1) + at(0, 1), at(0, -2) + at(0, 2));
        let mut rgb = [0.0; 3];
        if colour == 1 {
            let d = diagonal();
            let row_colour = usize::from(row_colour);
            rgb[1] = centre;
            rgb[row_colour] = (5.0 * centre + 4.0 * row_near - d - row_far + 0.5 * column_far) / 8.0;
            rgb[2 - row_colour] = (5.0 * centre + 4.0 * column_near - d - column_far + 0.5 * row_far) / 8.0;
        } else {
            let c = usize::from(colour);
            let far = row_far + column_far;
            rgb[c] = centre;
            rgb[1] = (4.0 * centre + 2.0 * (row_near + column_near) - far) / 8.0;
            rgb[2 - c] = (6.0 * centre + 2.0 * diagonal() - 1.5 * far) / 8.0;
        }
        rgb
    }
}

/// Mean of `value` over the taps of `colour` at `(x, y)` that lie inside the `w x h` plane.
fn tap_mean(taps: &[(i32, i32)], w: usize, h: usize, x: usize, y: usize, value: impl Fn(usize) -> f32) -> f64 {
    let (mut sum, mut n) = (0.0_f32, 0_u32);
    for &(dx, dy) in taps {
        let (sx, sy) = (x as i32 + dx, y as i32 + dy);
        if sx >= 0 && sy >= 0 && (sx as usize) < w && (sy as usize) < h {
            sum += value(sy as usize * w + sx as usize);
            n += 1;
        }
    }
    if n > 0 { f64::from(sum) / f64::from(n) } else { 0.0 }
}

/// Green everywhere: the sample at green sites, the mean of the nearest greens elsewhere.
fn green_plane(plane: &[f32], w: usize, h: usize, cfa: &Cfa, taps: &[Vec<(i32, i32)>], threads: usize) -> Vec<f32> {
    let mut green = vec![0.0_f32; w * h];
    crate::threading::for_each_chunk_mut(&mut green, w * 64, threads, |band, rows| {
        for (r, row) in rows.chunks_exact_mut(w).enumerate() {
            let y = band * 64 + r;
            for (x, g) in row.iter_mut().enumerate() {
                let position = (y % cfa.rows) * cfa.cols + x % cfa.cols;
                *g = tap_mean(&taps[position * 3 + 1], w, h, x, y, |i| plane[i]) as f32;
            }
        }
    });
    green
}

/// Red and blue by interpolating their difference to green (smoother than the colours themselves, so edges keep
/// less false colour than plain bilinear), green from the green plane; for patterns other than 2x2 Bayer (X-Trans).
#[expect(clippy::too_many_arguments)]
fn colour_difference(
    plane: &[f32],
    green: &[f32],
    w: usize,
    h: usize,
    cfa: &Cfa,
    taps: &[Vec<(i32, i32)>],
    x: usize,
    y: usize,
) -> [f64; 3] {
    let position = (y % cfa.rows) * cfa.cols + x % cfa.cols;
    let g = f64::from(green[y * w + x]);
    let difference = |colour: usize| tap_mean(&taps[position * 3 + colour], w, h, x, y, |i| plane[i] - green[i]);
    [g + difference(0), g, g + difference(2)]
}

/// `OpcodeList3` on one demosaiced pixel at `(x, y)` of the active area.
fn demosaiced_opcodes(mosaic: &RawMosaic, rgb: [f64; 3], x: usize, y: usize, w: usize, h: usize) -> [f64; 3] {
    if mosaic.opcode_list3.is_empty() {
        return rgb;
    }
    core::array::from_fn(|p| opcodes::apply(&mosaic.opcode_list3, x, y, w, h, p, rgb[p]))
}

/// Camera to sRGB split into the white balance and the rest, so white balanced values can be clipped at the sensor
/// saturation before the matrix: clipped highlights stay white instead of turning magenta.
struct Colour {
    balance: [f64; 3],
    matrix: Matrix,
}

impl Colour {
    fn new(mosaic: &RawMosaic) -> Result<Self> {
        let full = color::camera_to_srgb(mosaic)?;
        let neutral = color::camera_neutral(mosaic).unwrap_or([1.0; 3]);
        let highest = neutral.iter().copied().fold(0.0, f64::max);
        let neutral = neutral.map(|n| n / highest);
        Ok(Self {
            balance: neutral.map(|n| 1.0 / n),
            matrix: full.map(|row| [0, 1, 2].map(|k| row[k] * neutral[k])),
        })
    }
}

fn write_pixel(px: &mut [u16], colour: &Colour, rgb: [f64; 3], table: &[u16]) {
    let balanced: [f64; 3] = core::array::from_fn(|k| (rgb[k] * colour.balance[k]).min(1.0));
    for (c, out) in px.iter_mut().enumerate() {
        let v: f64 = (0..3).map(|k| colour.matrix[c][k] * balanced[k]).sum();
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
    fn malvar_filters_reproduce_a_grey_ramp_exactly() {
        let (w, h) = (16, 12);
        let plane: Vec<f32> = (0..w * h).map(|i| ((i % w) * 3 + (i / w) * 5) as f32 / 200.0).collect();
        for pattern in [[0, 1, 1, 2], [1, 0, 2, 1], [2, 1, 1, 0], [1, 2, 0, 1]] {
            let bayer = Bayer::of(&Cfa {
                rows: 2,
                cols: 2,
                pattern: pattern.to_vec(),
            })
            .unwrap();
            for y in 2..h - 2 {
                for x in 2..w - 2 {
                    let expected = f64::from(plane[y * w + x]);
                    let rgb = bayer.interpolate(&plane, w, h, x, y);
                    assert!(
                        rgb.iter().all(|v| (v - expected).abs() < 1e-6),
                        "{pattern:?} {x},{y}: {rgb:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn malvar_beats_bilinear_on_a_smooth_colour_picture() {
        let (w, h) = (96, 96);
        let truth = |x: usize, y: usize| -> [f64; 3] {
            let (fx, fy) = (x as f64, y as f64);
            let base = 0.5 + 0.3 * ((fx * 0.35).sin() * (fy * 0.21).cos());
            [
                base * 0.9 + 0.05 * (fy * 0.1).sin(),
                base,
                base * 0.8 + 0.1 * (fx * 0.05).cos(),
            ]
        };
        for pattern in [[0u8, 1, 1, 2], [1, 0, 2, 1]] {
            let cfa = Cfa {
                rows: 2,
                cols: 2,
                pattern: pattern.to_vec(),
            };
            let plane: Vec<f32> = (0..w * h)
                .map(|i| truth(i % w, i / w)[usize::from(pattern[(i / w % 2) * 2 + i % w % 2])] as f32)
                .collect();
            let bayer = Bayer::of(&cfa).unwrap();
            let t = taps(&cfa);
            let (mut e_m, mut e_b) = (0.0, 0.0);
            for y in 4..h - 4 {
                for x in 4..w - 4 {
                    let tr = truth(x, y);
                    let m = bayer.interpolate(&plane, w, h, x, y);
                    let pos = (y % 2) * 2 + x % 2;
                    for c in 0..3 {
                        let list = &t[pos * 3 + c];
                        let b: f64 = list
                            .iter()
                            .map(|&(dx, dy)| f64::from(plane[(y as i32 + dy) as usize * w + (x as i32 + dx) as usize]))
                            .sum::<f64>()
                            / list.len() as f64;
                        e_m += (m[c] - tr[c]).powi(2);
                        e_b += (b - tr[c]).powi(2);
                    }
                }
            }
            assert!(e_m < 0.5 * e_b, "{pattern:?}: {e_m} against {e_b}");
        }
    }

    #[test]
    fn saturated_samples_stay_white_after_white_balance() {
        let mosaic = RawMosaic {
            make: String::new(),
            model: String::new(),
            width: 4,
            height: 4,
            planes: 1,
            bits: 12,
            samples: vec![4095; 16],
            cfa: Some(Cfa {
                rows: 2,
                cols: 2,
                pattern: vec![0, 1, 1, 2],
            }),
            active_area: [0, 0, 4, 4],
            crop: [0, 0, 4, 4],
            black_repeat: [1, 1],
            black: vec![0.0],
            black_delta_h: Vec::new(),
            black_delta_v: Vec::new(),
            white: vec![4095.0],
            calibrations: Vec::new(),
            analog_balance: Vec::new(),
            as_shot_neutral: vec![0.5, 1.0, 0.6],
            as_shot_white_xy: None,
            preview_matrix: Some([[1.6, -0.4, -0.2], [-0.2, 1.4, -0.2], [0.0, -0.5, 1.5]]),
            previews: crate::codecs::raw_own::mosaic::Previews::default(),
            layout: crate::codecs::raw_own::mosaic::SensorLayout::Rectangular,
            opcode_list1: Vec::new(),
            opcode_list2: Vec::new(),
            opcode_list3: Vec::new(),
            orientation: 1,
            default_scale: [1.0, 1.0],
        };
        let image = develop(&mosaic, Tone::Linear, 1).unwrap();
        assert!(
            image.samples_u16().iter().all(|&v| v == 65535),
            "{:?}",
            &image.samples_u16()[..6]
        );
    }

    #[test]
    fn colour_differences_beat_bilinear_on_an_x_trans_pattern() {
        let (w, h) = (96, 96);
        let truth = |x: usize, y: usize| -> [f64; 3] {
            let (fx, fy) = (x as f64, y as f64);
            let base = 0.5 + 0.3 * ((fx * 0.35).sin() * (fy * 0.21).cos());
            [
                base * 0.9 + 0.05 * (fy * 0.1).sin(),
                base,
                base * 0.8 + 0.1 * (fx * 0.05).cos(),
            ]
        };
        let cfa = Cfa {
            rows: 6,
            cols: 6,
            pattern: vec![
                1, 2, 1, 1, 0, 1, 0, 1, 0, 2, 1, 2, 1, 2, 1, 1, 0, 1, 1, 0, 1, 1, 2, 1, 2, 1, 2, 0, 1, 0, 1, 0, 1, 2,
                1, 2,
            ],
        };
        let plane: Vec<f32> = (0..w * h)
            .map(|i| truth(i % w, i / w)[usize::from(cfa.colour_at(i % w, i / w))] as f32)
            .collect();
        let t = taps(&cfa);
        let green = green_plane(&plane, w, h, &cfa, &t, 1);
        let (mut e_d, mut e_b) = (0.0, 0.0);
        for y in 6..h - 6 {
            for x in 6..w - 6 {
                let tr = truth(x, y);
                let d = colour_difference(&plane, &green, w, h, &cfa, &t, x, y);
                let position = (y % 6) * 6 + x % 6;
                for c in 0..3 {
                    let b = tap_mean(&t[position * 3 + c], w, h, x, y, |i| plane[i]);
                    e_d += (d[c] - tr[c]).powi(2);
                    e_b += (b - tr[c]).powi(2);
                }
            }
        }
        assert!(e_d < 0.6 * e_b, "{e_d} against {e_b}");
    }

    #[test]
    fn srgb_curve_endpoints() {
        let t = output_table(Tone::Srgb);
        assert_eq!((t[0], t[65535]), (0, 65535));
        assert!(t[10000] > 10000);
        assert_eq!(output_table(Tone::Linear)[30000], 30000);
    }
}
