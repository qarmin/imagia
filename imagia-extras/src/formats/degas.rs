//! Atari ST Degas (PI1-PI3) and Degas Elite packed (PC1-PC3) pictures: a resolution word (0: 320x200 with 16 colours,
//! 1: 640x200 with 4, 2: 640x400 with 2; bit 15 set when packed), 16 palette words (ST 3 bits or STE 4 bits per
//! channel), then 32000 bytes of interleaved bitplanes or, packed, PackBits-like runs per plane of every scanline.
//! No magic number: detection checks the resolution word, the palette and the exact size (or a packed stream).
//! Writes images of exactly those three sizes whose colours fit the palette after rounding to 3 bits per channel,
//! 640x400 in black and white only.

use imagia::{Error, Image, Result};

use super::atari::{self, PICTURE, Screen};
use crate::{Options, detect::degas_header};

const CODEC: &str = "degas";
const HEADER: usize = 34;
const PACKED: u16 = 0x8000;

fn corrupt(m: &str) -> Error {
    crate::support::corrupt(CODEC, m)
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

pub fn decode(bytes: &[u8], options: &Options) -> Result<Image> {
    let (resolution, packed) = degas_header(bytes).ok_or_else(|| corrupt("missing or inconsistent header"))?;
    let screen = Screen::of_resolution(resolution).ok_or_else(|| corrupt("unknown resolution"))?;
    options.limits.check(screen.width as u32, screen.height as u32, 3, 1)?;
    let (registers, data) = (&bytes[2..HEADER], &bytes[HEADER..]);
    if !packed {
        return atari::picture(registers, &data[..PICTURE], screen);
    }
    let mut rows = vec![0u8; PICTURE];
    let mut at = 0;
    let mut plane_line = vec![0u8; screen.width / 8];
    for row in rows.chunks_exact_mut(screen.row_len()) {
        for p in 0..screen.planes {
            unpack_line(data, &mut at, &mut plane_line)?;
            for (k, &b) in plane_line.iter().enumerate() {
                row[(k / 2) * screen.planes * 2 + p * 2 + k % 2] = b;
            }
        }
    }
    atari::picture(registers, &rows, screen)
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

pub fn encode(image: &Image, packed: bool) -> Result<Vec<u8>> {
    let encoded = atari::encode(image, CODEC)?;
    let flag = if packed { PACKED } else { 0 };
    let mut out = (encoded.screen.resolution() | flag).to_be_bytes().to_vec();
    out.extend_from_slice(&encoded.registers);
    if !packed {
        out.extend_from_slice(&encoded.rows);
        return Ok(out);
    }
    let planes = encoded.screen.planes;
    let mut plane_line = vec![0u8; encoded.screen.width / 8];
    for row in encoded.rows.chunks_exact(encoded.screen.row_len()) {
        for p in 0..planes {
            for (k, b) in plane_line.iter_mut().enumerate() {
                *b = row[(k / 2) * planes * 2 + p * 2 + k % 2];
            }
            pack_line(&plane_line, &mut out);
        }
    }
    Ok(out)
}
