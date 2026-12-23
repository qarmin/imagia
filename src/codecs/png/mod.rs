//! PNG, own code: all colour types and bit depths, Adam7, `tRNS`, APNG frames; zlib comes from `miniz_oxide`.
//! Palette, low bit depths and `tRNS` are expanded (1/2/4-bit gray is scaled to 8 bits); 16-bit stays 16-bit. Images of
//! 9-15 bits are written as 16-bit with their values unchanged (they read back as 16-bit).

use crate::prelude::*;

mod deflate;
mod huffman;
mod optimal;
pub(crate) use deflate::Deflate;
mod filter;
pub(super) mod placed;
pub(crate) mod raw;
mod stream;
pub(crate) mod text;
#[cfg(feature = "fuzzing")]
pub use deflate::fuzz_parallel_deflate_roundtrip;
#[cfg(feature = "fuzzing")]
pub use filter::fuzz_filters_match_scalar;

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Pixels, Result, ops::BoxRows};

const CODEC: &str = "png";
const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

fn corrupt(m: impl core::fmt::Display) -> Error {
    Error::corrupt(CODEC, m)
}

/// Slicing-by-8 tables: `CRC_TABLES[k][b]` is the CRC of byte `b` followed by `k` zero bytes.
const CRC_TABLES: [[u32; 256]; 8] = {
    let mut tables = [[0u32; 256]; 8];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        tables[0][n] = c;
        n += 1;
    }
    let mut n = 0;
    while n < 256 {
        let mut k = 1;
        while k < 8 {
            let prev = tables[k - 1][n];
            tables[k][n] = tables[0][(prev & 0xFF) as usize] ^ (prev >> 8);
            k += 1;
        }
        n += 1;
    }
    tables
};

/// CRC-32 by carry-less multiplication (folding 64 bytes per step, the method of Intel's PCLMULQDQ white paper).
#[cfg(target_arch = "x86_64")]
mod clmul {
    use core::arch::x86_64::{
        __m128i, _mm_and_si128, _mm_clmulepi64_si128, _mm_cvtsi32_si128, _mm_extract_epi32, _mm_loadu_si128,
        _mm_set_epi32, _mm_set_epi64x, _mm_srli_si128, _mm_xor_si128,
    };

    const K1: i64 = 0x1_5444_2bd4;
    const K2: i64 = 0x1_c6e4_1596;
    const K3: i64 = 0x1_7519_97d0;
    const K4: i64 = 0x0_ccaa_009e;
    const K5: i64 = 0x1_63cd_6124;
    const P_X: i64 = 0x1_db71_0641;
    const U_PRIME: i64 = 0x1_f701_1641;

    pub(super) fn available() -> bool {
        crate::cpu::cpu_has!("pclmulqdq") && crate::cpu::cpu_has!("sse4.1")
    }

    /// Advances the checksum `crc` (finalised form) over the leading `data.len() / 16 * 16` bytes of `data`, which must
    /// hold at least 64; returns the new checksum and the number of bytes used. `available()` must be true.
    pub(super) fn update(crc: u32, data: &[u8]) -> (u32, usize) {
        // SAFETY: the caller checked `available()`, which covers the features enabled on `fold`.
        unsafe { fold(crc, data) }
    }

    #[target_feature(enable = "pclmulqdq", enable = "sse2", enable = "sse4.1")]
    fn reduce(a: __m128i, b: __m128i, keys: __m128i) -> __m128i {
        _mm_xor_si128(
            _mm_xor_si128(b, _mm_clmulepi64_si128(a, keys, 0x00)),
            _mm_clmulepi64_si128(a, keys, 0x11),
        )
    }

    #[target_feature(enable = "pclmulqdq", enable = "sse2", enable = "sse4.1")]
    fn fold(crc: u32, data: &[u8]) -> (u32, usize) {
        let (blocks, _) = data.as_chunks::<16>();
        // SAFETY: each block is 16 readable bytes.
        let get = |i: usize| unsafe { _mm_loadu_si128(blocks[i].as_ptr().cast()) };
        let mut x3 = _mm_xor_si128(get(0), _mm_cvtsi32_si128(!crc as i32));
        let (mut x2, mut x1, mut x0) = (get(1), get(2), get(3));
        let k1k2 = _mm_set_epi64x(K2, K1);
        let mut i = 4;
        while i + 4 <= blocks.len() {
            x3 = reduce(x3, get(i), k1k2);
            x2 = reduce(x2, get(i + 1), k1k2);
            x1 = reduce(x1, get(i + 2), k1k2);
            x0 = reduce(x0, get(i + 3), k1k2);
            i += 4;
        }
        let k3k4 = _mm_set_epi64x(K4, K3);
        let mut x = reduce(reduce(reduce(x3, x2, k3k4), x1, k3k4), x0, k3k4);
        while i < blocks.len() {
            x = reduce(x, get(i), k3k4);
            i += 1;
        }
        let low = _mm_set_epi32(0, 0, 0, !0);
        x = _mm_xor_si128(_mm_clmulepi64_si128(x, k3k4, 0x10), _mm_srli_si128(x, 8));
        x = _mm_xor_si128(
            _mm_clmulepi64_si128(_mm_and_si128(x, low), _mm_set_epi64x(0, K5), 0x00),
            _mm_srli_si128(x, 4),
        );
        let pu = _mm_set_epi64x(U_PRIME, P_X);
        let t1 = _mm_clmulepi64_si128(_mm_and_si128(x, low), pu, 0x10);
        let t2 = _mm_clmulepi64_si128(_mm_and_si128(t1, low), pu, 0x00);
        let c = _mm_extract_epi32(_mm_xor_si128(x, t2), 1) as u32;
        (!c, blocks.len() * 16)
    }
}

pub(super) fn crc32(parts: &[&[u8]]) -> u32 {
    let mut c = !0u32;
    for part in parts.iter().copied() {
        #[cfg(target_arch = "x86_64")]
        let part = if part.len() >= 64 && clmul::available() {
            let (crc, used) = clmul::update(!c, part);
            c = !crc;
            &part[used..]
        } else {
            part
        };
        let (blocks, remainder) = part.as_chunks::<8>();
        for block in blocks {
            let lo = u32::from_le_bytes([block[0], block[1], block[2], block[3]]) ^ c;
            let hi = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
            c = CRC_TABLES[7][(lo & 0xFF) as usize]
                ^ CRC_TABLES[6][((lo >> 8) & 0xFF) as usize]
                ^ CRC_TABLES[5][((lo >> 16) & 0xFF) as usize]
                ^ CRC_TABLES[4][(lo >> 24) as usize]
                ^ CRC_TABLES[3][(hi & 0xFF) as usize]
                ^ CRC_TABLES[2][((hi >> 8) & 0xFF) as usize]
                ^ CRC_TABLES[1][((hi >> 16) & 0xFF) as usize]
                ^ CRC_TABLES[0][(hi >> 24) as usize];
        }
        for &b in remainder {
            c = CRC_TABLES[0][((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8);
        }
    }
    !c
}

pub(crate) struct Chunks<'a> {
    bytes: &'a [u8],
    at: usize,
    lenient: bool,
}

impl<'a> Chunks<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Result<Self> {
        if !bytes.starts_with(SIGNATURE) {
            return Err(corrupt("bad signature").with_kind(crate::ErrorKind::BadHeader));
        }
        Ok(Self {
            bytes,
            at: 8,
            lenient: false,
        })
    }

    /// The type of the chunk `next` returns, from its header alone, so a reader can stop before a body that is cut.
    fn upcoming_kind(&self) -> Option<[u8; 4]> {
        self.bytes.get(self.at + 4..self.at + 8)?.try_into().ok()
    }

    pub(crate) fn lenient(mut self, lenient: bool) -> Self {
        self.lenient = lenient;
        self
    }

    /// The length stays inside the file and the next chunk header looks like one (or the file ends there).
    fn header_is_sound(&self, len: usize, kind: [u8; 4]) -> bool {
        if !kind.iter().all(u8::is_ascii_alphabetic) {
            return false;
        }
        let Some(end) = len.checked_add(self.at + 12).filter(|&end| end <= self.bytes.len()) else {
            return false;
        };
        end == self.bytes.len()
            || self
                .bytes
                .get(end + 4..end + 8)
                .is_some_and(|k| k.iter().all(u8::is_ascii_alphabetic))
    }

    /// First offset at or after `from` where a whole chunk with a valid CRC starts.
    fn find_chunk(&self, from: usize) -> Option<usize> {
        (from..self.bytes.len().saturating_sub(11)).find(|&p| {
            let len =
                u32::from_be_bytes([self.bytes[p], self.bytes[p + 1], self.bytes[p + 2], self.bytes[p + 3]]) as usize;
            let kind = &self.bytes[p + 4..p + 8];
            if !kind.iter().all(u8::is_ascii_alphabetic) {
                return false;
            }
            let Some(body) = crate::slices::part(self.bytes, p + 8, len) else {
                return false;
            };
            self.bytes
                .get(p + 8 + len..p + 12 + len)
                .is_some_and(|crc| u32::from_be_bytes([crc[0], crc[1], crc[2], crc[3]]) == crc32(&[kind, body]))
        })
    }
}

impl<'a> Iterator for Chunks<'a> {
    type Item = Result<([u8; 4], &'a [u8])>;

    fn next(&mut self) -> Option<Self::Item> {
        let head = self.bytes.get(self.at..self.at + 8)?;
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let kind = [head[4], head[5], head[6], head[7]];
        if self.lenient
            && !self.header_is_sound(len, kind)
            && let Some(next) = self.find_chunk(self.at + 4)
        {
            let start = self.at + 8;
            self.at = next;
            if kind.iter().all(u8::is_ascii_alphabetic) && next >= start + 4 {
                return Some(Ok((kind, &self.bytes[start..next - 4])));
            }
            return self.next();
        }
        let Some(body) = crate::slices::part(self.bytes, self.at + 8, len) else {
            if !self.lenient {
                return None;
            }
            let rest = &self.bytes[self.at + 8..];
            self.at = self.bytes.len();
            return Some(Ok((kind, rest)));
        };
        let Some(crc) = self.bytes.get(self.at + 8 + len..self.at + 12 + len) else {
            if !self.lenient {
                return None;
            }
            self.at = self.bytes.len();
            return Some(Ok((kind, body)));
        };
        self.at += 12 + len;
        let critical = kind[0] & 0x20 == 0;
        if critical && !self.lenient && u32::from_be_bytes([crc[0], crc[1], crc[2], crc[3]]) != crc32(&[&kind, body]) {
            return Some(Err(corrupt(format!("bad CRC in {}", String::from_utf8_lossy(&kind)))
                .with_kind(crate::ErrorKind::BadChecksum)));
        }
        Some(Ok((kind, body)))
    }
}

struct Info {
    width: u32,
    height: u32,
    depth: u8,
    kind: u8,
    interlaced: bool,
    palette: Vec<[u8; 3]>,
    trns: Vec<u8>,
}

impl Info {
    fn channels(&self) -> usize {
        match self.kind {
            0 | 3 => 1,
            4 => 2,
            2 => 3,
            _ => 4,
        }
    }

    fn bits_per_pixel(&self) -> usize {
        self.channels() * usize::from(self.depth)
    }

    /// Palette (with tRNS) or gray below 8 bits (no colour key) as an 8-bit lookup table: sample value to output channels.
    fn indexed_lut(&self) -> Option<Vec<[u8; 4]>> {
        match self.kind {
            3 => {
                let entries = 1usize << self.depth;
                Some(
                    (0..entries)
                        .map(|i| {
                            let [r, g, b] = self.palette.get(i).copied().unwrap_or([0; 3]);
                            [r, g, b, self.trns.get(i).copied().unwrap_or(255)]
                        })
                        .collect(),
                )
            }
            0 if self.depth < 8 && self.trns.len() < 2 => {
                let scale = 255 / ((1u16 << self.depth) - 1) as u8;
                Some((0..1u16 << self.depth).map(|i| [i as u8 * scale, 0, 0, 255]).collect())
            }
            _ => None,
        }
    }

    fn out_color(&self) -> ColorType {
        match self.kind {
            0 if self.trns.len() >= 2 => ColorType::GrayAlpha,
            0 => ColorType::Gray,
            2 if self.trns.len() >= 6 => ColorType::Rgba,
            3 if !self.trns.is_empty() => ColorType::Rgba,
            2 | 3 => ColorType::Rgb,
            4 => ColorType::GrayAlpha,
            _ => ColorType::Rgba,
        }
    }
}

struct AnimFrame {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    delay_num: u16,
    delay_den: u16,
    dispose: u8,
    blend: u8,
    uses_idat: bool,
    data: Vec<u8>,
}

struct Parsed {
    info: Info,
    idat: Vec<u8>,
    animation_frames: Option<u32>,
    frames: Vec<AnimFrame>,
}

fn parse_header(body: &[u8]) -> Result<Info> {
    if body.len() != 13 {
        return Err(corrupt("bad IHDR"));
    }
    let width = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
    let height = u32::from_be_bytes([body[4], body[5], body[6], body[7]]);
    let (depth, kind) = (body[8], body[9]);
    let valid = match kind {
        0 => matches!(depth, 1 | 2 | 4 | 8 | 16),
        3 => matches!(depth, 1 | 2 | 4 | 8),
        2 | 4 | 6 => matches!(depth, 8 | 16),
        _ => false,
    };
    if !valid {
        return Err(corrupt(format!("colour type {kind} with {depth} bits")));
    }
    if body[10] != 0 || body[11] != 0 || body[12] > 1 {
        return Err(corrupt("unknown compression, filter or interlace method"));
    }
    if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 {
        return Err(corrupt("bad dimensions"));
    }
    Ok(Info {
        width,
        height,
        depth,
        kind,
        interlaced: body[12] == 1,
        palette: Vec::new(),
        trns: Vec::new(),
    })
}

fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn parse(bytes: &[u8], with_frames: bool, options: &DecodeOptions) -> Result<Parsed> {
    let lenient = options.partial;
    let mut info: Option<Info> = None;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat = Vec::new();
    let mut seen_idat = false;
    let mut animation_frames = None;
    let mut frames: Vec<AnimFrame> = Vec::new();
    for chunk in Chunks::new(bytes)?.lenient(lenient) {
        let (kind, body) = chunk?;
        if info.is_none() && !seen_idat && &kind != b"IHDR" && !lenient {
            return Err(corrupt("IHDR is not first"));
        }
        match &kind {
            b"IHDR" => {
                if info.is_some() {
                    if lenient {
                        continue;
                    }
                    return Err(corrupt("second IHDR"));
                }
                match parse_header(body) {
                    Ok(header) => info = Some(header),
                    Err(_) if lenient => {}
                    Err(e) => return Err(e),
                }
            }
            b"PLTE" if !seen_idat => {
                if body.len() % 3 != 0 || body.len() > 768 {
                    return Err(corrupt("bad PLTE"));
                }
                palette = body.as_chunks::<3>().0.to_vec();
            }
            b"tRNS" if !seen_idat => trns = body.to_vec(),
            b"acTL" if with_frames && !seen_idat && body.len() == 8 => animation_frames = Some(be32(body, 0)),
            b"fcTL" if with_frames && body.len() == 26 => frames.push(AnimFrame {
                width: be32(body, 4),
                height: be32(body, 8),
                x: be32(body, 12),
                y: be32(body, 16),
                delay_num: u16::from_be_bytes([body[20], body[21]]),
                delay_den: u16::from_be_bytes([body[22], body[23]]),
                dispose: body[24],
                blend: body[25],
                uses_idat: !seen_idat,
                data: Vec::new(),
            }),
            b"IDAT" => {
                seen_idat = true;
                idat.extend_from_slice(body);
            }
            b"fdAT" if with_frames && body.len() >= 4 => {
                if let Some(frame) = frames.last_mut() {
                    frame.data.extend_from_slice(&body[4..]);
                }
            }
            b"IEND" => break,
            _ => {}
        }
    }
    if !seen_idat {
        return Err(corrupt(if info.is_some() { "no image data" } else { "no IHDR" }));
    }
    let info = match info {
        Some(info) => info,
        None if lenient => {
            guess_header(&idat, !palette.is_empty(), options.limits.max_bytes).ok_or_else(|| corrupt("no IHDR"))?
        }
        None => return Err(corrupt("no IHDR")),
    };
    let info = with_palette(info, palette, trns)?;
    Ok(Parsed {
        info,
        idat,
        animation_frames,
        frames,
    })
}

fn with_palette(mut info: Info, palette: Vec<[u8; 3]>, trns: Vec<u8>) -> Result<Info> {
    info.trns = match info.kind {
        3 => trns,
        0 if trns.len() >= 2 => trns[..2].to_vec(),
        2 if trns.len() >= 6 => trns[..6].to_vec(),
        _ => Vec::new(),
    };
    if info.kind != 3 && info.depth < 16 {
        let mask = (1u16 << info.depth) - 1;
        for key in info.trns.as_chunks_mut::<2>().0 {
            *key = (u16::from_be_bytes(*key) & mask).to_be_bytes();
        }
    }
    info.palette = palette;
    if info.kind == 3 && info.palette.is_empty() {
        return Err(corrupt("palette image without PLTE"));
    }
    Ok(info)
}

/// What [`decode`] gives (size, bits, colour after the expansion of palette, low depths and `tRNS`), read from the
/// chunks before the first `IDAT`; the image data itself may be cut.
pub(crate) fn info(bytes: &[u8]) -> Result<crate::Info> {
    let mut header: Option<Info> = None;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut chunks = Chunks::new(bytes)?;
    while chunks.upcoming_kind() != Some(*b"IDAT") {
        let Some(chunk) = chunks.next() else {
            return Err(corrupt(if header.is_some() { "no image data" } else { "no IHDR" }));
        };
        let (kind, body) = chunk?;
        match (&kind, header.is_some()) {
            (b"IHDR", false) => header = Some(parse_header(body)?),
            (b"IHDR", true) => return Err(corrupt("second IHDR")),
            (_, false) => return Err(corrupt("IHDR is not first")),
            (b"PLTE", true) => {
                if body.len() % 3 != 0 || body.len() > 768 {
                    return Err(corrupt("bad PLTE"));
                }
                palette = body.as_chunks::<3>().0.to_vec();
            }
            (b"tRNS", true) => trns = body.to_vec(),
            (b"IEND", true) => return Err(corrupt("no image data")),
            _ => {}
        }
    }
    let header = header.ok_or_else(|| corrupt("IHDR is not first"))?;
    let info = with_palette(header, palette, trns)?;
    Ok(crate::Info {
        format: crate::Format::Png,
        width: info.width,
        height: info.height,
        bits: if info.depth == 16 { 16 } else { 8 },
        channels: info.out_color().channels(),
    })
}

/// Header of a file whose IHDR is missing or damaged: 8-bit samples, the row length found by requiring a valid filter type at the start of every row.
fn guess_header(idat: &[u8], indexed: bool, max_bytes: u64) -> Option<Info> {
    const LIMIT: u64 = 1 << 27;
    /// Deflate spends at least two bits on a match of 258 bytes.
    const MAX_DEFLATE_RATIO: u64 = 1032;
    // twice the samples, since a row of one sample has a filter byte too
    let limit = (idat.len() as u64)
        .saturating_mul(MAX_DEFLATE_RATIO)
        .min(max_bytes.saturating_mul(2))
        .min(LIMIT);
    let data = match crate::codecs::inflate_zlib_with_limit(idat, limit as usize) {
        Ok(v) => v,
        Err(e) if !e.output.is_empty() => e.output,
        Err(_) => return None,
    };
    let kinds: &[(u8, usize)] = if indexed {
        &[(3, 1)]
    } else {
        &[(2, 3), (6, 4), (0, 1), (4, 2)]
    };
    let rows_valid = |stride: usize| data.iter().step_by(stride).all(|&f| f <= 4);
    let mut best: Option<(usize, usize, u8)> = None;
    for exact in [true, false] {
        for &(kind, bpp) in kinds {
            for width in 1..=data.len().saturating_sub(1).min(1 << 16) {
                let stride = 1 + width * bpp;
                if best.is_some_and(|(s, _, _)| s <= stride) || stride > data.len() {
                    continue;
                }
                if (data.len() % stride == 0 || !exact) && rows_valid(stride) {
                    best = Some((stride, width, kind));
                }
            }
        }
        if best.is_some() {
            break;
        }
    }
    let (stride, width, kind) = best?;
    let height = data.len().div_ceil(stride);
    Some(Info {
        width: width as u32,
        height: height as u32,
        depth: 8,
        kind,
        interlaced: false,
        palette: Vec::new(),
        trns: Vec::new(),
    })
}

const ADAM7: [(usize, usize, usize, usize); 7] = [
    (0, 0, 8, 8),
    (4, 0, 8, 8),
    (0, 4, 4, 8),
    (2, 0, 4, 4),
    (0, 2, 2, 4),
    (1, 0, 2, 2),
    (0, 1, 1, 2),
];

struct Pass {
    x0: usize,
    y0: usize,
    dx: usize,
    dy: usize,
    width: usize,
    height: usize,
}

fn passes(interlaced: bool, w: usize, h: usize) -> Vec<Pass> {
    if !interlaced {
        return vec![Pass {
            x0: 0,
            y0: 0,
            dx: 1,
            dy: 1,
            width: w,
            height: h,
        }];
    }
    ADAM7
        .iter()
        .map(|&(x0, y0, dx, dy)| Pass {
            x0,
            y0,
            dx,
            dy,
            width: (w + dx - 1 - x0.min(w + dx - 1)) / dx,
            height: (h + dy - 1 - y0.min(h + dy - 1)) / dy,
        })
        .filter(|p| p.width > 0 && p.height > 0)
        .collect()
}

fn read_samples(row: &[u8], depth: u8, out: &mut Vec<u16>, count: usize) {
    out.clear();
    match depth {
        8 => out.extend(row[..count].iter().map(|&b| u16::from(b))),
        16 => out.extend(
            row[..count * 2]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&p| u16::from_be_bytes(p)),
        ),
        _ => {
            let per_byte = 8 / usize::from(depth);
            let mask = (1u16 << depth) - 1;
            out.extend((0..count).map(|i| {
                let shift = 8 - usize::from(depth) * (i % per_byte + 1);
                u16::from(row[i / per_byte] >> shift) & mask
            }));
        }
    }
}

fn expand(info: &Info, samples: &[u16], out: &mut Vec<u16>) {
    out.clear();
    let opaque = if info.depth == 16 { 65535 } else { 255 };
    match info.kind {
        0 => {
            let scale = if info.depth < 8 {
                255 / ((1u16 << info.depth) - 1)
            } else {
                1
            };
            let key = (info.trns.len() >= 2).then(|| u16::from_be_bytes([info.trns[0], info.trns[1]]));
            for &s in samples {
                out.push(s * scale);
                if let Some(key) = key {
                    out.push(if s == key { 0 } else { opaque });
                }
            }
        }
        2 => {
            let key =
                (info.trns.len() >= 6).then(|| [0, 2, 4].map(|i| u16::from_be_bytes([info.trns[i], info.trns[i + 1]])));
            for px in samples.as_chunks::<3>().0 {
                out.extend_from_slice(px);
                if let Some(key) = key {
                    out.push(if *px == key { 0 } else { opaque });
                }
            }
        }
        3 => {
            let alpha = !info.trns.is_empty();
            for &s in samples {
                let i = usize::from(s);
                let rgb = info.palette.get(i).copied().unwrap_or([0; 3]);
                out.extend(rgb.map(u16::from));
                if alpha {
                    out.push(u16::from(info.trns.get(i).copied().unwrap_or(255)));
                }
            }
        }
        _ => out.extend_from_slice(samples),
    }
}

/// Maps the samples of one row (packed `depth` bits each) through `lut` into `OC` output channels.
fn indexed_row<const OC: usize>(depth: u8, cur: &[u8], lut: &[[u8; 4]], dst: &mut [u8]) {
    let mask = (1usize << depth) - 1;
    let per_byte = 8 / usize::from(depth);
    let mut pixels = dst.as_chunks_mut::<OC>().0.iter_mut();
    'bytes: for &byte in cur {
        for k in 0..per_byte {
            let Some(out) = pixels.next() else { break 'bytes };
            let shift = 8 - usize::from(depth) * (k + 1);
            let entry = lut[(usize::from(byte) >> shift) & mask];
            out.copy_from_slice(&entry[..OC]);
        }
    }
}

fn convert_indexed_row(oc: usize, depth: u8, cur: &[u8], lut: &[[u8; 4]], dst: &mut [u8]) {
    match oc {
        1 => indexed_row::<1>(depth, cur, lut, dst),
        3 => indexed_row::<3>(depth, cur, lut, dst),
        _ => indexed_row::<4>(depth, cur, lut, dst),
    }
}

/// One unfiltered row of a non-interlaced image into its output row (`dst8` or `dst16`, the other is empty).
fn store_row(
    info: &Info,
    cur: &[u8],
    direct: bool,
    lut: Option<&[[u8; 4]]>,
    dst8: &mut [u8],
    dst16: &mut [u16],
    scratch: &mut (Vec<u16>, Vec<u16>),
) {
    let oc = if dst8.is_empty() { dst16.len() } else { dst8.len() };
    let width = oc / info.out_color().channels();
    if direct {
        if dst8.is_empty() {
            for (d, p) in dst16.iter_mut().zip(cur.as_chunks::<2>().0) {
                *d = u16::from_be_bytes(*p);
            }
        } else {
            dst8.copy_from_slice(&cur[..oc]);
        }
        return;
    }
    if let (Some(lut), false) = (lut, dst8.is_empty()) {
        convert_indexed_row(oc / width, info.depth, cur, lut, dst8);
        return;
    }
    let (samples, converted) = scratch;
    read_samples(cur, info.depth, samples, width * info.channels());
    expand(info, samples, converted);
    if dst8.is_empty() {
        dst16.copy_from_slice(&converted[..oc]);
    } else {
        for (d, &s) in dst8.iter_mut().zip(converted.iter()) {
            *d = s as u8;
        }
    }
}

/// Unfilters every row of one pass (`height` rows of a filter byte and `stride` bytes); false for an unknown filter.
fn unfilter_pass(pass: &mut [u8], bpp: usize, stride: usize, height: usize) -> bool {
    let zeros = vec![0u8; stride];
    for j in 0..height {
        let start = j * (1 + stride);
        let (head, tail) = pass.split_at_mut(start + 1);
        let kind = head[start];
        let prev = if j == 0 {
            &zeros[..]
        } else {
            &head[start - stride..start]
        };
        if !filter::unfilter(kind, bpp, &mut tail[..stride], prev) {
            return false;
        }
    }
    true
}

/// Scatters the unfiltered rows of every Adam7 pass that land in the output rows of one band into `dst8` or `dst16`
/// (the band starting at row `y_start`, the other slice is empty).
fn scatter_band(
    info: &Info,
    raw: &[u8],
    plan: &[Pass],
    width: usize,
    y_start: usize,
    dst8: &mut [u8],
    dst16: &mut [u16],
) {
    let oc = info.out_color().channels();
    let wide = dst8.is_empty();
    let rows = if wide { dst16.len() } else { dst8.len() } / (width * oc);
    let y_end = y_start + rows;
    let direct = info.depth >= 8 && info.kind != 3 && oc == info.channels();
    let bits = info.bits_per_pixel();
    let (mut samples, mut converted) = (Vec::new(), Vec::new());
    let mut offset = 0;
    for pass in plan {
        let stride = (pass.width * bits).div_ceil(8);
        let first = if y_start > pass.y0 {
            (y_start - pass.y0).div_ceil(pass.dy)
        } else {
            0
        };
        for j in first..pass.height {
            let y = pass.y0 + j * pass.dy;
            if y >= y_end {
                break;
            }
            let start = offset + j * (1 + stride) + 1;
            let cur = &raw[start..start + stride];
            let row_base = (y - y_start) * width;
            if direct && pass.dx == 1 {
                let dst = (row_base + pass.x0) * oc;
                let count = pass.width * oc;
                if wide {
                    for (d, p) in dst16[dst..dst + count].iter_mut().zip(cur.as_chunks::<2>().0) {
                        *d = u16::from_be_bytes(*p);
                    }
                } else {
                    dst8[dst..dst + count].copy_from_slice(&cur[..count]);
                }
                continue;
            }
            read_samples(cur, info.depth, &mut samples, pass.width * info.channels());
            expand(info, &samples, &mut converted);
            for (i, px) in converted.chunks_exact(oc).enumerate() {
                let dst = (row_base + pass.x0 + i * pass.dx) * oc;
                if wide {
                    dst16[dst..dst + oc].copy_from_slice(px);
                } else {
                    for (d, &s) in dst8[dst..dst + oc].iter_mut().zip(px) {
                        *d = s as u8;
                    }
                }
            }
        }
        offset += pass.height * (1 + stride);
    }
}

/// Adam7 passes are independent of each other, so they are unfiltered side by side.
fn unfilter_passes_parallel(raw: &mut [u8], plan: &[Pass], bits: usize, threads: usize) -> Result<()> {
    let stride_of = |width: usize| (width * bits).div_ceil(8);
    let bpp = bits.div_ceil(8);
    let mut rest = raw;
    let mut cells = Vec::with_capacity(plan.len());
    for pass in plan {
        let stride = stride_of(pass.width);
        let (head, tail) = core::mem::take(&mut rest).split_at_mut(pass.height * (1 + stride));
        rest = tail;
        cells.push((crate::sync::Mutex::new(head), stride, pass.height));
    }
    let ok = crate::threading::map_parallel(&cells, threads, |(cell, stride, height)| {
        let mut guard = cell.lock();
        unfilter_pass(&mut guard, bpp, *stride, *height)
    });
    if ok.iter().all(|&ok| ok) {
        Ok(())
    } else {
        Err(corrupt("unknown filter"))
    }
}

/// Non-interlaced decode: the inverse filters run serially (every row needs the one above), the conversion of the
/// rows to output samples is split in bands over `threads`.
fn convert_banded(info: &Info, raw: &mut [u8], size: (usize, usize), threads: usize) -> Result<Pixels> {
    let (wu, hu) = size;
    let color = info.out_color();
    let oc = color.channels();
    let wide = info.depth == 16;
    let stride = (wu * info.bits_per_pixel()).div_ceil(8);
    let bpp = info.bits_per_pixel().div_ceil(8);
    let direct = info.depth >= 8 && info.kind != 3 && oc == info.channels();
    let lut = info.indexed_lut();
    let zeros = vec![0u8; stride];
    for j in 0..hu {
        let start = j * (1 + stride);
        let (head, tail) = raw.split_at_mut(start + 1);
        let kind = head[start];
        let prev = if j == 0 {
            &zeros[..]
        } else {
            &head[start - stride..start]
        };
        if !filter::unfilter(kind, bpp, &mut tail[..stride], prev) {
            return Err(corrupt(format!("unknown filter {kind}")));
        }
    }
    let raw: &[u8] = raw;
    let rows = crate::threading::rows_per_band(hu, threads);
    let row_len = wu * oc;
    let source = |y: usize| &raw[y * (1 + stride) + 1..(y + 1) * (1 + stride)];
    if wide {
        let mut out = vec![0u16; row_len * hu];
        crate::threading::for_each_chunk_mut(&mut out, rows * row_len, threads, |n, band| {
            let mut scratch = (Vec::new(), Vec::new());
            for (r, dst) in band.chunks_mut(row_len).enumerate() {
                store_row(
                    info,
                    source(n * rows + r),
                    direct,
                    lut.as_deref(),
                    &mut [],
                    dst,
                    &mut scratch,
                );
            }
        });
        Ok(Pixels::U16(out))
    } else {
        let mut out = vec![0u8; row_len * hu];
        crate::threading::for_each_chunk_mut(&mut out, rows * row_len, threads, |n, band| {
            let mut scratch = (Vec::new(), Vec::new());
            for (r, dst) in band.chunks_mut(row_len).enumerate() {
                store_row(
                    info,
                    source(n * rows + r),
                    direct,
                    lut.as_deref(),
                    dst,
                    &mut [],
                    &mut scratch,
                );
            }
        });
        Ok(Pixels::U8(out))
    }
}

/// Single-threaded non-interlaced decode of a well-formed stream; `None` for anything irregular (damaged or short
/// data, unknown filter, trailing data) so that the caller's whole-image path decides what to return.
fn decode_streaming(info: &Info, size: (usize, usize), zdata: &[u8]) -> Option<Pixels> {
    let (wu, hu) = size;
    let row_len = wu * info.out_color().channels();
    if info.depth == 16 {
        let mut out = vec![0u16; row_len * hu];
        let mut rows = out.chunks_exact_mut(row_len.max(1));
        stream_rows(info, size, zdata, |_, store| {
            store(&mut [], rows.next().unwrap_or_default());
        })?;
        Some(Pixels::U16(out))
    } else {
        let mut out = vec![0u8; row_len * hu];
        let mut rows = out.chunks_exact_mut(row_len.max(1));
        stream_rows(info, size, zdata, |_, store| {
            store(rows.next().unwrap_or_default(), &mut []);
        })?;
        Some(Pixels::U8(out))
    }
}

/// [`decode_streaming`] averaging `factor` x `factor` blocks as the rows come, without the full-size picture.
fn decode_streaming_boxed(info: &Info, size: (usize, usize), zdata: &[u8], factor: usize) -> Option<Pixels> {
    let (wu, hu) = size;
    let oc = info.out_color().channels();
    let row_len = wu * oc;
    if info.depth == 16 {
        let (mut boxed, mut row) = (BoxRows::new((wu, hu, oc), factor), vec![0u16; row_len]);
        stream_rows(info, size, zdata, |_, store| {
            store(&mut [], &mut row);
            boxed.push(&row);
        })?;
        Some(Pixels::U16(boxed.finish()))
    } else {
        let (mut boxed, mut row) = (BoxRows::new((wu, hu, oc), factor), vec![0u8; row_len]);
        let as_stored = info.depth == 8 && info.kind != 3 && oc == info.channels();
        stream_rows(info, size, zdata, |raw, store| {
            if as_stored {
                boxed.push(raw);
            } else {
                store(&mut row, &mut []);
                boxed.push(&row);
            }
        })?;
        Some(Pixels::U8(boxed.finish()))
    }
}

/// Inflates and unfilters the rows one by one; `each` gets the unfiltered row and a function that writes it into an
/// 8-bit or a 16-bit destination.
fn stream_rows(
    info: &Info,
    (wu, hu): (usize, usize),
    zdata: &[u8],
    mut each: impl FnMut(&[u8], &mut dyn FnMut(&mut [u8], &mut [u16])),
) -> Option<()> {
    let stride = (wu * info.bits_per_pixel()).div_ceil(8);
    let bpp = info.bits_per_pixel().div_ceil(8);
    let direct = info.depth >= 8 && info.kind != 3 && info.out_color().channels() == info.channels();
    let lut = info.indexed_lut();
    let mut rows = stream::RowStream::new(zdata, 1 + stride);
    let mut cur = vec![0u8; stride];
    let mut prev = vec![0u8; stride];
    let mut scratch = (Vec::new(), Vec::new());
    for _ in 0..hu {
        let row = rows.next_row()?;
        cur.copy_from_slice(&row[1..]);
        if !filter::unfilter(row[0], bpp, &mut cur, &prev) {
            return None;
        }
        each(&cur, &mut |dst8, dst16| {
            store_row(info, &cur, direct, lut.as_deref(), dst8, dst16, &mut scratch);
        });
        core::mem::swap(&mut cur, &mut prev);
    }
    rows.finish().then_some(())
}

fn decode_pixels(info: &Info, w: u32, h: u32, zdata: &[u8], options: &DecodeOptions) -> Result<(ColorType, Pixels)> {
    let (wu, hu) = (w as usize, h as usize);
    let color = info.out_color();
    let wide = info.depth == 16;
    options.limits.check(w, h, color.channels(), if wide { 2 } else { 1 })?;
    let bits = info.bits_per_pixel();
    let stride_of = |width: usize| (width * bits).div_ceil(8);
    let plan = passes(info.interlaced, wu, hu);
    let expected: usize = plan.iter().map(|p| p.height * (1 + stride_of(p.width))).sum();
    let oc = color.channels();
    let banded_threads = crate::threading::resolve(options.threads);
    // 8-bit samples that are copied as they are gain nothing from bands, the streaming decode is faster
    let copies_only = info.depth == 8 && info.kind != 3 && oc == info.channels();
    let parallel = banded_threads > 1
        && (plan.len() > 1 || !copies_only)
        && wu * hu * oc * (1 + usize::from(wide)) >= crate::threading::MIN_PARALLEL_BYTES;
    if plan.len() == 1
        && !options.partial
        && !parallel
        && let Some(pixels) = decode_streaming(info, (wu, hu), zdata)
    {
        return Ok((color, pixels));
    }
    let mut raw = match crate::codecs::inflate_zlib_with_limit(zdata, expected) {
        Ok(v) => v,
        Err(e) if e.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput => e.output,
        Err(e) if options.partial && !e.output.is_empty() => e.output,
        Err(e) => {
            return Err(corrupt(format!("zlib: {:?}", e.status)).with_kind(crate::codecs::zlib_error_kind(e.status)));
        }
    };
    if raw.len() < expected {
        if !options.partial {
            return Err(corrupt("image data is truncated").with_kind(crate::ErrorKind::Truncated));
        }
        if plan.len() == 1 {
            crate::report::record_rows(raw.len() / (1 + stride_of(wu)), hu);
        }
        raw.resize(expected, 0);
    }
    raw.truncate(expected);

    if plan.len() == 1 && !options.partial && parallel {
        return convert_banded(info, &mut raw, (wu, hu), banded_threads).map(|pixels| (color, pixels));
    }
    let unfiltered = plan.len() > 1 && !options.partial && parallel;
    if unfiltered {
        unfilter_passes_parallel(&mut raw, &plan, bits, banded_threads)?;
        let rows = crate::threading::rows_per_band(hu, banded_threads);
        let row_len = wu * oc;
        let raw: &[u8] = &raw;
        if wide {
            let mut out = vec![0u16; row_len * hu];
            crate::threading::for_each_chunk_mut(&mut out, rows * row_len, banded_threads, |n, band| {
                scatter_band(info, raw, &plan, wu, n * rows, &mut [], band);
            });
            return Ok((color, Pixels::U16(out)));
        }
        let mut out = vec![0u8; row_len * hu];
        crate::threading::for_each_chunk_mut(&mut out, rows * row_len, banded_threads, |n, band| {
            scatter_band(info, raw, &plan, wu, n * rows, band, &mut []);
        });
        return Ok((color, Pixels::U8(out)));
    }
    let mut out8 = if wide { Vec::new() } else { vec![0u8; wu * hu * oc] };
    let mut out16 = if wide { vec![0u16; wu * hu * oc] } else { Vec::new() };
    let direct = info.depth >= 8 && info.kind != 3 && oc == info.channels();
    let bpp = bits.div_ceil(8);
    let lut = info.indexed_lut();
    let (mut samples, mut converted) = (Vec::new(), Vec::new());
    let mut offset = 0;
    for pass in &plan {
        let stride = stride_of(pass.width);
        let zeros = vec![0u8; stride];
        for j in 0..pass.height {
            let start = offset + j * (1 + stride);
            let (head, tail) = raw.split_at_mut(start + 1);
            let kind = head[start];
            let prev = if j == 0 {
                &zeros[..]
            } else {
                &head[start - stride..start]
            };
            let cur = &mut tail[..stride];
            if !filter::unfilter(kind, bpp, cur, prev) && !options.partial {
                return Err(corrupt(format!("unknown filter {kind}")));
            }
            // The row stays as stored (filter None) and the rows below are decoded from it.
            let y = pass.y0 + j * pass.dy;
            let row_base = y * wu;
            if direct && pass.dx == 1 {
                let dst = (row_base + pass.x0) * oc;
                let count = pass.width * oc;
                if wide {
                    for (d, p) in out16[dst..dst + count].iter_mut().zip(cur.as_chunks::<2>().0) {
                        *d = u16::from_be_bytes(*p);
                    }
                } else {
                    out8[dst..dst + count].copy_from_slice(&cur[..count]);
                }
                continue;
            }
            if let (Some(lut), false, 1) = (&lut, wide, pass.dx) {
                let dst = (row_base + pass.x0) * oc;
                convert_indexed_row(oc, info.depth, cur, lut, &mut out8[dst..dst + pass.width * oc]);
                continue;
            }
            read_samples(cur, info.depth, &mut samples, pass.width * info.channels());
            expand(info, &samples, &mut converted);
            for (i, px) in converted.chunks_exact(oc).enumerate() {
                let dst = (row_base + pass.x0 + i * pass.dx) * oc;
                if wide {
                    out16[dst..dst + oc].copy_from_slice(px);
                } else {
                    for (d, &s) in out8[dst..dst + oc].iter_mut().zip(px) {
                        *d = s as u8;
                    }
                }
            }
        }
        offset += pass.height * (1 + stride);
    }
    Ok((color, if wide { Pixels::U16(out16) } else { Pixels::U8(out8) }))
}

/// The image and whether `options.scale` is already applied: a non-interlaced well-formed picture is averaged in
/// blocks while it is decoded, so a scaled decode never holds the full size.
pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<(Image, bool)> {
    let parsed = parse(bytes, false, options)?;
    let info = &parsed.info;
    let bits = if info.depth == 16 { 16 } else { 8 };
    let color = info.out_color();
    if let Some(factor) = options.scale.integer_factor().filter(|&f| f > 1)
        && !info.interlaced
        && !options.partial
    {
        options
            .limits
            .check(info.width, info.height, color.channels(), usize::from(bits / 8))?;
        let size = (info.width as usize, info.height as usize);
        if let Some(pixels) = decode_streaming_boxed(info, size, &parsed.idat, factor as usize) {
            let side = |s: u32| s.div_ceil(factor);
            return Ok((
                Image::new(side(info.width), side(info.height), bits, color, pixels)?,
                true,
            ));
        }
    }
    let (color, pixels) = decode_pixels(info, info.width, info.height, &parsed.idat, options)?;
    Ok((Image::new(info.width, info.height, bits, color, pixels)?, false))
}

fn rgba8(color: ColorType, pixels: &Pixels, index: usize) -> [u8; 4] {
    let ch = color.channels();
    let s = |c: usize| match pixels {
        Pixels::U8(v) => v[index * ch + c],
        Pixels::U16(v) => (v[index * ch + c] >> 8) as u8,
    };
    match color {
        ColorType::Gray => [s(0), s(0), s(0), 255],
        ColorType::GrayAlpha => [s(0), s(0), s(0), s(1)],
        ColorType::Rgb => [s(0), s(1), s(2), 255],
        ColorType::Rgba | ColorType::Cmyk => [s(0), s(1), s(2), s(3)],
    }
}

/// APNG frames composed onto the canvas as 8-bit RGBA, one per call (the default image is skipped when it is not part
/// of the animation); a PNG without animation gives its image as the only frame. A file that breaks after the first
/// frame ends the iteration without an error.
pub(crate) struct Frames {
    info: Info,
    idat: Vec<u8>,
    options: DecodeOptions,
    pending: alloc::vec::IntoIter<AnimFrame>,
    canvas: Vec<u8>,
    still: Option<crate::Frame>,
    produced: usize,
    done: bool,
}

impl Frames {
    pub(crate) fn open(bytes: &[u8], options: &DecodeOptions) -> Result<Self> {
        let mut parsed = parse(bytes, true, options)?;
        let (w, h) = (parsed.info.width as usize, parsed.info.height as usize);
        let mut still = None;
        let mut pending = Vec::new();
        let count = parsed.animation_frames.unwrap_or(0) as usize;
        if count == 0 || parsed.frames.is_empty() {
            let (color, pixels) = decode_pixels(
                &parsed.info,
                parsed.info.width,
                parsed.info.height,
                &parsed.idat,
                options,
            )?;
            let bits = if parsed.info.depth == 16 { 16 } else { 8 };
            let image = Image::new(parsed.info.width, parsed.info.height, bits, color, pixels)?;
            still = Some(crate::Frame { image, delay_ms: 0 });
        } else {
            options.limits.check(w as u32, h as u32, 4, 1)?;
            pending = core::mem::take(&mut parsed.frames);
            pending.truncate(count);
        }
        let canvas = if still.is_some() {
            Vec::new()
        } else {
            vec![0u8; w * h * 4]
        };
        Ok(Self {
            info: parsed.info,
            idat: parsed.idat,
            options: *options,
            pending: pending.into_iter(),
            canvas,
            still,
            produced: 0,
            done: false,
        })
    }

    pub(crate) fn frame_bytes(&self) -> u64 {
        u64::from(self.info.width) * u64::from(self.info.height) * 4
    }

    fn compose(&mut self, frame: &AnimFrame) -> Result<crate::Frame> {
        let (w, h) = (self.info.width as usize, self.info.height as usize);
        let data = if frame.uses_idat { &self.idat } else { &frame.data };
        let (fx, fy, fw, fh) = (
            frame.x as usize,
            frame.y as usize,
            frame.width as usize,
            frame.height as usize,
        );
        if fw == 0 || fh == 0 || fx.saturating_add(fw) > w || fy.saturating_add(fh) > h {
            return Err(corrupt("frame outside the canvas"));
        }
        let (color, pixels) = decode_pixels(&self.info, fw as u32, fh as u32, data, &self.options)?;
        let before = (frame.dispose == 2).then(|| self.canvas.clone());
        for y in 0..fh {
            for x in 0..fw {
                let rgba = rgba8(color, &pixels, y * fw + x);
                let dst = &mut self.canvas[((fy + y) * w + fx + x) * 4..][..4];
                if frame.blend == 0 || rgba[3] == 255 {
                    dst.copy_from_slice(&rgba);
                } else if rgba[3] != 0 {
                    let a = u32::from(rgba[3]);
                    let b = u32::from(dst[3]);
                    let out_a = a * 255 + b * (255 - a);
                    for c in 0..3 {
                        let top = u32::from(rgba[c]) * a * 255;
                        let bottom = u32::from(dst[c]) * b * (255 - a);
                        dst[c] = ((top + bottom + out_a / 2) / out_a.max(1)) as u8;
                    }
                    dst[3] = ((out_a + 127) / 255) as u8;
                }
            }
        }
        let den = if frame.delay_den == 0 {
            100
        } else {
            u32::from(frame.delay_den)
        };
        let composed = crate::Frame {
            image: Image::from_u8(w as u32, h as u32, ColorType::Rgba, self.canvas.clone())?,
            delay_ms: u32::from(frame.delay_num) * 1000 / den,
        };
        match frame.dispose {
            1 => {
                for y in fy..fy + fh {
                    self.canvas[(y * w + fx) * 4..(y * w + fx + fw) * 4].fill(0);
                }
            }
            2 => {
                if let Some(before) = before {
                    self.canvas = before;
                }
            }
            _ => {}
        }
        Ok(composed)
    }
}

impl Iterator for Frames {
    type Item = Result<crate::Frame>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        if let Some(frame) = self.still.take() {
            self.done = true;
            return Some(Ok(frame));
        }
        let Some(frame) = self.pending.next() else {
            self.done = true;
            return None;
        };
        match crate::error::guard("png", || self.compose(&frame)) {
            Ok(frame) => {
                self.produced += 1;
                Some(Ok(frame))
            }
            Err(e) => {
                self.done = true;
                (self.produced == 0).then_some(Err(e))
            }
        }
    }
}

/// All frames of an APNG; see [`Frames`].
pub(crate) fn decode_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::Frame>> {
    let frames = Frames::open(bytes, options)?;
    let frame_bytes = frames.frame_bytes();
    let mut out = Vec::new();
    for frame in frames {
        out.push(frame?);
        crate::animation::check_total(out.len(), frame_bytes, options)?;
    }
    Ok(out)
}

fn write_chunk(out: &mut Vec<u8>, kind: [u8; 4], body: &[u8]) {
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    out.extend_from_slice(&crc32(&[&kind, body]).to_be_bytes());
}

/// Puts iCCP, eXIf and an XMP iTXt chunk right after IHDR, replacing chunks of those kinds already in the file.
pub(crate) fn embed_metadata(bytes: &[u8], meta: &crate::Metadata) -> Result<Vec<u8>> {
    if !bytes.starts_with(SIGNATURE) {
        return Err(corrupt("missing signature").with_kind(crate::ErrorKind::BadHeader));
    }
    let mut out = SIGNATURE.to_vec();
    let mut at = 8;
    let mut inserted = false;
    while let Some(head) = bytes.get(at..at + 8) {
        let len = be32(bytes, at) as usize;
        let end = at + 12 + len;
        let chunk = bytes
            .get(at..end)
            .ok_or_else(|| corrupt("truncated chunk").with_kind(crate::ErrorKind::Truncated))?;
        let kind: [u8; 4] = [head[4], head[5], head[6], head[7]];
        let body = &chunk[8..8 + len];
        let replaced = (meta.icc.is_some() && &kind == b"iCCP")
            || (meta.exif.is_some() && &kind == b"eXIf")
            || (meta.cicp.is_some() && &kind == b"cICP")
            || (meta.xmp.is_some() && &kind == b"iTXt" && body.starts_with(b"XML:com.adobe.xmp\0"))
            || (meta.iptc.is_some()
                && matches!(&kind, b"tEXt" | b"zTXt" | b"iTXt")
                && crate::meta::png_is_iptc_text(body));
        if !replaced {
            out.extend_from_slice(chunk);
        }
        at = end;
        if &kind == b"IHDR" && !inserted {
            inserted = true;
            if let Some(icc) = &meta.icc {
                let mut body = b"ICC\0\0".to_vec();
                body.extend_from_slice(&miniz_oxide::deflate::compress_to_vec_zlib(icc, 6));
                write_chunk(&mut out, *b"iCCP", &body);
            }
            if let Some(c) = &meta.cicp {
                let narrow = |v: u16| u8::try_from(v).unwrap_or(2);
                let body = [
                    narrow(c.primaries),
                    narrow(c.transfer),
                    narrow(c.matrix),
                    u8::from(c.full_range),
                ];
                write_chunk(&mut out, *b"cICP", &body);
            }
            if let Some(exif) = &meta.exif {
                write_chunk(&mut out, *b"eXIf", exif);
            }
            if let Some(xmp) = &meta.xmp {
                let mut body = b"XML:com.adobe.xmp\0\0\0\0\0".to_vec();
                body.extend_from_slice(xmp);
                write_chunk(&mut out, *b"iTXt", &body);
            }
            if let Some(iptc) = &meta.iptc {
                write_chunk(&mut out, *b"tEXt", &crate::meta::png_raw_profile_iptc_text(iptc));
            }
        }
    }
    if !inserted {
        return Err(corrupt("no IHDR chunk"));
    }
    Ok(out)
}

/// Compressor and a fixed filter type for every row; `None` picks the best filter per row.
#[derive(Clone, Copy)]
pub(crate) struct Settings {
    pub deflate: deflate::Deflate,
    pub filter: Option<u8>,
    /// Upper bound on the threads of filtering and deflate; 0 uses all CPUs, 1 stays on the calling thread.
    pub threads: usize,
}

pub(crate) const DEFAULT: Settings = Settings {
    deflate: deflate::Deflate::Auto,
    filter: None,
    threads: 0,
};

fn filter_band(out: &mut [u8], data: &[u8], first_row: usize, stride: usize, bpp: usize, filter: Option<u8>) {
    let zeros = vec![0u8; stride];
    for (n, line) in out.chunks_exact_mut(1 + stride).enumerate() {
        let y = first_row + n;
        let cur = &data[y * stride..(y + 1) * stride];
        let prev = if y == 0 {
            &zeros[..]
        } else {
            &data[(y - 1) * stride..y * stride]
        };
        let (tag, row) = line.split_at_mut(1);
        tag[0] = match filter {
            Some(kind) => {
                filter::filter(kind, bpp, cur, prev, row);
                kind
            }
            None => filter::filter_best(bpp, cur, prev, row),
        };
    }
}

fn filter_rows(
    filtered: &mut Vec<u8>,
    data: &[u8],
    h: usize,
    stride: usize,
    bpp: usize,
    filter: Option<u8>,
    threads: usize,
) {
    let start = filtered.len();
    filtered.resize(start + h * (1 + stride), 0);
    let out = &mut filtered[start..];
    let threads = if h * stride >= crate::threading::MIN_PARALLEL_BYTES {
        threads
    } else {
        1
    };
    if crate::threading::resolve(threads) > 1 {
        let rows = crate::threading::rows_per_band(h, threads);
        crate::threading::for_each_chunk_mut(out, rows * (1 + stride), threads, |n, band| {
            filter_band(band, data, n * rows, stride, bpp, filter);
        });
        return;
    }
    filter_band(out, data, 0, stride, bpp, filter);
}

/// Filter choices tried before the optimal deflate: the per-row heuristic and each fixed type but none.
const FILTER_CANDIDATES: [Option<u8>; 5] = [None, Some(1), Some(2), Some(3), Some(4)];

fn compress_rows(data: &[u8], h: usize, stride: usize, bpp: usize, settings: Settings) -> Vec<u8> {
    let mut filtered = Vec::with_capacity(h * (1 + stride));
    let mut filter = settings.filter;
    if settings.deflate == deflate::Deflate::Optimal && filter.is_none() {
        // the row heuristic loses to one fixed filter on photos (10 percent at level 11); deflate level 4 of each ranks them (fdeflate does not)
        let mut best = usize::MAX;
        for candidate in FILTER_CANDIDATES {
            filtered.clear();
            filter_rows(&mut filtered, data, h, stride, bpp, candidate, settings.threads);
            let size = deflate::compress_with(&filtered, deflate::Deflate::Level(4), settings.threads).len();
            if size < best {
                (best, filter) = (size, candidate);
            }
        }
    }
    filtered.clear();
    filter_rows(&mut filtered, data, h, stride, bpp, filter, settings.threads);
    deflate::compress_with(&filtered, settings.deflate, settings.threads)
}

struct FramePlan {
    x0: usize,
    y0: usize,
    fw: usize,
    fh: usize,
    compressed: Vec<u8>,
    blend_over: bool,
}

fn pack_rect(canvas: &[u8], w: usize, channels: usize, (x0, y0, fw, fh): (usize, usize, usize, usize)) -> Vec<u8> {
    let mut out = Vec::with_capacity(fw * fh * channels);
    for y in y0..y0 + fh {
        for p in canvas[(y * w + x0) * 4..(y * w + x0 + fw) * 4].as_chunks::<4>().0 {
            out.extend_from_slice(&p[..channels]);
        }
    }
    out
}

/// The smallest rectangle that turns `base` (the canvas before the frame, none for the first frame) into `canvas`, stored
/// either as is or, when no changed pixel is translucent, with the unchanged pixels transparent for blend over.
fn plan_frame(canvas: &[u8], base: Option<&[u8]>, w: usize, h: usize, channels: usize) -> FramePlan {
    let (mut x0, mut y0, mut x1, mut y1) = (0, 0, w, h);
    if let Some(base) = base {
        (x0, y0, x1, y1) = (w, h, 0, 0);
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                if base[i..i + 4] != canvas[i..i + 4] {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                }
            }
        }
        if x1 == 0 {
            (x0, y0, x1, y1) = (0, 0, 1, 1);
        }
    }
    let (fw, fh) = (x1 - x0, y1 - y0);
    let rect = (x0, y0, fw, fh);
    let mut compressed = compress_rows(
        &pack_rect(canvas, w, channels, rect),
        fh,
        fw * channels,
        channels,
        DEFAULT,
    );
    let mut blend_over = false;
    if let (Some(base), 4) = (base, channels) {
        let mut over = pack_rect(canvas, w, channels, rect);
        let mut valid = true;
        for y in 0..fh {
            for x in 0..fw {
                let i = ((y0 + y) * w + x0 + x) * 4;
                if base[i..i + 4] == canvas[i..i + 4] {
                    over[(y * fw + x) * 4..(y * fw + x) * 4 + 4].fill(0);
                } else if canvas[i + 3] != 255 {
                    valid = false;
                }
            }
        }
        if valid {
            let candidate = compress_rows(&over, fh, fw * 4, 4, DEFAULT);
            if candidate.len() < compressed.len() {
                (compressed, blend_over) = (candidate, true);
            }
        }
    }
    FramePlan {
        x0,
        y0,
        fw,
        fh,
        compressed,
        blend_over,
    }
}

/// APNG: every frame after the first stores only the bounding box of the pixels that changed; blend over with the
/// unchanged pixels transparent is used instead of blend source when it is smaller and no changed pixel is translucent.
/// With an alpha channel the previous frame is also disposed to the background (transparent) when that makes the
/// rectangle of the next frame smaller, or to the previous canvas (dispose op 2) when the frame after it returns to
/// what was there before.
pub(crate) fn encode_frames(frames: &[crate::Frame], loops: u16) -> Result<Vec<u8>> {
    let first = frames.first().ok_or_else(|| Error::unsupported(CODEC, "no frames"))?;
    let (w, h) = (first.image.width() as usize, first.image.height() as usize);
    let mut canvases: Vec<Vec<u8>> = Vec::with_capacity(frames.len());
    for f in frames {
        if (f.image.width() as usize, f.image.height() as usize) != (w, h) {
            return Err(Error::unsupported(CODEC, "all frames need the same size"));
        }
        if f.image.bits() != 8 {
            return Err(Error::unsupported(CODEC, "animated PNG takes 8-bit frames"));
        }
        let rgba = f.image.to_color(ColorType::Rgba);
        canvases.push(rgba.as_u8().map(<[u8]>::to_vec).unwrap_or_default());
    }
    let opaque = canvases
        .iter()
        .all(|c| c.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    let channels = if opaque { 3 } else { 4 };
    let mut plans: Vec<FramePlan> = Vec::with_capacity(frames.len());
    let mut disposes = vec![0u8; frames.len()];
    for (n, canvas) in canvases.iter().enumerate() {
        let base = (n > 0).then(|| canvases[n - 1].as_slice());
        let mut plan = plan_frame(canvas, base, w, h, channels);
        if n > 0 && channels == 4 {
            let previous = &plans[n - 1];
            let mut cleared = canvases[n - 1].clone();
            for y in previous.y0..previous.y0 + previous.fh {
                cleared[(y * w + previous.x0) * 4..(y * w + previous.x0 + previous.fw) * 4].fill(0);
            }
            if cleared != canvases[n - 1] {
                let alternative = plan_frame(canvas, Some(&cleared), w, h, channels);
                if alternative.compressed.len() < plan.compressed.len() {
                    disposes[n - 1] = 1;
                    plan = alternative;
                }
            }
        }
        // Restoring the canvas of two frames back is exact only when that frame was left in place.
        if n >= 2 && disposes[n - 2] == 0 && canvases[n - 2] != canvases[n - 1] {
            let alternative = plan_frame(canvas, Some(&canvases[n - 2]), w, h, channels);
            if alternative.compressed.len() < plan.compressed.len() {
                disposes[n - 1] = 2;
                plan = alternative;
            }
        }
        plans.push(plan);
    }
    let mut out = Vec::new();
    out.extend_from_slice(SIGNATURE);
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&(w as u32).to_be_bytes());
    header.extend_from_slice(&(h as u32).to_be_bytes());
    header.extend_from_slice(&[8, if opaque { 2 } else { 6 }, 0, 0, 0]);
    write_chunk(&mut out, *b"IHDR", &header);
    if frames.len() > 1 {
        let mut actl = (frames.len() as u32).to_be_bytes().to_vec();
        actl.extend_from_slice(&u32::from(loops).to_be_bytes());
        write_chunk(&mut out, *b"acTL", &actl);
    }
    let mut sequence = 0u32;
    for (n, (frame, plan)) in frames.iter().zip(&plans).enumerate() {
        if frames.len() > 1 {
            let mut fctl = Vec::with_capacity(26);
            for v in [sequence, plan.fw as u32, plan.fh as u32, plan.x0 as u32, plan.y0 as u32] {
                fctl.extend_from_slice(&v.to_be_bytes());
            }
            fctl.extend_from_slice(&(frame.delay_ms.min(65535) as u16).to_be_bytes());
            fctl.extend_from_slice(&1000u16.to_be_bytes());
            fctl.extend_from_slice(&[disposes[n], u8::from(plan.blend_over)]);
            sequence += 1;
            write_chunk(&mut out, *b"fcTL", &fctl);
        }
        if n == 0 {
            write_chunk(&mut out, *b"IDAT", &plan.compressed);
        } else {
            let mut body = sequence.to_be_bytes().to_vec();
            body.extend_from_slice(&plan.compressed);
            sequence += 1;
            write_chunk(&mut out, *b"fdAT", &body);
        }
    }
    write_chunk(&mut out, *b"IEND", &[]);
    Ok(out)
}

struct Palette {
    plte: Vec<u8>,
    trns: Vec<u8>,
    depth: u8,
    packed: Vec<u8>,
    stride: usize,
}

/// Colour index of packed RGB(A) pixels: open addressing over 512 slots, enough for the 256 colours a palette holds.
struct ColourIndex {
    keys: [u32; 512],
    values: [u16; 512],
    used: [bool; 512],
}

impl ColourIndex {
    fn new() -> Self {
        Self {
            keys: [0; 512],
            values: [0; 512],
            used: [false; 512],
        }
    }

    /// The index of `key`, or `next` after inserting it.
    fn get_or_insert(&mut self, key: u32, next: u16) -> u16 {
        let mut slot = (key.wrapping_mul(0x9E37_79B1) >> 23) as usize;
        loop {
            if !self.used[slot] {
                self.used[slot] = true;
                self.keys[slot] = key;
                self.values[slot] = next;
                return next;
            }
            if self.keys[slot] == key {
                return self.values[slot];
            }
            slot = (slot + 1) & 511;
        }
    }
}

/// Palette indices of `samples` (`C` bytes per pixel) and the distinct pixels in order of appearance; `None` above 256.
fn index_colours<const C: usize>(samples: &[u8]) -> Option<(Vec<u8>, Vec<[u8; C]>)> {
    let mut index = ColourIndex::new();
    let mut colours: Vec<[u8; C]> = Vec::new();
    let mut indices = Vec::with_capacity(samples.len() / C);
    let mut last: Option<(u32, u8)> = None;
    for px in samples.as_chunks::<C>().0 {
        let key = px.iter().fold(0u32, |k, &b| (k << 8) | u32::from(b));
        let i = match last {
            Some((k, i)) if k == key => i,
            _ => {
                let next = colours.len() as u16;
                let i = index.get_or_insert(key, next);
                if i == next {
                    if next == 256 {
                        return None;
                    }
                    colours.push(*px);
                }
                last = Some((key, i as u8));
                i as u8
            }
        };
        indices.push(i);
    }
    Some((indices, colours))
}

/// RGB or RGBA 8-bit images with at most 256 distinct colours; RGBA keeps a full-length `tRNS` so it decodes as RGBA.
fn palettise(image: &Image) -> Option<Palette> {
    let Pixels::U8(samples) = image.pixels() else {
        return None;
    };
    let (indices, plte, trns, count) = match image.color() {
        ColorType::Rgb => {
            let (indices, colours) = index_colours::<3>(samples)?;
            (indices, colours.as_flattened().to_vec(), Vec::new(), colours.len())
        }
        ColorType::Rgba | ColorType::Cmyk => {
            let (indices, colours) = index_colours::<4>(samples)?;
            let plte = colours.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
            (indices, plte, colours.iter().map(|c| c[3]).collect(), colours.len())
        }
        ColorType::Gray | ColorType::GrayAlpha => return None,
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    let depth: u8 = match count {
        0..=2 => 1,
        3..=4 => 2,
        5..=16 => 4,
        _ => 8,
    };
    let stride = (w * usize::from(depth)).div_ceil(8);
    let packed = if depth == 8 {
        indices
    } else {
        let per_byte = 8 / usize::from(depth);
        let mut packed = Vec::with_capacity(stride * h);
        for row in indices.chunks_exact(w) {
            for group in row.chunks(per_byte) {
                packed.push(
                    group
                        .iter()
                        .enumerate()
                        .fold(0u8, |acc, (i, &v)| acc | (v << (8 - usize::from(depth) * (i + 1)))),
                );
            }
        }
        packed
    };
    Some(Palette {
        plte,
        trns,
        depth,
        packed,
        stride,
    })
}

fn encode_palette(image: &Image, palette: &Palette, settings: Settings) -> Vec<u8> {
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&image.width().to_be_bytes());
    header.extend_from_slice(&image.height().to_be_bytes());
    header.extend_from_slice(&[palette.depth, 3, 0, 0, 0]);
    let settings = Settings {
        filter: Some(settings.filter.unwrap_or(0)),
        ..settings
    };
    let compressed = compress_rows(&palette.packed, image.height() as usize, palette.stride, 1, settings);
    let mut out = Vec::with_capacity(compressed.len() + 64 + palette.plte.len() * 2);
    out.extend_from_slice(SIGNATURE);
    write_chunk(&mut out, *b"IHDR", &header);
    write_chunk(&mut out, *b"PLTE", &palette.plte);
    if !palette.trns.is_empty() {
        write_chunk(&mut out, *b"tRNS", &palette.trns);
    }
    write_chunk(&mut out, *b"IDAT", &compressed);
    write_chunk(&mut out, *b"IEND", &[]);
    out
}

#[cfg(any(feature = "ico", feature = "icns"))]
pub(crate) fn encode(image: &Image) -> Vec<u8> {
    encode_with(image, DEFAULT)
}

/// 8-bit gray whose levels are all multiples of 255, 85 or 17 packs into 1, 2 or 4 bits; the decoder scales them back.
fn encode_low_depth_gray(image: &Image, settings: Settings) -> Option<Vec<u8>> {
    let (ColorType::Gray, Pixels::U8(samples)) = (image.color(), image.pixels()) else {
        return None;
    };
    let (depth, step) = [(1u8, 255u8), (2, 85), (4, 17)]
        .into_iter()
        .find(|&(_, step)| samples.iter().all(|&s| s % step == 0))?;
    let (w, h) = (image.width() as usize, image.height() as usize);
    let per_byte = 8 / usize::from(depth);
    let stride = w.div_ceil(per_byte);
    let mut packed = Vec::with_capacity(stride * h);
    for row in samples.chunks_exact(w) {
        for group in row.chunks(per_byte) {
            packed.push(group.iter().enumerate().fold(0u8, |acc, (i, &v)| {
                acc | ((v / step) << (8 - usize::from(depth) * (i + 1)))
            }));
        }
    }
    let compressed = compress_rows(&packed, h, stride, 1, settings);
    let mut out = Vec::with_capacity(compressed.len() + 64);
    out.extend_from_slice(SIGNATURE);
    write_chunk(&mut out, *b"IHDR", &header(image, depth, 0));
    write_chunk(&mut out, *b"IDAT", &compressed);
    write_chunk(&mut out, *b"IEND", &[]);
    Some(out)
}

pub(crate) fn encode_with(image: &Image, settings: Settings) -> Vec<u8> {
    if let Some(out) = encode_low_depth_gray(image, settings) {
        return out;
    }
    if let Some(palette) = palettise(image) {
        let indexed = encode_palette(image, &palette, settings);
        // Above this size the palette always wins, so the direct encoding is only tried for small pictures.
        if image.pixel_count() > 64 * 64 {
            return indexed;
        }
        let direct = encode_direct(image, settings);
        return if indexed.len() < direct.len() { indexed } else { direct };
    }
    encode_direct(image, settings)
}

/// Adam7 interlaced, 8 or 16-bit, no palette.
pub(crate) fn encode_interlaced(image: &Image, threads: usize) -> Vec<u8> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let (depth, data) = pixel_bytes(image);
    let bpp = image.color().channels() * usize::from(depth) / 8;
    let mut filtered = Vec::with_capacity(h * (1 + w * bpp) + 64);
    for pass in passes(true, w, h) {
        let stride = pass.width * bpp;
        let mut rows = Vec::with_capacity(stride * pass.height);
        for r in 0..pass.height {
            let y = pass.y0 + r * pass.dy;
            for c in 0..pass.width {
                let x = pass.x0 + c * pass.dx;
                rows.extend_from_slice(&data[(y * w + x) * bpp..(y * w + x + 1) * bpp]);
            }
        }
        filter_rows(&mut filtered, &rows, pass.height, stride, bpp, None, threads);
    }
    let compressed = deflate::compress_with(&filtered, deflate::Deflate::Level(4), threads);
    let mut out = Vec::with_capacity(compressed.len() + 64);
    out.extend_from_slice(SIGNATURE);
    write_chunk(&mut out, *b"IHDR", &header(image, depth, 1));
    write_chunk(&mut out, *b"IDAT", &compressed);
    write_chunk(&mut out, *b"IEND", &[]);
    out
}

fn pixel_bytes(image: &Image) -> (u8, alloc::borrow::Cow<'_, [u8]>) {
    match image.pixels() {
        Pixels::U8(v) => (8, alloc::borrow::Cow::Borrowed(v)),
        Pixels::U16(v) => (16, v.iter().flat_map(|s| s.to_be_bytes()).collect()),
    }
}

fn header(image: &Image, depth: u8, interlace: u8) -> Vec<u8> {
    let kind = match image.color() {
        ColorType::Gray => 0,
        ColorType::GrayAlpha => 4,
        ColorType::Rgb => 2,
        ColorType::Rgba | ColorType::Cmyk => 6,
    };
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&image.width().to_be_bytes());
    header.extend_from_slice(&image.height().to_be_bytes());
    header.extend_from_slice(&[depth, kind, 0, 0, interlace]);
    header
}

fn encode_direct(image: &Image, settings: Settings) -> Vec<u8> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let (depth, data) = pixel_bytes(image);
    let bpp = image.color().channels() * usize::from(depth) / 8;
    let compressed = compress_rows(&data, h, w * bpp, bpp, settings);
    let mut out = Vec::with_capacity(compressed.len() + 64);
    out.extend_from_slice(SIGNATURE);
    write_chunk(&mut out, *b"IHDR", &header(image, depth, 0));
    write_chunk(&mut out, *b"IDAT", &compressed);
    write_chunk(&mut out, *b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_of_iend() {
        assert_eq!(crc32(&[b"IEND"]), 0xAE42_6082);
    }

    #[test]
    fn crc_matches_the_bytewise_definition_for_every_length_and_alignment() {
        let data: Vec<u8> = (0..700u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect();
        let bytewise = |parts: &[&[u8]]| {
            let mut c = !0u32;
            for &b in parts.iter().flat_map(|p| p.iter()) {
                c = CRC_TABLES[0][((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8);
            }
            !c
        };
        for offset in 0..16 {
            for len in (0..300).chain([511, 512, 513, 600]) {
                let part = &data[offset..offset + len];
                assert_eq!(crc32(&[part]), bytewise(&[part]), "offset {offset} len {len}");
                assert_eq!(
                    crc32(&[b"IDAT", part]),
                    bytewise(&[b"IDAT", part]),
                    "split offset {offset} len {len}"
                );
            }
        }
    }

    #[test]
    fn banded_filtering_matches_a_single_band() {
        let (h, stride, bpp) = (1100, 1000, 4);
        let mut state = 12345u32;
        let data: Vec<u8> = (0..h * stride)
            .map(|i| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                if i % 7 < 3 {
                    (state >> 24) as u8
                } else {
                    (i / stride) as u8
                }
            })
            .collect();
        for filter in [None, Some(0), Some(4)] {
            let mut whole = vec![0u8; h * (1 + stride)];
            filter_band(&mut whole, &data, 0, stride, bpp, filter);
            let mut banded = Vec::new();
            filter_rows(&mut banded, &data, h, stride, bpp, filter, 4);
            assert!(whole == banded, "filter {filter:?}");
        }
    }
}
