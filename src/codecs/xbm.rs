//! X bitmap (XBM, X11 format, and the X10 variant with 16-bit `short` words): C source with `_width`, `_height` and a
//! data array, least significant bit first, 1 = black. Decodes to 1-bit gray with 1 = white; encodes only 1-bit gray.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "xbm";

fn define(text: &str, suffix: &str) -> Result<usize> {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("#define "))
        .filter_map(|l| l.split_once(char::is_whitespace))
        .find(|(name, _)| name.ends_with(suffix))
        .and_then(|(_, v)| v.trim().parse().ok())
        .ok_or_else(|| Error::corrupt(CODEC, format!("no {suffix}")))
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let text = std::str::from_utf8(bytes).map_err(|_| Error::corrupt(CODEC, "not text"))?;
    let (w, h) = (define(text, "_width")?, define(text, "_height")?);
    if w == 0 || h == 0 {
        return Err(Error::corrupt(CODEC, "empty image"));
    }
    options.limits.check(w as u32, h as u32, 1, 1)?;
    let (declaration, rest) = text
        .split_once('{')
        .ok_or_else(|| Error::corrupt(CODEC, "no data array"))?;
    let body = rest
        .split_once('}')
        .ok_or_else(|| Error::corrupt(CODEC, "no data array"))?
        .0;
    let x10 = declaration.contains("short");
    let values = body
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| {
            t.strip_prefix("0x")
                .or_else(|| t.strip_prefix("0X"))
                .map_or_else(|| t.parse::<u16>().ok(), |hex| u16::from_str_radix(hex, 16).ok())
        })
        .collect::<Option<Vec<u16>>>()
        .ok_or_else(|| Error::corrupt(CODEC, "bad value"))?;
    let values: Vec<u8> = if x10 {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    } else if values.iter().any(|&v| v > 255) {
        return Err(Error::corrupt(CODEC, "byte value above 255"));
    } else {
        values.iter().map(|&v| v as u8).collect()
    };
    let stride = if x10 { w.div_ceil(16) * 2 } else { w.div_ceil(8) };
    let rows = values
        .get(..stride * h)
        .ok_or_else(|| Error::corrupt(CODEC, "truncated data"))?;
    let out = rows
        .chunks_exact(stride)
        .flat_map(|r| (0..w).map(move |x| (r[x / 8] >> (x % 8)) & 1 ^ 1))
        .collect();
    Image::new(w as u32, h as u32, 1, ColorType::Gray, Pixels::U8(out))
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let (ColorType::Gray, 1, Pixels::U8(samples)) = (image.color(), image.bits(), image.pixels()) else {
        return Err(Error::unsupported(CODEC, "only 1-bit gray"));
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    let mut bytes = Vec::new();
    for row in samples.chunks_exact(w) {
        bytes.extend(
            row.chunks(8)
                .map(|c| c.iter().enumerate().fold(0u8, |a, (i, &v)| a | ((v ^ 1) << i))),
        );
    }
    let list: Vec<String> = bytes
        .chunks(12)
        .map(|l| l.iter().map(|b| format!("0x{b:02x}")).collect::<Vec<_>>().join(", "))
        .collect();
    Ok(format!(
        "#define image_width {w}\n#define image_height {h}\nstatic unsigned char image_bits[] = {{\n  {}\n}};\n",
        list.join(",\n  ")
    )
    .into_bytes())
}
