//! NRRD (nearly raw raster data): text header lines `key: value` ending with an empty line, then the raw samples.
//! Reads 2D gray images and 3D images whose first (fastest) axis holds 1 to 4 channels, 8 or 16 bit unsigned, raw
//! encoding, in either byte order. Attached headers only, no `data file`.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "nrrd";

struct Header {
    wide: bool,
    little: bool,
    sizes: Vec<usize>,
    data_at: usize,
}

fn parse_type(value: &str) -> Result<bool> {
    match value {
        "uchar" | "unsigned char" | "uint8" | "uint8_t" => Ok(false),
        "ushort" | "unsigned short" | "unsigned short int" | "uint16" | "uint16_t" => Ok(true),
        _ => Err(Error::unsupported(CODEC, "sample type other than uint8 and uint16")),
    }
}

fn parse_header(bytes: &[u8]) -> Result<Header> {
    let end = bytes
        .windows(2)
        .position(|pair| pair == b"\n\n")
        .ok_or_else(|| Error::corrupt(CODEC, "header not terminated by an empty line"))?;
    let text = std::str::from_utf8(&bytes[..end]).map_err(|_| Error::corrupt(CODEC, "header is not text"))?;
    let mut lines = text.split('\n');
    let magic = lines.next().unwrap_or_default();
    if !magic.starts_with("NRRD000") || magic.len() != 8 {
        return Err(Error::corrupt(CODEC, "bad magic"));
    }
    let (mut wide, mut little, mut dimension, mut sizes) = (None, None, None, Vec::new());
    let mut raw = false;
    for line in lines {
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "type" => wide = Some(parse_type(value)?),
            "dimension" => dimension = value.parse::<usize>().ok(),
            "sizes" => {
                sizes = value
                    .split_whitespace()
                    .map(|part| part.parse::<usize>().map_err(|_| Error::corrupt(CODEC, "bad size")))
                    .collect::<Result<Vec<_>>>()?;
            }
            "encoding" => {
                if value != "raw" {
                    return Err(Error::unsupported(CODEC, "encodings other than raw"));
                }
                raw = true;
            }
            "endian" => little = Some(value == "little"),
            "data file" | "datafile" => return Err(Error::unsupported(CODEC, "detached data files")),
            _ => {}
        }
    }
    let wide = wide.ok_or_else(|| Error::corrupt(CODEC, "missing type"))?;
    if !raw {
        return Err(Error::corrupt(CODEC, "missing encoding"));
    }
    if dimension != Some(sizes.len()) || !(2..=3).contains(&sizes.len()) {
        return Err(Error::unsupported(CODEC, "dimension other than 2 or 3"));
    }
    if sizes.contains(&0) {
        return Err(Error::corrupt(CODEC, "empty axis"));
    }
    let little = match (wide, little) {
        (true, None) => return Err(Error::corrupt(CODEC, "missing endian for 16-bit samples")),
        (_, value) => value.unwrap_or(true),
    };
    Ok(Header {
        wide,
        little,
        sizes,
        data_at: end + 2,
    })
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let header = parse_header(bytes)?;
    let (channels, w, h) = match header.sizes[..] {
        [w, h] => (1, w, h),
        [c, w, h] if c <= 4 => (c, w, h),
        _ => return Err(Error::unsupported(CODEC, "first axis above 4 channels")),
    };
    let color = match channels {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        _ => ColorType::Rgba,
    };
    let sample_bytes = if header.wide { 2 } else { 1 };
    let (w32, h32) = (
        u32::try_from(w).map_err(|_| Error::unsupported(CODEC, "width above u32"))?,
        u32::try_from(h).map_err(|_| Error::unsupported(CODEC, "height above u32"))?,
    );
    options.limits.check(w32, h32, channels, sample_bytes)?;
    let count = w
        .checked_mul(h)
        .and_then(|n| n.checked_mul(channels))
        .ok_or_else(|| Error::corrupt(CODEC, "size overflow"))?;
    let data = bytes
        .get(header.data_at..header.data_at + count * sample_bytes)
        .ok_or_else(|| Error::corrupt(CODEC, "truncated pixel data"))?;
    if header.wide {
        let samples = data
            .chunks_exact(2)
            .map(|c| {
                if header.little {
                    u16::from_le_bytes([c[0], c[1]])
                } else {
                    u16::from_be_bytes([c[0], c[1]])
                }
            })
            .collect();
        Image::new(w32, h32, 16, color, Pixels::U16(samples))
    } else {
        Image::new(w32, h32, 8, color, Pixels::U8(data.to_vec()))
    }
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let wide = image.bits() == 16;
    if image.bits() != 8 && !wide {
        return Err(Error::unsupported(CODEC, "only 8 and 16 bits"));
    }
    let (w, h, channels) = (image.width(), image.height(), image.channels());
    let sizes = if channels == 1 {
        format!("{w} {h}")
    } else {
        format!("{channels} {w} {h}")
    };
    let dimension = if channels == 1 { 2 } else { 3 };
    let mut out = format!(
        "NRRD0004\ntype: {}\ndimension: {dimension}\nsizes: {sizes}\nencoding: raw\nendian: little\n\n",
        if wide { "uint16" } else { "uint8" }
    )
    .into_bytes();
    match image.pixels() {
        Pixels::U8(samples) => out.extend_from_slice(samples),
        Pixels::U16(samples) => out.extend(samples.iter().flat_map(|v| v.to_le_bytes())),
    }
    Ok(out)
}
