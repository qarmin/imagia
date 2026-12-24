//! Profile to profile conversion through D50 XYZ (the tables of a `RenderingIntent`, perceptual by default,
//! when a profile has them): the source is any profile `to_srgb` reads or a CMYK profile, the target a matrix/TRC RGB
//! profile, a gray `kTRC` profile or an RGB or CMYK profile with a `B2A` table.

use super::{
    CMYK_CHANNELS, CODEC, Curve, Profile, RenderingIntent,
    b2a::{B2a, MAX_OUTPUTS},
    curve, fixed, parse_with, tag,
};
use crate::{ColorType, Error, Image, Result, prelude::*};

const INVERSE_STEPS: usize = 1 << 14;
const RGB_OUTPUTS: usize = 3;
const GRAY_OUTPUTS: usize = 1;
const D50: [f64; 3] = [0.9642, 1.0, 0.8249];
/// Offset of the major version in the profile header.
const MAJOR_VERSION: usize = 8;
const VERSION_4: u8 = 4;
/// Black of the reference medium that the perceptual tables of version 4 profiles render to.
const PERCEPTUAL_BLACK: [f64; 3] = [0.003_36, 0.003_473_1, 0.002_87];

struct InverseCurve(Vec<f64>);

impl InverseCurve {
    fn new(curve: &Curve) -> Self {
        let mut top = 0.0f64;
        Self(
            (0..=INVERSE_STEPS)
                .map(|i| {
                    top = top.max(curve.eval(i as f64 / INVERSE_STEPS as f64).clamp(0.0, 1.0));
                    top
                })
                .collect(),
        )
    }

    fn eval(&self, y: f64) -> f64 {
        let y = y.clamp(0.0, 1.0);
        let above = self.0.partition_point(|&v| v < y);
        if above == 0 {
            return 0.0;
        }
        if above > INVERSE_STEPS {
            return 1.0;
        }
        let (lo, hi) = (self.0[above - 1], self.0[above]);
        let frac = if hi > lo { (y - lo) / (hi - lo) } else { 0.0 };
        (above as f64 - 1.0 + frac) / INVERSE_STEPS as f64
    }
}

fn invert(m: [[f64; 3]; 3]) -> Result<[[f64; 3]; 3]> {
    let cofactor = |r: usize, c: usize| {
        let (r1, r2, c1, c2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
        m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1]
    };
    let det: f64 = (0..3).map(|c| m[0][c] * cofactor(0, c)).sum();
    if det.abs() < 1e-12 {
        return Err(Error::corrupt(CODEC, "singular colorant matrix"));
    }
    Ok(core::array::from_fn(|r| core::array::from_fn(|c| cofactor(c, r) / det)))
}

enum Target {
    Gray(InverseCurve),
    Matrix {
        inverse: [[f64; 3]; 3],
        curves: [InverseCurve; 3],
    },
    Table(B2a),
}

impl Target {
    fn parse(icc: &[u8], intent: RenderingIntent) -> Result<Self> {
        let space = icc
            .get(16..20)
            .ok_or_else(|| Error::corrupt(CODEC, "short profile").with_kind(crate::ErrorKind::Truncated))?;
        match space {
            b"GRAY" => match tag(icc, *b"kTRC")? {
                Some(d) => Ok(Self::Gray(InverseCurve::new(&curve(d)?))),
                None => Self::table(icc, GRAY_OUTPUTS, intent),
            },
            b"RGB " if tag(icc, *b"rXYZ")?.is_some() => {
                let profile = parse_with(icc, intent)?;
                let [r, g, b] = <[Curve; 3]>::try_from(profile.curves)
                    .map_err(|_| Error::corrupt(CODEC, "RGB profile without three curves"))?;
                Ok(Self::Matrix {
                    inverse: invert(profile.matrix)?,
                    curves: [InverseCurve::new(&r), InverseCurve::new(&g), InverseCurve::new(&b)],
                })
            }
            b"RGB " => Self::table(icc, RGB_OUTPUTS, intent),
            b"CMYK" => Self::table(icc, MAX_OUTPUTS, intent),
            _ => Err(Error::unsupported(CODEC, "target profile colour space")),
        }
    }

    fn table(icc: &[u8], expected: usize, intent: RenderingIntent) -> Result<Self> {
        let table = B2a::parse(icc, intent)?;
        if table.outputs() != expected {
            return Err(Error::corrupt(
                CODEC,
                "output table channels do not match the colour space",
            ));
        }
        Ok(Self::Table(table))
    }

    fn color(&self, alpha: bool) -> Result<ColorType> {
        Ok(match (self, alpha) {
            (Self::Gray(_), false) => ColorType::Gray,
            (Self::Gray(_), true) => ColorType::GrayAlpha,
            (Self::Table(t), false) if t.outputs() == GRAY_OUTPUTS => ColorType::Gray,
            (Self::Table(t), true) if t.outputs() == GRAY_OUTPUTS => ColorType::GrayAlpha,
            (Self::Table(t), false) if t.outputs() == MAX_OUTPUTS => ColorType::Cmyk,
            (Self::Table(t), true) if t.outputs() == MAX_OUTPUTS => {
                return Err(Error::InvalidArgument("a CMYK image has no alpha channel".into()));
            }
            (_, false) => ColorType::Rgb,
            (_, true) => ColorType::Rgba,
        })
    }

    fn device_of_xyz(&self, xyz: [f64; 3]) -> [f64; MAX_OUTPUTS] {
        let mut out = [0.0; MAX_OUTPUTS];
        match self {
            Self::Gray(inverse) => out[0] = inverse.eval(xyz[1]),
            Self::Matrix { inverse, curves } => {
                for i in 0..3 {
                    out[i] = curves[i].eval(inverse[i].iter().zip(&xyz).map(|(a, b)| a * b).sum());
                }
            }
            Self::Table(table) => out = table.device_of_xyz(xyz),
        }
        out
    }
}

fn is_version_4(icc: &[u8]) -> bool {
    icc.get(MAJOR_VERSION).is_some_and(|&v| v >= VERSION_4)
}

fn media_white(icc: &[u8]) -> Result<[f64; 3]> {
    // version 2 display profiles store the white of the monitor although their colorants are relative to D50
    if !is_version_4(icc) && icc.get(12..16) == Some(b"mntr") {
        return Ok(D50);
    }
    let Some(d) = tag(icc, *b"wtpt")? else {
        return Ok(D50);
    };
    let white = [fixed(d, 8)?, fixed(d, 12)?, fixed(d, 16)?];
    if white.iter().any(|&v| v <= 0.0) {
        return Err(Error::corrupt(CODEC, "media white point is not positive"));
    }
    Ok(white)
}

impl Profile {
    /// The black of the colorimetric tables: for CMYK the ink mix the perceptual output table prints black with (all inks at
    /// full without that table), zero for matrix and curve profiles.
    fn colorimetric_black(&self, icc: &[u8]) -> [f64; 3] {
        let printed = || {
            B2a::parse(icc, RenderingIntent::Perceptual)
                .ok()
                .filter(|table| table.outputs() == CMYK_CHANNELS)
                .map(|table| table.device_of_xyz([0.0; 3]))
        };
        self.darkest(self.cmyk.then(printed).flatten())
    }

    fn has_reference_black(&self, icc: &[u8]) -> bool {
        self.lut.is_some() && is_version_4(icc)
    }

    /// The black of the perceptual and saturation tables.
    fn perceptual_black(&self, icc: &[u8]) -> [f64; 3] {
        if self.has_reference_black(icc) {
            PERCEPTUAL_BLACK
        } else {
            self.darkest(None)
        }
    }

    fn darkest(&self, inks: Option<[f64; CMYK_CHANNELS]>) -> [f64; 3] {
        let Some(lut) = &self.lut else {
            return [0.0; 3];
        };
        let full = if self.cmyk { 1.0 } else { 0.0 };
        lut.to_xyz(&inks.unwrap_or([full; CMYK_CHANNELS])[..lut.inputs()])
    }
}

#[derive(PartialEq)]
pub(super) struct Adjust {
    scale: [f64; 3],
    offset: [f64; 3],
}

impl Adjust {
    pub(super) const NONE: Self = Self {
        scale: [1.0; 3],
        offset: [0.0; 3],
    };

    fn black_point(source: [f64; 3], target: [f64; 3]) -> Self {
        let mut adjust = Self::NONE;
        for i in 0..3 {
            let span = D50[i] - source[i];
            if span > f64::EPSILON {
                adjust.scale[i] = (D50[i] - target[i]) / span;
                adjust.offset[i] = -D50[i] * (source[i] - target[i]) / span;
            }
        }
        adjust
    }

    /// The PCS correction of `intent` from the profile `icc` to sRGB (D50 white, zero black).
    pub(super) fn to_srgb(profile: &Profile, icc: &[u8], intent: RenderingIntent) -> Result<Self> {
        Ok(match intent {
            RenderingIntent::AbsoluteColorimetric => {
                let from = media_white(icc)?;
                Self {
                    scale: [0, 1, 2].map(|i| from[i] / D50[i]),
                    offset: [0.0; 3],
                }
            }
            RenderingIntent::RelativeColorimetricBlackPoint => {
                Self::black_point(profile.colorimetric_black(icc), [0.0; 3])
            }
            RenderingIntent::Perceptual | RenderingIntent::Saturation if profile.has_reference_black(icc) => {
                Self::black_point(profile.perceptual_black(icc), [0.0; 3])
            }
            _ => Self::NONE,
        })
    }

    pub(super) fn apply(&self, xyz: [f64; 3]) -> [f64; 3] {
        [0, 1, 2].map(|i| xyz[i] * self.scale[i] + self.offset[i])
    }
}

struct Source<'a> {
    profile: &'a Profile,
    tables: Vec<Vec<f32>>,
    max: f64,
}

impl Source<'_> {
    fn to_xyz(&self, px: &[u16]) -> [f64; 3] {
        let profile = self.profile;
        if let Some(lut) = &profile.lut {
            let channels = lut.inputs();
            let mut input = [0.0; 4];
            for (slot, &v) in input.iter_mut().zip(px).take(channels) {
                *slot = f64::from(v) / self.max;
            }
            lut.to_xyz(&input[..channels])
        } else if profile.gray {
            let y = f64::from(self.tables[0][usize::from(px[0])]);
            D50.map(|w| w * y)
        } else {
            let lin = [0, 1, 2].map(|i| f64::from(self.tables[i][usize::from(px[i])]));
            profile.matrix.map(|row| row.iter().zip(&lin).map(|(a, b)| a * b).sum())
        }
    }
}

/// Converts `image`, described by the ICC profile `from_icc`, to the profile `to_icc`; the bit depth and alpha are kept.
/// A [`ColorType::Cmyk`] image needs a CMYK source profile and a CMYK target gives a `Cmyk` image of ink amounts.
pub fn convert_profile(image: &Image, from_icc: &[u8], to_icc: &[u8]) -> Result<Image> {
    convert_profile_with(image, from_icc, to_icc, RenderingIntent::default())
}

/// [`convert_profile`] with the lookup tables of `intent` in both profiles (matrix and curve profiles have one rendering).
pub fn convert_profile_with(image: &Image, from_icc: &[u8], to_icc: &[u8], intent: RenderingIntent) -> Result<Image> {
    let profile = parse_with(from_icc, intent)?;
    let color = image.color();
    let matches = match color {
        ColorType::Gray | ColorType::GrayAlpha => profile.gray,
        ColorType::Cmyk => profile.cmyk,
        ColorType::Rgb | ColorType::Rgba => !profile.gray && !profile.cmyk,
    };
    if !matches {
        return Err(Error::InvalidArgument(
            "the profile's colour space does not match the image".into(),
        ));
    }
    let target = Target::parse(to_icc, intent)?;
    let out_color = target.color(color.has_alpha())?;
    let max = f64::from(image.max_value());
    let steps = usize::from(image.max_value()) + 1;
    let tables = profile
        .curves
        .iter()
        .map(|c| {
            (0..steps)
                .map(|v| c.eval(v as f64 / max).clamp(0.0, 1.0) as f32)
                .collect()
        })
        .collect();
    let adjust = match intent {
        RenderingIntent::AbsoluteColorimetric => {
            let (from, to) = (media_white(from_icc)?, media_white(to_icc)?);
            Adjust {
                scale: [0, 1, 2].map(|i| from[i] / to[i]),
                offset: [0.0; 3],
            }
        }
        RenderingIntent::RelativeColorimetricBlackPoint => Adjust::black_point(
            profile.colorimetric_black(from_icc),
            parse_with(to_icc, intent).map_or([0.0; 3], |target| target.colorimetric_black(to_icc)),
        ),
        RenderingIntent::Perceptual | RenderingIntent::Saturation => {
            let target = parse_with(to_icc, intent).ok();
            let target_has_black = target.as_ref().is_some_and(|t| t.has_reference_black(to_icc));
            if profile.has_reference_black(from_icc) || target_has_black {
                Adjust::black_point(
                    profile.perceptual_black(from_icc),
                    target.map_or([0.0; 3], |t| t.perceptual_black(to_icc)),
                )
            } else {
                Adjust::NONE
            }
        }
        RenderingIntent::RelativeColorimetric => Adjust::NONE,
    };
    let source = Source {
        profile: &profile,
        tables,
        max,
    };
    let (in_channels, out_channels) = (image.channels(), out_color.channels());
    let device_in = in_channels - usize::from(color.has_alpha());
    let samples = image.samples_u16();
    let mut out = Vec::with_capacity(samples.len() / in_channels * out_channels);
    for px in samples.chunks_exact(in_channels) {
        let xyz = source.to_xyz(&px[..device_in]);
        let device = target.device_of_xyz(adjust.apply(xyz));
        let out_device = out_channels - usize::from(out_color.has_alpha());
        out.extend(device.iter().take(out_device).map(|&v| (v * max + 0.5) as u16));
        if color.has_alpha() {
            out.push(px[device_in]);
        }
    }
    Image::from_samples(image.width(), image.height(), image.bits(), out_color, out)
}
