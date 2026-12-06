//! DNG opcode lists (DNG 1.7.1.0, chapter 7): parsing of the big-endian lists and the opcodes that change sample
//! values: `MapPolynomial` (8), `GainMap` (9), `FixVignetteRadial` (3), `ScalePerRow` (12), `ScalePerColumn` (13),
//! `MapTable` (7), `DeltaPerRow` (10) and `DeltaPerColumn` (11); `TrimBounds` (6), `WarpRectilinear` (1) and `WarpFisheye` (2) are read
//! for the crop and the lens correction of the developed picture (`warp.rs`).
//! They run on values normalised to 0..1, list 2 on the raw planes after levels, list 3 on the demosaiced picture,
//! both in the coordinates of the active area. `FixBadPixelsConstant` (4) and `FixBadPixelsList` (5) of list 1 replace
//! stored samples by the mean of the nearest good samples of the same colour. The others are skipped.

/// The image region an opcode works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpcodeArea {
    pub top: u32,
    pub left: u32,
    pub bottom: u32,
    pub right: u32,
    pub plane: u32,
    pub planes: u32,
    pub row_pitch: u32,
    pub col_pitch: u32,
}

impl OpcodeArea {
    fn contains(&self, x: usize, y: usize) -> bool {
        let (x, y) = (x as u32, y as u32);
        x >= self.left
            && x < self.right
            && y >= self.top
            && y < self.bottom
            && (y - self.top).is_multiple_of(self.row_pitch.max(1))
            && (x - self.left).is_multiple_of(self.col_pitch.max(1))
    }

    fn covers_plane(&self, plane: usize) -> bool {
        let plane = plane as u32;
        plane >= self.plane && plane < self.plane.saturating_add(self.planes.max(1))
    }
}

/// A sub-sampled gain image, bilinearly interpolated and edge-replicated.
#[derive(Debug, Clone, PartialEq)]
pub struct GainGrid {
    pub points_v: usize,
    pub points_h: usize,
    pub spacing_v: f64,
    pub spacing_h: f64,
    pub origin_v: f64,
    pub origin_h: f64,
    pub planes: usize,
    pub gains: Vec<f32>,
}

impl GainGrid {
    /// The gain at relative position `(u, v)` (0..1 across the image) for `plane` (the last map plane for planes beyond).
    fn at(&self, u: f64, v: f64, plane: usize) -> f64 {
        let plane = plane.min(self.planes - 1);
        let position = |rel: f64, origin: f64, spacing: f64, points: usize| {
            let p = if spacing > 0.0 { (rel - origin) / spacing } else { 0.0 };
            p.clamp(0.0, (points - 1) as f64)
        };
        let (py, px) = (
            position(v, self.origin_v, self.spacing_v, self.points_v),
            position(u, self.origin_h, self.spacing_h, self.points_h),
        );
        let (y0, x0) = (py.floor() as usize, px.floor() as usize);
        let (y1, x1) = ((y0 + 1).min(self.points_v - 1), (x0 + 1).min(self.points_h - 1));
        let (fy, fx) = (py - y0 as f64, px - x0 as f64);
        let g = |y: usize, x: usize| f64::from(self.gains[(y * self.points_h + x) * self.planes + plane]);
        let top = g(y0, x0) * (1.0 - fx) + g(y0, x1) * fx;
        let bottom = g(y1, x0) * (1.0 - fx) + g(y1, x1) * fx;
        top * (1.0 - fy) + bottom * fy
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Opcode {
    MapPolynomial {
        area: OpcodeArea,
        coefficients: Vec<f64>,
    },
    GainMap {
        area: OpcodeArea,
        grid: GainGrid,
    },
    MapTable {
        area: OpcodeArea,
        table: Vec<u16>,
    },
    DeltaPerRow {
        area: OpcodeArea,
        deltas: Vec<f32>,
    },
    DeltaPerColumn {
        area: OpcodeArea,
        deltas: Vec<f32>,
    },
    FixVignetteRadial {
        k: [f64; 5],
        centre: [f64; 2],
    },
    ScalePerRow {
        area: OpcodeArea,
        scales: Vec<f32>,
    },
    ScalePerColumn {
        area: OpcodeArea,
        scales: Vec<f32>,
    },
    /// Crop of the developed picture to `[top, left, bottom, right]` (bottom and right exclusive).
    TrimBounds {
        rect: [u32; 4],
    },
    /// Lens correction of the developed picture: per plane `kr0..kr3, kt0, kt1`, optical centre in 0..1.
    WarpRectilinear {
        planes: Vec<[f64; 6]>,
        centre: [f64; 2],
    },
    /// Fisheye lens correction of the developed picture: per plane `kr0..kr3` (as `WarpRectilinear` with zero tangential terms).
    WarpFisheye {
        planes: Vec<[f64; 6]>,
        centre: [f64; 2],
    },
    /// Samples equal to `constant` are bad.
    FixBadPixelsConstant {
        constant: u32,
    },
    /// Bad samples at `points` (row, column) and inside `rects` (top, left, bottom, right; bottom and right exclusive).
    FixBadPixelsList {
        points: Vec<[u32; 2]>,
        rects: Vec<[u32; 4]>,
    },
}

struct Params<'a> {
    data: &'a [u8],
    at: usize,
}

impl Params<'_> {
    fn u32(&mut self) -> Option<u32> {
        let v = u32::from_be_bytes(self.data.get(self.at..self.at + 4)?.try_into().ok()?);
        self.at += 4;
        Some(v)
    }

    fn f64(&mut self) -> Option<f64> {
        let v = f64::from_be_bytes(self.data.get(self.at..self.at + 8)?.try_into().ok()?);
        self.at += 8;
        v.is_finite().then_some(v)
    }

    fn f32(&mut self) -> Option<f32> {
        let v = f32::from_be_bytes(self.data.get(self.at..self.at + 4)?.try_into().ok()?);
        self.at += 4;
        v.is_finite().then_some(v)
    }

    fn area(&mut self) -> Option<OpcodeArea> {
        Some(OpcodeArea {
            top: self.u32()?,
            left: self.u32()?,
            bottom: self.u32()?,
            right: self.u32()?,
            plane: self.u32()?,
            planes: self.u32()?,
            row_pitch: self.u32()?,
            col_pitch: self.u32()?,
        })
    }
}

/// Largest number of values one opcode may carry (gain map points, per-row scales).
const MAX_VALUES: usize = 1 << 22;

fn parse_one(id: u32, data: &[u8]) -> Option<Opcode> {
    let mut p = Params { data, at: 0 };
    match id {
        3 => {
            let k = [p.f64()?, p.f64()?, p.f64()?, p.f64()?, p.f64()?];
            Some(Opcode::FixVignetteRadial {
                k,
                centre: [p.f64()?, p.f64()?],
            })
        }
        8 => {
            let area = p.area()?;
            let degree = p.u32()? as usize;
            if degree > 8 {
                return None;
            }
            let coefficients = (0..=degree).map(|_| p.f64()).collect::<Option<Vec<_>>>()?;
            Some(Opcode::MapPolynomial { area, coefficients })
        }
        9 => {
            let area = p.area()?;
            let (points_v, points_h) = (p.u32()? as usize, p.u32()? as usize);
            let (spacing_v, spacing_h, origin_v, origin_h) = (p.f64()?, p.f64()?, p.f64()?, p.f64()?);
            let planes = p.u32()? as usize;
            let count = points_v.checked_mul(points_h)?.checked_mul(planes)?;
            if count == 0 || count > MAX_VALUES || count * 4 > data.len() {
                return None;
            }
            let gains = (0..count).map(|_| p.f32()).collect::<Option<Vec<_>>>()?;
            Some(Opcode::GainMap {
                area,
                grid: GainGrid {
                    points_v,
                    points_h,
                    spacing_v,
                    spacing_h,
                    origin_v,
                    origin_h,
                    planes,
                    gains,
                },
            })
        }
        12 | 13 => {
            let area = p.area()?;
            let count = p.u32()? as usize;
            if count > MAX_VALUES || count * 4 > data.len() {
                return None;
            }
            let scales = (0..count).map(|_| p.f32()).collect::<Option<Vec<_>>>()?;
            Some(if id == 12 {
                Opcode::ScalePerRow { area, scales }
            } else {
                Opcode::ScalePerColumn { area, scales }
            })
        }
        7 => {
            let area = p.area()?;
            let count = p.u32()? as usize;
            if count == 0 || count > 65536 || count * 2 > data.len() {
                return None;
            }
            let table = (0..count)
                .map(|_| Some(u16::from_be_bytes(data.get(p.at..p.at + 2)?.try_into().ok()?)).inspect(|_| p.at += 2))
                .collect::<Option<Vec<_>>>()?;
            Some(Opcode::MapTable { area, table })
        }
        10 | 11 => {
            let area = p.area()?;
            let count = p.u32()? as usize;
            if count > MAX_VALUES || count * 4 > data.len() {
                return None;
            }
            let deltas = (0..count).map(|_| p.f32()).collect::<Option<Vec<_>>>()?;
            Some(if id == 10 {
                Opcode::DeltaPerRow { area, deltas }
            } else {
                Opcode::DeltaPerColumn { area, deltas }
            })
        }
        1 => {
            let count = p.u32()? as usize;
            if count == 0 || count > 4 {
                return None;
            }
            let planes = (0..count)
                .map(|_| Some([p.f64()?, p.f64()?, p.f64()?, p.f64()?, p.f64()?, p.f64()?]))
                .collect::<Option<Vec<_>>>()?;
            Some(Opcode::WarpRectilinear {
                planes,
                centre: [p.f64()?, p.f64()?],
            })
        }
        2 => {
            let count = p.u32()? as usize;
            if count == 0 || count > 4 {
                return None;
            }
            let planes = (0..count)
                .map(|_| Some([p.f64()?, p.f64()?, p.f64()?, p.f64()?, 0.0, 0.0]))
                .collect::<Option<Vec<_>>>()?;
            Some(Opcode::WarpFisheye {
                planes,
                centre: [p.f64()?, p.f64()?],
            })
        }
        6 => Some(Opcode::TrimBounds {
            rect: [p.u32()?, p.u32()?, p.u32()?, p.u32()?],
        }),
        4 => {
            let constant = p.u32()?;
            p.u32()?;
            Some(Opcode::FixBadPixelsConstant { constant })
        }
        5 => {
            p.u32()?;
            let (point_count, rect_count) = (p.u32()? as usize, p.u32()? as usize);
            if point_count.checked_mul(8)?.checked_add(rect_count.checked_mul(16)?)? > data.len() {
                return None;
            }
            let points = (0..point_count)
                .map(|_| Some([p.u32()?, p.u32()?]))
                .collect::<Option<_>>()?;
            let rects = (0..rect_count)
                .map(|_| Some([p.u32()?, p.u32()?, p.u32()?, p.u32()?]))
                .collect::<Option<_>>()?;
            Some(Opcode::FixBadPixelsList { points, rects })
        }
        _ => None,
    }
}

/// Runs the bad pixel opcodes of `ops` on a one-sample-per-pixel image; `colour` gives the CFA colour of a position
/// (all equal for a monochrome sensor).
pub(super) fn fix_bad_pixels(ops: &[Opcode], samples: &mut [u16], width: usize, colour: impl Fn(usize, usize) -> u8) {
    let height = samples.len() / width.max(1);
    for op in ops {
        let bad: Vec<bool> = match op {
            Opcode::FixBadPixelsConstant { constant } => samples.iter().map(|&v| u32::from(v) == *constant).collect(),
            Opcode::FixBadPixelsList { points, rects } => {
                let mut bad = vec![false; samples.len()];
                for &[row, col] in points {
                    if let Some(b) = (col < width as u32)
                        .then(|| bad.get_mut(row as usize * width + col as usize))
                        .flatten()
                    {
                        *b = true;
                    }
                }
                for &[top, left, bottom, right] in rects {
                    for y in (top as usize)..(bottom as usize).min(height) {
                        bad[y * width..][(left as usize).min(width)..(right as usize).min(width)].fill(true);
                    }
                }
                bad
            }
            _ => continue,
        };
        let fixed: Vec<(usize, u16)> = bad
            .iter()
            .enumerate()
            .filter(|&(_, &b)| b)
            .filter_map(|(i, _)| {
                let (x, y) = (i % width, i / width);
                let own = colour(x, y);
                let mut best = (u32::MAX, 0_u32, 0_u32);
                for dy in -2_isize..=2 {
                    for dx in -2_isize..=2 {
                        let (Some(nx), Some(ny)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) else {
                            continue;
                        };
                        let distance = (dx * dx + dy * dy) as u32;
                        if distance == 0 || nx >= width || ny >= height || bad[ny * width + nx] || colour(nx, ny) != own
                        {
                            continue;
                        }
                        let v = u32::from(samples[ny * width + nx]);
                        if distance < best.0 {
                            best = (distance, v, 1);
                        } else if distance == best.0 {
                            best = (distance, best.1 + v, best.2 + 1);
                        }
                    }
                }
                (best.2 > 0).then(|| (i, ((best.1 + best.2 / 2) / best.2) as u16))
            })
            .collect();
        for (i, v) in fixed {
            samples[i] = v;
        }
    }
}

/// The opcodes of a list that change sample values, in order; others and malformed ones are skipped.
pub(super) fn parse(list: &[u8]) -> Vec<Opcode> {
    let mut p = Params { data: list, at: 0 };
    let Some(count) = p.u32() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for _ in 0..count.min(1024) {
        let (Some(id), Some(_version), Some(_flags), Some(size)) = (p.u32(), p.u32(), p.u32(), p.u32()) else {
            break;
        };
        let Some(data) = p.at.checked_add(size as usize).and_then(|end| list.get(p.at..end)) else {
            break;
        };
        p.at += size as usize;
        if let Some(op) = parse_one(id, data) {
            out.push(op);
        }
    }
    out
}

/// Applies `ops` to the sample of `plane` at `(x, y)` of a `width x height` image with value `v` (0..1).
pub(super) fn apply(ops: &[Opcode], x: usize, y: usize, width: usize, height: usize, plane: usize, mut v: f64) -> f64 {
    for op in ops {
        v = match op {
            Opcode::MapPolynomial { area, coefficients } if area.covers_plane(plane) && area.contains(x, y) => {
                coefficients.iter().rev().fold(0.0, |acc, c| acc * v + c)
            }
            Opcode::MapTable { area, table } if area.covers_plane(plane) && area.contains(x, y) => {
                let index = ((v.clamp(0.0, 1.0) * 65535.0).round() as usize).min(table.len() - 1);
                f64::from(table[index]) / 65535.0
            }
            Opcode::DeltaPerRow { area, deltas } if area.covers_plane(plane) && area.contains(x, y) => {
                let index = (y - area.top as usize) / area.row_pitch.max(1) as usize;
                v + deltas.get(index).map_or(0.0, |&d| f64::from(d))
            }
            Opcode::DeltaPerColumn { area, deltas } if area.covers_plane(plane) && area.contains(x, y) => {
                let index = (x - area.left as usize) / area.col_pitch.max(1) as usize;
                v + deltas.get(index).map_or(0.0, |&d| f64::from(d))
            }
            Opcode::GainMap { area, grid } if area.covers_plane(plane) && area.contains(x, y) => {
                let u = (x as f64 + 0.5) / width as f64;
                let w = (y as f64 + 0.5) / height as f64;
                v * grid.at(u, w, plane - area.plane as usize)
            }
            Opcode::FixVignetteRadial { k, centre } => {
                let (cx, cy) = (centre[0] * (width - 1) as f64, centre[1] * (height - 1) as f64);
                let mx = cx.max((width - 1) as f64 - cx);
                let my = cy.max((height - 1) as f64 - cy);
                let m = (mx * mx + my * my).sqrt().max(1.0);
                let r2 = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)) / (m * m);
                let gain = 1.0 + r2 * (k[0] + r2 * (k[1] + r2 * (k[2] + r2 * (k[3] + r2 * k[4]))));
                v * gain
            }
            Opcode::ScalePerRow { area, scales } if area.covers_plane(plane) && area.contains(x, y) => {
                let index = (y - area.top as usize) / area.row_pitch.max(1) as usize;
                v * scales.get(index).map_or(1.0, |&s| f64::from(s))
            }
            Opcode::ScalePerColumn { area, scales } if area.covers_plane(plane) && area.contains(x, y) => {
                let index = (x - area.left as usize) / area.col_pitch.max(1) as usize;
                v * scales.get(index).map_or(1.0, |&s| f64::from(s))
            }
            _ => v,
        }
        .clamp(0.0, 1.0);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(ops: &[(u32, Vec<u8>)]) -> Vec<u8> {
        let mut out = (ops.len() as u32).to_be_bytes().to_vec();
        for (id, data) in ops {
            for v in [*id, 0x0103_0000, 0, data.len() as u32] {
                out.extend(v.to_be_bytes());
            }
            out.extend(data);
        }
        out
    }

    fn area(bottom: u32, right: u32) -> Vec<u8> {
        [0, 0, bottom, right, 0, 1, 1, 1]
            .iter()
            .flat_map(|v: &u32| v.to_be_bytes())
            .collect()
    }

    #[test]
    fn polynomial_and_gain_map_change_values() {
        let mut poly = area(10, 10);
        poly.extend(1_u32.to_be_bytes());
        for c in [0.1_f64, 0.5] {
            poly.extend(c.to_be_bytes());
        }
        let mut gain = area(10, 10);
        for v in [2_u32, 2] {
            gain.extend(v.to_be_bytes());
        }
        for v in [1.0_f64, 1.0, 0.0, 0.0] {
            gain.extend(v.to_be_bytes());
        }
        gain.extend(1_u32.to_be_bytes());
        for g in [1.0_f32, 2.0, 1.0, 2.0] {
            gain.extend(g.to_be_bytes());
        }
        let ops = parse(&list(&[(8, poly), (9, gain), (99, vec![1, 2, 3])]));
        assert_eq!(ops.len(), 2);
        let left = apply(&ops, 0, 0, 10, 10, 0, 0.4);
        let right = apply(&ops, 9, 0, 10, 10, 0, 0.4);
        assert!((left - 0.3 * (1.0 + 0.05)).abs() < 1e-9, "{left}");
        assert!((right - 0.3 * (1.0 + 0.95)).abs() < 1e-9, "{right}");
        assert_eq!(apply(&ops, 0, 0, 10, 10, 1, 0.4), 0.4);
    }

    #[test]
    fn table_and_deltas_change_values() {
        let mut table = area(4, 4);
        table.extend(2_u32.to_be_bytes());
        for v in [0_u16, 65535] {
            table.extend(v.to_be_bytes());
        }
        let mut row = area(4, 4);
        row.extend(2_u32.to_be_bytes());
        for d in [0.0_f32, 0.25] {
            row.extend(d.to_be_bytes());
        }
        let ops = parse(&list(&[(7, table), (10, row.clone()), (11, row)]));
        assert_eq!(ops.len(), 3);
        assert!((apply(&ops[..1], 0, 0, 4, 4, 0, 0.4) - 1.0).abs() < 1e-9);
        assert_eq!(apply(&ops[..1], 0, 0, 4, 4, 0, 0.0), 0.0);
        assert!((apply(&ops[1..2], 0, 1, 4, 4, 0, 0.5) - 0.75).abs() < 1e-9);
        assert!((apply(&ops[2..], 1, 0, 4, 4, 0, 0.5) - 0.75).abs() < 1e-9);
        assert!((apply(&ops[2..], 0, 0, 4, 4, 0, 0.5) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn vignette_gain_grows_with_the_radius() {
        let mut data = Vec::new();
        for v in [0.5_f64, 0.0, 0.0, 0.0, 0.0, 0.5, 0.5] {
            data.extend(v.to_be_bytes());
        }
        let ops = parse(&list(&[(3, data)]));
        assert!((apply(&ops, 5, 5, 11, 11, 0, 0.5) - 0.5).abs() < 1e-9);
        assert!((apply(&ops, 0, 0, 11, 11, 2, 0.5) - 0.75).abs() < 1e-9);
    }

    #[test]
    fn truncated_lists_give_what_was_complete() {
        let mut poly = area(4, 4);
        poly.extend(0_u32.to_be_bytes());
        poly.extend(0.5_f64.to_be_bytes());
        let bytes = list(&[(8, poly.clone()), (8, poly)]);
        assert_eq!(parse(&bytes[..bytes.len() - 3]).len(), 1);
        assert!(parse(&[0, 0]).is_empty());
    }

    #[test]
    fn bad_pixels_take_the_nearest_good_samples_of_their_colour() {
        let bayer = |x: usize, y: usize| [[0, 1], [1, 2]][y % 2][x % 2];
        let mut samples: Vec<u16> = (0..36).map(|i| 100 + i).collect();
        samples[14] = 0;
        samples[21] = 0;
        let constant = parse(&list(&[(4, [0_u32, 0].iter().flat_map(|v| v.to_be_bytes()).collect())]));
        fix_bad_pixels(&constant, &mut samples, 6, bayer);
        assert_eq!(samples[14], (112 + 116 + 102 + 126) / 4);
        assert_eq!(samples[21], (109 + 119 + 123 + 133) / 4);
        let rect = [0_u32, 1, 1, 1, 0, 2, 2, 4, 4];
        let ops = parse(&list(&[(5, rect.iter().flat_map(|v| v.to_be_bytes()).collect())]));
        let mut samples: Vec<u16> = vec![10; 36];
        samples[6] = 999;
        samples[14..16].fill(999);
        samples[20..22].fill(999);
        fix_bad_pixels(&ops, &mut samples, 6, bayer);
        assert!(samples.iter().all(|&v| v == 10), "{samples:?}");
    }
}
