//! The component samples of a JPEG as a PDF reader's `DCTDecode` filter needs them: upsampled to full size and left
//! as stored (CMYK and YCCK with the Adobe inversion, YCbCr when the PDF says not to transform it), only YCbCr turned
//! into RGB when asked.

use super::{DecodeOptions, wide};
use crate::{Error, Limits, Pixels, Result, prelude::*};

const CODEC: &str = "jpeg";
const ADOBE_RGB: u8 = 0;

/// The interleaved 8-bit samples of every component of a JPEG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JpegComponents {
    pub width: u32,
    pub height: u32,
    /// Samples per pixel: 1 gray, 3 RGB (or YCbCr left as stored), 4 CMYK or YCCK as stored, or any other count.
    pub components: usize,
    /// The transform flag of the Adobe marker (0 RGB or CMYK, 1 YCbCr, 2 YCCK), `None` without one.
    pub adobe_transform: Option<u8>,
    pub data: Vec<u8>,
}

/// How three-component YCbCr samples come out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YccOutput {
    /// Converted to RGB (JFIF; a PDF `ColorTransform` of 1 or none).
    Rgb,
    /// As stored (a PDF `ColorTransform` of 0).
    Stored,
}

/// See [`crate::decode_jpeg_components`].
pub(crate) fn decode(bytes: &[u8], ycc: YccOutput, limits: &Limits) -> Result<JpegComponents> {
    let (components, adobe) = header(bytes)?;
    let converted_by_decoder =
        components == 1 || (components == 3 && (ycc == YccOutput::Rgb || adobe == Some(ADOBE_RGB)));
    if converted_by_decoder {
        let options = DecodeOptions {
            limits: *limits,
            threads: 1,
            ..DecodeOptions::default()
        };
        let (image, _) = super::decode(bytes, &options)?;
        let (width, height, channels) = (image.width(), image.height(), image.channels());
        let Pixels::U8(data) = image.into_pixels() else {
            return Err(Error::unsupported(
                CODEC,
                "components of a stream with more than 8 bits",
            ));
        };
        return Ok(JpegComponents {
            width,
            height,
            components: channels,
            adobe_transform: adobe,
            data,
        });
    }
    let own_target = match components {
        3 => Some(super::dec::Target::YccStored),
        4 => Some(super::dec::Target::CmykStored),
        _ => None,
    };
    if let Some(target) = own_target {
        match super::own_samples(bytes, limits, false, target) {
            Ok((width, height, data)) => {
                return Ok(JpegComponents {
                    width: width as u32,
                    height: height as u32,
                    components,
                    adobe_transform: adobe,
                    data,
                });
            }
            Err(Error::Unsupported { .. }) => {}
            Err(error) => return Err(error),
        }
    }
    let (width, height, planes) = wide::decode_stored_planes(bytes, limits)?;
    let components = planes.len();
    let mut data = Vec::with_capacity(width * height * components);
    for i in 0..width * height {
        data.extend(planes.iter().map(|plane| plane.get(i).copied().unwrap_or_default()));
    }
    Ok(JpegComponents {
        width: width as u32,
        height: height as u32,
        components,
        adobe_transform: adobe,
        data,
    })
}

/// The number of components of the first frame and the Adobe transform flag before it.
fn header(bytes: &[u8]) -> Result<(usize, Option<u8>)> {
    let corrupt = |message: &str| Error::corrupt(CODEC, message);
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return Err(corrupt("no SOI"));
    }
    let mut adobe = None;
    let mut at = 2;
    loop {
        while bytes.get(at) == Some(&0xFF) && bytes.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        let marker = match bytes.get(at..at + 2) {
            Some([0xFF, marker]) => *marker,
            _ => return Err(corrupt("no frame header")),
        };
        if matches!(marker, 0x01 | 0xD0..=0xD7) {
            at += 2;
            continue;
        }
        let len = bytes
            .get(at + 2..at + 4)
            .map(|s| usize::from(u16::from_be_bytes([s[0], s[1]])))
            .filter(|&len| len >= 2)
            .ok_or_else(|| corrupt("truncated marker"))?;
        let body = bytes
            .get(at + 4..at + 2 + len)
            .ok_or_else(|| corrupt("segment past the end"))?;
        match marker {
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                let components = *body.get(5).ok_or_else(|| corrupt("short frame header"))?;
                return Ok((usize::from(components), adobe));
            }
            0xEE if body.starts_with(b"Adobe") => adobe = body.get(11).copied(),
            0xD9 | 0xDA => return Err(corrupt("no frame header")),
            _ => {}
        }
        at += 2 + len;
    }
}
