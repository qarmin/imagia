//! MSX Screen 2 dumps (`.sc2`): a 7-byte BSAVE header (0xFE, start 0, end 0x37FF, execute 0) followed by the VRAM image
//! of 256x192 pixels: pattern generator at 0x0000 (three banks of 2048 bytes), name table at 0x1800 (768 entries), colour
//! table at 0x2000. Every pixel row of an 8-pixel cell has its own foreground (high nibble) and background (low nibble)
//! colour from the TMS9918 palette. Writing needs a 256x192 image whose cell rows use at most two palette colours.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "msx";
const PALETTE: [[u8; 3]; 16] = [
    [0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00],
    [0x21, 0xC8, 0x42],
    [0x5E, 0xDC, 0x78],
    [0x54, 0x55, 0xED],
    [0x7D, 0x76, 0xFC],
    [0xD4, 0x52, 0x4D],
    [0x42, 0xEB, 0xF5],
    [0xFC, 0x55, 0x54],
    [0xFF, 0x79, 0x78],
    [0xD4, 0xC1, 0x54],
    [0xE6, 0xCE, 0x80],
    [0x21, 0xB0, 0x3B],
    [0xC9, 0x5B, 0xBA],
    [0xCC, 0xCC, 0xCC],
    [0xFF, 0xFF, 0xFF],
];
const HEADER: [u8; 7] = [0xFE, 0x00, 0x00, 0xFF, 0x37, 0x00, 0x00];
const SIZE: usize = 7 + 0x3800;
const NAMES: usize = 7 + 0x1800;
const COLOURS: usize = 7 + 0x2000;
const WIDTH: usize = 256;
const HEIGHT: usize = 192;

pub(crate) fn looks_like_msx(bytes: &[u8]) -> bool {
    bytes.len() == SIZE && bytes.starts_with(&HEADER)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !looks_like_msx(bytes) {
        return Err(Error::corrupt(CODEC, "not an MSX Screen 2 file"));
    }
    options.limits.check(WIDTH as u32, HEIGHT as u32, 3, 1)?;
    let mut out = Vec::with_capacity(WIDTH * HEIGHT * 3);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let name = usize::from(bytes[NAMES + y / 8 * 32 + x / 8]);
            let offset = y / 64 * 0x800 + name * 8 + y % 8;
            let pattern = bytes[7 + offset];
            let colour = bytes[COLOURS + offset];
            let index = if pattern >> (7 - x % 8) & 1 == 1 {
                colour >> 4
            } else {
                colour & 15
            };
            out.extend_from_slice(&PALETTE[usize::from(index)]);
        }
    }
    Image::new(WIDTH as u32, HEIGHT as u32, 8, ColorType::Rgb, Pixels::U8(out))
}

fn nearest(p: [u8; 3]) -> u8 {
    let distance = |c: &[u8; 3]| -> u32 { c.iter().zip(p).map(|(&a, b)| u32::from(a.abs_diff(b)).pow(2)).sum() };
    (0..16u8)
        .fold((0u8, u32::MAX), |best, id| {
            let d = distance(&PALETTE[usize::from(id)]);
            if d < best.1 { (id, d) } else { best }
        })
        .0
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    if image.bits() != 8 || (image.width(), image.height()) != (WIDTH as u32, HEIGHT as u32) {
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
    let mut out = vec![0u8; SIZE];
    out[..7].copy_from_slice(&HEADER);
    for cy in 0..HEIGHT / 8 {
        for cx in 0..WIDTH / 8 {
            let name = (cy % 8) * 32 + cx;
            out[NAMES + cy * 32 + cx] = name as u8;
            for row in 0..8 {
                let y = cy * 8 + row;
                let mut colours: Vec<u8> = Vec::new();
                for x in cx * 8..cx * 8 + 8 {
                    let id = ids[y * WIDTH + x];
                    if !colours.contains(&id) {
                        colours.push(id);
                    }
                }
                if colours.len() > 2 {
                    return Err(Error::unsupported(
                        CODEC,
                        format!("row {y} of cell {cx},{cy} uses more than two colours"),
                    ));
                }
                let background = colours[0];
                let foreground = colours.get(1).copied().unwrap_or(background);
                let mut byte = 0u8;
                for x in 0..8 {
                    let id = ids[y * WIDTH + cx * 8 + x];
                    byte |= u8::from(id == foreground && foreground != background) << (7 - x);
                }
                let offset = cy / 8 * 0x800 + name * 8 + row;
                out[7 + offset] = byte;
                out[COLOURS + offset] = foreground << 4 | background;
            }
        }
    }
    Ok(out)
}
