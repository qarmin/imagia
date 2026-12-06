//! Bio-Rad confocal PIC (`.pic`): little-endian 76-byte header (width, height, image count, ramps, notes, byte format,
//! name, the file id 12345 at offset 54), then raw 8-bit (byte format 1) or 16-bit (byte format 0) gray images.
//! Decodes the first image of a stack.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "biorad";
pub(crate) const HEADER: usize = 76;
const FILE_ID: u16 = 12345;
const FILE_ID_AT: usize = 54;

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

pub(crate) fn looks_like_biorad(bytes: &[u8]) -> bool {
    if bytes.len() < HEADER || u16_at(bytes, FILE_ID_AT) != FILE_ID {
        return false;
    }
    let (w, h, count, format) = (u16_at(bytes, 0), u16_at(bytes, 2), u16_at(bytes, 4), u16_at(bytes, 14));
    if w == 0 || h == 0 || count == 0 || format > 1 {
        return false;
    }
    let sample = if format == 1 { 1 } else { 2 };
    bytes.len() >= HEADER + usize::from(w) * usize::from(h) * sample
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if bytes.len() < HEADER || u16_at(bytes, FILE_ID_AT) != FILE_ID {
        return Err(Error::corrupt(CODEC, "bad file id or truncated header"));
    }
    let (w, h, count, format) = (u16_at(bytes, 0), u16_at(bytes, 2), u16_at(bytes, 4), u16_at(bytes, 14));
    if w == 0 || h == 0 || count == 0 {
        return Err(Error::corrupt(CODEC, "zero width, height or image count"));
    }
    let wide = match format {
        0 => true,
        1 => false,
        _ => return Err(Error::unsupported(CODEC, "byte format other than 0 and 1")),
    };
    let (w, h) = (u32::from(w), u32::from(h));
    options.limits.check(w, h, 1, if wide { 2 } else { 1 })?;
    let samples = w as usize * h as usize;
    let len = samples * if wide { 2 } else { 1 };
    let data = bytes
        .get(HEADER..HEADER + len)
        .ok_or_else(|| Error::corrupt(CODEC, "truncated pixel data"))?;
    if wide {
        let values = data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        Image::new(w, h, 16, ColorType::Gray, Pixels::U16(values))
    } else {
        Image::new(w, h, 8, ColorType::Gray, Pixels::U8(data.to_vec()))
    }
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    if image.color() != ColorType::Gray {
        return Err(Error::unsupported(CODEC, "only gray images"));
    }
    let too_big = || Error::unsupported(CODEC, "dimensions above 65535");
    let w = u16::try_from(image.width()).map_err(|_| too_big())?;
    let h = u16::try_from(image.height()).map_err(|_| too_big())?;
    let mut out = vec![0u8; HEADER];
    out[0..2].copy_from_slice(&w.to_le_bytes());
    out[2..4].copy_from_slice(&h.to_le_bytes());
    out[4..6].copy_from_slice(&1u16.to_le_bytes());
    let ramp_max: i16 = if image.bits() == 8 { 255 } else { i16::MAX };
    out[8..10].copy_from_slice(&ramp_max.to_le_bytes());
    out[18..28].copy_from_slice(b"imgalifier");
    out[FILE_ID_AT..FILE_ID_AT + 2].copy_from_slice(&FILE_ID.to_le_bytes());
    out[58..60].copy_from_slice(&ramp_max.to_le_bytes());
    match image.pixels() {
        Pixels::U8(samples) if image.bits() == 8 => {
            out[14..16].copy_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(samples);
        }
        Pixels::U16(samples) if image.bits() == 16 => {
            out.reserve(samples.len() * 2);
            for sample in samples {
                out.extend_from_slice(&sample.to_le_bytes());
            }
        }
        _ => return Err(Error::unsupported(CODEC, "only 8 and 16 bit samples")),
    }
    Ok(out)
}
