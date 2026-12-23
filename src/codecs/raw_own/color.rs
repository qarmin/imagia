//! Camera colour to linear sRGB following the DNG processing model: calibration interpolation by inverse correlated
//! colour temperature, forward matrices when the profile has them, Bradford adaptation otherwise.

use super::{Calibration, RawMosaic, corrupt};
use crate::Result;

pub(super) type Matrix = [[f64; 3]; 3];

const D50_XY: [f64; 2] = [0.3457, 0.3585];
const D50: [f64; 3] = [0.9642, 1.0, 0.8249];

/// XYZ (D50) to linear sRGB, the Bradford adapted matrix of the sRGB primaries.
const XYZ_D50_TO_SRGB: Matrix = [
    [3.133_856_1, -1.616_866_7, -0.490_614_6],
    [-0.978_768_4, 1.916_141_5, 0.033_454_0],
    [0.071_945_3, -0.228_991_4, 1.405_242_7],
];

const BRADFORD: Matrix = [
    [0.8951, 0.2664, -0.1614],
    [-0.7502, 1.7135, 0.0367],
    [0.0389, -0.0685, 1.0296],
];

fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    let mut out = [[0.0; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

fn apply(m: &Matrix, v: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| (0..3).map(|k| m[i][k] * v[k]).sum())
}

fn invert(m: &Matrix) -> Option<Matrix> {
    let cofactor = |r: usize, c: usize| {
        let (r1, r2) = ((r + 1) % 3, (r + 2) % 3);
        let (c1, c2) = ((c + 1) % 3, (c + 2) % 3);
        m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1]
    };
    let det: f64 = (0..3).map(|c| m[0][c] * cofactor(0, c)).sum();
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let mut out = [[0.0; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = cofactor(j, i) / det;
        }
    }
    Some(out)
}

fn diagonal(v: [f64; 3]) -> Matrix {
    [[v[0], 0.0, 0.0], [0.0, v[1], 0.0], [0.0, 0.0, v[2]]]
}

fn from_slice(values: &[f64]) -> Option<Matrix> {
    (values.len() == 9).then(|| {
        [
            [values[0], values[1], values[2]],
            [values[3], values[4], values[5]],
            [values[6], values[7], values[8]],
        ]
    })
}

fn blend(a: &Matrix, b: &Matrix, weight: f64) -> Matrix {
    let mut out = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = weight * a[i][j] + (1.0 - weight) * b[i][j];
        }
    }
    out
}

fn xy_to_xyz([x, y]: [f64; 2]) -> [f64; 3] {
    [x / y, 1.0, (1.0 - x - y) / y]
}

fn xyz_to_xy(v: [f64; 3]) -> [f64; 2] {
    let sum = v[0] + v[1] + v[2];
    if sum.abs() < 1e-12 {
        D50_XY
    } else {
        [v[0] / sum, v[1] / sum]
    }
}

/// Correlated colour temperature of a chromaticity (`McCamy`'s approximation).
fn cct_of_xy([x, y]: [f64; 2]) -> f64 {
    let n = (x - 0.3320) / (0.1858 - y);
    (((449.0 * n + 3525.0) * n + 6823.3) * n + 5520.33).clamp(1500.0, 20000.0)
}

/// Colour temperature of an EXIF `LightSource` code.
fn illuminant_cct(code: u16) -> Option<f64> {
    Some(match code {
        1 | 4 | 9 => 5500.0,
        2 => 4200.0,
        3 => 2850.0,
        10 => 6500.0,
        11 => 7500.0,
        12 => 6430.0,
        13 => 5000.0,
        14 => 4150.0,
        15 => 3450.0,
        16 => 3000.0,
        17 => 2856.0,
        18 => 4874.0,
        19 => 6774.0,
        20 => 5503.0,
        21 => 6504.0,
        22 => 7504.0,
        23 => 5003.0,
        24 => 3200.0,
        _ => return None,
    })
}

/// Linear Bradford chromatic adaptation from one white point to another.
fn adaptation(from: [f64; 3], to: [f64; 3]) -> Matrix {
    let (Some(inverse), source, target) = (invert(&BRADFORD), apply(&BRADFORD, from), apply(&BRADFORD, to)) else {
        return diagonal([1.0; 3]);
    };
    let scale = diagonal([target[0] / source[0], target[1] / source[1], target[2] / source[2]]);
    multiply(&inverse, &multiply(&scale, &BRADFORD))
}

/// Calibrations ordered from the lowest to the highest colour temperature, each with its temperature.
fn ordered(calibrations: &[Calibration]) -> Vec<(f64, &Calibration)> {
    let mut list: Vec<(f64, &Calibration)> = calibrations
        .iter()
        .enumerate()
        .map(|(i, c)| {
            (
                illuminant_cct(c.illuminant).unwrap_or(if i == 0 { 2856.0 } else { 6504.0 }),
                c,
            )
        })
        .collect();
    list.sort_by(|a, b| a.0.total_cmp(&b.0));
    list
}

/// Weight of the lower temperature calibration at `cct`, linear in the inverse temperature.
fn weight(cct: f64, low: f64, high: f64) -> f64 {
    if cct <= low {
        1.0
    } else if cct >= high || high <= low {
        0.0
    } else {
        ((1.0 / cct) - (1.0 / high)) / ((1.0 / low) - (1.0 / high))
    }
}

struct Interpolated {
    color: Matrix,
    forward: Option<Matrix>,
    calibration: Matrix,
}

fn interpolate(list: &[(f64, &Calibration)], cct: f64) -> Option<Interpolated> {
    let parse = |c: &Calibration| -> Option<Interpolated> {
        Some(Interpolated {
            color: from_slice(&c.color_matrix)?,
            forward: c.forward_matrix.as_deref().and_then(from_slice),
            calibration: c
                .camera_calibration
                .as_deref()
                .and_then(from_slice)
                .unwrap_or_else(|| diagonal([1.0; 3])),
        })
    };
    let first = parse(list.first()?.1)?;
    let Some(&(high, second)) = list.get(1) else {
        return Some(first);
    };
    let w = weight(cct, list[0].0, high);
    let second = parse(second)?;
    Some(Interpolated {
        color: blend(&first.color, &second.color, w),
        forward: match (first.forward, second.forward) {
            (Some(a), Some(b)) => Some(blend(&a, &b, w)),
            _ => None,
        },
        calibration: blend(&first.calibration, &second.calibration, w),
    })
}

/// `AnalogBalance * CameraCalibration * ColorMatrix` at a colour temperature, with the parts it was made of.
fn profile_at(mosaic: &RawMosaic, list: &[(f64, &Calibration)], cct: f64) -> Result<(Interpolated, Matrix)> {
    let p = interpolate(list, cct).ok_or_else(|| corrupt("calibration matrices"))?;
    let xyz_to_camera = multiply(&analog_balance(mosaic), &multiply(&p.calibration, &p.color));
    Ok((p, xyz_to_camera))
}

fn analog_balance(mosaic: &RawMosaic) -> Matrix {
    match mosaic.analog_balance.as_slice() {
        [a, b, c] => diagonal([*a, *b, *c]),
        _ => diagonal([1.0; 3]),
    }
}

fn as_shot_white(mosaic: &RawMosaic) -> Option<[f64; 2]> {
    mosaic.as_shot_white_xy.filter(|xy| xy[1] > 0.0)
}

/// The camera values of a neutral object: `AsShotNeutral`, or what the profile gives for `AsShotWhiteXY`, scaled to a
/// largest value of 1.
pub(super) fn camera_neutral(mosaic: &RawMosaic) -> Option<[f64; 3]> {
    if let [a, b, c] = mosaic.as_shot_neutral.as_slice()
        && *a > 0.0
        && *b > 0.0
        && *c > 0.0
    {
        return Some([*a, *b, *c]);
    }
    let white = as_shot_white(mosaic)?;
    let (_, xyz_to_camera) = profile_at(mosaic, &ordered(&mosaic.calibrations), cct_of_xy(white)).ok()?;
    let camera = apply(&xyz_to_camera, xy_to_xyz(white));
    let highest = camera.iter().copied().fold(0.0, f64::max);
    camera.iter().all(|&v| v > 0.0).then(|| camera.map(|v| v / highest))
}

/// The matrix from camera native samples (black subtracted, scaled to 0..1) to linear sRGB, with the as-shot white
/// balance included.
pub(super) fn camera_to_srgb(mosaic: &RawMosaic) -> Result<Matrix> {
    let neutral = camera_neutral(mosaic);
    let list = ordered(&mosaic.calibrations);
    if list.is_empty() {
        let balance = diagonal(neutral.unwrap_or([1.0; 3]).map(|v| 1.0 / v));
        return Ok(match &mosaic.colour_from_preview() {
            Some(m) => multiply(m, &balance),
            None => balance,
        });
    }
    let mut white_xy = as_shot_white(mosaic);
    let mut cct = white_xy.map_or(5000.0, cct_of_xy);
    if white_xy.is_none()
        && let Some(n) = neutral
    {
        for _ in 0..30 {
            let (_, m) = profile_at(mosaic, &list, cct)?;
            let inverse = invert(&m).ok_or_else(|| corrupt("singular ColorMatrix"))?;
            let next = cct_of_xy(xyz_to_xy(apply(&inverse, n)));
            let done = (next - cct).abs() < 1.0;
            cct = next;
            if done {
                break;
            }
        }
        let (_, m) = profile_at(mosaic, &list, cct)?;
        let inverse = invert(&m).ok_or_else(|| corrupt("singular ColorMatrix"))?;
        white_xy = Some(xyz_to_xy(apply(&inverse, n)));
    }
    let (profile, xyz_to_camera) = profile_at(mosaic, &list, cct)?;
    let camera_to_xyz = if let (Some(forward), Some(n)) = (profile.forward, neutral) {
        let reference = invert(&multiply(&analog_balance(mosaic), &profile.calibration))
            .ok_or_else(|| corrupt("singular CameraCalibration"))?;
        let reference_neutral = apply(&reference, n);
        let d = diagonal(reference_neutral.map(|v| if v.abs() < 1e-9 { 1.0 } else { 1.0 / v }));
        multiply(&forward, &multiply(&d, &reference))
    } else {
        let inverse = invert(&xyz_to_camera).ok_or_else(|| corrupt("singular ColorMatrix"))?;
        let white = xy_to_xyz(white_xy.unwrap_or(D50_XY));
        let mut m = multiply(&adaptation(white, D50), &inverse);
        if let Some(n) = neutral {
            let y = apply(&m, n)[1];
            if y > 1e-9 {
                m = multiply(&diagonal([1.0 / y; 3]), &m);
            }
        }
        m
    };
    Ok(multiply(&XYZ_D50_TO_SRGB, &camera_to_xyz))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: &Matrix, b: &Matrix) -> bool {
        (0..3).all(|i| (0..3).all(|j| (a[i][j] - b[i][j]).abs() < 1e-9))
    }

    #[test]
    fn inverse_times_matrix_is_identity() {
        let m: Matrix = [[2.0, 1.0, 0.5], [0.1, 3.0, 0.2], [0.0, 0.3, 1.5]];
        let product = multiply(&m, &invert(&m).unwrap());
        assert!(close(&product, &diagonal([1.0; 3])));
        assert!(invert(&[[1.0, 2.0, 3.0], [2.0, 4.0, 6.0], [0.0, 0.0, 1.0]]).is_none());
    }

    #[test]
    fn mccamy_gives_known_temperatures() {
        assert!((cct_of_xy([0.3127, 0.3290]) - 6504.0).abs() < 60.0);
        assert!((cct_of_xy(D50_XY) - 5003.0).abs() < 60.0);
    }

    #[test]
    fn adaptation_maps_the_source_white_to_the_target() {
        let d65 = xy_to_xyz([0.3127, 0.3290]);
        let mapped = apply(&adaptation(d65, D50), d65);
        assert!((0..3).all(|i| (mapped[i] - D50[i]).abs() < 1e-3), "{mapped:?}");
    }

    #[test]
    fn weights_follow_inverse_temperature() {
        assert_eq!(weight(2000.0, 2856.0, 6504.0), 1.0);
        assert_eq!(weight(9000.0, 2856.0, 6504.0), 0.0);
        let middle = weight(4000.0, 2856.0, 6504.0);
        assert!(middle > 0.0 && middle < 1.0);
    }

    #[test]
    fn srgb_matrix_maps_d50_white_to_one() {
        let rgb = apply(&XYZ_D50_TO_SRGB, D50);
        assert!(rgb.iter().all(|v| (v - 1.0).abs() < 1e-3), "{rgb:?}");
    }
}
