//! Colour conversions: CIELab and CMYK to RGB, floats to 16 bits.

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

/// CIELab (D50, as libtiff reads it) to sRGB through the Bradford-adapted matrix.
pub(super) fn unit_to_u16(value: f64) -> u16 {
    if value.is_nan() {
        0
    } else {
        (value.clamp(0.0, 1.0) * 65535.0).round() as u16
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

/// Full-range YCbCr (default ReferenceBlackWhite, BT.601 luma coefficients) to RGB; `half` is the chroma centre and
/// `max` the largest sample value.
pub(super) fn ycbcr_to_rgb<T: Copy + Into<f64> + FromClamped>(ycc: &[T], half: f64, max: f64) -> Vec<T> {
    let mut out = Vec::with_capacity(ycc.len());
    for px in ycc.as_chunks::<3>().0 {
        let (y, cb, cr): (f64, f64, f64) = (px[0].into(), px[1].into() - half, px[2].into() - half);
        let r = y + 1.402 * cr;
        let g = y - 0.344_136 * cb - 0.714_136 * cr;
        let b = y + 1.772 * cb;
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
