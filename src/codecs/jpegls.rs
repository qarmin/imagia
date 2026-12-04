//! JPEG-LS lossless (T.87) through codecsls: its output is byte-identical to CharLS and DCMTK (checked by
//! imgalifier-bench). Encodes gray and RGB with line interleave, decodes lossless streams of any interleave.

use std::borrow::Cow;

use codecsls::jpegls::{self, FrameInfo, Interleave};

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "jpeg-ls";

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    if image.bits() < 2 {
        return Err(Error::unsupported(CODEC, "precision below 2 bits"));
    }
    let frame = FrameInfo {
        width: image.width(),
        height: image.height(),
        bits_per_sample: image.bits(),
        components: image.channels() as u8,
    };
    jpegls::encode_interleaved(frame, Interleave::Line, &image.to_le_bytes()).map_err(|e| Error::unsupported(CODEC, e))
}

/// Fill bytes (0xFF) may precede any marker; codecsls wants the end-of-image marker right after the scan data (DCMTK
/// writes one extra 0xFF).
fn without_fill_before_eoi(bytes: &[u8]) -> Cow<'_, [u8]> {
    let Some(body) = bytes.strip_suffix(&[0xFF, 0xD9]) else {
        return Cow::Borrowed(bytes);
    };
    let kept = body.len() - body.iter().rev().take_while(|&&b| b == 0xFF).count();
    if kept == body.len() {
        return Cow::Borrowed(bytes);
    }
    let mut out = body[..kept].to_vec();
    out.extend_from_slice(&[0xFF, 0xD9]);
    Cow::Owned(out)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let bytes = without_fill_before_eoi(bytes);
    let decoder = jpegls::Decoder::new(&bytes).map_err(|e| Error::corrupt(CODEC, e))?;
    let f = decoder.frame();
    if decoder.near() != 0 {
        return Err(Error::unsupported(CODEC, "near-lossless stream"));
    }
    let color = match f.components {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        _ => ColorType::Rgba,
    };
    options
        .limits
        .check(f.width, f.height, color.channels(), f.bytes_per_sample())?;
    let bytes = decoder.decode().map_err(|e| Error::corrupt(CODEC, e))?;
    Image::from_le_bytes(f.width, f.height, f.bits_per_sample, color, &bytes)
}
