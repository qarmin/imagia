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

fn argb_of(image: &Image) -> Result<(Vec<u32>, bool)> {
    let data = image
        .as_u8()
        .filter(|_| image.bits() == 8)
        .ok_or_else(|| Error::unsupported(CODEC, "WebP takes 8-bit images"))?;
    if image.width() > 1 << 14 || image.height() > 1 << 14 {
        return Err(Error::unsupported(CODEC, "VP8L is limited to 16384 pixels per side"));
    }
    let has_alpha = matches!(image.color(), ColorType::GrayAlpha | ColorType::Rgba);
    let argb = match image.color() {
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
    Ok((argb, has_alpha))
}

fn push_chunk(out: &mut Vec<u8>, kind: [u8; 4], body: &[u8]) {
    out.extend_from_slice(&kind);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    if body.len() & 1 == 1 {
        out.push(0);
    }
}

fn riff(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 12);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(body.len() as u32 + 4).to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(body);
    out
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let (argb, has_alpha) = argb_of(image)?;
    let payload = super::vp8l_enc::encode(image.width() as usize, image.height() as usize, &argb, has_alpha);
    let mut body = Vec::with_capacity(payload.len() + 9);
    push_chunk(&mut body, *b"VP8L", &payload);
    Ok(riff(&body))
}

/// Animated WebP: VP8X, ANIM and one ANMF per frame holding only the changed rectangle (even offsets, no blending, no disposal).
pub(crate) fn encode_frames(frames: &[crate::Frame], loops: u16) -> Result<Vec<u8>> {
    let first = frames.first().ok_or_else(|| Error::unsupported(CODEC, "no frames"))?;
    let (w, h) = (first.image.width() as usize, first.image.height() as usize);
    let mut canvases = Vec::with_capacity(frames.len());
    for f in frames {
        if (f.image.width() as usize, f.image.height() as usize) != (w, h) {
            return Err(Error::unsupported(CODEC, "all frames need the same size"));
        }
        canvases.push(argb_of(&f.image.to_color(ColorType::Rgba))?.0);
    }
    let any_alpha = canvases.iter().flatten().any(|p| p >> 24 != 255);
    let mut body = Vec::new();
    let mut vp8x = vec![if any_alpha { 0x12 } else { 0x02 }, 0, 0, 0];
    vp8x.extend_from_slice(&(w as u32 - 1).to_le_bytes()[..3]);
    vp8x.extend_from_slice(&(h as u32 - 1).to_le_bytes()[..3]);
    push_chunk(&mut body, *b"VP8X", &vp8x);
    let mut anim = vec![0u8; 4];
    anim.extend_from_slice(&loops.to_le_bytes());
    push_chunk(&mut body, *b"ANIM", &anim);
    for (n, frame) in frames.iter().enumerate() {
        let canvas = &canvases[n];
        let (mut x0, mut y0, mut x1, mut y1) = (0, 0, w, h);
        if n > 0 {
            let previous = &canvases[n - 1];
            (x0, y0, x1, y1) = (w, h, 0, 0);
            for y in 0..h {
                for x in 0..w {
                    if previous[y * w + x] != canvas[y * w + x] {
                        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                    }
                }
            }
            if x1 == 0 {
                (x0, y0, x1, y1) = (0, 0, 1, 1);
            }
            (x0, y0) = (x0 & !1, y0 & !1);
        }
        let (fw, fh) = (x1 - x0, y1 - y0);
        let mut pixels = Vec::with_capacity(fw * fh);
        for y in y0..y1 {
            pixels.extend_from_slice(&canvas[y * w + x0..y * w + x1]);
        }
        let frame_alpha = pixels.iter().any(|p| p >> 24 != 255);
        let payload = super::vp8l_enc::encode(fw, fh, &pixels, frame_alpha);
        let mut anmf = Vec::with_capacity(payload.len() + 32);
        for v in [x0 / 2, y0 / 2, fw - 1, fh - 1] {
            anmf.extend_from_slice(&(v as u32).to_le_bytes()[..3]);
        }
        anmf.extend_from_slice(&frame.delay_ms.min(0xFF_FFFF).to_le_bytes()[..3]);
        anmf.push(0b10);
        push_chunk(&mut anmf, *b"VP8L", &payload);
        push_chunk(&mut body, *b"ANMF", &anmf);
    }
    Ok(riff(&body))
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
