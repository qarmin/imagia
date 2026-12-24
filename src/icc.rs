//! Conversion of pixels with an embedded ICC profile to sRGB. Reads matrix/TRC profiles (RGB with `rXYZ`, `gXYZ`,
//! `bXYZ` and three tone curves), RGB profiles with an `A2B0`/`A2B1` lookup table (lut8, lut16, lutAtoB) and gray
//! profiles (`kTRC`); CMYK profiles (a four-channel `A2B0`) convert through [`cmyk_to_srgb`]. The
//! conversion goes through D50 XYZ with the perceptual tables (relative colorimetric intent for matrix profiles) and clips out-of-gamut colours. [`convert_profile`]
//! goes from any of these profiles to another one, [`convert_profile_with`] with a [`RenderingIntent`] (matrix/TRC, gray `kTRC`, or an RGB or CMYK `B2A0` table).

use lut::Lut;

use crate::{ColorType, Error, Image, Result, prelude::*};

mod b2a;
mod convert;
pub(crate) mod lab;
mod lut;
mod space;
mod transform;

use convert::Adjust;
pub use convert::{convert_profile, convert_profile_with};
pub use space::{ColourSpace, colour_space};
pub use transform::SrgbTransform;

const CODEC: &str = "icc";
const CMYK_CHANNELS: usize = 4;

/// XYZ (D50) to linear sRGB, the inverse of the Bradford-adapted sRGB colorants.
pub(crate) const XYZ_D50_TO_SRGB: [[f64; 3]; 3] = [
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
    cmyk: bool,
    lut: Option<Lut>,
    curves: Vec<Curve>,
    matrix: [[f64; 3]; 3],
}

fn be32(d: &[u8], at: usize) -> Result<u32> {
    crate::slices::part(d, at, 4)
        .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| Error::corrupt(CODEC, "truncated profile").with_kind(crate::ErrorKind::Truncated))
}

fn fixed(d: &[u8], at: usize) -> Result<f64> {
    Ok(f64::from(be32(d, at)? as i32) / 65536.0)
}

fn tag(icc: &[u8], sig: [u8; 4]) -> Result<Option<&[u8]>> {
    let count = be32(icc, 128)? as usize;
    for i in 0..count.min(1000) {
        let at = 132 + 12 * i;
        let entry = icc
            .get(at..at + 12)
            .ok_or_else(|| Error::corrupt(CODEC, "truncated tag table").with_kind(crate::ErrorKind::Truncated))?;
        if entry[..4] == sig {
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
                    let raw = d
                        .get(12..14)
                        .ok_or_else(|| Error::corrupt(CODEC, "short curve").with_kind(crate::ErrorKind::Truncated))?;
                    Ok(Curve::Gamma(f64::from(u16::from_be_bytes([raw[0], raw[1]])) / 256.0))
                }
                _ => {
                    let raw = d
                        .get(12..12 + 2 * n)
                        .ok_or_else(|| Error::corrupt(CODEC, "short curve").with_kind(crate::ErrorKind::Truncated))?;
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
                .ok_or_else(|| Error::corrupt(CODEC, "short curve").with_kind(crate::ErrorKind::Truncated))?;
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

/// The table set of a profile used for a conversion: `A2B0`/`B2A0` perceptual, `A2B1`/`B2A1` relative colorimetric, `A2B2`/`B2A2` saturation.
/// A profile without the chosen table falls back to the perceptual one, then to the relative colorimetric one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RenderingIntent {
    /// The black that version 4 profiles define for their perceptual tables is mapped to the black of the other profile.
    #[default]
    Perceptual,
    RelativeColorimetric,
    Saturation,
    /// The relative colorimetric tables with the XYZ scaled by the ratio of the media white points (`wtpt`, D50 when absent and for display
    /// profiles before version 4).
    AbsoluteColorimetric,
    /// The relative colorimetric tables with black point compensation: the XYZ range between the black of the source and the
    /// black of the target (the darkest colour of the device seen through the lookup table, zero for matrix profiles) is mapped linearly.
    RelativeColorimetricBlackPoint,
}

impl RenderingIntent {
    fn table(self, icc: &[u8], direction: [u8; 3]) -> Result<Option<&[u8]>> {
        let preferred = match self {
            Self::Perceptual => b'0',
            Self::RelativeColorimetric | Self::AbsoluteColorimetric | Self::RelativeColorimetricBlackPoint => b'1',
            Self::Saturation => b'2',
        };
        for digit in [preferred, b'0', b'1'] {
            if let Some(t) = tag(icc, [direction[0], direction[1], direction[2], digit])? {
                return Ok(Some(t));
            }
        }
        Ok(None)
    }
}

fn parse_with(icc: &[u8], intent: RenderingIntent) -> Result<Profile> {
    if icc.get(36..40) != Some(b"acsp") {
        return Err(Error::corrupt(CODEC, "not an ICC profile"));
    }
    let space = icc
        .get(16..20)
        .ok_or_else(|| Error::corrupt(CODEC, "short profile").with_kind(crate::ErrorKind::Truncated))?;
    let missing = || Error::unsupported(CODEC, "profile without matrix and tone curves");
    match space {
        b"GRAY" => {
            if let Some(d) = tag(icc, *b"kTRC")? {
                Ok(Profile {
                    gray: true,
                    cmyk: false,
                    lut: None,
                    curves: vec![curve(d)?],
                    matrix: [[0.0; 3]; 3],
                })
            } else {
                let lut = Lut::parse(icc, intent)?;
                if lut.inputs() != 1 {
                    return Err(missing());
                }
                Ok(Profile {
                    gray: true,
                    cmyk: false,
                    lut: Some(lut),
                    curves: Vec::new(),
                    matrix: [[0.0; 3]; 3],
                })
            }
        }
        b"RGB " if tag(icc, *b"rXYZ")?.is_none() => Ok(Profile {
            gray: false,
            cmyk: false,
            lut: Some(Lut::parse(icc, intent)?),
            curves: Vec::new(),
            matrix: [[0.0; 3]; 3],
        }),
        b"RGB " => {
            let mut matrix = [[0.0; 3]; 3];
            for (column, sig) in [b"rXYZ", b"gXYZ", b"bXYZ"].into_iter().enumerate() {
                let d = tag(icc, *sig)?.ok_or_else(missing)?;
                for row in 0..3 {
                    matrix[row][column] = fixed(d, 8 + 4 * row)?;
                }
            }
            let mut curves = Vec::new();
            for sig in [b"rTRC", b"gTRC", b"bTRC"] {
                curves.push(curve(tag(icc, *sig)?.ok_or_else(missing)?)?);
            }
            Ok(Profile {
                gray: false,
                cmyk: false,
                lut: None,
                curves,
                matrix,
            })
        }
        b"CMYK" => {
            let lut = Lut::parse(icc, intent)?;
            if lut.inputs() != CMYK_CHANNELS {
                return Err(Error::unsupported(
                    CODEC,
                    "CMYK profile with other than four input channels",
                ));
            }
            Ok(Profile {
                gray: false,
                cmyk: true,
                lut: Some(lut),
                curves: Vec::new(),
                matrix: [[0.0; 3]; 3],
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
/// 8-bit RGB images of 65536 pixels or more go through a [`SrgbTransform`] (about ten times faster, within 1 level of
/// the floating point conversion for matrix profiles and 2 for lookup tables).
pub fn to_srgb(image: &Image, icc: &[u8]) -> Result<Image> {
    to_srgb_with(image, icc, RenderingIntent::default())
}

/// [`to_srgb`] with the lookup tables of `intent`; the absolute intent scales the XYZ by the media white point of the
/// profile and black point compensation maps its black to zero (sRGB has no lookup tables to choose).
pub fn to_srgb_with(image: &Image, icc: &[u8], intent: RenderingIntent) -> Result<Image> {
    let profile = parse_with(icc, intent)?;
    let adjust = Adjust::to_srgb(&profile, icc, intent)?;
    let color = image.color();
    if profile.cmyk {
        return Err(Error::InvalidArgument(
            "a CMYK profile needs ink amounts, use cmyk_to_srgb".into(),
        ));
    }
    let gray_image = matches!(color, ColorType::Gray | ColorType::GrayAlpha);
    if gray_image != profile.gray {
        return Err(Error::InvalidArgument(
            "the profile's colour space does not match the image".into(),
        ));
    }
    if let Some(converted) = rgb8_to_srgb(image, icc, intent)? {
        return Ok(converted);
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
    let to_rgb = |xyz: [f64; 3], dst: &mut [u16]| {
        let xyz = adjust.apply(xyz);
        for (i, d) in dst.iter_mut().take(3).enumerate() {
            *d = quantise(XYZ_D50_TO_SRGB[i].iter().zip(&xyz).map(|(a, b)| a * b).sum());
        }
    };
    let adjusted = adjust != Adjust::NONE;
    for (src, dst) in samples.chunks_exact(channels).zip(out.chunks_exact_mut(channels)) {
        if let (Some(lut), true) = (&profile.lut, profile.gray) {
            let xyz = lut.to_xyz(&[f64::from(src[0]) / max]);
            if adjusted {
                let adjusted_xyz = adjust.apply(xyz);
                dst[0] = quantise(adjusted_xyz[1]);
            } else {
                dst[0] = quantise(XYZ_D50_TO_SRGB[1].iter().zip(&xyz).map(|(a, b)| a * b).sum());
            }
        } else if let Some(lut) = &profile.lut {
            to_rgb(lut.to_xyz(&[0, 1, 2].map(|i| f64::from(src[i]) / max)), dst);
        } else if profile.gray {
            dst[0] = quantise(f64::from(tables[0][usize::from(src[0])]));
        } else {
            let lin = [0, 1, 2].map(|i| f64::from(tables[i][usize::from(src[i])]));
            if adjusted {
                to_rgb(
                    profile.matrix.map(|row| row.iter().zip(&lin).map(|(a, b)| a * b).sum()),
                    dst,
                );
            } else {
                for (i, d) in dst.iter_mut().take(3).enumerate() {
                    *d = quantise(m[i][0] * lin[0] + m[i][1] * lin[1] + m[i][2] * lin[2]);
                }
            }
        }
    }
    Image::from_samples(image.width(), image.height(), image.bits(), color, out)
}

/// Images smaller than this convert each pixel in floating point; building a [`SrgbTransform`] costs more there.
const MIN_TABLE_PIXELS: u64 = 1 << 16;

/// 8-bit RGB and RGBA through a prebuilt [`SrgbTransform`] (tables instead of floating point per pixel; within 1 level
/// of the exact conversion for matrix profiles, 2 for lookup tables); `None` for other images and for small ones, where
/// building the tables costs more than converting each pixel.
fn rgb8_to_srgb(image: &Image, icc: &[u8], intent: RenderingIntent) -> Result<Option<Image>> {
    const EIGHT_BITS: u8 = 8;
    let (Some(samples), EIGHT_BITS) = (image.as_u8(), image.bits()) else {
        return Ok(None);
    };
    if u64::from(image.width()) * u64::from(image.height()) < MIN_TABLE_PIXELS {
        return Ok(None);
    }
    let color = image.color();
    let mut out = samples.to_vec();
    match color {
        ColorType::Rgb => SrgbTransform::shared(icc, intent)?.to_rgb(samples, &mut out),
        ColorType::Rgba => {
            let transform = SrgbTransform::shared(icc, intent)?;
            let rgb: Vec<u8> = samples
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect();
            let mut converted = vec![0; rgb.len()];
            transform.to_rgb(&rgb, &mut converted);
            for (pixel, colour) in out.as_chunks_mut::<4>().0.iter_mut().zip(converted.as_chunks::<3>().0) {
                pixel[..3].copy_from_slice(colour);
            }
        }
        _ => return Ok(None),
    }
    Image::from_u8(image.width(), image.height(), color, out).map(Some)
}

/// Converts interleaved C, M, Y, K ink amounts (0 none, `2^bits - 1` full, as `decode_jpeg_cmyk16` returns them) of
/// `bits` (1 to 16) bits to an RGB sRGB image of the same depth with the CMYK ICC profile `icc` (a four-channel `A2B0`
/// or `A2B1` lookup table). 8-bit inks of 65536 pixels or more go through a [`SrgbTransform`] (within 2 levels).
pub fn cmyk_to_srgb(width: u32, height: u32, bits: u8, cmyk: &[u16], icc: &[u8]) -> Result<Image> {
    cmyk_to_srgb_with(width, height, bits, cmyk, icc, RenderingIntent::default())
}

/// [`cmyk_to_srgb`] with the lookup table of `intent` (absolute scaling and black point compensation as in
/// [`to_srgb_with`]).
pub fn cmyk_to_srgb_with(
    width: u32,
    height: u32,
    bits: u8,
    cmyk: &[u16],
    icc: &[u8],
    intent: RenderingIntent,
) -> Result<Image> {
    let profile = parse_with(icc, intent)?;
    let adjust = Adjust::to_srgb(&profile, icc, intent)?;
    let lut = profile
        .lut
        .as_ref()
        .filter(|_| profile.cmyk)
        .ok_or_else(|| Error::InvalidArgument("the profile is not a CMYK profile".into()))?;
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| Error::InvalidArgument("image size overflow".into()))?;
    if cmyk.len() != pixels * CMYK_CHANNELS {
        return Err(Error::InvalidArgument(format!(
            "{} samples for a {width}x{height} CMYK image",
            cmyk.len()
        )));
    }
    const EIGHT_BITS: u8 = 8;
    if bits == EIGHT_BITS && pixels as u64 >= MIN_TABLE_PIXELS {
        let inks: Vec<u8> = cmyk.iter().map(|&v| v as u8).collect();
        let mut rgb = vec![0; pixels * 3];
        SrgbTransform::shared(icc, intent)?.to_rgb(&inks, &mut rgb);
        return Image::from_u8(width, height, ColorType::Rgb, rgb);
    }
    let max = f64::from(crate::image::max_value(bits));
    let mut out = Vec::with_capacity(pixels * 3);
    for src in cmyk.as_chunks::<CMYK_CHANNELS>().0 {
        let xyz = adjust.apply(lut.to_xyz(&[0, 1, 2, 3].map(|i| f64::from(src[i]) / max)));
        for row in &XYZ_D50_TO_SRGB {
            let linear: f64 = row.iter().zip(&xyz).map(|(a, b)| a * b).sum();
            out.push((srgb_encode(linear) * max + 0.5) as u16);
        }
    }
    Image::from_samples(width, height, bits, ColorType::Rgb, out)
}
