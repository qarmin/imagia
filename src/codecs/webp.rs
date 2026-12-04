//! WebP through image-webp: decodes lossy and lossless (first frame), encodes lossless (VP8L).

use std::io::Cursor;

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Result};

const CODEC: &str = "webp";

/// The payload of the VP8L chunk of a file without animation.
fn lossless_chunk(bytes: &[u8]) -> Option<&[u8]> {
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WEBP" {
        return None;
    }
    let mut at = 12;
    let mut lossless = None;
    while let Some(head) = bytes.get(at..at + 8) {
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let body = bytes.get(at + 8..(at + 8).checked_add(size)?.min(bytes.len()))?;
        match &head[..4] {
            b"VP8L" => lossless = Some(body),
            b"VP8 " | b"ANIM" | b"ANMF" | b"ALPH" => return None,
            _ => {}
        }
        at = (at + 8).checked_add(size)?.checked_add(size & 1)?;
    }
    lossless
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if let Some(chunk) = lossless_chunk(bytes) {
        match super::vp8l::decode(chunk, &options.limits) {
            Ok(image) => {
                let color = if image.has_alpha {
                    ColorType::Rgba
                } else {
                    ColorType::Rgb
                };
                let data = if image.has_alpha {
                    image.rgba
                } else {
                    image
                        .rgba
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .flat_map(|p| [p[0], p[1], p[2]])
                        .collect()
                };
                return Image::from_u8(image.width, image.height, color, data);
            }
            Err(Error::Unsupported { .. }) => {}
            Err(e) => return Err(e),
        }
    }
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes)).map_err(|e| Error::corrupt(CODEC, e))?;
    decoder.set_memory_limit(usize::try_from(options.limits.max_bytes).unwrap_or(usize::MAX));
    let (w, h) = decoder.dimensions();
    options.limits.check(w, h, 4, 1)?;
    let color = if decoder.has_alpha() {
        ColorType::Rgba
    } else {
        ColorType::Rgb
    };
    let mut buf = vec![
        0;
        decoder
            .output_buffer_size()
            .ok_or_else(|| Error::corrupt(CODEC, "output size"))?
    ];
    decoder.read_image(&mut buf).map_err(|e| Error::corrupt(CODEC, e))?;
    Image::from_u8(w, h, color, buf)
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let data = image
        .as_u8()
        .filter(|_| image.bits() == 8)
        .ok_or_else(|| Error::unsupported(CODEC, "WebP takes 8-bit images"))?;
    let (width, height) = (image.width() as usize, image.height() as usize);
    if width > 1 << 14 || height > 1 << 14 {
        return Err(Error::unsupported(CODEC, "VP8L is limited to 16384 pixels per side"));
    }
    let has_alpha = matches!(image.color(), ColorType::GrayAlpha | ColorType::Rgba);
    let argb: Vec<u32> = match image.color() {
        ColorType::Gray => data
            .iter()
            .map(|&g| 0xFF00_0000 | (u32::from(g) * 0x0001_0101))
            .collect(),
        ColorType::GrayAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| (u32::from(p[1]) << 24) | (u32::from(p[0]) * 0x0001_0101))
            .collect(),
        ColorType::Rgb => data
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| 0xFF00_0000 | u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]))
            .collect(),
        ColorType::Rgba => data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| u32::from(p[3]) << 24 | u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]))
            .collect(),
    };
    let payload = super::vp8l_enc::encode(width, height, &argb, has_alpha);
    let padded = payload.len() + (payload.len() & 1);
    let mut out = Vec::with_capacity(padded + 20);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((padded + 12) as u32).to_le_bytes());
    out.extend_from_slice(b"WEBPVP8L");
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&payload);
    out.resize(padded + 20, 0);
    Ok(out)
}

/// All frames of an animated file composed by image-webp onto the canvas; still files give one frame.
pub(crate) fn decode_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::Frame>> {
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes)).map_err(|e| Error::corrupt(CODEC, e))?;
    decoder.set_memory_limit(usize::try_from(options.limits.max_bytes).unwrap_or(usize::MAX));
    if !decoder.is_animated() {
        let image = decode(bytes, options)?;
        return Ok(vec![crate::Frame { image, delay_ms: 0 }]);
    }
    let (w, h) = decoder.dimensions();
    options.limits.check(w, h, 4, 1)?;
    let frame_bytes = u64::from(w) * u64::from(h) * 4;
    let mut frames = Vec::new();
    for _ in 0..decoder.num_frames() {
        crate::animation::check_total(frames.len() + 1, frame_bytes, options)?;
        let mut buf = vec![
            0;
            decoder
                .output_buffer_size()
                .ok_or_else(|| Error::corrupt(CODEC, "output size"))?
        ];
        let delay_ms = match decoder.read_frame(&mut buf) {
            Ok(delay) => delay,
            Err(_) if !frames.is_empty() => break,
            Err(e) => return Err(Error::corrupt(CODEC, e)),
        };
        let color = if buf.len() == (w as usize) * (h as usize) * 4 {
            ColorType::Rgba
        } else {
            ColorType::Rgb
        };
        frames.push(crate::Frame {
            image: Image::from_u8(w, h, color, buf)?,
            delay_ms,
        });
    }
    Ok(frames)
}
