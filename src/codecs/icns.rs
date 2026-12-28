//! Apple ICNS: decodes the largest icon, stored as a PNG or JPEG 2000 file (the `ic07`-`ic14` and `icp4`-`icp6` types
//! written since Mac OS X 10.5, JPEG 2000 with the `jpeg2000` feature), as `ARGB` run-length data (`ic04`, `ic05`,
//! `icsb`, `icsd`) or in a legacy RLE type (`is32`, `il32`, `ih32`, `it32` with their 8-bit masks as alpha). Other types
//! are refused. Encodes one PNG icon of 16 to 1024 pixels square.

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

/// Side length of an icon type whose data may be `ARGB` run-length planes.
fn argb_side(kind: &[u8]) -> Option<usize> {
    match kind {
        b"ic04" => Some(16),
        b"icsb" => Some(18),
        b"ic05" => Some(32),
        b"icsd" => Some(36),
        _ => None,
    }
}

/// Side length of the icon types that hold a PNG or JPEG 2000 file.
#[cfg(feature = "jpeg2000")]
fn file_side(kind: &[u8]) -> Option<usize> {
    match kind {
        b"icp4" => Some(16),
        b"icp5" | b"ic11" => Some(32),
        b"icp6" | b"ic12" => Some(64),
        b"ic07" => Some(128),
        b"ic08" | b"ic13" => Some(256),
        b"ic09" | b"ic14" => Some(512),
        b"ic10" => Some(1024),
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum Icon<'a> {
    Png(&'a [u8]),
    #[cfg(feature = "jpeg2000")]
    Jpeg2000(&'a [u8]),
    Argb(&'a [u8]),
    Legacy(&'a [u8]),
}

impl<'a> Icon<'a> {
    /// The icon in a chunk and its pixel count; `None` for chunks that hold no icon this decoder reads.
    fn identify(kind: &[u8], payload: &'a [u8]) -> Option<(u64, Self)> {
        let square = |side: usize| (side * side) as u64;
        if payload.starts_with(b"\x89PNG") {
            let side = |at: usize| {
                payload
                    .get(at..at + 4)
                    .map_or(0, |b| u64::from(u32::from_be_bytes([b[0], b[1], b[2], b[3]])))
            };
            return Some((side(16) * side(20), Self::Png(payload)));
        }
        if let Some(planes) = payload.strip_prefix(b"ARGB") {
            return argb_side(kind).map(|side| (square(side), Self::Argb(planes)));
        }
        #[cfg(feature = "jpeg2000")]
        if payload.starts_with(b"\0\0\0\x0CjP  ") || payload.starts_with(&[0xFF, 0x4F, 0xFF, 0x51]) {
            return file_side(kind).map(|side| (square(side), Self::Jpeg2000(payload)));
        }
        legacy_side(kind).map(|side| (square(side), Self::Legacy(payload)))
    }

    const fn is_file(&self) -> bool {
        !matches!(self, Self::Argb(_) | Self::Legacy(_))
    }
}

/// `channels` planes of `side * side` bytes from `at` on, run-length coded one after the other.
fn unpack_planes(payload: &[u8], mut at: usize, side: usize, channels: usize) -> Result<Vec<u8>> {
    let truncated = || Error::corrupt(CODEC, "truncated icon data").with_kind(crate::ErrorKind::Truncated);
    let pixels = side * side;
    let mut out = Vec::with_capacity(pixels * channels);
    for _ in 0..channels {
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
    // `it32` data starts with four zero bytes
    let planes = unpack_planes(payload, if side == 128 { 4 } else { 0 }, side, 3)?;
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

fn decode_argb(side: usize, planes: &[u8]) -> Result<Image> {
    let planes = unpack_planes(planes, 0, side, 4)?;
    let pixels = side * side;
    let out = (0..pixels)
        .flat_map(|i| [1, 2, 3, 0].map(|plane| planes[plane * pixels + i]))
        .collect();
    Image::from_u8(side as u32, side as u32, ColorType::Rgba, out)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !bytes.starts_with(b"icns") || bytes.len() < 8 {
        return Err(Error::corrupt(CODEC, "missing header").with_kind(crate::ErrorKind::BadHeader));
    }
    let mut best: Option<(u64, &[u8], Icon, usize)> = None;
    let mut masks: Vec<(&[u8], &[u8])> = Vec::new();
    let mut refused = false;
    let mut at = 8;
    while at + 8 <= bytes.len() {
        let kind = &bytes[at..at + 4];
        let size = u32::from_be_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]) as usize;
        if size < 8 {
            return Err(Error::corrupt(CODEC, "chunk smaller than its header").with_kind(crate::ErrorKind::BadHeader));
        }
        let payload = bytes
            .get(at + 8..at.saturating_add(size).min(bytes.len()))
            .ok_or_else(|| Error::corrupt(CODEC, "chunk outside the file").with_kind(crate::ErrorKind::Truncated))?;
        if let Some((pixels, icon)) = Icon::identify(kind, payload) {
            // equal sizes: files before run-length data, then the longer data, which holds more of the picture
            let rank = |pixels, icon: &Icon, len: usize| (pixels, icon.is_file(), len);
            let wins =
                best.is_none_or(|(most, _, held, len)| rank(pixels, &icon, payload.len()) > rank(most, &held, len));
            if wins {
                best = Some((pixels, kind, icon, payload.len()));
            }
        } else if matches!(kind, b"s8mk" | b"l8mk" | b"h8mk" | b"t8mk") {
            masks.push((kind, payload));
        } else if kind != b"TOC " && payload.len() > 8 {
            refused = true;
        }
        at = at.saturating_add(size).min(bytes.len());
    }
    let Some((pixels, kind, icon, _)) = best else {
        return Err(if refused {
            Error::unsupported(CODEC, "only PNG, JPEG 2000, ARGB and legacy RLE icons are read")
        } else {
            Error::corrupt(CODEC, "no icons")
        });
    };
    let embedded = |file, format| {
        Decode::new(file)
            .limits(options.limits)
            .partial(options.partial)
            .strict(options.strict)
            .format(format)
            .run()
    };
    let side = pixels.isqrt() as u32;
    match icon {
        Icon::Png(file) => embedded(file, Format::Png),
        #[cfg(feature = "jpeg2000")]
        Icon::Jpeg2000(file) => embedded(file, Format::Jpeg2000),
        Icon::Argb(planes) => {
            options.limits.check(side, side, 4, 1)?;
            decode_argb(side as usize, planes)
        }
        Icon::Legacy(payload) => {
            let mask_kind: &[u8] = match kind {
                b"is32" => b"s8mk",
                b"il32" => b"l8mk",
                b"ih32" => b"h8mk",
                _ => b"t8mk",
            };
            let mask = masks.iter().find(|entry| entry.0 == mask_kind).map(|entry| entry.1);
            options.limits.check(side, side, 4, 1)?;
            decode_legacy(side as usize, payload, mask)
        }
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
