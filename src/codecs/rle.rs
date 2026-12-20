// Derived from DCMTK 3.6.9 `DcmRLEEncoder` (BSD-3-Clause, Copyright (C) 1994-2026 OFFIS e.V.). Text: LICENSE_THIRD_PARTY (dcmtk-COPYRIGHT.txt),
// details in LICENSE_THIRD_PARTY. This port was changed (Rust, own API) and is not endorsed by OFFIS.

//! DICOM RLE Lossless (PS3.5 Annex G). The encoder is a port of DCMTK 3.6.9 `DcmRLEEncoder` (dcrleenc.h, used
//! the way dcrlecce.cc does: one segment per byte plane, most significant first, runs restarted at every
//! row, segments padded to even length) and writes `dcmcrle`'s bytes exactly (checked by imagia-bench).
use crate::{ColorType, Error, Image, Result, prelude::*};

const CODEC: &str = "rle";

fn segments(image: &Image) -> Vec<Vec<u8>> {
    let bytes = if image.bits() <= 8 { 1 } else { 2 };
    let mut out = Vec::new();
    for plane in image.planes() {
        for b in (0..bytes).rev() {
            out.push(plane.iter().map(|&v| (v >> (8 * b)) as u8).collect());
        }
    }
    out
}

pub(crate) fn encode(image: &Image) -> Vec<u8> {
    let width = image.width() as usize;
    let segments = segments(image);
    let mut header = [0_u32; 16];
    header[0] = segments.len() as u32;
    let mut body = Vec::with_capacity(image.native_len());
    for (k, segment) in segments.iter().enumerate() {
        header[k + 1] = (64 + body.len()) as u32;
        for row in segment.chunks(width) {
            let mut packer = DcmtkPacker::new(&mut body);
            for &b in row {
                packer.add(b);
            }
            packer.flush();
        }
        if body.len() % 2 == 1 {
            body.push(0);
        }
    }
    let mut out: Vec<u8> = header.iter().flat_map(|v| v.to_le_bytes()).collect();
    out.extend_from_slice(&body);
    out
}

/// RLE carries no dimensions: they come from the DICOM header (Rows, Columns, Bits Stored, Samples per Pixel).
pub(crate) fn decode(stream: &[u8], width: u32, height: u32, bits: u8, color: ColorType) -> Result<Image> {
    if stream.len() < 64 {
        return Err(Error::corrupt(CODEC, "no RLE header").with_kind(crate::ErrorKind::BadHeader));
    }
    let header: Vec<usize> = stream[..64]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&b| u32::from_le_bytes(b) as usize)
        .collect();
    // Segments follow Bits Allocated, which may be above what Bits Stored needs (8 stored bits in 16-bit words).
    let channels = color.channels();
    let bytes = header[0] / channels;
    if !header[0].is_multiple_of(channels) || bytes == 0 || bytes > 4 || bytes < usize::from(bits).div_ceil(8) {
        return Err(Error::corrupt(
            CODEC,
            format!("{} segments for {channels} samples of {bits} bits", header[0]),
        ));
    }
    if bytes > 2 || bits > 16 {
        return Err(Error::unsupported(CODEC, "samples above 16 bits"));
    }
    let count = header[0];
    let pixels = width as usize * height as usize;
    let mut planes = vec![vec![0_u16; pixels]; color.channels()];
    for k in 0..count {
        let start = header[k + 1];
        let end = if k + 1 < count { header[k + 2] } else { stream.len() };
        if start > end || end > stream.len() {
            return Err(Error::corrupt(CODEC, "segment offsets"));
        }
        let segment = unpack(&stream[start..end], pixels)?;
        let (c, b) = (k / bytes, bytes - 1 - k % bytes);
        for (v, &byte) in planes[c].iter_mut().zip(&segment) {
            *v |= u16::from(byte) << (8 * b);
        }
    }
    let max = crate::max_value(bits);
    for plane in &mut planes {
        for v in plane.iter_mut() {
            *v &= max;
        }
    }
    Image::from_planes(width, height, bits, color, &planes)
}

/// DCMTK `DcmRLEEncoder::add` / `flush`, field for field.
struct DcmtkPacker<'a> {
    out: &'a mut Vec<u8>,
    buff: [u8; 132],
    prev: Option<u8>,
    pcount: usize,
    bindex: usize,
}

impl<'a> DcmtkPacker<'a> {
    fn new(out: &'a mut Vec<u8>) -> Self {
        Self {
            out,
            buff: [0; 132],
            prev: None,
            pcount: 0,
            bindex: 1,
        }
    }

    fn emit(&mut self, n: usize) {
        self.out.extend_from_slice(&self.buff[..n]);
    }

    fn replicate(&mut self, value: u8) {
        self.buff[1] = value;
        // For a count of 129..=255 DCMTK ends with "257 - 1" = 0, a one-byte literal run: still valid.
        let mut count = self.pcount as isize;
        while count > 0 {
            self.buff[0] = if count > 128 { 0x81 } else { (257 - count) as u8 };
            self.emit(2);
            count -= 128;
        }
        self.pcount = 0;
    }

    fn flush_full_literal(&mut self) {
        if self.bindex > 129 {
            self.buff[0] = 127;
            self.emit(129);
            self.bindex -= 128;
            if self.bindex > 1 {
                self.buff[1] = self.buff[129];
            }
            if self.bindex > 2 {
                self.buff[2] = self.buff[130];
            }
        }
    }

    fn add(&mut self, ch: u8) {
        if self.prev == Some(ch) {
            self.pcount += 1;
            return;
        }
        let prev = self.prev.unwrap_or(0);
        match self.pcount {
            0 => {}
            1 | 2 => {
                for _ in 0..self.pcount {
                    self.buff[self.bindex] = prev;
                    self.bindex += 1;
                }
            }
            _ => {
                if self.bindex > 1 {
                    self.buff[0] = (self.bindex - 2) as u8;
                    self.emit(self.bindex);
                }
                self.replicate(prev);
                self.buff[0] = 0;
                self.bindex = 1;
            }
        }
        self.flush_full_literal();
        self.prev = Some(ch);
        self.pcount = 1;
    }

    fn flush(mut self) {
        let prev = self.prev.unwrap_or(0);
        if self.pcount < 2 {
            for _ in 0..self.pcount {
                self.buff[self.bindex] = prev;
                self.bindex += 1;
            }
            self.pcount = 0;
        }
        self.flush_full_literal();
        if self.bindex > 1 {
            self.buff[0] = (self.bindex - 2) as u8;
            self.emit(self.bindex);
        }
        if self.pcount >= 2 {
            self.replicate(prev);
        }
    }
}

fn unpack(mut data: &[u8], len: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let (&n, rest) = data
            .split_first()
            .ok_or_else(|| Error::corrupt(CODEC, "segment too short").with_kind(crate::ErrorKind::Truncated))?;
        data = rest;
        match n {
            0..=127 => {
                let k = usize::from(n) + 1;
                if data.len() < k {
                    return Err(Error::corrupt(CODEC, "literal past the end").with_kind(crate::ErrorKind::Truncated));
                }
                out.extend_from_slice(&data[..k]);
                data = &data[k..];
            }
            128 => {}
            _ => {
                let (&v, rest) = data
                    .split_first()
                    .ok_or_else(|| Error::corrupt(CODEC, "run past the end").with_kind(crate::ErrorKind::Truncated))?;
                data = rest;
                out.resize(out.len() + 257 - usize::from(n), v);
            }
        }
    }
    if out.len() != len {
        return Err(Error::corrupt(
            CODEC,
            format!("segment decodes to {} bytes, {len} expected", out.len()),
        ));
    }
    Ok(out)
}
