//! Wavefront RLA (big-endian): a 740-byte header, a table with the offset of every scanline (bottom row first), then per
//! scanline one run-length coded plane for every colour, matte and auxiliary channel. 8-bit integer storage only.

use super::DecodeOptions;
use crate::format::{RLA_HEADER, RlaHeader, rla_header};
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "rla";
const MAX_WIDTH: usize = 16000;

fn word(bytes: &[u8], at: usize) -> Result<usize> {
    let b = bytes
        .get(at..at + 2)
        .ok_or_else(|| Error::corrupt(CODEC, "truncated"))?;
    Ok(usize::from(u16::from_be_bytes([b[0], b[1]])))
}

fn decode_plane(src: &[u8], plane: &mut [u8]) -> Result<()> {
    let mut at = 0;
    let mut x = 0;
    while x < plane.len() {
        let code = usize::from(*src.get(at).ok_or_else(|| Error::corrupt(CODEC, "truncated run"))?);
        at += 1;
        if code < 128 {
            let count = code + 1;
            let value = *src.get(at).ok_or_else(|| Error::corrupt(CODEC, "truncated run"))?;
            at += 1;
            plane
                .get_mut(x..x + count)
                .ok_or_else(|| Error::corrupt(CODEC, "run past the end of the row"))?
                .fill(value);
            x += count;
        } else {
            let count = 256 - code;
            let literal = src
                .get(at..at + count)
                .ok_or_else(|| Error::corrupt(CODEC, "truncated literal"))?;
            plane
                .get_mut(x..x + count)
                .ok_or_else(|| Error::corrupt(CODEC, "literal past the end of the row"))?
                .copy_from_slice(literal);
            at += count;
            x += count;
        }
    }
    Ok(())
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let Some(RlaHeader {
        width,
        height,
        colors,
        mattes,
        bits,
        matte_bits,
        storage,
    }) = rla_header(bytes)
    else {
        return Err(Error::corrupt(CODEC, "not a Wavefront RLA header"));
    };
    if storage != 0 || bits != 8 || (mattes > 0 && matte_bits != 8) {
        return Err(Error::unsupported(CODEC, "only 8-bit integer channels"));
    }
    let color = match (colors, mattes) {
        (1, 0) => ColorType::Gray,
        (1, _) => ColorType::GrayAlpha,
        (_, 0) => ColorType::Rgb,
        _ => ColorType::Rgba,
    };
    let channels = color.channels();
    options.limits.check(width as u32, height as u32, channels, 1)?;
    let mut out = vec![0u8; width * height * channels];
    let mut plane = vec![0u8; width];
    for scanline in 0..height {
        let offset = usize::try_from(i32::from_be_bytes(
            bytes[RLA_HEADER + scanline * 4..RLA_HEADER + scanline * 4 + 4]
                .try_into()
                .unwrap_or_default(),
        ))
        .map_err(|_| Error::corrupt(CODEC, "negative scanline offset"))?;
        let row_at = (height - 1 - scanline) * width * channels;
        let mut at = offset;
        for channel in 0..colors + mattes {
            let len = word(bytes, at)?;
            let data = bytes
                .get(at + 2..at + 2 + len)
                .ok_or_else(|| Error::corrupt(CODEC, "truncated channel"))?;
            at += 2 + len;
            decode_plane(data, &mut plane)?;
            for (x, &v) in plane.iter().enumerate() {
                out[row_at + x * channels + channel] = v;
            }
        }
    }
    Image::new(width as u32, height as u32, 8, color, Pixels::U8(out))
}

fn encode_plane(out: &mut Vec<u8>, plane: &[u8]) {
    let mut i = 0;
    while i < plane.len() {
        let run = plane[i..].iter().take(128).take_while(|&&v| v == plane[i]).count();
        if run >= 2 {
            out.push((run - 1) as u8);
            out.push(plane[i]);
            i += run;
            continue;
        }
        let mut end = i + 1;
        while end < plane.len() && end - i < 128 && !(end + 1 < plane.len() && plane[end] == plane[end + 1]) {
            end += 1;
        }
        out.push((256 - (end - i)) as u8);
        out.extend_from_slice(&plane[i..end]);
        i = end;
    }
}

fn put(header: &mut [u8], at: usize, value: u16) {
    header[at..at + 2].copy_from_slice(&value.to_be_bytes());
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let (Pixels::U8(samples), 8) = (image.pixels(), image.bits()) else {
        return Err(Error::unsupported(CODEC, "only 8-bit samples"));
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w > MAX_WIDTH || h > 32767 {
        return Err(Error::unsupported(CODEC, "width above 16000 or height above 32767"));
    }
    let channels = image.channels();
    let (colors, mattes) = match image.color() {
        ColorType::Gray => (1, 0),
        ColorType::GrayAlpha => (1, 1),
        ColorType::Rgb => (3, 0),
        ColorType::Rgba => (3, 1),
    };
    let mut header = vec![0u8; RLA_HEADER];
    for at in [2, 10] {
        put(&mut header, at, (w - 1) as u16);
    }
    for at in [6, 14] {
        put(&mut header, at, (h - 1) as u16);
    }
    put(&mut header, 16, 1);
    put(&mut header, 20, colors as u16);
    put(&mut header, 22, mattes as u16);
    put(&mut header, 26, 0xFFFE);
    header[28..31].copy_from_slice(b"2.2");
    header[580..580 + colors].copy_from_slice(&b"rgb"[..colors.min(3)]);
    put(&mut header, 658, 8);
    put(&mut header, 662, 8);

    let table = RLA_HEADER + h * 4;
    let mut offsets = Vec::with_capacity(h * 4);
    let mut body = Vec::new();
    let mut plane = vec![0u8; w];
    let mut packed = Vec::new();
    for row in samples.chunks_exact(w * channels).rev() {
        let offset = i32::try_from(table + body.len()).map_err(|_| Error::unsupported(CODEC, "file above 2 GiB"))?;
        offsets.extend_from_slice(&offset.to_be_bytes());
        for channel in 0..channels {
            for (x, v) in plane.iter_mut().enumerate() {
                *v = row[x * channels + channel];
            }
            packed.clear();
            encode_plane(&mut packed, &plane);
            body.extend_from_slice(&(packed.len() as u16).to_be_bytes());
            body.extend_from_slice(&packed);
        }
    }
    header.extend_from_slice(&offsets);
    header.extend_from_slice(&body);
    Ok(header)
}
