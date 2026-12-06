//! Microsoft Paint MSP: a 32-byte header (`DanM` for version 1 or `LinS` for version 2, width and height as
//! little-endian `u16`, aspect fields, a checksum), then 1-bit rows (1 = white). Version 1 stores the rows raw,
//! version 2 a table of compressed row lengths followed by the rows: `0 count value` repeats a byte, `n bytes` is a
//! literal.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "msp";
const HEADER: usize = 32;
const V1: &[u8; 4] = b"DanM";
const V2: &[u8; 4] = b"LinS";
const MIN_RUN: usize = 3;

fn unpack_row(packed: &[u8], width: usize, out: &mut Vec<u8>) {
    out.extend((0..width).map(|x| (packed[x / 8] >> (7 - x % 8)) & 1));
}

fn decompress_row(data: &[u8], stride: usize, row: &mut Vec<u8>) -> Result<()> {
    row.clear();
    let mut at = 0;
    while at < data.len() {
        let count = usize::from(data[at]);
        at += 1;
        if count == 0 {
            let pair = data
                .get(at..at + 2)
                .ok_or_else(|| Error::corrupt(CODEC, "truncated run"))?;
            let (run, value) = (usize::from(pair[0]), pair[1]);
            at += 2;
            row.resize(row.len() + run, value);
        } else {
            row.extend_from_slice(
                data.get(at..at + count)
                    .ok_or_else(|| Error::corrupt(CODEC, "truncated literal"))?,
            );
            at += count;
        }
        if row.len() > stride {
            return Err(Error::corrupt(CODEC, "row longer than the image"));
        }
    }
    if row.len() != stride {
        return Err(Error::corrupt(CODEC, "row shorter than the image"));
    }
    Ok(())
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if bytes.len() < HEADER {
        return Err(Error::corrupt(CODEC, "missing header"));
    }
    let compressed = match &bytes[..4] {
        magic if magic == V1 => false,
        magic if magic == V2 => true,
        _ => return Err(Error::corrupt(CODEC, "bad magic")),
    };
    let w = usize::from(u16::from_le_bytes([bytes[4], bytes[5]]));
    let h = usize::from(u16::from_le_bytes([bytes[6], bytes[7]]));
    if w == 0 || h == 0 {
        return Err(Error::corrupt(CODEC, "empty image"));
    }
    options.limits.check(w as u32, h as u32, 1, 1)?;
    let stride = w.div_ceil(8);
    let mut out = Vec::with_capacity(w * h);
    if compressed {
        let table = bytes
            .get(HEADER..HEADER + 2 * h)
            .ok_or_else(|| Error::corrupt(CODEC, "truncated length table"))?;
        let mut at = HEADER + 2 * h;
        let mut row = Vec::with_capacity(stride);
        for length in table.as_chunks::<2>().0 {
            let length = usize::from(u16::from_le_bytes([length[0], length[1]]));
            let data = bytes
                .get(at..at + length)
                .ok_or_else(|| Error::corrupt(CODEC, "truncated row"))?;
            decompress_row(data, stride, &mut row)?;
            unpack_row(&row, w, &mut out);
            at += length;
        }
    } else {
        let rows = bytes
            .get(HEADER..HEADER + stride * h)
            .ok_or_else(|| Error::corrupt(CODEC, "truncated data"))?;
        for row in rows.chunks_exact(stride) {
            unpack_row(row, w, &mut out);
        }
    }
    Image::new(w as u32, h as u32, 1, ColorType::Gray, Pixels::U8(out))
}

fn compress_row(row: &[u8], out: &mut Vec<u8>) {
    let mut literal_start = 0;
    let mut i = 0;
    let flush = |out: &mut Vec<u8>, from: usize, to: usize| {
        for chunk in row[from..to].chunks(255) {
            out.push(chunk.len() as u8);
            out.extend_from_slice(chunk);
        }
    };
    while i < row.len() {
        let run = row[i..].iter().take(255).take_while(|&&v| v == row[i]).count();
        if run >= MIN_RUN {
            flush(out, literal_start, i);
            out.extend_from_slice(&[0, run as u8, row[i]]);
            i += run;
            literal_start = i;
        } else {
            i += run;
        }
    }
    flush(out, literal_start, row.len());
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let (ColorType::Gray, 1, Pixels::U8(samples)) = (image.color(), image.bits(), image.pixels()) else {
        return Err(Error::unsupported(CODEC, "only 1-bit gray"));
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w > usize::from(u16::MAX) || h > usize::from(u16::MAX) {
        return Err(Error::unsupported(CODEC, "sides above 65535"));
    }
    let mut table = Vec::with_capacity(2 * h);
    let mut body = Vec::new();
    let mut packed = Vec::with_capacity(w.div_ceil(8));
    let mut compressed = Vec::new();
    for row in samples.chunks_exact(w) {
        packed.clear();
        packed.extend(
            row.chunks(8)
                .map(|c| c.iter().enumerate().fold(0u8, |a, (i, &v)| a | (v << (7 - i)))),
        );
        compressed.clear();
        compress_row(&packed, &mut compressed);
        let length = u16::try_from(compressed.len()).map_err(|_| Error::unsupported(CODEC, "row too long"))?;
        table.extend_from_slice(&length.to_le_bytes());
        body.extend_from_slice(&compressed);
    }
    let mut out = vec![0u8; HEADER];
    out[..4].copy_from_slice(V2);
    out[4..6].copy_from_slice(&(w as u16).to_le_bytes());
    out[6..8].copy_from_slice(&(h as u16).to_le_bytes());
    let checksum = out[..24]
        .as_chunks::<2>()
        .0
        .iter()
        .fold(0u16, |a, c| a ^ u16::from_le_bytes([c[0], c[1]]));
    out[24..26].copy_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(&table);
    out.extend_from_slice(&body);
    Ok(out)
}
