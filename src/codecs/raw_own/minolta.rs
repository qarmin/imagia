//! Minolta MRW: an `\0MRM` block (big-endian length) holding `\0PRD` (sensor and image size, bits stored and used,
//! packing, Bayer pattern), `\0WBG` (white balance gains), `\0TTW` (a TIFF with the camera tags) and padding; the sensor
//! samples follow the block, either 12-bit packed most significant bit first (`0x59`) or one big-endian 16-bit word
//! per sample (`0x52`). Layout from hex analysis of sample files (the `ExifTool` `MinoltaRaw` tag table names the fields).

use super::{
    RawMosaic,
    bayer::{self, BLUE, Bayer, GREEN, Pattern, RED},
    corrupt,
    tiff::Tiff,
    unsupported,
};
use crate::{Result, codecs::DecodeOptions};

struct Prd {
    sensor_height: usize,
    sensor_width: usize,
    image_height: u32,
    image_width: u32,
    stored_bits: u8,
    used_bits: u8,
    packed: bool,
    pattern: Pattern,
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?]))
}

fn parse_prd(b: &[u8]) -> Result<Prd> {
    let field = |at| be16(b, at).ok_or_else(|| corrupt("short PRD block").with_kind(crate::ErrorKind::Truncated));
    let packing = *b
        .get(18)
        .ok_or_else(|| corrupt("short PRD block").with_kind(crate::ErrorKind::Truncated))?;
    let pattern = match field(22)? {
        1 => [RED, GREEN, GREEN, BLUE],
        4 => [GREEN, BLUE, RED, GREEN],
        p => return Err(unsupported(format!("MRW Bayer pattern code {p}"))),
    };
    Ok(Prd {
        sensor_height: usize::from(field(8)?),
        sensor_width: usize::from(field(10)?),
        image_height: u32::from(field(12)?),
        image_width: u32::from(field(14)?),
        stored_bits: b.get(16).copied().unwrap_or(0),
        used_bits: b.get(17).copied().unwrap_or(0),
        packed: match packing {
            0x59 => true,
            0x52 => false,
            p => return Err(unsupported(format!("MRW storage method {p:#04x}"))),
        },
        pattern,
    })
}

pub(super) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<RawMosaic> {
    let total = be16(bytes, 4)
        .zip(be16(bytes, 6))
        .map(|(hi, lo)| (usize::from(hi) << 16) | usize::from(lo))
        .ok_or_else(|| corrupt("short MRW header").with_kind(crate::ErrorKind::BadHeader))?;
    let data_at = total.checked_add(8).ok_or_else(|| corrupt("MRW block length"))?;
    let mut prd = None;
    let mut wb = None;
    let mut ttw: Option<&[u8]> = None;
    let mut at = 8;
    while at + 8 <= data_at.min(bytes.len()) {
        let name = &bytes[at..at + 4];
        let len = u32::from_be_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]) as usize;
        let body = bytes
            .get(at + 8..at.saturating_add(8).saturating_add(len))
            .ok_or_else(|| corrupt("MRW block outside the file").with_kind(crate::ErrorKind::Truncated))?;
        match name {
            b"\0PRD" => prd = Some(parse_prd(body)?),
            b"\0WBG" => {
                let gains: Option<Vec<u16>> = (0..4).map(|i| be16(body, 4 + 2 * i)).collect();
                if let Some([r, g1, g2, b]) = gains.as_deref().and_then(|g| <[u16; 4]>::try_from(g).ok()) {
                    wb = Some([f64::from(r), f64::midpoint(f64::from(g1), f64::from(g2)), f64::from(b)]);
                }
            }
            b"\0TTW" => ttw = Some(body),
            _ => {}
        }
        at += 8 + len;
    }
    let prd = prd.ok_or_else(|| corrupt("MRW without a PRD block"))?;
    let (width, height) = (prd.sensor_width, prd.sensor_height);
    if width == 0 || height == 0 {
        return Err(corrupt("MRW sensor size"));
    }
    options.limits.check(width as u32, height as u32, 1, 2)?;
    let raw = bytes.get(data_at..).ok_or_else(|| corrupt("MRW without sensor data"))?;
    let samples = if prd.packed {
        if prd.stored_bits != 12 {
            return Err(unsupported(format!("MRW packed {}-bit data", prd.stored_bits)));
        }
        let stride = (width * 12).div_ceil(8);
        if raw.len() < stride * height {
            return Err(corrupt("MRW sensor data too short").with_kind(crate::ErrorKind::Truncated));
        }
        let mut out = Vec::with_capacity(width * height);
        for row in raw.chunks_exact(stride).take(height) {
            for pair in row.chunks(3) {
                let [a, b, c] = [pair[0], *pair.get(1).unwrap_or(&0), *pair.get(2).unwrap_or(&0)].map(u16::from);
                out.push((a << 4) | (b >> 4));
                if out.len() % width != 0 {
                    out.push(((b & 15) << 8) | c);
                }
            }
        }
        out
    } else {
        if raw.len() < width * height * 2 {
            return Err(corrupt("MRW sensor data too short").with_kind(crate::ErrorKind::Truncated));
        }
        raw.as_chunks::<2>().0[..width * height]
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect()
    };
    let (make, model, orientation) = match ttw.and_then(|t| Tiff::parse(t).ok()) {
        Some(tiff) => match tiff.first_ifd() {
            Ok(ifd0) => bayer::identity(&tiff, &ifd0),
            Err(_) => (String::from("Minolta"), String::new(), 1),
        },
        None => (String::from("Minolta"), String::new(), 1),
    };
    let bits = prd.used_bits.clamp(8, 16);
    let white = bayer::saturation(
        &samples,
        width,
        [0, 0, height as u32, width as u32],
        f64::from((1_u32 << bits) - 1),
    );
    Bayer {
        make,
        model,
        width,
        height,
        bits,
        samples,
        pattern: prd.pattern,
        active: [0, 0, height as u32, width as u32],
        crop: Some([
            0,
            0,
            prd.image_width.min(width as u32),
            prd.image_height.min(height as u32),
        ]),
        black: [0.0; 4],
        white,
        wb,
        orientation,
    }
    .into_mosaic()
}
