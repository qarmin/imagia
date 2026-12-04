//! Commodore 64 Art Studio hires bitmaps (`.art`, `.aas`): the load address 0x2000, an 8000 byte bitmap in 8x8 pixel
//! cells (one bit per pixel, set = foreground), 1000 screen RAM bytes (foreground colour in the high nibble, background
//! in the low one), padded to 9009 bytes (9002 is accepted). Decoded to 320x200 in the Pepto palette. Writing needs a
//! 320x200 image whose 8x8 cells use at most two palette colours (nearest palette colour is taken).

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "artstudio";
const PALETTE: [[u8; 3]; 16] = [
    [0x00, 0x00, 0x00],
    [0xFF, 0xFF, 0xFF],
    [0x68, 0x37, 0x2B],
    [0x70, 0xA4, 0xB2],
    [0x6F, 0x3D, 0x86],
    [0x58, 0x8D, 0x43],
    [0x35, 0x28, 0x79],
    [0xB8, 0xC7, 0x6F],
    [0x6F, 0x4F, 0x25],
    [0x43, 0x39, 0x00],
    [0x9A, 0x67, 0x59],
    [0x44, 0x44, 0x44],
    [0x6C, 0x6C, 0x6C],
    [0x9A, 0xD2, 0x84],
    [0x6C, 0x5E, 0xB5],
    [0x95, 0x95, 0x95],
];
const LOAD_ADDRESS: [u8; 2] = [0x00, 0x20];
const PADDED_SIZE: usize = 9009;
const MIN_SIZE: usize = 9002;
const SCREEN: usize = 2 + 8000;

pub(crate) fn looks_like_artstudio(bytes: &[u8]) -> bool {
    (bytes.len() == PADDED_SIZE || bytes.len() == MIN_SIZE) && bytes.starts_with(&LOAD_ADDRESS)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !looks_like_artstudio(bytes) {
        return Err(Error::corrupt(CODEC, "not an Art Studio file"));
    }
    options.limits.check(320, 200, 3, 1)?;
    let mut out = Vec::with_capacity(320 * 200 * 3);
    for y in 0..200 {
        for x in 0..320 {
            let cell = y / 8 * 40 + x / 8;
            let byte = bytes[2 + cell * 8 + y % 8];
            let screen = bytes[SCREEN + cell];
            let index = if byte >> (7 - x % 8) & 1 == 1 {
                screen >> 4
            } else {
                screen & 15
            };
            out.extend_from_slice(&PALETTE[usize::from(index)]);
        }
    }
    Image::new(320, 200, 8, ColorType::Rgb, Pixels::U8(out))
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
    if image.bits() != 8 || (image.width(), image.height()) != (320, 200) {
        return Err(Error::unsupported(CODEC, "needs an 8-bit image of exactly 320x200"));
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
    let mut out = vec![0u8; PADDED_SIZE];
    out[..2].copy_from_slice(&LOAD_ADDRESS);
    for cy in 0..25 {
        for cx in 0..40 {
            let cell = cy * 40 + cx;
            let mut colours: Vec<u8> = Vec::new();
            for y in cy * 8..cy * 8 + 8 {
                for x in cx * 8..cx * 8 + 8 {
                    let id = ids[y * 320 + x];
                    if !colours.contains(&id) {
                        colours.push(id);
                    }
                }
            }
            if colours.len() > 2 {
                return Err(Error::unsupported(
                    CODEC,
                    format!("cell {cx},{cy} uses more than two colours"),
                ));
            }
            let background = colours[0];
            let foreground = colours.get(1).copied().unwrap_or(background);
            out[SCREEN + cell] = foreground << 4 | background;
            for y in 0..8 {
                let mut byte = 0u8;
                for x in 0..8 {
                    let id = ids[(cy * 8 + y) * 320 + cx * 8 + x];
                    byte |= u8::from(id == foreground && foreground != background) << (7 - x);
                }
                out[2 + cell * 8 + y] = byte;
            }
        }
    }
    Ok(out)
}
