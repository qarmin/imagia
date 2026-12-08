//! Atari ST Degas (PI1-PI3) and Degas Elite packed (PC1-PC3) pictures: a resolution word (0: 320x200 with 16 colours,
//! 1: 640x200 with 4, 2: 640x400 with 2; bit 15 set when packed), 16 palette words (ST 3 bits or STE 4 bits per
//! channel), then 32000 bytes of interleaved bitplanes or, packed, PackBits-like runs per plane of every scanline.
//! No magic number: detection checks the resolution word, the palette and the exact size (or a packed stream).
//! Writes images of exactly those three sizes whose colours fit the palette after rounding to 3 bits per channel.

use std::collections::HashMap;

use super::DecodeOptions;
use crate::format::degas_header;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "degas";
const PICTURE: usize = 32000;

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

/// Width, height and planes of resolution 0 to 2.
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

fn unpack_line(data: &[u8], at: &mut usize, out: &mut [u8]) -> Result<()> {
    let truncated = || corrupt("truncated data");
    let mut filled = 0;
    while filled < out.len() {
        let n = *data.get(*at).ok_or_else(truncated)?;
        *at += 1;
        match n {
            0..=127 => {
                let count = usize::from(n) + 1;
                let src = data.get(*at..*at + count).ok_or_else(truncated)?;
                *at += count;
                let take = count.min(out.len() - filled);
                out[filled..filled + take].copy_from_slice(&src[..take]);
                filled += take;
            }
            128 => {}
            _ => {
                let count = 257 - usize::from(n);
                let value = *data.get(*at).ok_or_else(truncated)?;
                *at += 1;
                let take = count.min(out.len() - filled);
                out[filled..filled + take].fill(value);
                filled += take;
            }
        }
    }
    Ok(())
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let (resolution, packed) = degas_header(bytes).ok_or_else(|| corrupt("missing or inconsistent header"))?;
    let (w, h, planes) = layout(resolution).ok_or_else(|| corrupt("unknown resolution"))?;
    options.limits.check(w as u32, h as u32, 3, 1)?;
    let words: Vec<u16> = bytes[2..34]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    let ste = words.iter().any(|&v| v & 0x0888 != 0);
    let palette: Vec<[u8; 3]> = words.iter().map(|&v| rgb(v, ste)).collect();
    let line_bytes = w / 8;
    let row_len = line_bytes * planes;

    let mut rows = vec![0u8; row_len * h];
    if packed {
        let data = &bytes[34..];
        let mut at = 0;
        let mut plane_line = vec![0u8; line_bytes];
        for row in rows.chunks_exact_mut(row_len) {
            for p in 0..planes {
                unpack_line(data, &mut at, &mut plane_line)?;
                for (k, &b) in plane_line.iter().enumerate() {
                    row[(k / 2) * planes * 2 + p * 2 + k % 2] = b;
                }
            }
        }
    } else {
        rows.copy_from_slice(&bytes[34..34 + PICTURE]);
    }

    let mut out = Vec::with_capacity(w * h * 3);
    for row in rows.chunks_exact(row_len) {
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

fn pack_line(line: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < line.len() {
        let run = line[i..].iter().take(128).take_while(|&&v| v == line[i]).count();
        if run >= 3 {
            out.push((257 - run) as u8);
            out.push(line[i]);
            i += run;
            continue;
        }
        let start = i;
        i += run;
        while i < line.len() && i - start < 128 {
            let next = line[i..].iter().take(3).take_while(|&&v| v == line[i]).count();
            if next >= 3 {
                break;
            }
            i += 1;
        }
        let end = i.min(start + 128);
        out.push((end - start - 1) as u8);
        out.extend_from_slice(&line[start..end]);
        i = end;
    }
}

pub(crate) fn encode(image: &Image, packed: bool) -> Result<Vec<u8>> {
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
    let mut out = (resolution | if packed { 0x8000 } else { 0 }).to_be_bytes().to_vec();
    for i in 0..16 {
        out.extend_from_slice(&palette.get(i).copied().unwrap_or(0).to_be_bytes());
    }
    let mut row = vec![0u8; w / 8 * planes];
    let mut plane_line = vec![0u8; w / 8];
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
        if packed {
            for p in 0..planes {
                for (k, b) in plane_line.iter_mut().enumerate() {
                    *b = row[(k / 2) * planes * 2 + p * 2 + k % 2];
                }
                pack_line(&plane_line, &mut out);
            }
        } else {
            out.extend_from_slice(&row);
        }
    }
    Ok(out)
}
