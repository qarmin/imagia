//! X pixmap (XPM version 3): a C source with a palette of `c` colours (`#RGB` in 1 to 4 hex digits per channel, `None`
//! for transparent, a few X11 colour names) and one string per row. Decodes to 8-bit RGB, or RGBA when a colour is
//! `None`. Encodes 8-bit gray, gray-alpha, RGB and RGBA with at most 8464 colours and alpha of 0 or 255 only.

use std::collections::HashMap;

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "xpm";
const ALPHABET: &[u8] = b" .XoO+@#$%&*=-;:>,<1234567890qwertyuipasdfghjklzxcvbnmMNBVCZASDFGHJKLPIUYTREWQ!~^/()_`'][{}|";

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

fn strings(text: &str) -> Vec<&str> {
    text.split('"').skip(1).step_by(2).collect()
}

fn named(name: &str) -> Option<[u8; 3]> {
    let lower: String = name
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    if let Some(level) = lower.strip_prefix("gray").or_else(|| lower.strip_prefix("grey")) {
        if level.is_empty() {
            return Some([190; 3]);
        }
        let n: u32 = level.parse().ok().filter(|&n| n <= 100)?;
        let v = (n * 255 + 50) / 100;
        return Some([v as u8; 3]);
    }
    Some(match lower.as_str() {
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        "red" => [255, 0, 0],
        "green" => [0, 255, 0],
        "blue" => [0, 0, 255],
        "yellow" => [255, 255, 0],
        "cyan" | "aqua" => [0, 255, 255],
        "magenta" | "fuchsia" => [255, 0, 255],
        "orange" => [255, 165, 0],
        "purple" => [160, 32, 240],
        "brown" => [165, 42, 42],
        "pink" => [255, 192, 203],
        "navy" => [0, 0, 128],
        "maroon" => [176, 48, 96],
        "lightgray" | "lightgrey" => [211; 3],
        "darkgray" | "darkgrey" => [169; 3],
        _ => return None,
    })
}

enum Entry {
    Color([u8; 3]),
    Transparent,
}

fn parse_color(value: &str) -> Result<Entry> {
    if value.eq_ignore_ascii_case("none") {
        return Ok(Entry::Transparent);
    }
    if let Some(hex) = value.strip_prefix('#') {
        let digits = match hex.len() {
            3 => 1,
            6 => 2,
            9 => 3,
            12 => 4,
            _ => return Err(corrupt("bad hex colour")),
        };
        let mut rgb = [0u8; 3];
        for (i, out) in rgb.iter_mut().enumerate() {
            let v = hex
                .get(i * digits..(i + 1) * digits)
                .and_then(|d| u32::from_str_radix(d, 16).ok())
                .ok_or_else(|| corrupt("bad hex colour"))?;
            let max = (1u32 << (4 * digits)) - 1;
            *out = ((v * 255 + max / 2) / max) as u8;
        }
        return Ok(Entry::Color(rgb));
    }
    named(value)
        .map(Entry::Color)
        .ok_or_else(|| Error::unsupported(CODEC, format!("colour name {value}")))
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let text = std::str::from_utf8(bytes).map_err(|_| corrupt("not text"))?;
    let lines = strings(text);
    let header: Vec<usize> = lines
        .first()
        .ok_or_else(|| corrupt("no header"))?
        .split_whitespace()
        .map_while(|t| t.parse().ok())
        .collect();
    let [w, h, colors, cpp, ..] = header[..] else {
        return Err(corrupt("bad header"));
    };
    if w == 0 || h == 0 || colors == 0 || !(1..=8).contains(&cpp) || colors > 1 << 20 {
        return Err(corrupt("bad header values"));
    }
    options.limits.check(w as u32, h as u32, 4, 1)?;
    let palette_lines = lines.get(1..1 + colors).ok_or_else(|| corrupt("truncated palette"))?;
    let rows = lines
        .get(1 + colors..1 + colors + h)
        .ok_or_else(|| corrupt("truncated pixels"))?;
    let mut palette: HashMap<&[u8], Entry> = HashMap::new();
    let mut transparent = false;
    for line in palette_lines {
        let key = line
            .as_bytes()
            .get(..cpp)
            .ok_or_else(|| corrupt("short palette line"))?;
        let rest = line.get(cpp..).ok_or_else(|| corrupt("bad palette line"))?;
        let mut tokens = rest.split_whitespace();
        let mut value = None;
        while let Some(kind) = tokens.next() {
            let v: Vec<&str> = tokens.clone().collect();
            if kind == "c" {
                let joined = v.join(" ");
                let end = ["m ", "g ", "g4 ", "s "]
                    .iter()
                    .filter_map(|k| joined.find(&format!(" {k}")))
                    .min()
                    .unwrap_or(joined.len());
                value = joined.get(..end).map(str::to_string);
                break;
            }
        }
        let value = value.ok_or_else(|| corrupt("palette line without a colour"))?;
        let entry = parse_color(&value)?;
        transparent |= matches!(entry, Entry::Transparent);
        palette.insert(key, entry);
    }
    let channels = if transparent { 4 } else { 3 };
    let mut out = Vec::with_capacity(w * h * channels);
    for row in rows {
        let row = row.as_bytes();
        if row.len() < w * cpp {
            return Err(corrupt("short pixel row"));
        }
        for x in 0..w {
            match palette
                .get(&row[x * cpp..(x + 1) * cpp])
                .ok_or_else(|| corrupt("unknown pixel key"))?
            {
                Entry::Color(rgb) => {
                    out.extend_from_slice(rgb);
                    if transparent {
                        out.push(255);
                    }
                }
                Entry::Transparent => out.extend_from_slice(&[0, 0, 0, 0]),
            }
        }
    }
    let color = if transparent { ColorType::Rgba } else { ColorType::Rgb };
    Image::new(w as u32, h as u32, 8, color, Pixels::U8(out))
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let (Pixels::U8(samples), 8) = (image.pixels(), image.bits()) else {
        return Err(Error::unsupported(CODEC, "only 8-bit images"));
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    let channels = image.channels();
    let mut index: HashMap<Option<[u8; 3]>, usize> = HashMap::new();
    let mut order: Vec<Option<[u8; 3]>> = Vec::new();
    let mut pixels = Vec::with_capacity(w * h);
    for px in samples.chunks_exact(channels) {
        let (rgb, alpha) = match image.color() {
            ColorType::Gray => ([px[0]; 3], 255),
            ColorType::GrayAlpha => ([px[0]; 3], px[1]),
            ColorType::Rgb => ([px[0], px[1], px[2]], 255),
            ColorType::Rgba => ([px[0], px[1], px[2]], px[3]),
        };
        let key = match alpha {
            255 => Some(rgb),
            0 => None,
            _ => return Err(Error::unsupported(CODEC, "partial transparency")),
        };
        let next = order.len();
        let id = *index.entry(key).or_insert_with(|| {
            order.push(key);
            next
        });
        pixels.push(id);
    }
    let cpp = if order.len() <= ALPHABET.len() { 1 } else { 2 };
    if order.len() > ALPHABET.len() * ALPHABET.len() {
        return Err(Error::unsupported(CODEC, "more than 8464 colours"));
    }
    let key = |i: usize| -> String {
        if cpp == 1 {
            char::from(ALPHABET[i]).to_string()
        } else {
            format!(
                "{}{}",
                char::from(ALPHABET[i / ALPHABET.len()]),
                char::from(ALPHABET[i % ALPHABET.len()])
            )
        }
    };
    let mut text = format!(
        "/* XPM */\nstatic char *image[] = {{\n\"{w} {h} {} {cpp}\",\n",
        order.len()
    );
    for (i, color) in order.iter().enumerate() {
        match color {
            Some([r, g, b]) => text.push_str(&format!("\"{} c #{r:02X}{g:02X}{b:02X}\",\n", key(i))),
            None => text.push_str(&format!("\"{} c None\",\n", key(i))),
        }
    }
    for (y, row) in pixels.chunks_exact(w).enumerate() {
        text.push('"');
        for &id in row {
            text.push_str(&key(id));
        }
        text.push_str(if y + 1 == h { "\"\n" } else { "\",\n" });
    }
    text.push_str("};\n");
    Ok(text.into_bytes())
}
