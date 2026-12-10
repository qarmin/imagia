//! Output colour of XYB frames: the linear sRGB (D65) samples of the XYB conversion become the colour encoding named in the image header (primaries, white point, transfer function).
//! No tone mapping and no gamut mapping: out of gamut values are clipped when the samples are stored, like libjxl does by default. Formulas follow libjxl and jxl-color (MIT or Apache-2.0).

use super::headers::{ColourEncoding, colour_space, primaries, transfer, white_point};
use super::vardct::hf_dequant::SamplePlane;
use crate::threading::for_each_chunk_mut;
use crate::{Error, Result};

const SRGB_PRIMARIES: [[f64; 2]; 3] = [
    [0.639_998_686, 0.330_010_138],
    [0.300_003_784, 0.600_003_357],
    [0.150_002_046, 0.059_997_204],
];
const D65: [f64; 2] = [0.3127, 0.329];
const BT2100_PRIMARIES: [[f64; 2]; 3] = [[0.708, 0.292], [0.170, 0.797], [0.131, 0.046]];
const P3_PRIMARIES: [[f64; 2]; 3] = [[0.680, 0.320], [0.265, 0.690], [0.150, 0.060]];
const BRADFORD: [f64; 9] = [
    0.8951, 0.2664, -0.1614, -0.7502, 1.7135, 0.0367, 0.0389, -0.0685, 1.0296,
];
const BRADFORD_INVERSE: [f64; 9] = [
    0.986_992_9,
    -0.147_054_3,
    0.159_962_7,
    0.432_305_3,
    0.518_360_3,
    0.049_291_2,
    -0.008_528_7,
    0.040_042_8,
    0.968_486_7,
];

type Matrix = [f64; 9];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Transfer {
    Linear,
    Srgb,
    Bt709,
    Pq,
    Hlg,
    Gamma(f32),
}

/// Conversion from linear sRGB to the encoding of the image header.
pub(crate) struct OutputColour {
    matrix: Option<[f32; 9]>,
    transfer: Transfer,
    luminances: [f32; 3],
    intensity_target: f32,
    gray: bool,
}

fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|i| (0..3).map(|k| a[i / 3 * 3 + k] * b[k * 3 + i % 3]).sum())
}

fn apply(a: &Matrix, v: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i * 3] * v[0] + a[i * 3 + 1] * v[1] + a[i * 3 + 2] * v[2])
}

fn inverse(m: &Matrix) -> Matrix {
    let det =
        m[0] * (m[4] * m[8] - m[5] * m[7]) + m[1] * (m[5] * m[6] - m[3] * m[8]) + m[2] * (m[3] * m[7] - m[4] * m[6]);
    [
        (m[4] * m[8] - m[5] * m[7]) / det,
        (m[7] * m[2] - m[8] * m[1]) / det,
        (m[1] * m[5] - m[2] * m[4]) / det,
        (m[5] * m[6] - m[3] * m[8]) / det,
        (m[8] * m[0] - m[6] * m[2]) / det,
        (m[2] * m[3] - m[0] * m[5]) / det,
        (m[3] * m[7] - m[4] * m[6]) / det,
        (m[6] * m[1] - m[7] * m[0]) / det,
        (m[0] * m[4] - m[1] * m[3]) / det,
    ]
}

fn white_xyz(xy: [f64; 2]) -> [f64; 3] {
    [xy[0] / xy[1], 1.0, (1.0 - xy[0]) / xy[1] - 1.0]
}

fn primaries_to_xyz(p: &[[f64; 2]; 3], white: [f64; 2]) -> Matrix {
    let columns = [
        p[0][0],
        p[1][0],
        p[2][0],
        p[0][1],
        p[1][1],
        p[2][1],
        1.0 - p[0][0] - p[0][1],
        1.0 - p[1][0] - p[1][1],
        1.0 - p[2][0] - p[2][1],
    ];
    let scale = apply(&inverse(&columns), white_xyz(white));
    std::array::from_fn(|i| columns[i] * scale[i % 3])
}

#[allow(clippy::float_cmp)]
fn adaptation(from: [f64; 2], to: [f64; 2]) -> Matrix {
    let (from_white, to_white) = (white_xyz(from), white_xyz(to));
    if from_white == to_white {
        return [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    }
    let (from_lms, to_lms) = (apply(&BRADFORD, from_white), apply(&BRADFORD, to_white));
    let scale: Matrix = std::array::from_fn(|i| BRADFORD[i] * to_lms[i / 3] / from_lms[i / 3]);
    multiply(&BRADFORD_INVERSE, &scale)
}

fn xy(v: super::headers::Xy) -> [f64; 2] {
    [f64::from(v.x) / 1e6, f64::from(v.y) / 1e6]
}

fn white_of(colour: &ColourEncoding) -> [f64; 2] {
    match colour.white_point {
        white_point::D65 => D65,
        white_point::E => [1.0 / 3.0, 1.0 / 3.0],
        white_point::DCI => [0.314, 0.351],
        _ => xy(colour.white),
    }
}

fn primaries_of(colour: &ColourEncoding) -> [[f64; 2]; 3] {
    match colour.primaries {
        primaries::SRGB => SRGB_PRIMARIES,
        primaries::BT2100 => BT2100_PRIMARIES,
        primaries::P3 => P3_PRIMARIES,
        _ => [xy(colour.red), xy(colour.green), xy(colour.blue)],
    }
}

impl OutputColour {
    /// `None` when the encoding needs no work beyond the transfer function of sRGB (the common case, handled by the caller's fast path is not needed: `apply` handles it too).
    pub(crate) fn new(colour: &ColourEncoding, intensity_target: f32) -> Result<Self> {
        let gray = colour.colour_space == colour_space::GRAY;
        if !gray && colour.colour_space != colour_space::RGB {
            return Err(Error::unsupported("jxl", "colour space of an XYB image"));
        }
        let transfer = if colour.have_gamma {
            Transfer::Gamma(colour.gamma as f32 / 1e7)
        } else {
            match colour.transfer {
                transfer::LINEAR => Transfer::Linear,
                transfer::SRGB => Transfer::Srgb,
                transfer::BT709 => Transfer::Bt709,
                transfer::PQ => Transfer::Pq,
                transfer::HLG => Transfer::Hlg,
                transfer::DCI => Transfer::Gamma(1.0 / 2.6),
                _ => return Err(Error::unsupported("jxl", "unknown transfer function")),
            }
        };
        let white = white_of(colour);
        let target_primaries = if gray { SRGB_PRIMARIES } else { primaries_of(colour) };
        let to_xyz = primaries_to_xyz(&target_primaries, white);
        let luminances = [to_xyz[3] as f32, to_xyz[4] as f32, to_xyz[5] as f32];
        let same = colour.white_point == white_point::D65 && (gray || colour.primaries == primaries::SRGB);
        let matrix = if same || gray {
            None
        } else {
            let srgb_to_xyz = primaries_to_xyz(&SRGB_PRIMARIES, D65);
            let adapt = if colour.rendering_intent == 3 {
                adaptation(D65, D65)
            } else {
                adaptation(D65, white)
            };
            let xyz_to_target = inverse(&to_xyz);
            Some(multiply(&xyz_to_target, &multiply(&adapt, &srgb_to_xyz)).map(|v| v as f32))
        };
        Ok(Self {
            matrix,
            transfer,
            luminances,
            intensity_target,
            gray,
        })
    }

    /// Converts `planes` (linear sRGB, 1.0 = `intensity_target` nits) in place.
    pub(crate) fn apply(&self, planes: &mut [SamplePlane; 3], threads: usize) {
        let len = planes[0].data.len();
        let [r, g, b] = planes;
        let chunk = 16_384;
        let mut bands: Vec<_> = r
            .data
            .chunks_mut(chunk)
            .zip(g.data.chunks_mut(chunk))
            .zip(b.data.chunks_mut(chunk))
            .collect();
        for_each_chunk_mut(&mut bands, 1, threads, |_, band| {
            crate::avx2::with_avx2(
                #[inline(always)]
                || {
                    for ((rs, gs), bs) in band {
                        if self.transfer == Transfer::Srgb {
                            for ((r, g), b) in rs.iter_mut().zip(gs.iter_mut()).zip(bs.iter_mut()) {
                                [*r, *g, *b] = self.matrix_step([*r, *g, *b]);
                            }
                            srgb_encode_slice(rs);
                            srgb_encode_slice(gs);
                            srgb_encode_slice(bs);
                            continue;
                        }
                        for ((r, g), b) in rs.iter_mut().zip(gs.iter_mut()).zip(bs.iter_mut()) {
                            let mut rgb = self.matrix_step([*r, *g, *b]);
                            if self.transfer == Transfer::Hlg {
                                rgb = hlg_inverse_ootf(rgb, self.luminances, self.intensity_target);
                            }
                            rgb = rgb.map(|v| self.encode(v));
                            (*r, *g, *b) = (rgb[0], rgb[1], rgb[2]);
                        }
                    }
                },
            );
        });
        debug_assert_eq!(len, planes[0].data.len());
    }

    #[inline(always)]
    fn matrix_step(&self, rgb: [f32; 3]) -> [f32; 3] {
        if self.gray {
            let y = self.luminances[0] * rgb[0] + self.luminances[1] * rgb[1] + self.luminances[2] * rgb[2];
            [y; 3]
        } else if let Some(m) = &self.matrix {
            [
                m[0] * rgb[0] + m[1] * rgb[1] + m[2] * rgb[2],
                m[3] * rgb[0] + m[4] * rgb[1] + m[5] * rgb[2],
                m[6] * rgb[0] + m[7] * rgb[1] + m[8] * rgb[2],
            ]
        } else {
            rgb
        }
    }

    fn encode(&self, v: f32) -> f32 {
        match self.transfer {
            Transfer::Linear => v,
            Transfer::Srgb => srgb_encode(v),
            Transfer::Bt709 => {
                let a = v.abs();
                (if a <= 0.018 {
                    4.5 * a
                } else {
                    1.099 * a.powf(0.45) - 0.099
                })
                .copysign(v)
            }
            Transfer::Gamma(exponent) => {
                if v <= 1e-7 {
                    0.0
                } else {
                    v.powf(exponent)
                }
            }
            Transfer::Pq => {
                const M1: f32 = 2610.0 / 16384.0;
                const M2: f32 = 2523.0 / 4096.0 * 128.0;
                const C1: f32 = 3424.0 / 4096.0;
                const C2: f32 = 2413.0 / 4096.0 * 32.0;
                const C3: f32 = 2392.0 / 4096.0 * 32.0;
                let y = (v.abs() * self.intensity_target / 10_000.0).powf(M1);
                (((C1 + C2 * y) / (1.0 + C3 * y)).powf(M2)).copysign(v)
            }
            Transfer::Hlg => {
                const A: f32 = 0.178_832_77;
                const B: f32 = 0.284_668_92;
                const C: f32 = 0.559_910_7;
                let a = v.abs();
                (if a <= 1.0 / 12.0 {
                    (3.0 * a).sqrt()
                } else {
                    A * (12.0 * a - B).ln() + C
                })
                .copysign(v)
            }
        }
    }
}

const SRGB_TABLE_SIZE: usize = 1 << 14;

fn srgb_exact(a: f32) -> f32 {
    if a <= 0.003_130_8 {
        12.92 * a
    } else {
        1.055 * a.powf(1.0 / 2.4) - 0.055
    }
}

const SRGB_TABLE_MASK: usize = (1 << 15) - 1;

type SrgbTable = [f32; SRGB_TABLE_MASK + 1];

/// The table padded to a power of two so lookups need no bounds checks and the loops vectorise.
fn srgb_table() -> &'static SrgbTable {
    static TABLE: std::sync::OnceLock<Box<SrgbTable>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table: Box<SrgbTable> = vec![0.0; SRGB_TABLE_MASK + 1]
            .into_boxed_slice()
            .try_into()
            .expect("table size");
        for (i, v) in table.iter_mut().enumerate().take(SRGB_TABLE_SIZE + 1) {
            *v = srgb_exact(i as f32 / SRGB_TABLE_SIZE as f32);
        }
        table
    })
}

/// Linear to sRGB; between 0 and 1 a linearly interpolated table (error below 2e-6, far under one 16-bit step) replaces `powf`.
fn srgb_encode(v: f32) -> f32 {
    let a = v.abs();
    if a <= 0.003_130_8 || a >= 1.0 {
        return srgb_exact(a).copysign(v);
    }
    srgb_interpolated(srgb_table(), a).copysign(v)
}

#[inline(always)]
fn srgb_interpolated(table: &SrgbTable, a: f32) -> f32 {
    let scaled = a * SRGB_TABLE_SIZE as f32;
    let index = scaled as i32;
    let frac = scaled - index as f32;
    let (low, high) = (
        table[index as usize & SRGB_TABLE_MASK],
        table[index.wrapping_add(1) as usize & SRGB_TABLE_MASK],
    );
    low + (high - low) * frac
}

/// [`srgb_encode`] over a slice, with the same results; blocks without a value of 1 or more run branch free.
#[inline(always)]
fn srgb_encode_slice(values: &mut [f32]) {
    let table = srgb_table();
    for block in values.chunks_mut(64) {
        if block.iter().any(|v| v.abs() >= 1.0) {
            for v in block {
                *v = srgb_encode(*v);
            }
            continue;
        }
        for v in block {
            let a = v.abs();
            let encoded = if a <= 0.003_130_8 {
                12.92 * a
            } else {
                srgb_interpolated(table, a)
            };
            *v = encoded.copysign(*v);
        }
    }
}

/// Display light to scene light for HLG (skipped near the 300 nit system gamma of 1).
fn hlg_inverse_ootf(rgb: [f32; 3], luminances: [f32; 3], intensity_target: f32) -> [f32; 3] {
    if (295.0..=305.0).contains(&intensity_target) {
        return rgb;
    }
    let gamma = 1.2 * 1.111f32.powf((intensity_target / 1e3).log2());
    let mixed = luminances[0] * rgb[0] + luminances[1] * rgb[1] + luminances[2] * rgb[2];
    let scale = mixed.powf((1.0 - gamma) / gamma);
    rgb.map(|v| v * scale)
}
