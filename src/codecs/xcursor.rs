//! X11 cursor files (Xcursor, magic `Xcur`, little-endian): a file header, a table of contents and image chunks of
//! `width height xhot yhot delay` followed by premultiplied ARGB pixels. `decode` returns the first image chunk (alpha is
//! un-premultiplied), `decode_frames` every chunk with its delay; the encoder writes hotspots at 0,0.

use super::DecodeOptions;
use crate::{ColorType, Error, Frame, Image, Pixels, Result};

const CODEC: &str = "xcursor";
const MAGIC: &[u8; 4] = b"Xcur";
const FILE_HEADER: u32 = 16;
const FILE_VERSION: u32 = 0x0001_0000;
const IMAGE_TYPE: u32 = 0xFFFD_0002;
const IMAGE_HEADER: u32 = 36;
const MAX_SIDE: u32 = 0x7FFF;

fn word(bytes: &[u8], at: usize) -> Result<u32> {
    let end = at.checked_add(4).ok_or_else(|| Error::corrupt(CODEC, "truncated"))?;
    let slice = bytes.get(at..end).ok_or_else(|| Error::corrupt(CODEC, "truncated"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn unpremultiply(value: u8, alpha: u8) -> u8 {
    match alpha {
        0 => 0,
        255 => value,
        _ => unpremultiply_partial(value, alpha),
    }
}

fn unpremultiply_partial(value: u8, alpha: u8) -> u8 {
    ((u32::from(value) * 255 + u32::from(alpha) / 2) / u32::from(alpha)).min(255) as u8
}

fn premultiply(value: u8, alpha: u8) -> u8 {
    ((u32::from(value) * u32::from(alpha) + 127) / 255) as u8
}

fn image_chunks(bytes: &[u8]) -> Result<Vec<usize>> {
    if !bytes.starts_with(MAGIC) {
        return Err(Error::corrupt(CODEC, "missing magic number"));
    }
    let header = word(bytes, 4)? as usize;
    let count = word(bytes, 12)? as usize;
    let mut chunks = Vec::new();
    for i in 0..count.min(bytes.len() / 12) {
        let entry = header.saturating_add(i * 12);
        if word(bytes, entry)? == IMAGE_TYPE {
            chunks.push(word(bytes, entry + 8)? as usize);
        }
    }
    if chunks.is_empty() {
        return Err(Error::corrupt(CODEC, "no image chunk"));
    }
    Ok(chunks)
}

fn decode_chunk(bytes: &[u8], at: usize, options: &DecodeOptions) -> Result<(Image, u32)> {
    if word(bytes, at)? < IMAGE_HEADER || word(bytes, at + 4)? != IMAGE_TYPE {
        return Err(Error::corrupt(CODEC, "bad image chunk header"));
    }
    let (w, h) = (word(bytes, at + 16)?, word(bytes, at + 20)?);
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return Err(Error::corrupt(CODEC, format!("size {w}x{h}")));
    }
    options.limits.check(w, h, 4, 1)?;
    let delay = word(bytes, at + 32)?;
    let pixels = at.saturating_add(word(bytes, at)? as usize);
    let data = pixels
        .checked_add(w as usize * h as usize * 4)
        .and_then(|end| bytes.get(pixels..end))
        .ok_or_else(|| Error::corrupt(CODEC, "truncated pixels"))?;
    let mut out = Vec::with_capacity(data.len());
    for px in data.as_chunks::<4>().0 {
        let alpha = px[3];
        out.extend_from_slice(&[
            unpremultiply(px[2], alpha),
            unpremultiply(px[1], alpha),
            unpremultiply(px[0], alpha),
            alpha,
        ]);
    }
    Ok((Image::new(w, h, 8, ColorType::Rgba, Pixels::U8(out))?, delay))
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let chunks = image_chunks(bytes)?;
    Ok(decode_chunk(bytes, chunks[0], options)?.0)
}

pub(crate) fn decode_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<Frame>> {
    let chunks = image_chunks(bytes)?;
    let mut total = 0u64;
    let mut frames = Vec::with_capacity(chunks.len());
    for at in chunks {
        let (image, delay_ms) = decode_chunk(bytes, at, options)?;
        total += u64::from(image.width()) * u64::from(image.height()) * 4;
        if total > options.limits.max_bytes {
            return Err(Error::LimitExceeded {
                what: "animation bytes",
                value: total,
                limit: options.limits.max_bytes,
            });
        }
        frames.push(Frame { image, delay_ms });
    }
    Ok(frames)
}

fn premultiplied_pixels(image: &Image, out: &mut Vec<u8>) -> Result<()> {
    let (color, 8, Pixels::U8(samples)) = (image.color(), image.bits(), image.pixels()) else {
        return Err(Error::unsupported(CODEC, "only 8-bit RGB or RGBA"));
    };
    let channels = match color {
        ColorType::Rgb => 3,
        ColorType::Rgba => 4,
        _ => return Err(Error::unsupported(CODEC, "only 8-bit RGB or RGBA")),
    };
    if image.width() > MAX_SIDE || image.height() > MAX_SIDE {
        return Err(Error::unsupported(CODEC, "sides above 32767"));
    }
    for px in samples.chunks_exact(channels) {
        let alpha = if channels == 4 { px[3] } else { 255 };
        out.extend_from_slice(&[
            premultiply(px[2], alpha),
            premultiply(px[1], alpha),
            premultiply(px[0], alpha),
            alpha,
        ]);
    }
    Ok(())
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    encode_frames(&[Frame {
        image: image.clone(),
        delay_ms: 0,
    }])
}

pub(crate) fn encode_frames(frames: &[Frame]) -> Result<Vec<u8>> {
    if frames.is_empty() {
        return Err(Error::unsupported(CODEC, "no frames"));
    }
    let count = u32::try_from(frames.len()).map_err(|_| Error::unsupported(CODEC, "too many frames"))?;
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    let mut offset = FILE_HEADER + 12 * count;
    let mut chunks = Vec::new();
    for frame in frames {
        let (w, h) = (frame.image.width(), frame.image.height());
        let start = chunks.len();
        for value in [IMAGE_HEADER, IMAGE_TYPE, w.max(h), 1, w, h, 0, 0, frame.delay_ms] {
            chunks.extend_from_slice(&value.to_le_bytes());
        }
        premultiplied_pixels(&frame.image, &mut chunks)?;
        for value in [IMAGE_TYPE, w.max(h), offset] {
            out.extend_from_slice(&value.to_le_bytes());
        }
        offset += u32::try_from(chunks.len() - start).map_err(|_| Error::unsupported(CODEC, "file too large"))?;
    }
    let mut head = Vec::new();
    for value in [FILE_HEADER, FILE_VERSION, count] {
        head.extend_from_slice(&value.to_le_bytes());
    }
    out.splice(4..4, head);
    out.extend_from_slice(&chunks);
    Ok(out)
}
