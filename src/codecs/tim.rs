//! Sony PlayStation TIM textures: magic 0x10, a flags word (bits 0-1 the pixel mode: 4-bit, 8-bit, 15-bit or 24-bit,
//! bit 3 set when a colour lookup table follows), the CLUT block, then the image block whose width is counted in 16-bit
//! words. Colours are 5-5-5 (the semi-transparency bit is ignored) or 24-bit RGB; the first CLUT row is used. There is no
//! pixel width in the file, so images decode with the padded width of the block. Writes 24-bit RGB, or an 8-bit or 4-bit
//! CLUT texture when every colour is one of the 32 levels a 5-bit channel can hold; the width is padded to whole words
//! by repeating the last pixel of each row.

use super::DecodeOptions;
use crate::format::looks_like_tim;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "tim";

fn le16(b: &[u8], at: usize) -> Result<usize> {
    b.get(at..at + 2)
        .map(|s| usize::from(u16::from_le_bytes([s[0], s[1]])))
        .ok_or_else(|| Error::corrupt(CODEC, "truncated data"))
}

fn le32(b: &[u8], at: usize) -> Result<usize> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize)
        .ok_or_else(|| Error::corrupt(CODEC, "truncated data"))
}

fn expand5(v: u16) -> u8 {
    let v = (v & 31) as u8;
    (v << 3) | (v >> 2)
}

fn rgb555(word: u16) -> [u8; 3] {
    [expand5(word), expand5(word >> 5), expand5(word >> 10)]
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !looks_like_tim(bytes) {
        return Err(Error::corrupt(CODEC, "missing header"));
    }
    let flags = le32(bytes, 4)?;
    let mode = flags & 3;
    let mut at = 8;
    let mut clut: Vec<[u8; 3]> = Vec::new();
    if flags & 8 != 0 {
        let size = le32(bytes, at)?;
        let (colours, rows) = (le16(bytes, at + 8)?, le16(bytes, at + 10)?);
        if colours == 0 || rows == 0 {
            return Err(Error::corrupt(CODEC, "empty colour table"));
        }
        for i in 0..colours {
            clut.push(rgb555(le16(bytes, at + 12 + 2 * i)? as u16));
        }
        at += size.max(12);
    } else if mode < 2 {
        return Err(Error::corrupt(CODEC, "indexed pixels without a colour table"));
    }
    let size = le32(bytes, at)?;
    let (words, height) = (le16(bytes, at + 8)?, le16(bytes, at + 10)?);
    let width = match mode {
        0 => words * 4,
        1 => words * 2,
        2 => words,
        _ => words * 2 / 3,
    };
    if width == 0 || height == 0 || size < 12 {
        return Err(Error::corrupt(CODEC, "empty image"));
    }
    options.limits.check(width as u32, height as u32, 3, 1)?;
    let data = bytes
        .get(at + 12..at + 12 + words * 2 * height)
        .ok_or_else(|| Error::corrupt(CODEC, "truncated pixel data"))?;
    let row_bytes = words * 2;
    let mut out = Vec::with_capacity(width * height * 3);
    for row in data.chunks_exact(row_bytes) {
        for x in 0..width {
            let colour = match mode {
                0 => clut
                    .get(usize::from(row[x / 2] >> (4 * (x % 2)) & 15))
                    .copied()
                    .unwrap_or([0; 3]),
                1 => clut.get(usize::from(row[x])).copied().unwrap_or([0; 3]),
                2 => rgb555(u16::from_le_bytes([row[2 * x], row[2 * x + 1]])),
                _ => [row[3 * x], row[3 * x + 1], row[3 * x + 2]],
            };
            out.extend_from_slice(&colour);
        }
    }
    Image::new(width as u32, height as u32, 8, ColorType::Rgb, Pixels::U8(out))
}

fn block(out: &mut Vec<u8>, x: u16, y: u16, words: usize, rows: usize, data: &[u8]) {
    out.extend_from_slice(&((12 + data.len()) as u32).to_le_bytes());
    out.extend_from_slice(&x.to_le_bytes());
    out.extend_from_slice(&y.to_le_bytes());
    out.extend_from_slice(&(words as u16).to_le_bytes());
    out.extend_from_slice(&(rows as u16).to_le_bytes());
    out.extend_from_slice(data);
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    if image.bits() != 8 {
        return Err(Error::unsupported(CODEC, "needs 8-bit samples"));
    }
    let (w, h) = (image.width() as usize, image.height() as usize);
    let flat = image.to_color(ColorType::Rgb);
    let representable = |c: &[u8; 3]| c.iter().all(|&v| expand5(u16::from(v >> 3)) == v);
    let indexed = super::palette::exact(image, 256).filter(|(_, palette)| palette.iter().all(representable));
    let mut out = vec![0x10, 0, 0, 0];
    let (mode, words, rows_data): (u32, usize, Vec<u8>) = match &indexed {
        Some((indices, palette)) => {
            let four = palette.len() <= 16;
            let per_byte = if four { 2 } else { 1 };
            let row_bytes = w.div_ceil(per_byte).next_multiple_of(2);
            let mut data = Vec::with_capacity(row_bytes * h);
            for row in indices.chunks_exact(w) {
                let start = data.len();
                for x in 0..row_bytes * per_byte {
                    let index = row[x.min(w - 1)];
                    if four {
                        if x % 2 == 0 {
                            data.push(index);
                        } else if let Some(last) = data.last_mut() {
                            *last |= index << 4;
                        }
                    } else {
                        data.push(index);
                    }
                }
                debug_assert_eq!(data.len() - start, row_bytes);
            }
            (u32::from(!four), row_bytes / 2, data)
        }
        None => {
            let row_bytes = (w * 3).next_multiple_of(2);
            let mut data = Vec::with_capacity(row_bytes * h);
            for row in flat.as_u8().unwrap_or_default().chunks_exact(w * 3) {
                data.extend_from_slice(row);
                data.resize(data.len() + row_bytes - w * 3, 0);
            }
            (3, row_bytes / 2, data)
        }
    };
    if words > usize::from(u16::MAX) || h > usize::from(u16::MAX) {
        return Err(Error::unsupported(CODEC, "image too large for a TIM"));
    }
    let has_clut = indexed.is_some();
    out.extend_from_slice(&(mode | if has_clut { 8 } else { 0 }).to_le_bytes());
    if let Some((_, palette)) = &indexed {
        let entries = if palette.len() <= 16 { 16 } else { 256 };
        let mut table = Vec::with_capacity(entries * 2);
        for i in 0..entries {
            let [r, g, b] = palette.get(i).copied().unwrap_or([0; 3]);
            let word = u16::from(r >> 3) | u16::from(g >> 3) << 5 | u16::from(b >> 3) << 10;
            table.extend_from_slice(&word.to_le_bytes());
        }
        block(&mut out, 0, 0, entries, 1, &table);
    }
    block(&mut out, 0, 0, words, h, &rows_data);
    Ok(out)
}
