//! ImageMagick MIFF: a text header of `key=value` pairs ended by `:` and Ctrl-Z, then uncompressed DirectClass
//! samples (8 or 16 bit, big-endian, interleaved gray, gray-alpha, RGB or RGBA). Compressed, PseudoClass, CMYK
//! and multi-image files are refused. Encodes 8 and 16-bit images the same way.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "miff";

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

fn header_end(bytes: &[u8]) -> Option<usize> {
    let mut in_comment = false;
    let mut at = 0;
    while at + 1 < bytes.len() {
        match bytes[at] {
            b'{' => in_comment = true,
            b'}' => in_comment = false,
            b':' if !in_comment && bytes[at + 1] == 0x1a => return Some(at + 2),
            _ => {}
        }
        at += 1;
    }
    None
}

fn pairs(header: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut chars = header.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        match chars.peek() {
            None => return out,
            Some('{') => {
                for c in chars.by_ref() {
                    if c == '}' {
                        break;
                    }
                }
                continue;
            }
            _ => {}
        }
        let mut key = String::new();
        while let Some(c) = chars.next_if(|&c| c != '=' && !c.is_whitespace()) {
            key.push(c);
        }
        let mut value = String::new();
        if chars.next_if_eq(&'=').is_some() {
            if chars.next_if_eq(&'{').is_some() {
                for c in chars.by_ref() {
                    if c == '}' {
                        break;
                    }
                    value.push(c);
                }
            } else {
                while let Some(c) = chars.next_if(|c| !c.is_whitespace()) {
                    value.push(c);
                }
            }
        }
        out.push((key, value));
    }
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let end = header_end(bytes).ok_or_else(|| corrupt("no end of header"))?;
    let header = String::from_utf8_lossy(&bytes[..end - 2]);
    let get = |name: &str| pairs(&header).into_iter().find(|(k, _)| k == name).map(|(_, v)| v);
    let number = |name: &str| -> Result<u32> {
        get(name)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| corrupt(&format!("missing or bad {name}")))
    };
    let (width, height) = (number("columns")?, number("rows")?);
    let depth = number("depth")?;
    if width == 0 || height == 0 {
        return Err(corrupt("empty image"));
    }
    if get("class").is_some_and(|c| c != "DirectClass") {
        return Err(Error::unsupported(CODEC, "PseudoClass images"));
    }
    if get("compression").is_some_and(|c| c != "None") {
        return Err(Error::unsupported(CODEC, "compressed pixel data"));
    }
    if get("colorspace").is_some_and(|c| c.eq_ignore_ascii_case("CMYK")) {
        return Err(Error::unsupported(CODEC, "CMYK"));
    }
    if get("scene").is_some_and(|s| s != "0") || get("iterations").is_some() && get("delay").is_some() {
        return Err(Error::unsupported(CODEC, "image sequences"));
    }
    let color = match number("number-channels").unwrap_or(0) {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        4 => ColorType::Rgba,
        _ => return Err(Error::unsupported(CODEC, "channel layout")),
    };
    let wide = match depth {
        8 => false,
        16 => true,
        _ => return Err(Error::unsupported(CODEC, format!("{depth}-bit samples"))),
    };
    options
        .limits
        .check(width, height, color.channels(), 1 + usize::from(wide))?;
    let count = width as usize * height as usize * color.channels();
    let size = count * (1 + usize::from(wide));
    let data = bytes
        .get(end..)
        .and_then(|d| d.get(..size))
        .ok_or_else(|| corrupt("truncated pixel data"))?;
    if wide {
        let samples = data.as_chunks::<2>().0.iter().map(|b| u16::from_be_bytes(*b)).collect();
        Image::from_samples(width, height, 16, color, samples)
    } else {
        Image::from_u8(width, height, color, data.to_vec())
    }
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    if image.bits() != 8 && image.bits() != 16 {
        return Err(Error::unsupported(CODEC, "only 8 and 16-bit images"));
    }
    let (kind, space, alpha) = match image.color() {
        ColorType::Gray => ("Grayscale", "Gray", "Undefined"),
        ColorType::GrayAlpha => ("GrayscaleAlpha", "Gray", "Blend"),
        ColorType::Rgb => ("TrueColor", "sRGB", "Undefined"),
        ColorType::Rgba => ("TrueColorAlpha", "sRGB", "Blend"),
    };
    let header = format!(
        "id=ImageMagick version=1.0\nclass=DirectClass colors=0 alpha-trait={alpha}\nnumber-channels={} number-meta-channels=0\ncolumns={} rows={} depth={}\ntype={kind}\ncolorspace={space}\n:\x1a",
        image.channels(),
        image.width(),
        image.height(),
        image.bits(),
    );
    let mut out = header.into_bytes();
    match image.pixels() {
        Pixels::U8(v) => out.extend_from_slice(v),
        Pixels::U16(v) => out.extend(v.iter().flat_map(|s| s.to_be_bytes())),
    }
    Ok(out)
}
