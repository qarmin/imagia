//! PGX (the JPEG 2000 conformance format): `PG ML + 8 64 48` header line, then one gray component of 1 to 16 bits,
//! one byte per sample up to 8 bits and two bytes (big-endian `ML` or little-endian `LM`) above. Signed samples are
//! shifted by 2^(bits-1) into unsigned ones.
//! Encodes gray images of 1 to 16 bits.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "pgx";

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let end = bytes
        .iter()
        .take(64)
        .position(|&b| b == b'\n')
        .ok_or_else(|| corrupt("no header line"))?;
    let line = std::str::from_utf8(&bytes[..end]).map_err(|_| corrupt("header is not text"))?;
    let mut fields = line.trim_end_matches('\r').split_ascii_whitespace();
    if fields.next() != Some("PG") {
        return Err(corrupt("missing PG magic"));
    }
    let big_endian = match fields.next() {
        Some("ML") => true,
        Some("LM") => false,
        _ => return Err(corrupt("unknown byte order")),
    };
    let mut next = |what: &str| fields.next().ok_or_else(|| corrupt(&format!("missing {what}")));
    let signed = match next("sign")? {
        "+" => false,
        "-" => true,
        _ => return Err(corrupt("bad sign")),
    };
    let mut number = |what: &str| -> Result<u32> { next(what)?.parse().map_err(|_| corrupt(&format!("bad {what}"))) };
    let (bits, width, height) = (number("depth")?, number("width")?, number("height")?);
    if !(1..=16).contains(&bits) {
        return Err(Error::unsupported(CODEC, format!("{bits}-bit samples")));
    }
    if width == 0 || height == 0 {
        return Err(corrupt("empty image"));
    }
    let wide = bits > 8;
    options.limits.check(width, height, 1, 1 + usize::from(wide))?;
    let count = width as usize * height as usize;
    let data = bytes
        .get(end + 1..)
        .and_then(|d| d.get(..count * (1 + usize::from(wide))))
        .ok_or_else(|| corrupt("truncated samples"))?;
    let limit = u16::MAX >> (16 - bits);
    let offset = 1i32 << (bits - 1);
    let to_unsigned = |v: i32| -> Result<u16> {
        u16::try_from(v + offset)
            .ok()
            .filter(|&s| s <= limit)
            .ok_or_else(|| corrupt("sample outside the declared depth"))
    };
    if signed {
        let samples: Vec<u16> = if wide {
            data.as_chunks::<2>()
                .0
                .iter()
                .map(|b| {
                    to_unsigned(i32::from(if big_endian {
                        i16::from_be_bytes(*b)
                    } else {
                        i16::from_le_bytes(*b)
                    }))
                })
                .collect::<Result<_>>()?
        } else {
            data.iter()
                .map(|&b| to_unsigned(i32::from(b as i8)))
                .collect::<Result<_>>()?
        };
        return if wide {
            Image::from_samples(width, height, bits as u8, ColorType::Gray, samples)
        } else {
            let bytes = samples.iter().map(|&v| v as u8).collect();
            Image::new(width, height, bits as u8, ColorType::Gray, Pixels::U8(bytes))
        };
    }
    if wide {
        let samples: Vec<u16> = data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| {
                if big_endian {
                    u16::from_be_bytes(*b)
                } else {
                    u16::from_le_bytes(*b)
                }
            })
            .collect();
        if samples.iter().any(|&s| s > limit) {
            return Err(corrupt("sample above the declared depth"));
        }
        Image::from_samples(width, height, bits as u8, ColorType::Gray, samples)
    } else {
        if data.iter().any(|&s| u16::from(s) > limit) {
            return Err(corrupt("sample above the declared depth"));
        }
        Image::new(width, height, bits as u8, ColorType::Gray, Pixels::U8(data.to_vec()))
    }
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    if image.color() != ColorType::Gray {
        return Err(Error::unsupported(CODEC, "only gray images"));
    }
    let mut out = format!("PG ML + {} {} {}\n", image.bits(), image.width(), image.height()).into_bytes();
    match image.pixels() {
        Pixels::U8(v) => out.extend_from_slice(v),
        Pixels::U16(v) => out.extend(v.iter().flat_map(|s| s.to_be_bytes())),
    }
    Ok(out)
}
