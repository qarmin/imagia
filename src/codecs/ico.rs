//! ICO and CUR: decodes the largest image of the directory (PNG payload with the `png` feature, or a BMP DIB with
//! its AND mask). Encodes one image of at most 256x256 as a 32-bit DIB.

use super::DecodeOptions;
use crate::{ColorType, Decode, Error, Format, Image, Pixels, Result, format::looks_like_ico, prelude::*};

const CODEC: &str = "ico";

fn le32(b: &[u8], at: usize) -> Result<usize> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize)
        .ok_or_else(|| Error::corrupt(CODEC, "truncated data").with_kind(crate::ErrorKind::Truncated))
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !looks_like_ico(bytes) {
        return Err(Error::corrupt(CODEC, "missing header").with_kind(crate::ErrorKind::BadHeader));
    }
    let count = usize::from(u16::from_le_bytes([bytes[4], bytes[5]]));
    let mut best: Option<(usize, usize, usize)> = None;
    for k in 0..count {
        let e = bytes
            .get(6 + 16 * k..22 + 16 * k)
            .ok_or_else(|| Error::corrupt(CODEC, "truncated directory").with_kind(crate::ErrorKind::Truncated))?;
        let side = |v: u8| if v == 0 { 256 } else { usize::from(v) };
        let area = side(e[0]) * side(e[1]);
        let (size, offset) = (le32(e, 8)?, le32(e, 12)?);
        if best.is_none_or(|(a, ..)| area > a) {
            best = Some((area, size, offset));
        }
    }
    let (_, size, offset) = best.ok_or_else(|| Error::corrupt(CODEC, "no images"))?;
    let payload = bytes
        .get(offset..offset.saturating_add(size).min(bytes.len()))
        .ok_or_else(|| Error::corrupt(CODEC, "image outside the file").with_kind(crate::ErrorKind::Truncated))?;
    if payload.starts_with(b"\x89PNG") {
        return Decode::new(payload).limits(options.limits).format(Format::Png).run();
    }
    decode_dib(payload, options)
}

fn decode_dib(dib: &[u8], options: &DecodeOptions) -> Result<Image> {
    let header = le32(dib, 0)?;
    if header < 40 {
        return Err(Error::unsupported(CODEC, format!("DIB header of {header} bytes")));
    }
    let width = le32(dib, 4)?;
    let height = (le32(dib, 8)? as i32).unsigned_abs() as usize / 2;
    let bpp = dib
        .get(14..16)
        .map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])))
        .ok_or_else(|| Error::corrupt(CODEC, "truncated DIB").with_kind(crate::ErrorKind::Truncated))?;
    let (compression, used) = (le32(dib, 16)?, le32(dib, 32)?);
    if width == 0 || height == 0 || width > 4096 {
        return Err(Error::corrupt(CODEC, "bad image size"));
    }
    let palette = if bpp <= 8 {
        if used > 0 { used } else { 1 << bpp }
    } else {
        0
    };
    let masks = if header == 40 && matches!(compression, 3 | 6) {
        12
    } else {
        0
    };
    let pixel_offset = 14 + header + masks + palette * 4;
    let mut file = b"BM".to_vec();
    file.extend_from_slice(&((14 + dib.len()) as u32).to_le_bytes());
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&(pixel_offset as u32).to_le_bytes());
    file.extend_from_slice(dib);
    file[22..26].copy_from_slice(&(height as u32).to_le_bytes());
    let image = super::bmp::decode(&file, options)?;
    let xor_len = (width * bpp).div_ceil(32) * 4 * height;
    let mask_stride = width.div_ceil(32) * 4;
    let Some(mask) = file
        .get(pixel_offset + xor_len..pixel_offset + xor_len + mask_stride * height)
        .filter(|_| compression == 0 || compression == 3)
    else {
        return Ok(image);
    };
    let transparent = |x: usize, y: usize| mask[(height - 1 - y) * mask_stride + x / 8] >> (7 - x % 8) & 1 == 1;
    let has_alpha = image.color() == ColorType::Rgba
        && image
            .as_u8()
            .is_some_and(|v| v.as_chunks::<4>().0.iter().any(|p| p[3] != 0));
    if has_alpha || !(0..height).any(|y| (0..width).any(|x| transparent(x, y))) {
        return Ok(image);
    }
    let Pixels::U8(samples) = image.pixels() else {
        return Ok(image);
    };
    let channels = image.channels();
    let mut out = Vec::with_capacity(width * height * 4);
    for (i, p) in samples.chunks_exact(channels).enumerate() {
        let alpha = if transparent(i % width, i / width) { 0 } else { 255 };
        out.extend_from_slice(&match channels {
            1 => [p[0], p[0], p[0], alpha],
            _ => [p[0], p[1], p[2], alpha],
        });
    }
    Image::from_u8(width as u32, height as u32, ColorType::Rgba, out)
}

fn dib_payload(image: &Image) -> Result<Vec<u8>> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let Pixels::U8(samples) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "more than 8 bits per sample"));
    };
    if w > 256 || h > 256 || image.bits() != 8 {
        return Err(Error::unsupported(CODEC, "needs 8-bit samples and sides up to 256"));
    }
    let channels = image.channels();
    let rgba: Vec<u8> = samples
        .chunks_exact(channels)
        .flat_map(|p| match channels {
            1 => [p[0], p[0], p[0], 255],
            2 => [p[0], p[0], p[0], p[1]],
            3 => [p[0], p[1], p[2], 255],
            _ => [p[0], p[1], p[2], p[3]],
        })
        .collect();
    let rgba = Image::from_u8(w as u32, h as u32, ColorType::Rgba, rgba)?;
    let bmp = super::bmp::encode(&rgba)?;
    let mut dib = bmp[14..].to_vec();
    dib[8..12].copy_from_slice(&((h * 2) as u32).to_le_bytes());
    dib.resize(dib.len() + w.div_ceil(32) * 4 * h, 0);
    Ok(dib)
}

#[cfg(feature = "png")]
fn png_payload(image: &Image) -> Result<Vec<u8>> {
    if image.width() > 256 || image.height() > 256 {
        return Err(Error::unsupported(CODEC, "sides up to 256"));
    }
    Ok(super::png::encode(image))
}

#[cfg(not(feature = "png"))]
fn png_payload(_image: &Image) -> Result<Vec<u8>> {
    Err(Error::unsupported(CODEC, "PNG payloads need the png feature"))
}

/// One directory entry per image, 32 bits per pixel; sides of 256 are stored as 0.
fn directory(images: &[(&Image, Vec<u8>)], hotspot: Option<(u16, u16)>) -> Vec<u8> {
    let mut out = vec![0, 0, if hotspot.is_some() { 2 } else { 1 }, 0];
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len();
    for (image, payload) in images {
        out.extend_from_slice(&[image.width() as u8, image.height() as u8, 0, 0]);
        match hotspot {
            Some((x, y)) => {
                out.extend_from_slice(&x.to_le_bytes());
                out.extend_from_slice(&y.to_le_bytes());
            }
            None => out.extend_from_slice(&[1, 0, 32, 0]),
        }
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += payload.len();
    }
    for (_, payload) in images {
        out.extend_from_slice(payload);
    }
    out
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    encode_images(&[image], false)
}

/// Like `encode`, but the payload is a PNG file (what Windows uses for 256x256 icons).
pub(crate) fn encode_png(image: &Image) -> Result<Vec<u8>> {
    encode_images(&[image], true)
}

/// An icon with one entry per image (sizes up to 256x256, at most 65535 entries), DIB or PNG payloads.
pub(crate) fn encode_images(images: &[&Image], png: bool) -> Result<Vec<u8>> {
    encode_entries(images, png, None)
}

/// A cursor: the same directory with type 2 and the hotspot in the place of planes and bit count.
pub(crate) fn encode_cursor(image: &Image, hotspot: (u16, u16)) -> Result<Vec<u8>> {
    if hotspot.0 >= image.width() as u16 || hotspot.1 >= image.height() as u16 {
        return Err(Error::unsupported(CODEC, "hotspot outside the image"));
    }
    encode_entries(&[image], false, Some(hotspot))
}

fn encode_entries(images: &[&Image], png: bool, hotspot: Option<(u16, u16)>) -> Result<Vec<u8>> {
    if images.is_empty() || images.len() > usize::from(u16::MAX) {
        return Err(Error::unsupported(CODEC, "between 1 and 65535 images"));
    }
    let entries = images
        .iter()
        .map(|&image| Ok((image, if png { png_payload(image)? } else { dib_payload(image)? })))
        .collect::<Result<Vec<_>>>()?;
    Ok(directory(&entries, hotspot))
}
