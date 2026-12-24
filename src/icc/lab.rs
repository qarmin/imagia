//! CIE L*a*b* samples to linear sRGB with the formula itself: a grid of colours would interpolate across the edge of
//! the sRGB gamut, where the clipped channels bend.

use super::{XYZ_D50_TO_SRGB, transform::RGB_CHANNELS};
use crate::{Error, Result, prelude::*};

const LEVELS: usize = 256;
pub(super) const D50: [f64; 3] = [0.9642, 1.0, 0.8249];

type Matrix = [[f64; 3]; 3];

/// XYZ to the cone responses of the Bradford chromatic adaptation.
pub(crate) const BRADFORD: Matrix = [
    [0.8951, 0.2664, -0.1614],
    [-0.7502, 1.7135, 0.0367],
    [0.0389, -0.0685, 1.0296],
];
const BRADFORD_INVERSE: Matrix = [
    [0.986_992_905_466_712, -0.147_054_256_420_990, 0.159_962_651_663_731],
    [0.432_305_269_723_395, 0.518_360_271_536_778, 0.049_291_228_212_856],
    [-0.008_528_664_575_177, 0.040_042_821_654_085, 0.968_486_695_787_550],
];

/// Per level the `f` values of the CIE formula (`fy` of L*, and what a* and b* add to it for X and Z), and the matrix
/// from the three relative tristimulus values to linear sRGB.
pub(super) struct LabTables {
    fy: [f32; LEVELS],
    fx_minus_fy: [f32; LEVELS],
    fz_minus_fy: [f32; LEVELS],
    to_linear: [[f32; RGB_CHANNELS]; RGB_CHANNELS],
}

impl LabTables {
    /// Tables of L*a*b* relative to `white` (XYZ), which is adapted to the white of sRGB.
    pub(super) fn new(white: [f64; 3]) -> Self {
        let (from, to) = (apply(&BRADFORD, white), apply(&BRADFORD, D50));
        let columns: Matrix = core::array::from_fn(|c| {
            let mut axis = [0.0; 3];
            axis[c] = white[c];
            let cones = apply(&BRADFORD, axis);
            let adapted = core::array::from_fn(|i| cones[i] / from[i] * to[i]);
            apply(&XYZ_D50_TO_SRGB, apply(&BRADFORD_INVERSE, adapted))
        });
        let to_linear = core::array::from_fn(|r| core::array::from_fn(|c| columns[c][r] as f32));
        let centred = |level: usize| level as f64 - 128.0;
        Self {
            fy: core::array::from_fn(|l| ((l as f64 * 100.0 / 255.0 + 16.0) / 116.0) as f32),
            fx_minus_fy: core::array::from_fn(|a| (centred(a) / 500.0) as f32),
            fz_minus_fy: core::array::from_fn(|b| (centred(b) / -200.0) as f32),
            to_linear,
        }
    }

    /// The same for a `white` that comes from a file: refused when no light has that colour.
    pub(super) fn with_white_of_file(white: [f64; 3]) -> Result<Self> {
        let cones = apply(&BRADFORD, white);
        let positive = white.iter().chain(&cones).all(|&v| v.is_finite() && v > 0.0);
        let tables = Self::new(white);
        if !positive || !tables.to_linear.iter().flatten().all(|v| v.is_finite()) {
            return Err(Error::InvalidArgument(format!("{white:?} is not a white point")));
        }
        Ok(tables)
    }

    pub(super) fn linear(&self, [l, a, b]: [u8; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
        let fy = self.fy[usize::from(l)];
        let x = tristimulus(fy + self.fx_minus_fy[usize::from(a)]);
        let y = tristimulus(fy);
        let z = tristimulus(fy + self.fz_minus_fy[usize::from(b)]);
        self.to_linear.map(|row| row[0] * x + row[1] * y + row[2] * z)
    }
}

/// The inverse of the CIE `f`: a cube with a linear part near black.
fn tristimulus(f: f32) -> f32 {
    const LINEAR_BELOW: f32 = 6.0 / 29.0;
    const SLOPE: f32 = 3.0 * LINEAR_BELOW * LINEAR_BELOW;
    const OFFSET: f32 = 4.0 / 29.0;
    if f > LINEAR_BELOW {
        f * f * f
    } else {
        SLOPE * (f - OFFSET)
    }
}

fn apply(m: &Matrix, v: [f64; 3]) -> [f64; 3] {
    m.map(|row| row.iter().zip(v).map(|(m, v)| m * v).sum())
}
