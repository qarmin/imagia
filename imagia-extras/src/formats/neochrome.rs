//! Atari ST `NEOchrome` (`.neo`): exactly 32128 bytes, a zero flag word, a resolution word (0: 320x200 with 16 colours,
//! 1: 640x200 with 4, 2: 640x400 with 2), 16 palette words (ST 3 bits or STE 4 bits per channel), a 12 byte name,
//! animation fields and padding up to 128 bytes, then 32000 bytes of interleaved bitplanes.
//! Writes images of exactly those three sizes whose colours fit the palette after rounding to 3 bits per channel, 640x400 in black and white only.

use imagia::{Error, Image, Result};

use super::atari::{self, PICTURE, Screen};
use crate::{Options, detect::neochrome_header};

const CODEC: &str = "neochrome";
const HEADER: usize = 128;

fn corrupt(m: &str) -> Error {
    crate::support::corrupt(CODEC, m)
}

pub fn decode(bytes: &[u8], options: &Options) -> Result<Image> {
    if !neochrome_header(bytes) {
        return Err(corrupt("missing or inconsistent header"));
    }
    let resolution = u16::from_be_bytes([bytes[2], bytes[3]]);
    let screen = Screen::of_resolution(resolution).ok_or_else(|| corrupt("unknown resolution"))?;
    options.limits.check(screen.width as u32, screen.height as u32, 3, 1)?;
    atari::picture(&bytes[4..36], &bytes[HEADER..HEADER + PICTURE], screen)
}

pub fn encode(image: &Image) -> Result<Vec<u8>> {
    let encoded = atari::encode(image, CODEC)?;
    let mut out = vec![0u8; 2];
    out.extend_from_slice(&encoded.screen.resolution().to_be_bytes());
    out.extend_from_slice(&encoded.registers);
    out.resize(HEADER, 0);
    out.extend_from_slice(&encoded.rows);
    Ok(out)
}
