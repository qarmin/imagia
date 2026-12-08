//! Atari ST NEOchrome (`.neo`): exactly 32128 bytes, a zero flag word, a resolution word (0: 320x200 with 16 colours,
//! 1: 640x200 with 4, 2: 640x400 with 2), 16 palette words (ST 3 bits or STE 4 bits per channel), a 12 byte name,
//! animation fields and padding up to 128 bytes, then 32000 bytes of interleaved bitplanes.
//! Writes images of exactly those three sizes whose colours fit the palette after rounding to 3 bits per channel.

use std::collections::HashMap;

use super::DecodeOptions;
use crate::format::neochrome_header;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "neochrome";
const HEADER: usize = 128;
const PICTURE: usize = 32000;

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

const fn layout(resolution: u16) -> Option<(usize, usize, usize)> {
    match resolution {
        0 => Some((320, 200, 4)),
        1 => Some((640, 200, 2)),
        2 => Some((640, 400, 1)),
        _ => None,
    }
}

fn rgb(word: u16, ste: bool) -> [u8; 3] {
    [word >> 8, word >> 4, word].map(|v| {
        let nibble = u32::from(v & 0x0F);
        if ste {
            (((nibble & 7) << 1 | nibble >> 3) * 17) as u8
        } else {
            ((nibble * 255 + 3) / 7) as u8
        }
    })
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !neochrome_header(bytes) {
        return Err(corrupt("missing or inconsistent header"));
    }
    let resolution = u16::from_be_bytes([bytes[2], bytes[3]]);
    let (w, h, planes) = layout(resolution).ok_or_else(|| corrupt("unknown resolution"))?;
    options.limits.check(w as u32, h as u32, 3, 1)?;
    let words: Vec<u16> = bytes[4..36]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    let ste = words.iter().any(|&v| v & 0x0888 != 0);
    let palette: Vec<[u8; 3]> = words.iter().map(|&v| rgb(v, ste)).collect();
    let row_len = w / 8 * planes;

    let mut out = Vec::with_capacity(w * h * 3);
    for row in bytes[HEADER..HEADER + PICTURE].chunks_exact(row_len) {
        for x in 0..w {
            let (group, bit) = (x / 16, 15 - x % 16);
            let index = (0..planes).fold(0usize, |acc, p| {
                let at = (group * planes + p) * 2;
                let word = u16::from_be_bytes([row[at], row[at + 1]]);
                acc | usize::from(word >> bit & 1) << p
            });
            out.extend_from_slice(&palette[index]);
        }
    }
    Image::new(w as u32, h as u32, 8, ColorType::Rgb, Pixels::U8(out))
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    if image.bits() != 8 {
        return Err(Error::unsupported(CODEC, format!("{}-bit samples", image.bits())));
    }
    let (w, h) = (image.width() as usize, image.height() as usize);
    let resolution = (0..3u16)
        .find(|&r| layout(r).is_some_and(|(lw, lh, _)| (lw, lh) == (w, h)))
        .ok_or_else(|| Error::unsupported(CODEC, "only 320x200, 640x200 and 640x400"))?;
    let (_, _, planes) = layout(resolution).ok_or_else(|| corrupt("unknown resolution"))?;
    let flat = image.to_color(ColorType::Rgb);
    let samples = flat.as_u8().unwrap_or_default();
    let mut indices: HashMap<u16, usize> = HashMap::new();
    let mut palette: Vec<u16> = Vec::new();
    let mut pixels = Vec::with_capacity(w * h);
    for p in samples.as_chunks::<3>().0 {
        let [r, g, b] = p.map(|v| (u16::from(v) * 7 + 127) / 255);
        let word = r << 8 | g << 4 | b;
        let next = palette.len();
        let index = *indices.entry(word).or_insert(next);
        if index == next {
            palette.push(word);
        }
        if palette.len() > 1 << planes {
            return Err(Error::unsupported(CODEC, format!("more than {} colours", 1 << planes)));
        }
        pixels.push(index);
    }
    if planes == 1 {
        super::palette::mono_bright_first(&mut palette, &mut pixels);
    }
    let mut out = vec![0u8; 2];
    out.extend_from_slice(&resolution.to_be_bytes());
    for i in 0..16 {
        out.extend_from_slice(&palette.get(i).copied().unwrap_or(0).to_be_bytes());
    }
    out.resize(HEADER, 0);
    let mut row = vec![0u8; w / 8 * planes];
    for line in pixels.chunks_exact(w) {
        row.fill(0);
        for (x, &index) in line.iter().enumerate() {
            for p in 0..planes {
                if index >> p & 1 == 1 {
                    let at = ((x / 16) * planes + p) * 2 + x % 16 / 8;
                    row[at] |= 0x80 >> (x % 8);
                }
            }
        }
        out.extend_from_slice(&row);
    }
    Ok(out)
}
