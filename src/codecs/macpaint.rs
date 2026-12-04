//! MacPaint (`.mac`, `.pntg`): a 512 byte header (version word 0 or 2, 38 fill patterns, zero padding), then 720 rows
//! of 72 bytes (576 pixels, a set bit is black) each coded with PackBits. Decoded as a 1-bit gray image (1 is white).
//! No magic number: detection checks the header padding and that 720 rows unpack exactly. Writes 576x720 1-bit images.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "macpaint";
const WIDTH: usize = 576;
const HEIGHT: usize = 720;
const ROW: usize = WIDTH / 8;
const HEADER: usize = 512;

/// The unpacked bitmap when `b` is a MacPaint file.
fn unpack(b: &[u8]) -> Option<Vec<u8>> {
    if b.len() < HEADER + HEIGHT * 2 || !matches!(b[..4], [0, 0, 0, 0 | 2]) || b[324..HEADER].iter().any(|&v| v != 0) {
        return None;
    }
    let mut out = Vec::with_capacity(ROW * HEIGHT);
    let mut at = HEADER;
    while out.len() < ROW * HEIGHT {
        let n = *b.get(at)?;
        at += 1;
        let row_end = (out.len() / ROW + 1) * ROW;
        match n {
            0..=127 => {
                let count = usize::from(n) + 1;
                out.extend_from_slice(b.get(at..at + count)?);
                at += count;
            }
            128 => {}
            _ => {
                let value = *b.get(at)?;
                at += 1;
                out.extend(std::iter::repeat_n(value, 257 - usize::from(n)));
            }
        }
        if out.len() > row_end {
            return None;
        }
    }
    Some(out)
}

pub(crate) fn looks_like_macpaint(b: &[u8]) -> bool {
    unpack(b).is_some()
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let bits = unpack(bytes).ok_or_else(|| Error::corrupt(CODEC, "not a MacPaint file"))?;
    options.limits.check(WIDTH as u32, HEIGHT as u32, 1, 1)?;
    let mut out = Vec::with_capacity(WIDTH * HEIGHT);
    for byte in bits {
        out.extend((0..8).map(|i| 1 - (byte >> (7 - i) & 1)));
    }
    Image::new(WIDTH as u32, HEIGHT as u32, 1, ColorType::Gray, Pixels::U8(out))
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let samples = match image.pixels() {
        Pixels::U8(v) if image.bits() == 1 && image.color() == ColorType::Gray => v,
        _ => return Err(Error::unsupported(CODEC, "needs a 1-bit gray image")),
    };
    if (image.width() as usize, image.height() as usize) != (WIDTH, HEIGHT) {
        return Err(Error::unsupported(CODEC, "needs exactly 576x720 pixels"));
    }
    let mut out = vec![0u8; HEADER];
    for row in samples.as_chunks::<WIDTH>().0 {
        let bytes: Vec<u8> = row
            .as_chunks::<8>()
            .0
            .iter()
            .map(|g| g.iter().fold(0u8, |acc, &v| acc << 1 | (1 - v)))
            .collect();
        let mut i = 0;
        while i < bytes.len() {
            let run = bytes[i..].iter().take(128).take_while(|&&v| v == bytes[i]).count();
            if run >= 3 {
                out.push((257 - run) as u8);
                out.push(bytes[i]);
                i += run;
                continue;
            }
            let start = i;
            i += run;
            while i < bytes.len() && i - start < 128 {
                let next = bytes[i..].iter().take(3).take_while(|&&v| v == bytes[i]).count();
                if next >= 3 {
                    break;
                }
                i += 1;
            }
            let end = i.min(start + 128);
            out.push((end - start - 1) as u8);
            out.extend_from_slice(&bytes[start..end]);
            i = end;
        }
    }
    Ok(out)
}
