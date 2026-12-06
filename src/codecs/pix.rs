//! Alias/Wavefront PIX: big-endian `width height x_offset y_offset depth` (depth 8 or 24), then runs of one count byte
//! (1-255) and a pixel (one gray byte, or blue, green, red). No magic number, so detection checks that the runs cover
//! exactly width * height pixels and end with the file. Runs never cross rows when writing.

use super::DecodeOptions;
use crate::format::pix_header;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "pix";

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let (w, h, depth) = pix_header(bytes).ok_or_else(|| Error::corrupt(CODEC, "missing or inconsistent header"))?;
    let channels = depth / 8;
    options.limits.check(w as u32, h as u32, channels, 1)?;
    let mut out = vec![0u8; w * h * channels];
    let mut filled = 0;
    for run in bytes[10..].chunks_exact(1 + channels) {
        let count = usize::from(run[0]).min((out.len() - filled) / channels);
        let pixel = if channels == 1 {
            [run[1], 0, 0]
        } else {
            [run[3], run[2], run[1]]
        };
        for dst in out[filled..filled + count * channels].chunks_exact_mut(channels) {
            dst.copy_from_slice(&pixel[..channels]);
        }
        filled += count * channels;
        if filled == out.len() {
            break;
        }
    }
    out.truncate(filled);
    let color = if channels == 1 { ColorType::Gray } else { ColorType::Rgb };
    Image::new(w as u32, h as u32, 8, color, Pixels::U8(out))
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let Pixels::U8(_) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "more than 8 bits per sample"));
    };
    if image.bits() != 8 {
        return Err(Error::unsupported(CODEC, format!("{}-bit samples", image.bits())));
    }
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w > usize::from(u16::MAX) || h > usize::from(u16::MAX) {
        return Err(Error::unsupported(CODEC, "sides above 65535"));
    }
    let gray = matches!(image.color(), ColorType::Gray | ColorType::GrayAlpha);
    let flat = image.to_color(if gray { ColorType::Gray } else { ColorType::Rgb });
    let samples = flat.as_u8().unwrap_or_default();
    let channels = if gray { 1 } else { 3 };
    let mut out = Vec::with_capacity(10 + samples.len());
    out.extend_from_slice(&(w as u16).to_be_bytes());
    out.extend_from_slice(&(h as u16).to_be_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(channels as u16 * 8).to_be_bytes());
    for row in samples.chunks_exact(w * channels) {
        let mut pixels = row.chunks_exact(channels).peekable();
        while let Some(pixel) = pixels.next() {
            let mut run = 1u8;
            while run < u8::MAX && pixels.next_if_eq(&pixel).is_some() {
                run += 1;
            }
            out.push(run);
            if gray {
                out.push(pixel[0]);
            } else {
                out.extend_from_slice(&[pixel[2], pixel[1], pixel[0]]);
            }
        }
    }
    Ok(out)
}
