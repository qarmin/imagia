//! Autodesk Animator FLI and FLC: a 128-byte header (size, magic `0xAF11` for FLI or `0xAF12` for FLC, frame count,
//! width, height, depth 8), then frames of `size:u32 0xF1FA chunks:u16 8 reserved bytes` holding chunks of
//! `size:u32 type:u16 data`. Only the first frame is decoded, from the chunks COLOR_256 (4), COLOR_64 (11), BLACK
//! (13), BYTE_RUN (15) and COPY (16); the result is the palette expanded to RGB (6-bit COLOR_64 entries by bit
//! replication) and a frame or chunk running past the end of the file is read from the bytes present, as ffmpeg does.
//! Writing needs at most 256 colours and stores one FLC frame (COLOR_256 plus BYTE_RUN).

use std::collections::HashMap;

use super::DecodeOptions;
use crate::format::fli_header;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "fli";
const HEADER: usize = 128;
const FRAME_HEADER: usize = 16;
const FRAME_MAGIC: u16 = 0xF1FA;
const MIN_RUN: usize = 3;
const COLOR_256: u16 = 4;
const COLOR_64: u16 = 11;
const BLACK: u16 = 13;
const BYTE_RUN: u16 = 15;
const COPY: u16 = 16;

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

fn read_palette(data: &[u8], six_bit: bool, palette: &mut [[u8; 3]; 256]) -> Result<()> {
    let count = data.get(..2).ok_or_else(|| corrupt("truncated palette chunk"))?;
    let mut at = 2;
    let mut index = 0usize;
    for _ in 0..u16::from_le_bytes([count[0], count[1]]) {
        let pair = data
            .get(at..at + 2)
            .ok_or_else(|| corrupt("truncated palette packet"))?;
        at += 2;
        index += usize::from(pair[0]);
        let colours = if pair[1] == 0 { 256 } else { usize::from(pair[1]) };
        let rgb = data
            .get(at..at + colours * 3)
            .ok_or_else(|| corrupt("truncated palette colours"))?;
        at += colours * 3;
        for colour in rgb.as_chunks::<3>().0 {
            let slot = palette
                .get_mut(index)
                .ok_or_else(|| corrupt("palette index above 255"))?;
            *slot = colour.map(|v| if six_bit { ((v & 63) << 2) | ((v & 63) >> 4) } else { v });
            index += 1;
        }
    }
    Ok(())
}

fn byte_run(data: &[u8], w: usize, h: usize, pixels: &mut [u8]) -> Result<()> {
    let mut at = 0;
    for row in pixels.chunks_exact_mut(w).take(h) {
        at += 1;
        let mut x = 0;
        while x < w {
            let count = *data.get(at).ok_or_else(|| corrupt("truncated run data"))? as i8;
            at += 1;
            if count >= 0 {
                let value = *data.get(at).ok_or_else(|| corrupt("truncated run"))?;
                at += 1;
                let run = usize::from(count.unsigned_abs());
                row.get_mut(x..x + run)
                    .ok_or_else(|| corrupt("run past the row end"))?
                    .fill(value);
                x += run;
            } else {
                let len = usize::from(count.unsigned_abs());
                let literal = data.get(at..at + len).ok_or_else(|| corrupt("truncated literal"))?;
                row.get_mut(x..x + len)
                    .ok_or_else(|| corrupt("literal past the row end"))?
                    .copy_from_slice(literal);
                at += len;
                x += len;
            }
        }
    }
    Ok(())
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let (w, h, frame_at) = fli_header(bytes).ok_or_else(|| corrupt("invalid header"))?;
    options.limits.check(w as u32, h as u32, 3, 1)?;
    let frame = &bytes[frame_at..];
    let chunk_count = usize::from(u16::from_le_bytes([frame[6], frame[7]]));
    let frame_size = u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]) as usize;
    let frame = frame
        .get(FRAME_HEADER..frame_size.max(FRAME_HEADER).min(frame.len()))
        .ok_or_else(|| corrupt("truncated frame"))?;

    let mut palette = [[0u8; 3]; 256];
    let mut pixels = vec![0u8; w * h];
    let mut at = 0;
    for _ in 0..chunk_count {
        let header = frame.get(at..at + 6).ok_or_else(|| corrupt("truncated chunk header"))?;
        let size = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
        let kind = u16::from_le_bytes([header[4], header[5]]);
        let data = frame
            .get(at + 6..(at + size.max(6)).min(frame.len()))
            .ok_or_else(|| corrupt("truncated chunk"))?;
        match kind {
            COLOR_256 => read_palette(data, false, &mut palette)?,
            COLOR_64 => read_palette(data, true, &mut palette)?,
            BLACK => pixels.fill(0),
            BYTE_RUN => byte_run(data, w, h, &mut pixels)?,
            COPY => pixels.copy_from_slice(data.get(..w * h).ok_or_else(|| corrupt("truncated copy chunk"))?),
            _ => {}
        }
        at += size.max(6);
    }

    let mut out = Vec::with_capacity(w * h * 3);
    for &index in &pixels {
        out.extend_from_slice(&palette[usize::from(index)]);
    }
    Image::new(w as u32, h as u32, 8, ColorType::Rgb, Pixels::U8(out))
}

fn compress_row(row: &[u8], out: &mut Vec<u8>) {
    out.push(0);
    let mut literal_start = 0;
    let mut i = 0;
    let flush = |out: &mut Vec<u8>, from: usize, to: usize| {
        for chunk in row[from..to].chunks(127) {
            out.push(0u8.wrapping_sub(chunk.len() as u8));
            out.extend_from_slice(chunk);
        }
    };
    while i < row.len() {
        let run = row[i..].iter().take(127).take_while(|&&v| v == row[i]).count();
        if run >= MIN_RUN {
            flush(out, literal_start, i);
            out.extend_from_slice(&[run as u8, row[i]]);
            i += run;
            literal_start = i;
        } else {
            i += run;
        }
    }
    flush(out, literal_start, row.len());
}

fn push_chunk(out: &mut Vec<u8>, kind: u16, data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32 + 6).to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(data);
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    if image.bits() != 8 {
        return Err(Error::unsupported(CODEC, "only 8-bit images"));
    }
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w > usize::from(u16::MAX) || h > usize::from(u16::MAX) {
        return Err(Error::unsupported(CODEC, "sides above 65535"));
    }
    let flat = image.to_color(ColorType::Rgb);
    let samples = flat
        .as_u8()
        .ok_or_else(|| Error::unsupported(CODEC, "only 8-bit images"))?;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut lookup: HashMap<[u8; 3], u8> = HashMap::new();
    let mut indices = Vec::with_capacity(w * h);
    for &colour in samples.as_chunks::<3>().0 {
        let index = match lookup.get(&colour) {
            Some(&index) => index,
            None => {
                let index =
                    u8::try_from(palette.len()).map_err(|_| Error::unsupported(CODEC, "more than 256 colours"))?;
                palette.push(colour);
                lookup.insert(colour, index);
                index
            }
        };
        indices.push(index);
    }

    let mut colours = Vec::with_capacity(4 + 256 * 3);
    colours.extend_from_slice(&1u16.to_le_bytes());
    colours.extend_from_slice(&[0, 0]);
    for entry in 0..256 {
        colours.extend_from_slice(&palette.get(entry).copied().unwrap_or([0; 3]));
    }
    let mut runs = Vec::new();
    for row in indices.chunks_exact(w) {
        compress_row(row, &mut runs);
    }

    let mut frame = Vec::new();
    push_chunk(&mut frame, COLOR_256, &colours);
    push_chunk(&mut frame, BYTE_RUN, &runs);
    let frame_size = (FRAME_HEADER + frame.len()) as u32;

    let mut out = vec![0u8; HEADER];
    out[4..6].copy_from_slice(&0xAF12u16.to_le_bytes());
    out[6..8].copy_from_slice(&1u16.to_le_bytes());
    out[8..10].copy_from_slice(&(w as u16).to_le_bytes());
    out[10..12].copy_from_slice(&(h as u16).to_le_bytes());
    out[12..14].copy_from_slice(&8u16.to_le_bytes());
    out[14..16].copy_from_slice(&3u16.to_le_bytes());
    out[16..20].copy_from_slice(&70u32.to_le_bytes());
    out[38..40].copy_from_slice(&1u16.to_le_bytes());
    out[40..42].copy_from_slice(&1u16.to_le_bytes());
    out[80..84].copy_from_slice(&(HEADER as u32).to_le_bytes());
    out[84..88].copy_from_slice(&(HEADER as u32).to_le_bytes());
    out.extend_from_slice(&frame_size.to_le_bytes());
    out.extend_from_slice(&FRAME_MAGIC.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&[0; 8]);
    out.extend_from_slice(&frame);
    let total = out.len() as u32;
    out[..4].copy_from_slice(&total.to_le_bytes());
    Ok(out)
}
