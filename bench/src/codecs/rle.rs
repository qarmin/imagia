//! DICOM RLE Lossless (PS3.5 Annex G): one PackBits segment per byte plane, most significant byte first,
//! colour by component (R high, R low, G high, ...), runs restarted at every row.
//! `rle-rust` follows Annex G.3.1 (runs of 3 or more equal bytes replicate, the rest literal);
//! `rle-dcmtk-port` is a port of DCMTK 3.6.9 `DcmRLEEncoder` (dcrleenc.h), which also replicates a run of
//! two bytes when it ends a literal-free stretch.

use anyhow::{Result, anyhow, ensure};

use super::{Decoder, Encoder, Format, Lang, Library};
use crate::image::{Image, Shape};

pub const TS: &str = "1.2.840.10008.1.2.5";

const RUST: Library = Library {
    name: "rle (this repo)",
    version: "this repo",
    lang: Lang::Rust,
    safe: true,
};

const DCMTK_PORT: Library = Library {
    name: "rle (port of DCMTK dcrleenc.h)",
    version: "this repo",
    lang: Lang::Rust,
    safe: true,
};

const BACKEND: &str = "imgalifier (port of DCMTK dcrleenc.h)";

pub fn encoders() -> Vec<Box<dyn Encoder>> {
    vec![
        Box::new(super::imgalifier::ImgalifierEncoder {
            name: "imgalifier rle".into(),
            how: imgalifier::Encode::Rle,
            format: Format::Rle,
            ts: TS,
            backend: BACKEND,
            supports: |_| true,
        }),
        Box::new(Rle { dcmtk: false }),
    ]
}

pub fn decoders() -> Vec<Box<dyn Decoder>> {
    vec![
        Box::new(super::imgalifier::ImgalifierDecoder {
            format: Format::Rle,
            backend: BACKEND,
        }),
        Box::new(RleDecoder),
    ]
}

struct Rle {
    dcmtk: bool,
}

fn segments(image: &Image) -> Vec<Vec<u8>> {
    let s = image.shape;
    let planes = image.planes();
    let bytes = s.bytes_per_sample();
    let mut out = Vec::new();
    for plane in &planes {
        for b in (0..bytes).rev() {
            out.push(plane.iter().map(|&v| (v >> (8 * b)) as u8).collect());
        }
    }
    out
}

/// PackBits of one row; DICOM restarts runs at every row.
fn pack_row(row: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < row.len() {
        let mut run = 1;
        while i + run < row.len() && run < 128 && row[i + run] == row[i] {
            run += 1;
        }
        if run >= 3 {
            out.push((257 - run) as u8);
            out.push(row[i]);
            i += run;
            continue;
        }
        let start = i;
        while i < row.len() && i - start < 128 {
            if i + 2 < row.len() && row[i] == row[i + 1] && row[i] == row[i + 2] {
                break;
            }
            i += 1;
        }
        out.push((i - start - 1) as u8);
        out.extend_from_slice(&row[start..i]);
    }
}

pub fn encode(image: &Image, dcmtk: bool) -> Result<Vec<u8>> {
    let width = usize::from(image.shape.width);
    let segments = segments(image);
    ensure!(segments.len() <= 15, "{} segments", segments.len());
    let mut header = [0_u32; 16];
    header[0] = segments.len() as u32;
    let mut body = Vec::with_capacity(image.samples.len() * 2);
    for (k, segment) in segments.iter().enumerate() {
        header[k + 1] = u32::try_from(64 + body.len())?;
        for row in segment.chunks(width) {
            if dcmtk {
                let mut packer = DcmtkPacker::new(&mut body);
                for &b in row {
                    packer.add(b);
                }
                packer.flush();
            } else {
                pack_row(row, &mut body);
            }
        }
        if body.len() % 2 == 1 {
            body.push(0);
        }
    }
    let mut out: Vec<u8> = header.iter().flat_map(|v| v.to_le_bytes()).collect();
    out.extend_from_slice(&body);
    Ok(out)
}

impl Encoder for Rle {
    fn name(&self) -> String {
        if self.dcmtk {
            "rle-dcmtk-port".into()
        } else {
            "rle-rust".into()
        }
    }
    fn format(&self) -> Format {
        Format::Rle
    }
    fn transfer_syntax(&self) -> &'static str {
        TS
    }
    fn library(&self) -> Library {
        if self.dcmtk { DCMTK_PORT } else { RUST }
    }
    fn supports(&self, _shape: Shape) -> bool {
        true
    }
    fn encode(&self, image: &Image) -> Result<Vec<u8>> {
        encode(image, self.dcmtk)
    }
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
        let (&n, rest) = data.split_first().ok_or_else(|| anyhow!("segment too short"))?;
        data = rest;
        match n {
            0..=127 => {
                let k = usize::from(n) + 1;
                ensure!(data.len() >= k, "literal past the end");
                out.extend_from_slice(&data[..k]);
                data = &data[k..];
            }
            128 => {}
            _ => {
                let (&v, rest) = data.split_first().ok_or_else(|| anyhow!("run past the end"))?;
                data = rest;
                out.resize(out.len() + 257 - usize::from(n), v);
            }
        }
    }
    ensure!(
        out.len() == len,
        "segment decodes to {} bytes, {len} expected",
        out.len()
    );
    Ok(out)
}

struct RleDecoder;

impl Decoder for RleDecoder {
    fn name(&self) -> String {
        "rle-rust".into()
    }
    fn format(&self) -> Format {
        Format::Rle
    }
    fn library(&self) -> Library {
        RUST
    }
    fn supports(&self, _shape: Shape) -> bool {
        true
    }
    fn decode(&self, stream: &[u8], shape: Shape) -> Result<Image> {
        ensure!(stream.len() >= 64, "no RLE header");
        let header: Vec<usize> = stream[..64]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&b| u32::from_le_bytes(b) as usize)
            .collect();
        let bytes = shape.bytes_per_sample();
        let count = shape.components() * bytes;
        ensure!(header[0] == count, "{} segments, {count} expected", header[0]);
        let pixels = shape.pixels();
        let mut planes = vec![vec![0_u16; pixels]; shape.components()];
        for k in 0..count {
            let start = header[k + 1];
            let end = if k + 1 < count { header[k + 2] } else { stream.len() };
            ensure!(start <= end && end <= stream.len(), "segment offsets");
            let segment = unpack(&stream[start..end], pixels)?;
            let (c, b) = (k / bytes, bytes - 1 - k % bytes);
            for (v, &byte) in planes[c].iter_mut().zip(&segment) {
                *v |= u16::from(byte) << (8 * b);
            }
        }
        Image::from_planes(shape, &planes)
    }
}
