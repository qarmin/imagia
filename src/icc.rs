//! Conversion of pixels with an embedded ICC profile to sRGB. Reads matrix/TRC profiles (RGB with `rXYZ`, `gXYZ`,
//! `bXYZ` and three tone curves), RGB profiles with an `A2B0`/`A2B1` lookup table (lut8, lut16, lutAtoB) and gray
//! profiles (`kTRC`); CMYK profiles are refused. The
//! conversion goes through D50 XYZ with relative colorimetric intent and clips out-of-gamut colours.

use lut::Lut;

use crate::{ColorType, Error, Image, Result};

mod lut;

const CODEC: &str = "icc";

/// XYZ (D50) to linear sRGB, the inverse of the Bradford-adapted sRGB colorants.
const XYZ_D50_TO_SRGB: [[f64; 3]; 3] = [
    [3.133_856_1, -1.616_866_7, -0.490_614_6],
    [-0.978_768_4, 1.916_141_5, 0.033_454_0],
    [0.071_945_3, -0.228_991_4, 1.405_242_7],
];

enum Curve {
    Identity,
    Gamma(f64),
    Table(Vec<u16>),
    Parametric { kind: u16, p: [f64; 7] },
}

impl Curve {
    fn eval(&self, x: f64) -> f64 {
        match self {
            Self::Identity => x,
            Self::Gamma(g) => x.powf(*g),
            Self::Table(t) => {
                let pos = x.clamp(0.0, 1.0) * (t.len() - 1) as f64;
                let i = pos.floor() as usize;
                let j = (i + 1).min(t.len() - 1);
                let f = pos - i as f64;
                (f64::from(t[i]) * (1.0 - f) + f64::from(t[j]) * f) / 65535.0
            }
            Self::Parametric { kind, p } => {
                let [g, a, b, c, d, e, f] = *p;
                let power = |v: f64| if v > 0.0 { v.powf(g) } else { 0.0 };
                match kind {
                    0 => x.powf(g),
                    1 => {
                        if a != 0.0 && x >= -b / a {
                            power(a * x + b)
                        } else {
                            0.0
                        }
                    }
                    2 => {
                        if a != 0.0 && x >= -b / a {
                            power(a * x + b) + c
                        } else {
                            c
                        }
                    }
                    3 => {
                        if x >= d {
                            power(a * x + b)
                        } else {
                            c * x
                        }
                    }
                    _ => {
                        if x >= d {
                            power(a * x + b) + e
                        } else {
                            c * x + f
                        }
                    }
                }
            }
        }
    }
}

struct Profile {
    gray: bool,
    lut: Option<Lut>,
    curves: Vec<Curve>,
    matrix: [[f64; 3]; 3],
}

fn be32(d: &[u8], at: usize) -> Result<u32> {
    d.get(at..at + 4)
        .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| Error::corrupt(CODEC, "truncated profile"))
}

fn fixed(d: &[u8], at: usize) -> Result<f64> {
    Ok(f64::from(be32(d, at)? as i32) / 65536.0)
}

fn tag<'a>(icc: &'a [u8], sig: &[u8; 4]) -> Result<Option<&'a [u8]>> {
    let count = be32(icc, 128)? as usize;
    for i in 0..count.min(1000) {
        let at = 132 + 12 * i;
        let entry = icc
            .get(at..at + 12)
            .ok_or_else(|| Error::corrupt(CODEC, "truncated tag table"))?;
        if &entry[..4] == sig {
            let offset = be32(icc, at + 4)? as usize;
            let size = be32(icc, at + 8)? as usize;
            return icc
                .get(
                    offset
                        ..offset
                            .checked_add(size)
                            .ok_or_else(|| Error::corrupt(CODEC, "tag size"))?,
                )
                .map(Some)
                .ok_or_else(|| Error::corrupt(CODEC, "tag outside the profile"));
        }
    }
    Ok(None)
}

fn curve(d: &[u8]) -> Result<Curve> {
    match d.get(..4) {
        Some(b"curv") => {
            let n = be32(d, 8)? as usize;
            match n {
                0 => Ok(Curve::Identity),
                1 => {
                    let raw = d.get(12..14).ok_or_else(|| Error::corrupt(CODEC, "short curve"))?;
                    Ok(Curve::Gamma(f64::from(u16::from_be_bytes([raw[0], raw[1]])) / 256.0))
                }
                _ => {
                    let raw = d
                        .get(12..12 + 2 * n)
                        .ok_or_else(|| Error::corrupt(CODEC, "short curve"))?;
                    Ok(Curve::Table(
                        raw.as_chunks::<2>()
                            .0
                            .iter()
                            .map(|c| u16::from_be_bytes([c[0], c[1]]))
                            .collect(),
                    ))
                }
            }
        }
        Some(b"para") => {
            let kind = d
                .get(8..10)
                .map(|s| u16::from_be_bytes([s[0], s[1]]))
                .ok_or_else(|| Error::corrupt(CODEC, "short curve"))?;
            let count = match kind {
                0 => 1,
                1 => 3,
                2 => 4,
                3 => 5,
                4 => 7,
                _ => return Err(Error::unsupported(CODEC, "parametric curve type")),
            };
            let mut p = [0.0; 7];
            for (i, v) in p.iter_mut().enumerate().take(count) {
                *v = fixed(d, 12 + 4 * i)?;
            }
            Ok(Curve::Parametric { kind, p })
        }
        _ => Err(Error::unsupported(CODEC, "tone curve type")),
    }
}

fn parse(icc: &[u8]) -> Result<Profile> {
    if icc.get(36..40) != Some(b"acsp") {
        return Err(Error::corrupt(CODEC, "not an ICC profile"));
    }
    let space = icc.get(16..20).ok_or_else(|| Error::corrupt(CODEC, "short profile"))?;
    let missing = || Error::unsupported(CODEC, "profile without matrix and tone curves");
    match space {
        b"GRAY" => Ok(Profile {
            gray: true,
            lut: None,
            curves: vec![curve(tag(icc, b"kTRC")?.ok_or_else(missing)?)?],
            matrix: [[0.0; 3]; 3],
        }),
        b"RGB " if tag(icc, b"rXYZ")?.is_none() => Ok(Profile {
            gray: false,
            lut: Some(Lut::parse(icc)?),
            curves: Vec::new(),
            matrix: [[0.0; 3]; 3],
        }),
        b"RGB " => {
            let mut matrix = [[0.0; 3]; 3];
            for (column, sig) in [b"rXYZ", b"gXYZ", b"bXYZ"].iter().enumerate() {
                let d = tag(icc, sig)?.ok_or_else(missing)?;
                for row in 0..3 {
                    matrix[row][column] = fixed(d, 8 + 4 * row)?;
                }
            }
            let mut curves = Vec::new();
            for sig in [b"rTRC", b"gTRC", b"bTRC"] {
                curves.push(curve(tag(icc, sig)?.ok_or_else(missing)?)?);
            }
            Ok(Profile {
                gray: false,
                lut: None,
                curves,
                matrix,
            })
        }
        _ => Err(Error::unsupported(CODEC, "profile colour space")),
    }
}

fn srgb_encode(v: f64) -> f64 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// Converts `image` (whose pixels are described by the ICC profile `icc`) to sRGB, keeping the bit depth and alpha.
pub fn to_srgb(image: &Image, icc: &[u8]) -> Result<Image> {
    let profile = parse(icc)?;
    let color = image.color();
    let gray_image = matches!(color, ColorType::Gray | ColorType::GrayAlpha);
    if gray_image != profile.gray {
        return Err(Error::InvalidArgument(
            "the profile's colour space does not match the image".into(),
        ));
    }
    let max = f64::from(image.max_value());
    let steps = usize::from(image.max_value()) + 1;
    let tables: Vec<Vec<f32>> = profile
        .curves
        .iter()
        .map(|c| {
            (0..steps)
                .map(|v| c.eval(v as f64 / max).clamp(0.0, 1.0) as f32)
                .collect()
        })
        .collect();
    let m = {
        let mut out = [[0.0f64; 3]; 3];
        for (r, row) in out.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                *v = (0..3).map(|k| XYZ_D50_TO_SRGB[r][k] * profile.matrix[k][c]).sum();
            }
        }
        out
    };
    let channels = image.channels();
    let samples = image.samples_u16();
    let mut out = samples.clone();
    let quantise = |v: f64| (srgb_encode(v) * max + 0.5) as u16;
    for (src, dst) in samples.chunks_exact(channels).zip(out.chunks_exact_mut(channels)) {
        if let Some(lut) = &profile.lut {
            let xyz = lut.to_xyz([0, 1, 2].map(|i| f64::from(src[i]) / max));
            for (i, d) in dst.iter_mut().take(3).enumerate() {
                *d = quantise(XYZ_D50_TO_SRGB[i].iter().zip(&xyz).map(|(a, b)| a * b).sum());
            }
        } else if profile.gray {
            dst[0] = quantise(f64::from(tables[0][usize::from(src[0])]));
        } else {
            let lin = [0, 1, 2].map(|i| f64::from(tables[i][usize::from(src[i])]));
            for (i, d) in dst.iter_mut().take(3).enumerate() {
                *d = quantise(m[i][0] * lin[0] + m[i][1] * lin[1] + m[i][2] * lin[2]);
            }
        }
    }
    Image::from_samples(image.width(), image.height(), image.bits(), color, out)
}
