//! PNG scanlines in the file's own layout (palette indices, 1/2/4-bit samples, big-endian 16-bit) together with the
//! chunks before `IDAT`, for tools that repair or rewrite a PNG and must not change its colour model.
//! Decoding stops at the first damaged row and keeps what came before; encoding writes the rows back with the same chunks.

use super::{CODEC, SIGNATURE, adam7::passes, compress_rows, corrupt, crc32, filter, parse_header, write_chunk};
use crate::{Error, Result, prelude::*};

const IEND: [u8; 4] = *b"IEND";
const IDAT: [u8; 4] = *b"IDAT";
const IHDR: [u8; 4] = *b"IHDR";
/// Chunks that describe the pixel stream itself and are never copied from the source file to the output.
const NOT_COPIED: [[u8; 4]; 6] = [IHDR, IDAT, IEND, *b"acTL", *b"fcTL", *b"fdAT"];

/// The colour types of the PNG header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawColor {
    Gray,
    Rgb,
    Indexed,
    GrayAlpha,
    Rgba,
}

impl RawColor {
    /// The colour type of an `IHDR` colour type byte.
    pub fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0 => Self::Gray,
            2 => Self::Rgb,
            3 => Self::Indexed,
            4 => Self::GrayAlpha,
            6 => Self::Rgba,
            _ => return None,
        })
    }

    /// The value stored in the `IHDR` colour type byte.
    pub fn code(self) -> u8 {
        match self {
            Self::Gray => 0,
            Self::Rgb => 2,
            Self::Indexed => 3,
            Self::GrayAlpha => 4,
            Self::Rgba => 6,
        }
    }

    /// Samples per pixel.
    pub fn samples(self) -> usize {
        match self {
            Self::Gray | Self::Indexed => 1,
            Self::GrayAlpha => 2,
            Self::Rgb => 3,
            Self::Rgba => 4,
        }
    }

    /// Whether the header allows this bit depth for the colour type.
    pub fn allows_depth(self, depth: u8) -> bool {
        match self {
            Self::Gray => matches!(depth, 1 | 2 | 4 | 8 | 16),
            Self::Indexed => matches!(depth, 1 | 2 | 4 | 8),
            Self::Rgb | Self::GrayAlpha | Self::Rgba => matches!(depth, 8 | 16),
        }
    }
}

/// A chunk copied from before `IDAT` (`PLTE`, `tRNS`, `gAMA`, `iCCP`, text, ...), kept verbatim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawChunk {
    pub kind: [u8; 4],
    pub data: Vec<u8>,
}

/// How strictly [`decode_rows`] reads the file.
#[derive(Clone, Copy, Debug)]
pub struct RawOptions {
    /// Accept chunks with a wrong CRC, a wrong zlib checksum and a missing `IEND`; the pixel stream is still decoded
    /// only as far as it is valid.
    pub ignore_checksums: bool,
    /// The rows of the whole image may not need more bytes than this.
    pub max_bytes: u64,
}

impl Default for RawOptions {
    fn default() -> Self {
        Self {
            ignore_checksums: false,
            max_bytes: crate::Limits::default().max_bytes,
        }
    }
}

/// The scanlines of a PNG as stored, without the filter bytes.
#[derive(Clone, Debug)]
pub struct RawPng {
    pub width: u32,
    pub height: u32,
    pub bit_depth: u8,
    pub color: RawColor,
    pub interlaced: bool,
    /// Every chunk between `IHDR` and the first `IDAT`, in file order.
    pub chunks: Vec<RawChunk>,
    /// The unfiltered rows that decoded. For an interlaced file they come pass by pass, not in image order.
    pub rows: Vec<u8>,
    /// Number of rows in `rows`.
    pub rows_recovered: u32,
    /// Why decoding ended before every row (or, without `ignore_checksums`, before a clean end of the file).
    pub stopped_by: Option<String>,
}

impl RawPng {
    /// Bytes of one scanline of the full-width image.
    pub fn row_bytes(&self) -> usize {
        (self.width as usize * self.bits_per_pixel()).div_ceil(8)
    }

    fn bits_per_pixel(&self) -> usize {
        self.color.samples() * usize::from(self.bit_depth)
    }

    /// Every row decoded and, in the strict mode, the file is sound to its end.
    pub fn is_complete(&self) -> bool {
        self.stopped_by.is_none() && self.rows_recovered >= self.total_rows()
    }

    fn total_rows(&self) -> u32 {
        if self.interlaced {
            let plan = passes(true, self.width as usize, self.height as usize);
            plan.iter().map(|p| p.height as u32).sum()
        } else {
            self.height
        }
    }

    /// Writes the first `height` rows as a non-interlaced PNG with the chunks of the source file.
    pub fn encode(&self, height: u32) -> Result<Vec<u8>> {
        if self.interlaced {
            return Err(corrupt("rows of an interlaced image are in pass order"));
        }
        let stride = self.row_bytes();
        let rows = (height as usize)
            .checked_mul(stride)
            .and_then(|len| self.rows.get(..len))
            .ok_or_else(|| corrupt("fewer rows than the requested height"))?;
        let bpp = self.bits_per_pixel().div_ceil(8);
        let compressed = compress_rows(rows, height as usize, stride, bpp, super::DEFAULT);
        let mut header = Vec::with_capacity(13);
        header.extend_from_slice(&self.width.to_be_bytes());
        header.extend_from_slice(&height.to_be_bytes());
        header.extend_from_slice(&[self.bit_depth, self.color.code(), 0, 0, 0]);
        let mut out = Vec::with_capacity(compressed.len() + 128);
        out.extend_from_slice(SIGNATURE);
        write_chunk(&mut out, IHDR, &header);
        for chunk in self.chunks.iter().filter(|c| !NOT_COPIED.contains(&c.kind)) {
            write_chunk(&mut out, chunk.kind, &chunk.data);
        }
        write_chunk(&mut out, IDAT, &compressed);
        write_chunk(&mut out, IEND, &[]);
        Ok(out)
    }
}

struct Walk {
    header: Vec<u8>,
    chunks: Vec<RawChunk>,
    zdata: Vec<u8>,
    /// First problem met while reading chunks.
    problem: Option<String>,
    ended: bool,
}

fn walk(bytes: &[u8], ignore_checksums: bool) -> Result<Walk> {
    if !bytes.starts_with(SIGNATURE) {
        return Err(corrupt("bad signature").with_kind(crate::ErrorKind::BadHeader));
    }
    let mut walk = Walk {
        header: Vec::new(),
        chunks: Vec::new(),
        zdata: Vec::new(),
        problem: None,
        ended: false,
    };
    let mut at = SIGNATURE.len();
    let mut seen_idat = false;
    while let Some(head) = bytes.get(at..at + 8) {
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let kind = [head[4], head[5], head[6], head[7]];
        if walk.header.is_empty() && kind != IHDR {
            return Err(corrupt("IHDR is not first"));
        }
        let body_start = at + 8;
        let body_end = body_start.saturating_add(len).min(bytes.len());
        let body = &bytes[body_start..body_end];
        let complete = body.len() == len;
        let crc = bytes.get(body_end..body_end + 4).filter(|_| complete);
        if !complete || crc.is_none() {
            if kind == IDAT {
                walk.zdata.extend_from_slice(body);
            }
            walk.problem
                .get_or_insert_with(|| format!("{} is cut short", String::from_utf8_lossy(&kind)));
            break;
        }
        if let Some(crc) = crc
            && !ignore_checksums
            && u32::from_be_bytes([crc[0], crc[1], crc[2], crc[3]]) != crc32(&[&kind, body])
        {
            walk.problem = Some(format!("bad CRC in {}", String::from_utf8_lossy(&kind)));
            break;
        }
        match kind {
            IHDR if walk.header.is_empty() => walk.header = body.to_vec(),
            IDAT => {
                seen_idat = true;
                walk.zdata.extend_from_slice(body);
            }
            IEND => {
                walk.ended = true;
                break;
            }
            _ if !seen_idat => walk.chunks.push(RawChunk {
                kind,
                data: body.to_vec(),
            }),
            _ => {}
        }
        at = body_end + 4;
    }
    if walk.header.is_empty() {
        return Err(corrupt("no IHDR"));
    }
    if walk.zdata.is_empty() {
        return Err(corrupt("no image data"));
    }
    Ok(walk)
}

/// Everything a zlib stream yields before it breaks, and why it broke. A damaged stream keeps producing bytes for a
/// while, so only the bytes inflate really wrote are returned (`miniz_oxide` pads its partial output).
fn inflate_prefix(zdata: &[u8], expected: usize, ignore_checksums: bool) -> (Vec<u8>, Option<String>) {
    const SLACK: usize = 64;
    // An error discards what the failing call wrote, so a small window keeps the loss below one row of a typical image.
    const WINDOW: usize = 2048;
    let mut out = vec![0u8; expected + SLACK];
    let mut decoder = crate::fdeflate::Decompressor::new();
    let (mut consumed, mut produced) = (0, 0);
    let mut problem = None;
    while !decoder.is_done() {
        let limit = out.len().min(produced + WINDOW);
        match decoder.read(&zdata[consumed..], &mut out[..limit], produced, false) {
            Ok((used, made)) if used > 0 || made > 0 => {
                consumed += used;
                produced += made;
            }
            Ok(_) => {
                problem = Some("zlib stream is truncated".to_owned());
                break;
            }
            Err(e) => {
                if !(ignore_checksums && produced >= expected) {
                    problem = Some(format!("zlib: {e:?}"));
                }
                break;
            }
        }
        if produced >= expected && ignore_checksums {
            break;
        }
    }
    out.truncate(produced);
    (out, problem)
}

/// Reads as many rows as the file allows. Fails only when the header is unusable or the image is larger than
/// `options.max_bytes`.
pub fn decode_rows(bytes: &[u8], options: &RawOptions) -> Result<RawPng> {
    let walk = walk(bytes, options.ignore_checksums)?;
    let info = parse_header(&walk.header)?;
    let color = RawColor::from_code(info.kind).ok_or_else(|| corrupt("unknown colour type"))?;
    if color == RawColor::Indexed && !walk.chunks.iter().any(|c| c.kind == *b"PLTE") {
        return Err(corrupt("palette image without PLTE"));
    }
    let bits = info.bits_per_pixel();
    let (w, h) = (info.width as usize, info.height as usize);
    let plan = passes(info.interlaced, w, h);
    let stride_of = |width: usize| (width * bits).div_ceil(8);
    let expected: usize = plan.iter().map(|p| p.height * (1 + stride_of(p.width))).sum();
    if expected as u64 > options.max_bytes {
        return Err(Error::corrupt(CODEC, "image is larger than the byte limit"));
    }

    let mut problem = walk.problem;
    let (mut raw, inflate_problem) = inflate_prefix(&walk.zdata, expected, options.ignore_checksums);
    raw.truncate(expected);
    if problem.is_none() {
        problem = inflate_problem;
    }
    if !walk.ended && problem.is_none() && !options.ignore_checksums {
        problem = Some("IEND is missing".to_owned());
    }

    let bpp = bits.div_ceil(8);
    let mut rows = Vec::with_capacity(raw.len());
    let mut rows_recovered = 0u32;
    let mut offset = 0;
    'passes: for pass in &plan {
        let stride = stride_of(pass.width);
        let mut prev = vec![0u8; stride];
        for _ in 0..pass.height {
            let Some(line) = raw.get(offset..offset + 1 + stride) else {
                break 'passes;
            };
            let mut cur = line[1..].to_vec();
            if !filter::unfilter(line[0], bpp, &mut cur, &prev) {
                problem.get_or_insert_with(|| format!("unknown filter type {}", line[0]));
                break 'passes;
            }
            rows.extend_from_slice(&cur);
            prev = cur;
            rows_recovered += 1;
            offset += 1 + stride;
        }
    }

    let total: u32 = plan.iter().map(|p| p.height as u32).sum();
    let stopped_by = if rows_recovered < total {
        Some(problem.unwrap_or_else(|| "image data is truncated".to_owned()))
    } else if options.ignore_checksums {
        None
    } else {
        problem
    };
    Ok(RawPng {
        width: info.width,
        height: info.height,
        bit_depth: info.depth,
        color,
        interlaced: info.interlaced,
        chunks: walk.chunks,
        rows,
        rows_recovered,
        stopped_by,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(width: u32, height: u32) -> RawPng {
        let rows = (0..width * height * 3).map(|i| (i * 7 % 251) as u8).collect();
        RawPng {
            width,
            height,
            bit_depth: 8,
            color: RawColor::Rgb,
            interlaced: false,
            chunks: vec![RawChunk {
                kind: *b"gAMA",
                data: vec![0, 1, 0x86, 0xA0],
            }],
            rows,
            rows_recovered: height,
            stopped_by: None,
        }
    }

    #[test]
    fn rows_and_chunks_survive_a_round_trip() {
        let source = gradient(20, 30);
        let bytes = source.encode(30).unwrap();
        let decoded = decode_rows(&bytes, &RawOptions::default()).unwrap();
        assert!(decoded.is_complete());
        assert_eq!(decoded.rows, source.rows);
        assert_eq!(decoded.chunks, source.chunks);
    }

    #[test]
    fn a_cut_file_keeps_the_leading_rows() {
        let bytes = gradient(64, 200).encode(200).unwrap();
        let decoded = decode_rows(&bytes[..bytes.len() / 2], &RawOptions::default()).unwrap();
        assert!(!decoded.is_complete());
        assert!(decoded.rows_recovered > 0 && decoded.rows_recovered < 200);
        let want = gradient(64, 200).rows;
        let first = decoded.rows.iter().zip(&want).position(|(a, b)| a != b);
        assert_eq!(first, None, "rows {} of {}", decoded.rows_recovered, decoded.rows.len());
    }

    #[test]
    fn a_wrong_crc_fails_the_strict_read_only() {
        let mut bytes = gradient(8, 8).encode(8).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0xFF;
        assert!(!decode_rows(&bytes, &RawOptions::default()).unwrap().is_complete());
        let lenient = RawOptions {
            ignore_checksums: true,
            ..RawOptions::default()
        };
        assert!(decode_rows(&bytes, &lenient).unwrap().is_complete());
    }
}
