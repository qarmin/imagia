//! What the Atari ST screen formats share: the three resolutions, the palette registers and the interleaved bitplanes.

use std::collections::HashMap;

use imagia::{ColorType, Image, Pixels, Result};

use crate::support::unsupported;

pub(super) const PICTURE: usize = 32000;
/// Palette registers of the video chip.
const REGISTERS: usize = 16;
const WHITE: u16 = 0x777;
const BLACK: u16 = 0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Screen {
    pub width: usize,
    pub height: usize,
    pub planes: usize,
}

impl Screen {
    const ALL: [Self; 3] = [Self::new(320, 200, 4), Self::new(640, 200, 2), Self::new(640, 400, 1)];

    const fn new(width: usize, height: usize, planes: usize) -> Self {
        Self { width, height, planes }
    }

    pub fn of_resolution(resolution: u16) -> Option<Self> {
        Self::ALL.get(usize::from(resolution)).copied()
    }

    /// The number of the resolution in the file headers.
    pub fn resolution(self) -> u16 {
        (0..)
            .zip(Self::ALL)
            .find(|(_, s)| *s == self)
            .map_or(0, |(number, _)| number)
    }

    pub fn row_len(self) -> usize {
        self.width / 8 * self.planes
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

/// The colours of the big-endian palette words. The monochrome screen has no colours: bit 0 of register 0 says whether a clear pixel is white, the other registers often hold the colours of the desktop.
fn palette(registers: &[u8], screen: Screen) -> Vec<[u8; 3]> {
    let words: Vec<u16> = registers
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_be_bytes(*c))
        .collect();
    if screen.planes == 1 {
        let (black, white) = ([0; 3], [u8::MAX; 3]);
        return if words.first().is_some_and(|word| word & 1 == 1) {
            vec![white, black]
        } else {
            vec![black, white]
        };
    }
    let ste = words.iter().any(|&v| v & 0x0888 != 0);
    words.iter().map(|&v| rgb(v, ste)).collect()
}

/// The picture of `rows`, where the planes take turns word by word.
pub(super) fn picture(registers: &[u8], rows: &[u8], screen: Screen) -> Result<Image> {
    let palette = palette(registers, screen);
    let mut out = Vec::with_capacity(screen.width * screen.height * 3);
    for row in rows.chunks_exact(screen.row_len()) {
        for x in 0..screen.width {
            let (group, bit) = (x / 16, 15 - x % 16);
            let index = (0..screen.planes).fold(0usize, |acc, p| {
                let at = (group * screen.planes + p) * 2;
                let word = u16::from_be_bytes([row[at], row[at + 1]]);
                acc | usize::from(word >> bit & 1) << p
            });
            out.extend_from_slice(&palette[index]);
        }
    }
    Image::new(
        screen.width as u32,
        screen.height as u32,
        8,
        ColorType::Rgb,
        Pixels::U8(out),
    )
}

pub(super) struct Encoded {
    pub screen: Screen,
    /// The palette words, big-endian.
    pub registers: Vec<u8>,
    pub rows: Vec<u8>,
}

/// Colours are rounded to 3 bits per channel.
pub(super) fn encode(image: &Image, codec: &'static str) -> Result<Encoded> {
    if image.bits() != 8 {
        return Err(unsupported(codec, format!("{}-bit samples", image.bits())));
    }
    let size = (image.width() as usize, image.height() as usize);
    let screen = Screen::ALL
        .into_iter()
        .find(|screen| (screen.width, screen.height) == size)
        .ok_or_else(|| unsupported(codec, "only 320x200, 640x200 and 640x400"))?;
    let mono = screen.planes == 1;
    let mut palette: Vec<u16> = if mono { vec![WHITE, BLACK] } else { Vec::new() };
    let mut indices: HashMap<u16, usize> = palette.iter().copied().zip(0..).collect();
    let mut rows = vec![0u8; screen.row_len() * screen.height];
    let flat = image.to_color(ColorType::Rgb);
    let pixels = flat.as_u8().unwrap_or_default().as_chunks::<3>().0;
    for (row, line) in rows
        .chunks_exact_mut(screen.row_len())
        .zip(pixels.chunks_exact(screen.width))
    {
        for (x, pixel) in line.iter().enumerate() {
            let [r, g, b] = pixel.map(|v| (u16::from(v) * 7 + 127) / 255);
            let word = r << 8 | g << 4 | b;
            let next = palette.len();
            let index = *indices.entry(word).or_insert(next);
            if index == next {
                palette.push(word);
            }
            if palette.len() > 1 << screen.planes {
                return Err(unsupported(
                    codec,
                    if mono {
                        "640x400 is black and white only".to_owned()
                    } else {
                        format!("more than {} colours", 1 << screen.planes)
                    },
                ));
            }
            for p in 0..screen.planes {
                if index >> p & 1 == 1 {
                    let at = ((x / 16) * screen.planes + p) * 2 + x % 16 / 8;
                    row[at] |= 0x80 >> (x % 8);
                }
            }
        }
    }
    palette.resize(REGISTERS, BLACK);
    Ok(Encoded {
        screen,
        registers: palette.iter().flat_map(|word| word.to_be_bytes()).collect(),
        rows,
    })
}
