//! APNG frames written as given by the caller: own rectangle, dispose and blend operations.

use super::{CODEC, DEFAULT, SIGNATURE, compress_rows, write_chunk};
use crate::{BlendMode, ColorType, DisposeMode, Error, Image, Pixels, PlacedFrame, Result, prelude::*};

/// Parts of a second a delay is counted in, the finest one that fits 16 bits is written.
const DELAY_DENOMINATORS: [u16; 4] = [1000, 100, 10, 1];
const MS_PER_SECOND: u32 = 1000;
pub(super) const DISPOSE_NONE: u8 = 0;
pub(super) const DISPOSE_BACKGROUND: u8 = 1;
pub(super) const BLEND_SOURCE: u8 = 0;
pub(super) const DISPOSE_PREVIOUS: u8 = 2;
const BLEND_OVER: u8 = 1;
pub(super) const COLOR_RGB: u8 = 2;
pub(super) const COLOR_RGBA: u8 = 6;
const FCTL_LEN: usize = 26;

/// `delay_num` and `delay_den` of an `fcTL` chunk.
pub(super) fn delay_fraction(delay_ms: u32) -> [u8; 4] {
    let (numerator, denominator) = DELAY_DENOMINATORS
        .into_iter()
        .find_map(|denominator| {
            let unit = MS_PER_SECOND / u32::from(denominator);
            let count = delay_ms.saturating_add(unit / 2) / unit;
            Some((u16::try_from(count).ok()?, denominator))
        })
        .unwrap_or((u16::MAX, 1));
    let ([a, b], [c, d]) = (numerator.to_be_bytes(), denominator.to_be_bytes());
    [a, b, c, d]
}

/// The picture as RGBA samples of 8 bits, or of 16 in big endian when `deep`.
pub(super) fn rgba_bytes(image: &Image, deep: bool) -> Result<Vec<u8>> {
    let rgba = image.convert_bits(if deep { 16 } else { 8 })?.to_color(ColorType::Rgba);
    Ok(match rgba.pixels() {
        Pixels::U8(samples) => samples.clone(),
        Pixels::U16(samples) => samples.iter().flat_map(|v| v.to_be_bytes()).collect(),
    })
}

pub(crate) fn encode(canvas: (u32, u32), frames: &[PlacedFrame], loops: u16) -> Result<Vec<u8>> {
    if frames.is_empty() {
        return Err(Error::unsupported(CODEC, "no frames"));
    }
    if canvas.0 == 0 || canvas.1 == 0 {
        return Err(Error::unsupported(CODEC, "canvas sides must be at least 1"));
    }
    let fits = |offset: u32, size: u32, limit: u32| offset.checked_add(size).is_some_and(|end| end <= limit);
    let deep = frames.iter().any(|f| f.image.bits() > 8);
    let sample = if deep { 2 } else { 1 };
    let mut rgbas = Vec::with_capacity(frames.len());
    for f in frames {
        let (w, h) = (f.image.width(), f.image.height());
        if w == 0 || h == 0 || !fits(f.x, w, canvas.0) || !fits(f.y, h, canvas.1) {
            return Err(Error::unsupported(CODEC, "a frame does not fit the canvas"));
        }
        rgbas.push(rgba_bytes(&f.image, deep)?);
    }
    if frames.len() == 1
        && ((frames[0].image.width(), frames[0].image.height()) != canvas || frames[0].x != 0 || frames[0].y != 0)
    {
        return Err(Error::unsupported(CODEC, "a single frame must cover the whole canvas"));
    }
    let opaque = rgbas.iter().all(|c| {
        c.chunks_exact(4 * sample)
            .all(|p| p[3 * sample..].iter().all(|&v| v == u8::MAX))
    });
    let channels = if opaque { 3 } else { 4 };
    let mut out = SIGNATURE.to_vec();
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&canvas.0.to_be_bytes());
    header.extend_from_slice(&canvas.1.to_be_bytes());
    header.extend_from_slice(&[8 * sample as u8, if opaque { COLOR_RGB } else { COLOR_RGBA }, 0, 0, 0]);
    write_chunk(&mut out, *b"IHDR", &header);
    if frames.len() > 1 {
        let mut actl = (frames.len() as u32).to_be_bytes().to_vec();
        actl.extend_from_slice(&u32::from(loops).to_be_bytes());
        write_chunk(&mut out, *b"acTL", &actl);
    }
    let mut sequence = 0u32;
    for (n, (f, rgba)) in frames.iter().zip(&rgbas).enumerate() {
        let (w, h) = (f.image.width() as usize, f.image.height() as usize);
        let pixels: Vec<u8> = if channels == 4 {
            rgba.clone()
        } else {
            rgba.chunks_exact(4 * sample)
                .flat_map(|p| &p[..3 * sample])
                .copied()
                .collect()
        };
        let compressed = compress_rows(&pixels, h, w * channels * sample, channels * sample, DEFAULT);
        if frames.len() == 1 {
            write_chunk(&mut out, *b"IDAT", &compressed);
            break;
        }
        let mut fctl = Vec::with_capacity(FCTL_LEN);
        for v in [sequence, w as u32, h as u32, f.x, f.y] {
            fctl.extend_from_slice(&v.to_be_bytes());
        }
        fctl.extend_from_slice(&delay_fraction(f.delay_ms));
        fctl.push(match f.dispose {
            DisposeMode::None => DISPOSE_NONE,
            DisposeMode::Background => DISPOSE_BACKGROUND,
        });
        fctl.push(match f.blend {
            BlendMode::Source => BLEND_SOURCE,
            BlendMode::Over => BLEND_OVER,
        });
        sequence += 1;
        write_chunk(&mut out, *b"fcTL", &fctl);
        if n == 0 {
            write_chunk(&mut out, *b"IDAT", &compressed);
        } else {
            let mut body = sequence.to_be_bytes().to_vec();
            body.extend_from_slice(&compressed);
            sequence += 1;
            write_chunk(&mut out, *b"fdAT", &body);
        }
    }
    write_chunk(&mut out, *b"IEND", &[]);
    Ok(out)
}
