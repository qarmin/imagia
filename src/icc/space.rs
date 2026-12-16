use super::{fixed, tag};
use crate::{Cicp, Error, Result, metadata};

const CODEC: &str = "icc";
const COLORANT_TOLERANCE: f64 = 0.01;
const CICP_BT709: u16 = 1;
const CICP_BT2020: u16 = 9;
const CICP_DISPLAY_P3: u16 = 12;
const COLORANT_TAGS: [[u8; 4]; 3] = [*b"rXYZ", *b"gXYZ", *b"bXYZ"];

/// D50 adapted colorants (red, green, blue columns as X, Y, Z rows) of the well known RGB spaces.
const KNOWN_RGB: [(ColourSpace, [[f64; 3]; 3]); 5] = [
    (
        ColourSpace::Srgb,
        [
            [0.4361, 0.3851, 0.1431],
            [0.2225, 0.7169, 0.0606],
            [0.0139, 0.0971, 0.7141],
        ],
    ),
    (
        ColourSpace::DisplayP3,
        [
            [0.5151, 0.2920, 0.1571],
            [0.2412, 0.6922, 0.0666],
            [-0.0011, 0.0419, 0.7841],
        ],
    ),
    (
        ColourSpace::AdobeRgb,
        [
            [0.6097, 0.2053, 0.1492],
            [0.3111, 0.6257, 0.0632],
            [0.0195, 0.0609, 0.7446],
        ],
    ),
    (
        ColourSpace::Rec2020,
        [
            [0.6734, 0.1656, 0.1251],
            [0.2790, 0.6753, 0.0456],
            [-0.0019, 0.0299, 0.7969],
        ],
    ),
    (
        ColourSpace::ProPhoto,
        [[0.7977, 0.1352, 0.0313], [0.2880, 0.7119, 0.0001], [0.0, 0.0, 0.8249]],
    ),
];

/// Colour space of the pixels of a file, as far as its embedded profile or CICP code points say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColourSpace {
    /// No profile and no code points, so the file is untagged (usually treated as sRGB).
    Unspecified,
    Srgb,
    DisplayP3,
    AdobeRgb,
    Rec2020,
    ProPhoto,
    /// An RGB profile or CICP primaries that match none of the known spaces.
    OtherRgb,
    Gray,
    Cmyk,
}

impl ColourSpace {
    /// Classifies an ICC profile by its header colour space and, for RGB, its colorants (the tone curve is not compared).
    pub fn from_icc(icc: &[u8]) -> Result<Self> {
        if icc.get(36..40) != Some(b"acsp") {
            return Err(Error::corrupt(CODEC, "not an ICC profile"));
        }
        match icc.get(16..20) {
            Some(b"GRAY") => Ok(Self::Gray),
            Some(b"CMYK") => Ok(Self::Cmyk),
            Some(b"RGB ") => Ok(rgb_from_colorants(icc)?),
            _ => Err(Error::unsupported(CODEC, "profile colour space")),
        }
    }

    /// Classifies the primaries of CICP code points.
    pub fn from_cicp(cicp: Cicp) -> Self {
        match cicp.primaries {
            CICP_BT709 => Self::Srgb,
            CICP_DISPLAY_P3 => Self::DisplayP3,
            CICP_BT2020 => Self::Rec2020,
            _ => Self::OtherRgb,
        }
    }
}

fn rgb_from_colorants(icc: &[u8]) -> Result<ColourSpace> {
    let mut matrix = [[0.0; 3]; 3];
    for (column, sig) in COLORANT_TAGS.into_iter().enumerate() {
        let Some(data) = tag(icc, sig)? else {
            return Ok(ColourSpace::OtherRgb);
        };
        for (row, line) in matrix.iter_mut().enumerate() {
            line[column] = fixed(data, 8 + 4 * row)?;
        }
    }
    let close = |known: &[[f64; 3]; 3]| {
        known
            .iter()
            .zip(&matrix)
            .all(|(a, b)| a.iter().zip(b).all(|(x, y)| (x - y).abs() < COLORANT_TOLERANCE))
    };
    Ok(KNOWN_RGB
        .iter()
        .find(|(_, known)| close(known))
        .map_or(ColourSpace::OtherRgb, |(space, _)| *space))
}

/// Colour space a file declares: from its ICC profile when it has one, else from its CICP code points, else
/// [`ColourSpace::Unspecified`].
pub fn colour_space(bytes: &[u8]) -> Result<ColourSpace> {
    let meta = metadata(bytes)?;
    if let Some(icc) = &meta.icc {
        return ColourSpace::from_icc(icc);
    }
    Ok(meta.cicp.map_or(ColourSpace::Unspecified, ColourSpace::from_cicp))
}
