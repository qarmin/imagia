//! Apple ICNS: decodes the largest icon stored as a PNG (the `ic07`-`ic14` and `icp4`-`icp6` types written since Mac OS X 10.7).
//! Legacy RLE icons and JPEG 2000 payloads are refused. Encodes one PNG icon of 16 to 1024 pixels square.

use super::DecodeOptions;
use crate::{Decode, Error, Format, Image, Result};

const CODEC: &str = "icns";

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !bytes.starts_with(b"icns") || bytes.len() < 8 {
        return Err(Error::corrupt(CODEC, "missing header"));
    }
    let mut best: Option<&[u8]> = None;
    let mut refused = false;
    let mut at = 8;
    while at + 8 <= bytes.len() {
        let size = u32::from_be_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]) as usize;
        if size < 8 {
            return Err(Error::corrupt(CODEC, "chunk smaller than its header"));
        }
        let payload = bytes
            .get(at + 8..at.saturating_add(size).min(bytes.len()))
            .ok_or_else(|| Error::corrupt(CODEC, "chunk outside the file"))?;
        if payload.starts_with(b"\x89PNG") {
            if best.is_none_or(|b| payload.len() > b.len()) {
                best = Some(payload);
            }
        } else if &bytes[at..at + 4] != b"TOC " && payload.len() > 8 {
            refused = true;
        }
        at = at.saturating_add(size);
    }
    match best {
        Some(png) => Decode::new(png).limits(options.limits).format(Format::Png).run(),
        None if refused => Err(Error::unsupported(CODEC, "only PNG icons are read")),
        None => Err(Error::corrupt(CODEC, "no icons")),
    }
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let kind: &[u8; 4] = match (image.width(), image.height()) {
        (16, 16) => b"icp4",
        (32, 32) => b"icp5",
        (64, 64) => b"icp6",
        (128, 128) => b"ic07",
        (256, 256) => b"ic08",
        (512, 512) => b"ic09",
        (1024, 1024) => b"ic10",
        _ => {
            return Err(Error::unsupported(
                CODEC,
                "icons are 16, 32, 64, 128, 256, 512 or 1024 pixels square",
            ));
        }
    };
    let png = super::png::encode(image)?;
    let mut out = Vec::with_capacity(png.len() + 16);
    out.extend_from_slice(b"icns");
    out.extend_from_slice(&(png.len() as u32 + 16).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(&(png.len() as u32 + 8).to_be_bytes());
    out.extend_from_slice(&png);
    Ok(out)
}
