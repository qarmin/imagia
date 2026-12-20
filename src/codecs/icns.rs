//! Apple ICNS: decodes the largest icon stored as a PNG (the `ic07`-`ic14` and `icp4`-`icp6` types written since Mac OS X 10.7),
//! else the largest legacy RLE icon (`is32`, `il32`, `ih32`, `it32` with their 8-bit masks as alpha). JPEG 2000 payloads
//! and other types are refused. Encodes one PNG icon of 16 to 1024 pixels square.

use super::DecodeOptions;
use crate::{ColorType, Decode, Error, Format, Image, Result, prelude::*};

const CODEC: &str = "icns";

/// Side length of a legacy colour icon type.
fn legacy_side(kind: &[u8]) -> Option<usize> {
    match kind {
        b"is32" => Some(16),
        b"il32" => Some(32),
        b"ih32" => Some(48),
        b"it32" => Some(128),
        _ => None,
    }
}

/// Three channels of `side * side` bytes, run-length coded one after the other (`it32` has four zero bytes first).
fn unpack_legacy(payload: &[u8], side: usize) -> Result<Vec<u8>> {
    let truncated = || Error::corrupt(CODEC, "truncated icon data").with_kind(crate::ErrorKind::Truncated);
    let pixels = side * side;
    let mut at = if side == 128 { 4 } else { 0 };
    let mut out = Vec::with_capacity(pixels * 3);
    for _ in 0..3 {
        let end = out.len() + pixels;
        while out.len() < end {
            let b = *payload.get(at).ok_or_else(truncated)?;
            at += 1;
            if b & 0x80 != 0 {
                let value = *payload.get(at).ok_or_else(truncated)?;
                at += 1;
                let count = usize::from(b & 0x7F) + 3;
                out.resize(out.len() + count.min(end - out.len()), value);
            } else {
                let count = usize::from(b) + 1;
                let src = payload.get(at..at + count).ok_or_else(truncated)?;
                at += count;
                out.extend_from_slice(&src[..count.min(end - out.len())]);
            }
        }
    }
    Ok(out)
}

fn decode_legacy(side: usize, payload: &[u8], mask: Option<&[u8]>) -> Result<Image> {
    let planes = unpack_legacy(payload, side)?;
    let pixels = side * side;
    let mask = mask.filter(|m| m.len() >= pixels);
    let mut out = Vec::with_capacity(pixels * if mask.is_some() { 4 } else { 3 });
    for i in 0..pixels {
        out.extend_from_slice(&[planes[i], planes[pixels + i], planes[2 * pixels + i]]);
        if let Some(mask) = mask {
            out.push(mask[i]);
        }
    }
    let color = if mask.is_some() {
        ColorType::Rgba
    } else {
        ColorType::Rgb
    };
    Image::from_u8(side as u32, side as u32, color, out)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !bytes.starts_with(b"icns") || bytes.len() < 8 {
        return Err(Error::corrupt(CODEC, "missing header").with_kind(crate::ErrorKind::BadHeader));
    }
    let mut best: Option<&[u8]> = None;
    let mut legacy: Vec<(usize, &[u8])> = Vec::new();
    let mut masks: Vec<(&[u8], &[u8])> = Vec::new();
    let mut refused = false;
    let mut at = 8;
    while at + 8 <= bytes.len() {
        let size = u32::from_be_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]) as usize;
        if size < 8 {
            return Err(Error::corrupt(CODEC, "chunk smaller than its header").with_kind(crate::ErrorKind::BadHeader));
        }
        let payload = bytes
            .get(at + 8..at.saturating_add(size).min(bytes.len()))
            .ok_or_else(|| Error::corrupt(CODEC, "chunk outside the file").with_kind(crate::ErrorKind::Truncated))?;
        if payload.starts_with(b"\x89PNG") {
            if best.is_none_or(|b| payload.len() > b.len()) {
                best = Some(payload);
            }
        } else if let Some(side) = legacy_side(&bytes[at..at + 4]) {
            legacy.push((side, payload));
        } else if matches!(&bytes[at..at + 4], b"s8mk" | b"l8mk" | b"h8mk" | b"t8mk") {
            masks.push((&bytes[at..at + 4], payload));
        } else if &bytes[at..at + 4] != b"TOC " && payload.len() > 8 {
            refused = true;
        }
        at = at.saturating_add(size);
    }
    if let Some(png) = best {
        return Decode::new(png).limits(options.limits).format(Format::Png).run();
    }
    if let Some(&(side, payload)) = legacy.iter().max_by_key(|entry| entry.0) {
        let mask_kind: &[u8] = match side {
            16 => b"s8mk",
            32 => b"l8mk",
            48 => b"h8mk",
            _ => b"t8mk",
        };
        let mask = masks.iter().find(|entry| entry.0 == mask_kind).map(|entry| entry.1);
        options.limits.check(side as u32, side as u32, 4, 1)?;
        return decode_legacy(side, payload, mask);
    }
    if refused {
        Err(Error::unsupported(CODEC, "only PNG and legacy RLE icons are read"))
    } else {
        Err(Error::corrupt(CODEC, "no icons"))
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
    let png = super::png::encode(image);
    let mut out = Vec::with_capacity(png.len() + 16);
    out.extend_from_slice(b"icns");
    out.extend_from_slice(&(png.len() as u32 + 16).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(&(png.len() as u32 + 8).to_be_bytes());
    out.extend_from_slice(&png);
    Ok(out)
}
