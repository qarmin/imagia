//! Dr. Halo CUT: `width:u16 height:u16 0:u16` (little-endian), then per row a `u16` byte length and the row data. Row
//! data is counted runs (`0x80 | n`, value) and literals (`n`, bytes), ended by 0. Pixels are palette indices (the
//! palette lives in a separate `.pal` file), decoded as 8-bit gray. No magic number, so detection decodes every row.

use super::DecodeOptions;
use crate::format::{cut_header, cut_row};
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "cut";
const MIN_RUN: usize = 3;

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let (w, h) = cut_header(bytes).ok_or_else(|| Error::corrupt(CODEC, "invalid header or row data"))?;
    options.limits.check(w as u32, h as u32, 1, 1)?;
    let mut out = Vec::with_capacity(w * h);
    let mut at = 6;
    for _ in 0..h {
        let len = usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
        cut_row(&bytes[at + 2..at + 2 + len], &mut out).ok_or_else(|| Error::corrupt(CODEC, "truncated row"))?;
        at += 2 + len;
    }
    Image::new(w as u32, h as u32, 8, ColorType::Gray, Pixels::U8(out))
}

fn encode_row(row: &[u8], out: &mut Vec<u8>) {
    let mut literal_start = 0;
    let mut i = 0;
    let flush = |out: &mut Vec<u8>, from: usize, to: usize| {
        for chunk in row[from..to].chunks(127) {
            out.push(chunk.len() as u8);
            out.extend_from_slice(chunk);
        }
    };
    while i < row.len() {
        let run = row[i..].iter().take(127).take_while(|&&v| v == row[i]).count();
        if run >= MIN_RUN {
            flush(out, literal_start, i);
            out.extend_from_slice(&[0x80 | run as u8, row[i]]);
            i += run;
            literal_start = i;
        } else {
            i += run;
        }
    }
    flush(out, literal_start, row.len());
    out.push(0);
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let (ColorType::Gray, 8, Pixels::U8(samples)) = (image.color(), image.bits(), image.pixels()) else {
        return Err(Error::unsupported(CODEC, "only 8-bit gray"));
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w > usize::from(u16::MAX) || h > usize::from(u16::MAX) {
        return Err(Error::unsupported(CODEC, "sides above 65535"));
    }
    let mut out = Vec::with_capacity(6 + samples.len() / 2);
    out.extend_from_slice(&(w as u16).to_le_bytes());
    out.extend_from_slice(&(h as u16).to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    let mut row_data = Vec::new();
    for row in samples.chunks_exact(w) {
        row_data.clear();
        encode_row(row, &mut row_data);
        let len =
            u16::try_from(row_data.len()).map_err(|_| Error::unsupported(CODEC, "row longer than 65535 bytes"))?;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&row_data);
    }
    Ok(out)
}
