//! Colour conversions: `CIELab` and CMYK to RGB, floats to 16 bits.

use crate::prelude::*;

pub(super) trait LabSample: Copy {
    fn lab(self, index: usize) -> f64;
    fn from_level(level: f64) -> Self;
}

impl LabSample for u8 {
    fn lab(self, index: usize) -> f64 {
        if index == 0 {
            f64::from(self) * 100.0 / 255.0
        } else {
            f64::from(self as i8)
        }
    }
    fn from_level(level: f64) -> Self {
        (level * 255.0).round() as Self
    }
}

impl LabSample for u16 {
    fn lab(self, index: usize) -> f64 {
        if index == 0 {
            f64::from(self) * 100.0 / 65535.0
        } else {
            f64::from(self as i16) / 256.0
        }
    }
    fn from_level(level: f64) -> Self {
        (level * 65535.0).round() as Self
    }
}

/// `CIELab` (D50, as libtiff reads it) to sRGB through the Bradford-adapted matrix.
pub(super) fn unit_to_u16(value: f64) -> u16 {
    if value.is_nan() {
        0
    } else {
        let scaled = value.clamp(0.0, 1.0) * 65535.0;
        let floor = scaled as u16;
        floor + u16::from(scaled - f64::from(floor) >= 0.5)
    }
}

pub(super) fn lab_to_srgb<T: LabSample>(lab: &[T]) -> Vec<T> {
    fn inverse(t: f64) -> f64 {
        if t > 6.0 / 29.0 {
            t * t * t
        } else {
            3.0 * (6.0f64 / 29.0).powi(2) * (t - 4.0 / 29.0)
        }
    }
    fn gamma(v: f64) -> f64 {
        let v = v.clamp(0.0, 1.0);
        if v <= 0.003_130_8 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    }
    let mut out = Vec::with_capacity(lab.len());
    for px in lab.as_chunks::<3>().0 {
        let (l, a, b) = (px[0].lab(0), px[1].lab(1), px[2].lab(2));
        let fy = (l + 16.0) / 116.0;
        let (x, y, z) = (
            0.9642 * inverse(fy + a / 500.0),
            inverse(fy),
            0.8249 * inverse(fy - b / 200.0),
        );
        let linear = [
            3.133_856_1 * x - 1.616_866_7 * y - 0.490_614_6 * z,
            -0.978_768_4 * x + 1.916_141_5 * y + 0.033_454_0 * z,
            0.071_945_3 * x - 0.228_991_4 * y + 1.405_242_7 * z,
        ];
        out.extend(linear.map(|c| T::from_level(gamma(c))));
    }
    out
}

pub(super) fn cmyk_to_rgb<T: Copy + Into<u32> + TryFrom<u32>>(cmyk: &[T], max: u32) -> Vec<T> {
    let mut out = Vec::with_capacity(cmyk.len() / 4 * 3);
    for px in cmyk.as_chunks::<4>().0 {
        let k = max - px[3].into();
        for &ink in &px[..3] {
            let v = (max - ink.into()) * k / max;
            out.push(T::try_from(v).unwrap_or(px[0]));
        }
    }
    out
}

/// How the YCbCr samples are coded: the luma coefficients (tag 529) and `ReferenceBlackWhite` (tag 532, black and white
/// reference of Y, Cb and Cr in sample units).
pub(super) struct YcbcrCoding {
    pub luma: [f64; 3],
    pub reference: Option<[f64; 6]>,
}

impl YcbcrCoding {
    pub(super) fn from_ifd(ifd: &super::ifd::Ifd) -> Self {
        let luma = ifd
            .rationals(529)
            .and_then(|v| <[f64; 3]>::try_from(v).ok())
            .filter(|l| l.iter().all(|&k| k > 0.0) && l[0] + l[2] < 1.0)
            .unwrap_or([0.299, 0.587, 0.114]);
        let reference = ifd.rationals(532).and_then(|v| <[f64; 6]>::try_from(v).ok());
        Self { luma, reference }
    }
}

/// YCbCr to RGB; `half` is the chroma centre and `max` the largest sample value. Without `ReferenceBlackWhite` the
/// samples use the full range (the TIFF default); with it Y, Cb and Cr are rescaled like libtiff does.
pub(super) fn ycbcr_to_rgb<T: Copy + Into<f64> + FromClamped>(
    ycc: &[T],
    half: f64,
    max: f64,
    coding: &YcbcrCoding,
) -> Vec<T> {
    let [kr, kg, kb] = [coding.luma[0], 1.0 - coding.luma[0] - coding.luma[2], coding.luma[2]];
    let (cr_r, cb_b) = (2.0 - 2.0 * kr, 2.0 - 2.0 * kb);
    let (cb_g, cr_g) = (kb * cb_b / kg, kr * cr_r / kg);
    let [y0, y1, cb0, cb1, cr0, cr1] = coding.reference.unwrap_or([0.0, max, half, max, half, max]);
    let scale = |code: f64, black: f64, white: f64, range: f64| {
        let span = white - black;
        if span.abs() < f64::EPSILON {
            0.0
        } else {
            (code - black) * range / span
        }
    };
    let mut out = Vec::with_capacity(ycc.len());
    for px in ycc.as_chunks::<3>().0 {
        let y = scale(px[0].into(), y0, y1, max);
        let cb = scale(px[1].into(), cb0, cb1, half - 1.0);
        let cr = scale(px[2].into(), cr0, cr1, half - 1.0);
        let r = y + cr_r * cr;
        let g = y - cb_g * cb - cr_g * cr;
        let b = y + cb_b * cb;
        out.extend([r, g, b].map(|v| T::from_clamped(v.round().clamp(0.0, max))));
    }
    out
}

pub(super) trait FromClamped {
    fn from_clamped(v: f64) -> Self;
}

impl FromClamped for u8 {
    fn from_clamped(v: f64) -> Self {
        v as Self
    }
}

impl FromClamped for u16 {
    fn from_clamped(v: f64) -> Self {
        v as Self
    }
}
