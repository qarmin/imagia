//! A colour matrix for maker formats that carry none, estimated from the file itself: the camera's own JPEG rendering
//! of the same exposure is compared cell by cell with the white balanced sensor data, and the 3x3 matrix whose rows
//! sum to one (neutral stays neutral) that best maps the camera chromaticities to the linearised JPEG chromaticities is
//! fitted by iteratively reweighted least squares. Fitting chromaticities keeps the camera's tone curve out of the
//! estimate; its saturation choices stay in, so the result is blended half way with the identity. Files whose preview
//! does not cover the same frame (aspect, brightness correlation), has too few usable cells or gives an implausible
//! matrix get no estimate.

use super::{RawMosaic, color::Matrix, corrupt};
use crate::{Limits, Result, Scale, codecs::DecodeOptions};

const GRID: usize = 48;
const MIN_CELLS: usize = 200;
/// Share of the fitted matrix in the result, the rest is the identity: the camera renderings are more saturated than
/// a colorimetric conversion, and half way is closest to `LibRaw`'s colour on the CC0 samples (median hue angle 1.0
/// degrees against 2.6 for the full fit and 4.3 for no matrix on 48 files, none worse than no matrix).
const CAMERA_LOOK: f64 = 0.5;

/// Mean linear red, green, blue per grid cell, `None` for cells with clipped or too dark content.
type Cells = Vec<Option<[f64; 3]>>;

fn srgb_to_linear(v: f64) -> f64 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn usable(c: [f64; 3]) -> Option<[f64; 3]> {
    let sum: f64 = c.iter().sum();
    (c.iter().all(|&v| v < 0.9) && sum > 0.03).then_some(c)
}

/// Cells over `rect` (x, y, width, height in the active area), or over its centred band of `aspect` (width / height)
/// when that is wider.
fn mosaic_cells(m: &RawMosaic, rect: [u32; 4], grid_w: usize, grid_h: usize, aspect: f64) -> Option<Cells> {
    if m.planes == 3 && m.cfa.is_none() {
        return Some(plane_cells(m, rect, grid_w, grid_h, aspect));
    }
    let cfa = m.cfa.as_ref()?;
    let [top, left, ..] = m.active_area.map(|v| v as usize);
    let [cx, cy, cw, ch] = rect.map(|v| v as usize);
    let band = ((cw as f64 / aspect).round() as usize).clamp(1, ch);
    let (cy, ch) = (cy + (ch - band) / 2, band);
    let neutral = match m.as_shot_neutral.as_slice() {
        [r, g, b] if *r > 0.0 && *g > 0.0 && *b > 0.0 => [*r, *g, *b],
        _ => [1.0; 3],
    };
    let white = m.white.first().copied().unwrap_or(65535.0);
    if !cfa.is_rgb() || cfa.rows == 0 || cfa.cols == 0 {
        return None;
    }
    let cell_x: Vec<usize> = (0..cw).map(|x| x * grid_w / cw).collect();
    let colours: Vec<Vec<usize>> = (0..cfa.rows)
        .map(|r| (0..cw).map(|x| usize::from(cfa.colour_at(cx + x, r))).collect())
        .collect();
    let [black_rows, black_cols] = m.black_repeat.map(|v| v.max(1));
    let black_base: Vec<Vec<f64>> = (0..black_rows)
        .map(|r| {
            (0..cw)
                .map(|x| {
                    let ax = cx + x;
                    let base = m
                        .black
                        .get((r * black_cols + ax % black_cols) * m.planes)
                        .copied()
                        .unwrap_or(0.0);
                    base + m.black_delta_h.get(ax).copied().unwrap_or(0.0)
                })
                .collect()
        })
        .collect();
    let mut raw_sums = vec![[0_u64; 3]; grid_w * grid_h];
    let mut black_sums = vec![[0.0_f64; 3]; grid_w * grid_h];
    let mut counts = vec![[0_u32; 3]; grid_w * grid_h];
    let mut clipped = vec![false; grid_w * grid_h];
    // Every other period of pattern rows is enough for cell means and halves the time.
    for y in (0..ch).filter(|y| (y / cfa.rows).is_multiple_of(2)) {
        let gy = y * grid_h / ch;
        let (ay, sy) = (cy + y, top + cy + y);
        let row = &m.samples[sy * m.width as usize + left + cx..sy * m.width as usize + left + cx + cw];
        let colour_row = &colours[ay % cfa.rows];
        let delta_v = m.black_delta_v.get(ay).copied().unwrap_or(0.0);
        let black_row = &black_base[ay % black_rows];
        let span = gy * grid_w..(gy + 1) * grid_w;
        let (raws, blacks) = (&mut raw_sums[span.clone()], &mut black_sums[span.clone()]);
        let (cell_counts, cell_clipped) = (&mut counts[span.clone()], &mut clipped[span]);
        let clip_at: Vec<u16> = black_row
            .iter()
            .map(|&b| (b + delta_v + 0.95 * (white - b - delta_v)).clamp(0.0, 65535.0) as u16)
            .collect();
        for x in 0..cw {
            let (cell, colour) = (cell_x[x], colour_row[x]);
            cell_clipped[cell] |= row[x] > clip_at[x];
            raws[cell][colour] += u64::from(row[x]);
            blacks[cell][colour] += black_row[x] + delta_v;
            cell_counts[cell][colour] += 1;
        }
    }
    let sums: Vec<[f64; 3]> = raw_sums
        .iter()
        .zip(&black_sums)
        .zip(&counts)
        .map(|((r, b), n)| {
            core::array::from_fn(|c| {
                let black = b[c] / f64::from(n[c].max(1));
                (r[c] as f64 - b[c]) / (white - black)
            })
        })
        .collect();
    Some(
        sums.iter()
            .zip(&counts)
            .zip(&clipped)
            .map(|((s, n), &clip)| {
                if clip || n.contains(&0) {
                    return None;
                }
                usable([0, 1, 2].map(|c| s[c] / f64::from(n[c]) / neutral[c]))
            })
            .collect(),
    )
}

/// [`mosaic_cells`] for three-plane data (Canon sRAW): the mean of each plane per cell.
fn plane_cells(m: &RawMosaic, rect: [u32; 4], grid_w: usize, grid_h: usize, aspect: f64) -> Cells {
    let [top, left, ..] = m.active_area.map(|v| v as usize);
    let [cx, cy, cw, ch] = rect.map(|v| v as usize);
    let band = ((cw as f64 / aspect).round() as usize).clamp(1, ch);
    let (cy, ch) = (cy + (ch - band) / 2, band);
    let neutral = match m.as_shot_neutral.as_slice() {
        [r, g, b] if *r > 0.0 && *g > 0.0 && *b > 0.0 => [*r, *g, *b],
        _ => [1.0; 3],
    };
    let black: [f64; 3] = core::array::from_fn(|p| m.black.get(p).copied().unwrap_or(0.0));
    let range: [f64; 3] = core::array::from_fn(|p| (m.white.get(p).copied().unwrap_or(65535.0) - black[p]).max(1.0));
    let mut sums = vec![[0.0_f64; 3]; grid_w * grid_h];
    let mut counts = vec![0_u32; grid_w * grid_h];
    let mut clipped = vec![false; grid_w * grid_h];
    for y in (0..ch).step_by(2) {
        let gy = y * grid_h / ch;
        let row = (top + cy + y) * m.width as usize + left + cx;
        for x in 0..cw {
            let cell = gy * grid_w + x * grid_w / cw;
            for p in 0..3 {
                let v = f64::from(m.samples[(row + x) * 3 + p]);
                clipped[cell] |= v > black[p] + 0.95 * range[p];
                sums[cell][p] += (v - black[p]) / range[p];
            }
            counts[cell] += 1;
        }
    }
    sums.iter()
        .zip(&counts)
        .zip(&clipped)
        .map(|((s, &n), &clip)| {
            if clip || n == 0 {
                return None;
            }
            usable([0, 1, 2].map(|c| s[c] / f64::from(n) / neutral[c]))
        })
        .collect()
}

fn preview_cells(jpeg: &[u8], grid_w: usize, grid_h: usize, limits: Limits) -> Result<(Cells, f64)> {
    let (full_w, full_h) = jpeg_size(jpeg).ok_or_else(|| corrupt("preview size"))?;
    let scale = [(Scale::Eighth, 8), (Scale::Quarter, 4), (Scale::Half, 2)]
        .into_iter()
        .find(|&(_, f)| full_w / f >= 2 * grid_w && full_h / f >= 2 * grid_h)
        .map_or(Scale::Full, |(s, _)| s);
    let options = DecodeOptions {
        scale,
        limits,
        ..DecodeOptions::default()
    };
    let (image, _) = crate::codecs::jpeg::decode(jpeg, &options)?;
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w < grid_w || h < grid_h {
        return Err(corrupt("preview too small"));
    }
    let samples = image.samples_u16();
    let channels = samples.len() / (w * h);
    if channels < 3 {
        return Err(corrupt("grey preview"));
    }
    let max = f64::from(crate::max_value(image.bits()));
    let table: Vec<f64> = (0..=max as usize).map(|v| srgb_to_linear(v as f64 / max)).collect();
    let mut sums = vec![[0.0_f64; 3]; grid_w * grid_h];
    let mut counts = vec![0_u32; grid_w * grid_h];
    for y in 0..h {
        for x in 0..w {
            let cell = (y * grid_h / h) * grid_w + x * grid_w / w;
            let at = (y * w + x) * channels;
            for c in 0..3 {
                sums[cell][c] += table[usize::from(samples[at + c]).min(table.len() - 1)];
            }
            counts[cell] += 1;
        }
    }
    let cells = sums
        .iter()
        .zip(&counts)
        .map(|(s, &n)| usable(s.map(|v| v / f64::from(n.max(1)))))
        .collect();
    Ok((cells, w as f64 / h as f64))
}

/// Rows summing to one (`row = [a, b, 1 - a - b]`) so neutral stays neutral; minimises `|M c - k t|` over the
/// chromaticities `c` and `t` of the cells with a free brightness `k` per cell, alternating between the matrix (weighted
/// least squares) and the scales, with weights that damp outliers.
fn fit(camera: &[[f64; 3]], target: &[[f64; 3]]) -> Option<Matrix> {
    let normalise = |c: &[f64; 3]| {
        let s: f64 = c.iter().sum();
        c.map(|v| v / s)
    };
    let cn: Vec<[f64; 3]> = camera.iter().map(normalise).collect();
    let tn: Vec<[f64; 3]> = target.iter().map(normalise).collect();
    let mut weights = vec![1.0_f64; cn.len()];
    let mut scales = vec![1.0_f64; cn.len()];
    let mut m = [[0.0; 3]; 3];
    let apply = |m: &Matrix, c: &[f64; 3]| [0, 1, 2].map(|r| m[r].iter().zip(c).map(|(k, v)| k * v).sum::<f64>());
    for _ in 0..80 {
        for (row, out) in m.iter_mut().enumerate() {
            let (mut s00, mut s01, mut s11, mut r0, mut r1) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for (((c, t), &w), &k) in cn.iter().zip(&tn).zip(&weights).zip(&scales) {
                let (a, b, y) = (c[0] - c[2], c[1] - c[2], k * t[row] - c[2]);
                s00 += w * a * a;
                s01 += w * a * b;
                s11 += w * b * b;
                r0 += w * a * y;
                r1 += w * b * y;
            }
            let det = s00 * s11 - s01.powi(2);
            if det.abs() < 1e-12 {
                return None;
            }
            let a = (r0 * s11 - r1 * s01) / det;
            let b = (s00 * r1 - s01 * r0) / det;
            *out = [a, b, 1.0 - a - b];
        }
        let mut residuals = Vec::with_capacity(cn.len());
        for ((c, t), k) in cn.iter().zip(&tn).zip(&mut scales) {
            let p = apply(&m, c);
            let tt: f64 = t.iter().map(|v| v * v).sum();
            *k = p.iter().zip(t).map(|(a, b)| a * b).sum::<f64>() / tt;
            residuals.push(p.iter().zip(t).map(|(a, b)| (a - *k * b).powi(2)).sum::<f64>().sqrt());
        }
        let mut sorted = residuals.clone();
        sorted.sort_by(f64::total_cmp);
        let median = sorted[sorted.len() / 2].max(1e-4);
        for (w, r) in weights.iter_mut().zip(&residuals) {
            *w = 1.0 / r.max(median);
        }
    }
    let plausible = (0..3).all(|i| {
        (0..3).all(|j| {
            let v = m[i][j];
            if i == j {
                (0.6..=3.0).contains(&v)
            } else {
                (-1.6..=0.8).contains(&v)
            }
        })
    });
    plausible.then_some(m)
}

/// Usable cells of the white balanced sensor data and of the linearised JPEG on a grid `grid_w` wide, paired; `None`
/// when the preview does not show the same frame (brightness correlation below `min_correlation`).
fn paired_cells(
    mosaic: &RawMosaic,
    jpeg: &[u8],
    grid_w: usize,
    min_correlation: f64,
    limits: Limits,
) -> Option<(Vec<[f64; 3]>, Vec<[f64; 3]>)> {
    let (w, h) = jpeg_size(jpeg)?;
    let preview_aspect = w as f64 / h as f64;
    let [top, left, bottom, right] = mosaic.active_area;
    let active = [0, 0, right - left, bottom - top];
    let aspect = |r: [u32; 4]| f64::from(r[2]) / f64::from(r[3]).max(1.0);
    // Some cameras show the whole sensor area in the preview when the crop is a narrower aspect ratio (Panasonic 3:2).
    let rect = [mosaic.crop, active]
        .into_iter()
        .find(|&r| preview_aspect >= aspect(r) * 0.97)?;
    let grid_h = ((grid_w as f64 / preview_aspect).round() as usize).clamp(4, 4 * grid_w);
    let (preview, _) = preview_cells(jpeg, grid_w, grid_h, limits).ok()?;
    let camera = mosaic_cells(mosaic, rect, grid_w, grid_h, preview_aspect)?;
    let (c, t): (Vec<[f64; 3]>, Vec<[f64; 3]>) = camera
        .iter()
        .zip(&preview)
        .filter_map(|(c, t)| Some(((*c)?, (*t)?)))
        .unzip();
    (brightness_correlation(&c, &t) >= min_correlation).then_some((c, t))
}

/// White balanced camera RGB to linear sRGB, estimated from the embedded JPEG; `None` when the estimate is not
/// trustworthy.
pub(super) fn estimate(mosaic: &RawMosaic, jpeg: &[u8], limits: Limits) -> Option<Matrix> {
    let (c, t) = paired_cells(mosaic, jpeg, GRID, 0.9, limits)?;
    if c.len() < MIN_CELLS {
        return None;
    }
    let fitted = fit(&c, &t)?;
    Some(core::array::from_fn(|i| {
        core::array::from_fn(|j| CAMERA_LOOK * fitted[i][j] + (1.0 - CAMERA_LOOK) * f64::from(u8::from(i == j)))
    }))
}

/// Median angle (degrees) between the colours of the sensor data through `matrix` and of the embedded JPEG on a coarse
/// grid that tolerates a preview with lens corrections; for telling apart Bayer phases the file does not store.
pub(super) fn colour_error(mosaic: &RawMosaic, jpeg: &[u8], matrix: &Matrix, limits: Limits) -> Option<f64> {
    // Only compares two candidates, so a loosely matching thumbnail still helps.
    let (c, t) = paired_cells(mosaic, jpeg, 12, 0.5, limits)?;
    let mut angles: Vec<f64> = c
        .iter()
        .zip(&t)
        .map(|(c, t)| {
            let p = matrix.map(|row| row.iter().zip(c).map(|(k, v)| k * v).sum::<f64>());
            let dot: f64 = p.iter().zip(t).map(|(a, b)| a * b).sum();
            let norm = (p.iter().map(|v| v * v).sum::<f64>() * t.iter().map(|v| v * v).sum::<f64>()).sqrt();
            (dot / norm.max(1e-12)).clamp(-1.0, 1.0).acos().to_degrees()
        })
        .collect();
    if angles.len() < 20 {
        return None;
    }
    angles.sort_by(f64::total_cmp);
    Some(angles[angles.len() / 2])
}

/// Puts the previews in the order worth trying: the smallest one at least 384 pixels wide first (cells need little
/// resolution and decoding a full-size JPEG costs more than the raw data), then the larger ones, the tiny ones last.
pub(super) fn order_candidates(candidates: &mut [&[u8]]) {
    candidates.sort_by_key(|jpeg| match jpeg_size(jpeg) {
        Some((w, h)) if w >= 384 => (0, w * h),
        Some((w, h)) => (1, usize::MAX - w * h),
        None => (2, 0),
    });
}

fn jpeg_size(jpeg: &[u8]) -> Option<(usize, usize)> {
    let (_, w, h, _) = super::samples::frame_header(jpeg)?;
    (w > 0 && h > 0).then_some((w, h))
}

/// Pearson correlation of the cell brightness (cube root, close to perceptual) of both pictures: low when the preview
/// shows another frame or orientation.
fn brightness_correlation(camera: &[[f64; 3]], target: &[[f64; 3]]) -> f64 {
    let a: Vec<f64> = camera.iter().map(|c| c.iter().sum::<f64>().cbrt()).collect();
    let b: Vec<f64> = target.iter().map(|c| c.iter().sum::<f64>().cbrt()).collect();
    let n = a.len() as f64;
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let (mut sab, mut saa, mut sbb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(&b) {
        sab += (x - ma) * (y - mb);
        saa += (x - ma) * (x - ma);
        sbb += (y - mb) * (y - mb);
    }
    if saa <= 0.0 || sbb <= 0.0 {
        0.0
    } else {
        sab / (saa * sbb).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preview_is_decoded_within_the_limits_of_the_caller() {
        let picture = crate::Image::from_u8(192, 128, crate::ColorType::Rgb, vec![90; 192 * 128 * 3]).unwrap();
        let jpeg = picture
            .encode(crate::Encode::Jpeg {
                quality: 90,
                subsampling: crate::Subsampling::S444,
            })
            .unwrap();
        let limits = |max_side| Limits {
            max_side,
            ..Limits::default()
        };
        preview_cells(&jpeg, GRID, 32, limits(192)).unwrap();
        assert!(matches!(
            preview_cells(&jpeg, GRID, 32, limits(191)),
            Err(crate::Error::LimitExceeded { .. })
        ));
    }

    #[test]
    fn a_known_matrix_is_recovered_from_chromaticities() {
        let truth: Matrix = [[1.6, -0.5, -0.1], [-0.2, 1.5, -0.3], [0.0, -0.4, 1.4]];
        let mut camera = Vec::new();
        let mut target = Vec::new();
        for i in 0..300 {
            let c = [
                0.1 + (i % 7) as f64 * 0.05,
                0.15 + (i % 11) as f64 * 0.03,
                0.1 + (i % 13) as f64 * 0.04,
            ];
            let t = [0, 1, 2].map(|r| (0..3).map(|k| truth[r][k] * c[k]).sum::<f64>() * (0.5 + (i % 5) as f64 * 0.1));
            camera.push(c);
            target.push(t);
        }
        let m = fit(&camera, &target).unwrap();
        for r in 0..3 {
            for k in 0..3 {
                assert!((m[r][k] - truth[r][k]).abs() < 1e-2, "{m:?}");
            }
        }
    }
}
