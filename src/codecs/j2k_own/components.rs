//! The samples of a JPEG 2000 image as a PDF reader's `JPXDecode` filter needs them: every channel at its precision,
//! the colour space read the way `hayro-jpeg2000` reads it, palettes optionally left as indices.

use super::{
    decoder::{self, Decoded, ENUMCS_CMYK, ENUMCS_SYCC, ENUMCS_YCCK, Request},
    jp2::Jp2,
};
use crate::{Limits, Result, codecs::DecodeOptions, prelude::*};

const ENUMCS_SRGB: u32 = 16;
const ENUMCS_GREYSCALE: u32 = 17;
const ENUMCS_ES_RGB: u32 = 20;
const ENUMCS_ROMM_RGB: u32 = 21;
const ENUMCS_CIELAB: u32 = 14;

/// The colour space of the colour channels of a JPEG 2000 image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Jpeg2000Colour {
    Gray,
    Rgb,
    Cmyk,
    /// Neither of the above, with this many colour channels.
    Other(u8),
}

impl Jpeg2000Colour {
    fn from_channels(channels: usize) -> Self {
        match channels {
            1 => Self::Gray,
            3 => Self::Rgb,
            4 => Self::Cmyk,
            n => Self::Other(u8::try_from(n).unwrap_or(u8::MAX)),
        }
    }

    #[must_use]
    pub fn channels(self) -> usize {
        match self {
            Self::Gray => 1,
            Self::Rgb => 3,
            Self::Cmyk => 4,
            Self::Other(n) => usize::from(n),
        }
    }
}

/// What [`crate::decode_jpeg2000_components`] decodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Jpeg2000Request {
    /// Leave out the finest resolution levels while the image stays at least this large (as far as the levels allow).
    pub fit: Option<(u32, u32)>,
    /// Map the palette of a JP2 file; otherwise its indices come out as one gray channel.
    pub resolve_palette: bool,
    /// The number of colour channels the caller expects (a PDF `ColorSpace`): it then decides the colour space of a bare
    /// codestream and one more channel is alpha.
    pub colour_channels: Option<u8>,
}

impl Default for Jpeg2000Request {
    fn default() -> Self {
        Self {
            fit: None,
            resolve_palette: true,
            colour_channels: None,
        }
    }
}

/// Full-size planes of a JPEG 2000 image: the colour channels, then alpha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Jpeg2000Components {
    pub width: u32,
    pub height: u32,
    /// Bits of every sample (1 to 16); palette indices keep the precision of the codestream.
    pub precision: u8,
    pub colour: Jpeg2000Colour,
    pub has_alpha: bool,
    /// sYCC is converted to RGB and YCCK to CMYK; CIE Lab channels are left as stored.
    pub planes: Vec<Vec<u16>>,
}

/// See [`crate::decode_jpeg2000_components`].
pub(crate) fn decode(bytes: &[u8], request: Jpeg2000Request, limits: &Limits) -> Result<Jpeg2000Components> {
    let options = DecodeOptions {
        limits: *limits,
        threads: 1,
        ..DecodeOptions::default()
    };
    let inner = Request {
        fit: request.fit,
        resolve_palette: request.resolve_palette,
        max_channels: None,
    };
    let Decoded {
        width,
        height,
        precision,
        mut planes,
        jp2,
        subsampled_chroma,
        palette_left,
    } = decoder::decode_planes(bytes, &options, inner)?;
    let bare = bytes.starts_with(&[0xFF, 0x4F]);
    let (colour, has_alpha) = if let Some(expected) = request.colour_channels.filter(|_| bare) {
        let colour = Jpeg2000Colour::from_channels(usize::from(expected));
        (colour, planes.len() == colour.channels() + 1)
    } else if palette_left {
        (Jpeg2000Colour::Gray, false)
    } else {
        colour_and_alpha(&jp2, planes.len(), bare)
    };
    let max = (1i32 << precision) - 1;
    let conversion = if palette_left || (request.colour_channels.is_some() && bare) {
        None
    } else if bare {
        subsampled_chroma.then_some(ENUMCS_SYCC)
    } else {
        jp2.enumerated_colourspace
    };
    match conversion {
        Some(ENUMCS_SYCC) if planes.len() >= 3 => {
            let rgb = decoder::sycc_to_rgb_planes(&planes[..3], precision, max);
            planes.splice(..3, rgb);
        }
        Some(ENUMCS_YCCK) if planes.len() >= 4 => {
            let cmyk = decoder::ycck_to_cmyk_planes(&planes[..4], precision, max);
            planes.splice(..4, cmyk);
        }
        _ => {}
    }
    Ok(Jpeg2000Components {
        width: width as u32,
        height: height as u32,
        precision: precision as u8,
        colour,
        has_alpha,
        planes,
    })
}

/// The colour space by the colour specification, and an alpha channel by the channel definitions, both corrected by
/// the channel count as `hayro-jpeg2000` does.
fn colour_and_alpha(jp2: &Jp2, channels: usize, bare: bool) -> (Jpeg2000Colour, bool) {
    let mut has_alpha = jp2.definitions.iter().any(|d| d.kind == 1 || d.kind == 2);
    let mut colour = if bare {
        Jpeg2000Colour::from_channels(if channels < 3 { 1 } else { 3 })
    } else if let Some(enumerated) = jp2.enumerated_colourspace {
        match enumerated {
            ENUMCS_CMYK | ENUMCS_YCCK => Jpeg2000Colour::Cmyk,
            ENUMCS_GREYSCALE => Jpeg2000Colour::Gray,
            ENUMCS_SRGB | ENUMCS_ES_RGB | ENUMCS_ROMM_RGB | ENUMCS_SYCC | ENUMCS_CIELAB => Jpeg2000Colour::Rgb,
            _ => Jpeg2000Colour::from_channels(channels - usize::from(has_alpha)),
        }
    } else if let Some(signature) = jp2.icc_colour_space {
        icc_colour(signature)
    } else {
        Jpeg2000Colour::from_channels(channels - usize::from(has_alpha))
    };
    if jp2.palette.is_none() && channels != colour.channels() + usize::from(has_alpha) {
        if channels == colour.channels() + 1 && !has_alpha {
            has_alpha = true;
        } else {
            colour = match channels {
                1 => Jpeg2000Colour::Gray,
                2 if has_alpha => Jpeg2000Colour::Gray,
                3 => Jpeg2000Colour::Rgb,
                4 if has_alpha => Jpeg2000Colour::Rgb,
                n => Jpeg2000Colour::from_channels(n - usize::from(has_alpha)),
            };
        }
    }
    (colour, has_alpha)
}

/// The channel count of an ICC data colour space; an unknown signature is taken for RGB.
fn icc_colour(signature: [u8; 4]) -> Jpeg2000Colour {
    match &signature {
        b"GRAY" => Jpeg2000Colour::Gray,
        b"CMYK" => Jpeg2000Colour::Cmyk,
        [count @ (b'2'..=b'9' | b'A'..=b'F'), b'C', b'L', b'R'] => {
            Jpeg2000Colour::from_channels(usize::from(char::from(*count).to_digit(16).unwrap_or(3) as u8))
        }
        _ => Jpeg2000Colour::Rgb,
    }
}
