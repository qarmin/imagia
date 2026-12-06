//! ZX Spectrum screen dump (`.scr`): exactly 6912 bytes, a 256x192 bitmap in the Spectrum's interleaved row order
//! followed by 32x24 attribute bytes (ink bits 0-2, paper bits 3-5, bright bit 6, flash bit 7, which is ignored).
//! Colours are GRB bits with 0xCD (205) as the normal level and 0xFF as the bright level. Writing needs a 256x192
//! image whose 8x8 cells each use at most two Spectrum colours of one brightness (the nearest colour is taken).

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "scr";
const WIDTH: usize = 256;
const HEIGHT: usize = 192;
const BITMAP: usize = 6144;

fn colour(id: u8) -> [u8; 3] {
    let level = if id & 8 != 0 { 0xFF } else { 0xCD };
    let on = |bit: u8| if id >> bit & 1 == 1 { level } else { 0 };
    [on(1), on(2), on(0)]
}

fn row_offset(y: usize) -> usize {
    ((y & 0xC0) << 5) | ((y & 7) << 8) | ((y & 0x38) << 2)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if bytes.len() != 6912 {
        return Err(Error::corrupt(CODEC, "a screen dump has exactly 6912 bytes"));
    }
    options.limits.check(WIDTH as u32, HEIGHT as u32, 3, 1)?;
    let mut out = Vec::with_capacity(WIDTH * HEIGHT * 3);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let attribute = bytes[BITMAP + y / 8 * 32 + x / 8];
            let bright = attribute >> 6 & 1;
            let set = bytes[row_offset(y) + x / 8] >> (7 - x % 8) & 1 == 1;
            let index = if set { attribute & 7 } else { attribute >> 3 & 7 };
            out.extend_from_slice(&colour(index | bright << 3));
        }
    }
    Image::new(WIDTH as u32, HEIGHT as u32, 8, ColorType::Rgb, Pixels::U8(out))
}

fn nearest(p: [u8; 3]) -> u8 {
    let distance = |id: u8| -> u32 {
        colour(id)
            .iter()
            .zip(p)
            .map(|(&a, b)| u32::from(a.abs_diff(b)).pow(2))
            .sum()
    };
    (0..16u8)
        .fold((0u8, u32::MAX), |best, id| {
            let d = distance(id);
            if d < best.1 { (id, d) } else { best }
        })
        .0
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    if image.bits() != 8 || (image.width() as usize, image.height() as usize) != (WIDTH, HEIGHT) {
        return Err(Error::unsupported(CODEC, "needs an 8-bit image of exactly 256x192"));
    }
    let flat = image.to_color(ColorType::Rgb);
    let ids: Vec<u8> = flat
        .as_u8()
        .unwrap_or_default()
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&p| nearest(p))
        .collect();
    let mut out = vec![0u8; 6912];
    for cy in 0..HEIGHT / 8 {
        for cx in 0..WIDTH / 8 {
            let mut cell: Vec<u8> = Vec::new();
            for y in cy * 8..cy * 8 + 8 {
                for &id in &ids[y * WIDTH + cx * 8..][..8] {
                    let id = if id == 8 { 0 } else { id };
                    if !cell.contains(&id) {
                        cell.push(id);
                    }
                }
            }
            if cell.len() > 2 {
                return Err(Error::unsupported(
                    CODEC,
                    format!("cell {cx},{cy} uses more than two colours"),
                ));
            }
            let bright = cell.iter().any(|&id| id >= 8);
            if cell.iter().any(|&id| id != 0 && (id >= 8) != bright) {
                return Err(Error::unsupported(
                    CODEC,
                    format!("cell {cx},{cy} mixes normal and bright colours"),
                ));
            }
            let paper = cell[0] & 7;
            let ink = cell.get(1).map_or(paper, |&id| id & 7);
            out[BITMAP + cy * 32 + cx] = u8::from(bright) << 6 | paper << 3 | ink;
            for y in cy * 8..cy * 8 + 8 {
                let mut byte = 0u8;
                for x in 0..8 {
                    let id = ids[y * WIDTH + cx * 8 + x];
                    let id = if id == 8 { 0 } else { id };
                    if cell.len() == 2 && id == cell[1] {
                        byte |= 0x80 >> x;
                    }
                }
                out[row_offset(y) + cx] = byte;
            }
        }
    }
    Ok(out)
}
