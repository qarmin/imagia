//! Commodore 64 Koala Painter multicolour bitmaps (`.koa`, `.kla`): exactly 10003 bytes, the load address 0x6000, an
//! 8000 byte bitmap in 4x8 pixel cells (two bits per pixel, 160x200 pixels), 1000 screen RAM bytes, 1000 colour RAM
//! bytes and the background colour. Decoded to 320x200 with every pixel doubled, in the Pepto palette. Writing needs a
//! 320x200 image of horizontal pixel pairs whose cells use at most the background and three more colours (nearest
//! palette colour is taken).

use std::collections::HashMap;

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "koala";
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
const SIZE: usize = 10003;
const SCREEN: usize = 2 + 8000;
const COLOUR_RAM: usize = SCREEN + 1000;
const BACKGROUND: usize = COLOUR_RAM + 1000;

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if bytes.len() != SIZE || bytes[..2] != [0x00, 0x60] {
        return Err(Error::corrupt(CODEC, "not a Koala file"));
    }
    options.limits.check(320, 200, 3, 1)?;
    let background = usize::from(bytes[BACKGROUND] & 15);
    let mut out = Vec::with_capacity(320 * 200 * 3);
    for y in 0..200 {
        for x in 0..160 {
            let cell = y / 8 * 40 + x / 4;
            let byte = bytes[2 + cell * 8 + y % 8];
            let code = byte >> (6 - 2 * (x % 4)) & 3;
            let index = match code {
                0 => background,
                1 => usize::from(bytes[SCREEN + cell] >> 4),
                2 => usize::from(bytes[SCREEN + cell] & 15),
                _ => usize::from(bytes[COLOUR_RAM + cell] & 15),
            };
            for _ in 0..2 {
                out.extend_from_slice(&PALETTE[index]);
            }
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
    let mut counts: HashMap<u8, usize> = HashMap::new();
    for &id in &ids {
        *counts.entry(id).or_default() += 1;
    }
    let background = (0..16u8)
        .max_by_key(|id| (counts.get(id).copied().unwrap_or(0), 16 - *id))
        .unwrap_or(0);
    let mut out = vec![0u8; SIZE];
    out[..2].copy_from_slice(&[0x00, 0x60]);
    out[BACKGROUND] = background;
    for cy in 0..25 {
        for cx in 0..40 {
            let cell = cy * 40 + cx;
            let mut free: Vec<u8> = Vec::new();
            for y in cy * 8..cy * 8 + 8 {
                for x in 0..4 {
                    let (left, right) = (ids[y * 320 + (cx * 4 + x) * 2], ids[y * 320 + (cx * 4 + x) * 2 + 1]);
                    if left != right {
                        return Err(Error::unsupported(CODEC, "pixels must come in horizontal pairs"));
                    }
                    if left != background && !free.contains(&left) {
                        free.push(left);
                    }
                }
            }
            if free.len() > 3 {
                return Err(Error::unsupported(
                    CODEC,
                    format!("cell {cx},{cy} uses more than four colours"),
                ));
            }
            free.resize(3, background);
            out[SCREEN + cell] = free[0] << 4 | free[1];
            out[COLOUR_RAM + cell] = free[2];
            for y in 0..8 {
                let mut byte = 0u8;
                for x in 0..4 {
                    let id = ids[(cy * 8 + y) * 320 + (cx * 4 + x) * 2];
                    let code = if id == background {
                        0
                    } else {
                        free.iter().position(|&c| c == id).map_or(0, |p| p as u8 + 1)
                    };
                    byte |= code << (6 - 2 * x);
                }
                out[2 + cell * 8 + y] = byte;
            }
        }
    }
    Ok(out)
}
