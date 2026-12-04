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
    let color = match image.color() {
        ColorType::Gray => image_webp::ColorType::L8,
        ColorType::GrayAlpha => image_webp::ColorType::La8,
        ColorType::Rgb => image_webp::ColorType::Rgb8,
        ColorType::Rgba => image_webp::ColorType::Rgba8,
    };
    let mut out = Vec::new();
    image_webp::WebPEncoder::new(&mut out)
        .encode(data, image.width(), image.height(), color)
        .map_err(|e| Error::unsupported(CODEC, e))?;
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
