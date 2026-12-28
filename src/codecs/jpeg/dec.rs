// Derived from libjpeg-turbo (IJG License and Modified BSD License; copyright of the Independent JPEG Group authors and
// the libjpeg-turbo Project). Texts: LICENSE_THIRD_PARTY (libjpeg-turbo-LICENSE.md) and LICENSE_THIRD_PARTY (libjpeg-IJG-README.txt), details in
// LICENSE_THIRD_PARTY. This port was changed (Rust, no libjpeg API, SIMD kernels) and is not endorsed by the original authors.

//! JPEG decoder: libjpeg-turbo's default decompression path in Rust (`jdhuff.c` and `jdphuff.c`, `jidctint.c` islow
//! and `jidctred.c` 4x4/2x2/1x1 for scaled output, `jdmaster.c` per-component DCT scaling, `jdsample.c` fancy
//! upsampling, `jdcolor.c` YCbCr->RGB), so the pixels equal `tj3Decompress8`'s, scaled or not. Huffman sequential
//! (one interleaved scan streamed, several scans through a coefficient buffer) and progressive, 8-bit, gray or
//! 3-component YCbCr with luma sampling 1x1, 2x1 or 2x2 and 1x1 chroma. Anything else is `Unsupported` and the
//! caller needs another decoder.
use core::{cell::Cell, num::Wrapping};

use crate::prelude::*;

mod output;

use output::{CmykLayout, Output};
pub(crate) use output::{Decoded, PlaneRect, Target};

use super::enc::{self, NATURAL_ORDER};
use crate::{Error, Image, Limits, Result, Scale};

const CODEC: &str = "jpeg";

fn corrupt(m: impl core::fmt::Display) -> Error {
    Error::corrupt(CODEC, m)
}

fn unsupported(m: impl core::fmt::Display) -> Error {
    Error::unsupported(CODEC, m)
}

const FAST_BITS: u32 = 9;
/// Combined AC lookup: code and its extra bits resolved from this many bits.
const AC_BITS: u32 = 11;
const EOB: u8 = 0xFF;

#[derive(Clone)]
struct Huffman {
    fast: Box<[(u8, u8); 1 << FAST_BITS]>,
    maxcode: [i32; 18],
    valoffset: [i32; 17],
    values: Vec<u8>,
    /// AC: (value, advance, total length) for prefixes that hold a whole code + extra bits; length 0 = slow
    /// path. `advance` is run + 1 (the coefficient lands at k + run), 16 for ZRL (value 0), `EOB` for end of block.
    ac: Box<[(i16, u8, u8); 1 << AC_BITS]>,
}

fn extend(v: i32, s: u32) -> i32 {
    if s == 0 {
        0
    } else if v < 1 << (s - 1) {
        v - (1 << s) + 1
    } else {
        v
    }
}

impl Huffman {
    fn new(bits: &[u8; 16], values: &[u8]) -> Result<Self> {
        let mut fast = Box::new([(0_u8, 0_u8); 1 << FAST_BITS]);
        let mut ac = Box::new([(0_i16, 0_u8, 0_u8); 1 << AC_BITS]);
        let mut maxcode = [-1_i32; 18];
        let mut valoffset = [0_i32; 17];
        let mut code = 0_i32;
        let mut k = 0_usize;
        for len in 1..=16_usize {
            let count = usize::from(bits[len - 1]);
            valoffset[len] = k as i32 - code;
            for _ in 0..count {
                let symbol = *values.get(k).ok_or_else(|| {
                    corrupt("Huffman table shorter than its counts").with_kind(crate::ErrorKind::Truncated)
                })?;
                if code >= 1 << len {
                    return Err(corrupt("Huffman code overflow"));
                }
                if len as u32 <= FAST_BITS {
                    let shift = FAST_BITS - len as u32;
                    let start = (code as usize) << shift;
                    for slot in &mut fast[start..start + (1 << shift)] {
                        *slot = (symbol, len as u8);
                    }
                }
                let (run, size) = (u32::from(symbol >> 4), u32::from(symbol & 15));
                let total = len as u32 + size;
                if total <= AC_BITS {
                    let free = AC_BITS - total;
                    for extra in 0..(1_u32 << size) {
                        let entry = match (run, size) {
                            (0, 0) => (0, EOB, total as u8),
                            (15, 0) => (0, 16, total as u8),
                            (_, 0) => continue,
                            _ => (extend(extra as i32, size) as i16, run as u8 + 1, total as u8),
                        };
                        let prefix = ((((code as u32) << size) | extra) << free) as usize;
                        for slot in &mut ac[prefix..prefix + (1 << free)] {
                            *slot = entry;
                        }
                    }
                }
                code += 1;
                k += 1;
            }
            if count > 0 {
                maxcode[len] = code - 1;
            }
            code <<= 1;
        }
        maxcode[17] = i32::MAX;
        Ok(Self {
            fast,
            maxcode,
            valoffset,
            values: values.to_vec(),
            ac,
        })
    }
}

/// MSB-first reader over entropy-coded data: removes stuffed zeros, stops at a marker and then supplies zeros.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    acc: u64,
    count: u32,
    marker: Option<u8>,
    /// Zero bits supplied after the data ended; more than `count` means some of them were consumed.
    padded: usize,
}

impl Bits<'_> {
    #[inline(always)]
    fn fill(&mut self) {
        // Fast path: the next 8 bytes hold no 0xFF (no stuffing, no marker), take as many whole bytes as fit.
        if self.marker.is_none()
            && let Some(next) = self.data.get(self.at..self.at + 8)
        {
            let word = u64::from_be_bytes([next[0], next[1], next[2], next[3], next[4], next[5], next[6], next[7]]);
            if (!word).wrapping_sub(0x0101_0101_0101_0101) & word & 0x8080_8080_8080_8080 == 0 {
                let take = (64 - self.count) / 8;
                let kept = word >> (64 - take * 8) << (64 - take * 8);
                self.acc |= kept >> self.count;
                self.count += take * 8;
                self.at += take as usize;
                return;
            }
        }
        while self.count <= 56 {
            let mut byte = 0_u8;
            if self.marker.is_none() {
                match self.data.get(self.at) {
                    Some(&0xFF) => match self.data.get(self.at + 1) {
                        Some(&0x00) => {
                            byte = 0xFF;
                            self.at += 2;
                        }
                        Some(&m) => self.marker = Some(m),
                        None => self.marker = Some(0xD9),
                    },
                    Some(&b) => {
                        byte = b;
                        self.at += 1;
                    }
                    None => self.marker = Some(0xD9),
                }
            }
            if self.marker.is_some() {
                self.padded = self.padded.saturating_add(8);
            }
            self.acc |= u64::from(byte) << (56 - self.count);
            self.count += 8;
        }
    }

    fn overrun(&self) -> bool {
        self.padded > self.count as usize
    }

    #[inline(always)]
    fn peek(&mut self, n: u32) -> u32 {
        if self.count < n {
            self.fill();
        }
        (self.acc >> (64 - n)) as u32
    }

    #[inline(always)]
    fn consume(&mut self, n: u32) {
        self.acc <<= n;
        self.count -= n;
    }

    /// `n` (1..=16) raw bits.
    #[inline(always)]
    fn bits(&mut self, n: u32) -> u32 {
        let v = self.peek(n);
        self.consume(n);
        v
    }

    #[inline(always)]
    fn bit(&mut self) -> bool {
        self.bits(1) != 0
    }

    #[inline(always)]
    fn receive(&mut self, n: u32) -> i32 {
        if n == 0 {
            return 0;
        }
        let v = self.peek(n);
        self.consume(n);
        extend(v as i32, n)
    }

    #[inline(always)]
    fn symbol(&mut self, h: &Huffman) -> Result<u8> {
        if self.count < 16 {
            self.fill();
        }
        let (symbol, len) = h.fast[(self.acc >> (64 - FAST_BITS)) as usize];
        if len > 0 {
            self.consume(u32::from(len));
            return Ok(symbol);
        }
        let code16 = (self.acc >> 48) as i32;
        for l in FAST_BITS as usize + 1..=16 {
            let code = code16 >> (16 - l);
            if code <= h.maxcode[l] {
                self.consume(l as u32);
                return h
                    .values
                    .get((code + h.valoffset[l]) as usize)
                    .copied()
                    .ok_or_else(|| corrupt("Huffman symbol out of range"));
            }
        }
        Err(corrupt("invalid Huffman code"))
    }

    /// Position of the next `RSTn` marker at or after the read position (stops at any other marker), as its number 0 to 7.
    fn find_restart(&mut self) -> Option<u8> {
        let mut at = self.at;
        if self.marker.is_some() {
            self.marker = None;
        }
        loop {
            at += self.data.get(at..)?.iter().position(|&b| b == 0xFF)?;
            match *self.data.get(at + 1)? {
                0x00 => at += 2,
                0xFF => at += 1,
                m @ 0xD0..=0xD7 => {
                    self.at = at;
                    return Some(m - 0xD0);
                }
                _ => return None,
            }
        }
    }

    fn restart(&mut self, expected: u8) -> Result<()> {
        self.acc = 0;
        self.count = 0;
        self.padded = 0;
        let marker = match self.marker.take() {
            Some(m) => m,
            None => loop {
                match self.data.get(self.at..self.at + 2) {
                    Some([0xFF, m]) if *m != 0 && *m != 0xFF => break *m,
                    Some(_) => self.at += 1,
                    None => return Err(corrupt("missing restart marker")),
                }
            },
        };
        if marker != 0xD0 + expected {
            return Err(corrupt(format!("restart marker {marker:#04X}, expected RST{expected}")));
        }
        self.at += 2;
        Ok(())
    }
}

/// Decodes one block into `block` (natural order; must be zero on entry); returns the new DC predictor and whether
/// the block has only its DC coefficient (end of block right after it).
#[inline(always)]
fn decode_block(
    bits: &mut Bits<'_>,
    dc: &Huffman,
    ac: &Huffman,
    pred: i32,
    block: &mut [i16; 64],
) -> Result<(i32, bool)> {
    let s = u32::from(bits.symbol(dc)?);
    if s > 11 {
        return Err(corrupt("DC category above 11"));
    }
    let dcval = pred + bits.receive(s);
    block[0] = dcval as i16;
    let mut k = 1_usize;
    while k < 64 {
        if bits.count < AC_BITS {
            bits.fill();
        }
        let (value, advance, len) = ac.ac[(bits.acc >> (64 - AC_BITS)) as usize];
        if len > 0 {
            bits.consume(u32::from(len));
            if advance == EOB {
                break;
            }
            // ZRL stores its zero at a position that is still zero.
            k += usize::from(advance);
            block[NATURAL_ORDER[(k - 1) & 63] & 63] = value;
            continue;
        }
        let sym = bits.symbol(ac)?;
        let (run, size) = (usize::from(sym >> 4), u32::from(sym & 15));
        if size == 0 {
            if run == 15 {
                k += 16;
                continue;
            }
            break;
        }
        k += run;
        if k > 63 {
            return Err(corrupt("AC run past the block"));
        }
        block[NATURAL_ORDER[k] & 63] = bits.receive(size) as i16;
        k += 1;
    }
    if k > 64 {
        return Err(corrupt("AC run past the block"));
    }
    Ok((dcval, k == 1))
}

#[derive(Clone)]
struct Component {
    id: u8,
    h: usize,
    v: usize,
    tq: usize,
    /// DCT scaled size (8, 4, 2 or 1) chosen as `jpeg_core_output_dimensions` does.
    ssize: usize,
    /// The last `RING` MCU rows of this component (row r lives in slot (r / `strip_rows`) % RING).
    plane: Vec<u8>,
    stride: usize,
    /// Sample rows per MCU row at this component's scale.
    strip_rows: usize,
    /// Real (non-padding) size of the component at its scale.
    width: usize,
    height: usize,
}

/// MCU rows kept: the one being written out needs the chroma row above (previous MCU row) and below (next one).
const RING: usize = 3;

impl Component {
    #[inline(always)]
    fn row(&self, r: usize) -> &[u8] {
        let at = ((r / self.strip_rows) % RING * self.strip_rows + r % self.strip_rows) * self.stride;
        &self.plane[at..at + self.stride]
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Process {
    Sequential,
    Progressive,
}

struct Frame {
    width: usize,
    height: usize,
    process: Process,
    comps: Vec<Component>,
}

struct HuffSpec {
    class: u8,
    slot: usize,
    counts: [u8; 16],
    values: Vec<u8>,
}

/// Tables and settings as they stand at the current position of the stream.
struct Stream {
    qt: [[u16; 64]; 4],
    huffman: Vec<HuffSpec>,
    restart_interval: usize,
    adobe_transform: Option<u8>,
}

impl Stream {
    /// The last definition of (`class`, `slot`) among the first `defined` tables.
    fn table(&self, class: u8, slot: usize, defined: usize) -> Result<Huffman> {
        let defined_table = self.huffman[..defined]
            .iter()
            .rev()
            .find(|t| t.class == class && t.slot == slot);
        if let Some(t) = defined_table {
            return Huffman::new(&t.counts, &t.values);
        }
        // Motion-JPEG frames leave the DHT out and rely on the tables of ITU-T T.81 annex K.3
        match (class, slot) {
            (0, 0) => Huffman::new(&enc::DC_LUMA_BITS, &enc::DC_VALUES),
            (0, 1) => Huffman::new(&enc::DC_CHROMA_BITS, &enc::DC_VALUES),
            (1, 0) => Huffman::new(&enc::AC_LUMA_BITS, &enc::AC_LUMA_VALUES),
            (1, 1) => Huffman::new(&enc::AC_CHROMA_BITS, &enc::AC_CHROMA_VALUES),
            _ => Err(corrupt("missing Huffman table")),
        }
    }
}

impl Stream {
    /// A damaged or cut-away DQT leaves a table zero; the Annex K.1 tables (quality 50) are the best guess.
    fn default_missing_quant(&mut self, frame: &Frame) {
        for c in &frame.comps {
            let table = &mut self.qt[c.tq];
            if table.iter().all(|&q| q == 0) {
                *table = if c.tq == 0 { enc::LUMA_QUANT } else { enc::CHROMA_QUANT };
            }
        }
    }
}

const MAX_COMPS_IN_SCAN: usize = 4;
/// Every scan walks the whole image, so a stream of empty scan headers would be a cheap way to burn CPU; real
/// progressive files have about ten.
const MAX_SCANS: usize = 1000;

struct Scan {
    /// Frame component indices in SOS order.
    comps: Vec<usize>,
    td: [usize; MAX_COMPS_IN_SCAN],
    ta: [usize; MAX_COMPS_IN_SCAN],
    ss: usize,
    se: usize,
    ah: u32,
    al: u32,
    start: usize,
    restart_interval: usize,
    tables: usize,
}

enum Next {
    Frame(Frame),
    Scan(Scan),
    End,
}

/// What a decode does with a damaged stream, above all a scan that runs out of data (its rest decodes from zero padding).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Damage {
    /// Decodes the padding as if it were data, as libjpeg-turbo does (with a warning).
    Tolerate,
    /// Fails with "truncated scan": `Decode::strict`.
    Reject,
    /// Keeps what decoded before the damage, the rest is mid gray: `Decode::partial`.
    Keep,
}

impl Damage {
    pub(crate) fn new(partial: bool, strict: bool) -> Self {
        match (partial, strict) {
            (true, _) => Self::Keep,
            (false, true) => Self::Reject,
            (false, false) => Self::Tolerate,
        }
    }

    fn keeps(self) -> bool {
        self == Self::Keep
    }
}

/// Width, height and the sampling of the first component of a frame whose SOF is missing.
#[derive(Clone, Copy)]
pub(crate) struct Assumed {
    pub width: usize,
    pub height: usize,
    pub sampling: (usize, usize),
}

struct Parser<'a> {
    data: &'a [u8],
    at: usize,
    stream: Stream,
    partial: bool,
    /// Frame assumed when a scan comes before any SOF: width, height and the sampling of the first component.
    assumed: Option<Assumed>,
}

impl Parser<'_> {
    /// First offset at or after `from` that starts a marker this parser knows, for skipping damaged segments.
    fn next_known_marker(&self, from: usize) -> usize {
        let d = self.data;
        (from..d.len().saturating_sub(1))
            .find(|&i| {
                d[i] == 0xFF && matches!(d[i + 1], 0xC0..=0xC2 | 0xC4 | 0xDA | 0xDB | 0xDD | 0xD9 | 0xE0..=0xEF | 0xFE)
            })
            .unwrap_or(d.len())
    }

    /// Reads markers up to the next SOF, SOS (`at` moved to its entropy-coded data) or EOI.
    fn next(&mut self, frame: Option<&Frame>) -> Result<Next> {
        let data = self.data;
        loop {
            while data.get(self.at) == Some(&0xFF) && data.get(self.at + 1) == Some(&0xFF) {
                self.at += 1;
            }
            let marker = match data.get(self.at..self.at + 2) {
                Some([0xFF, m]) => *m,
                None if frame.is_some() => return Ok(Next::End),
                _ if self.partial => {
                    self.at = self.next_known_marker(self.at);
                    if self.at >= data.len() {
                        return Ok(Next::End);
                    }
                    continue;
                }
                _ => return Err(corrupt("expected a marker")),
            };
            match marker {
                0xD9 => return Ok(Next::End),
                0x01 | 0xD0..=0xD8 => {
                    self.at += 2;
                    continue;
                }
                _ => {}
            }
            let len = usize::from(u16::from_be_bytes([
                *data
                    .get(self.at + 2)
                    .ok_or_else(|| corrupt("short").with_kind(crate::ErrorKind::Truncated))?,
                *data
                    .get(self.at + 3)
                    .ok_or_else(|| corrupt("short").with_kind(crate::ErrorKind::Truncated))?,
            ]));
            let Some(seg) = data.get(self.at + 4..self.at + 2 + len) else {
                if self.partial && matches!(marker, 0xE0..=0xEF | 0xFE) {
                    self.at = self.next_known_marker(self.at + 2);
                    continue;
                }
                return Err(corrupt("segment past the end").with_kind(crate::ErrorKind::Truncated));
            };
            let next = self.at + 2 + len;
            match marker {
                0xDE => return Err(unsupported("hierarchical frames (DHP)")),
                0xC0..=0xC2 => {
                    let frame = read_frame(seg, marker)?;
                    self.at = next;
                    return Ok(Next::Frame(frame));
                }
                0xC3..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                    return Err(unsupported(format!("SOF{}", marker - 0xC0)));
                }
                0xC4 => {
                    let mut p = 0;
                    while p < seg.len() {
                        let (class, slot) = (seg[p] >> 4, usize::from(seg[p] & 3));
                        let counts: [u8; 16] = seg
                            .get(p + 1..p + 17)
                            .and_then(|b| b.try_into().ok())
                            .ok_or_else(|| corrupt("short DHT").with_kind(crate::ErrorKind::Truncated))?;
                        let n: usize = counts.iter().map(|&b| usize::from(b)).sum();
                        let values = seg
                            .get(p + 17..p + 17 + n)
                            .ok_or_else(|| corrupt("short DHT").with_kind(crate::ErrorKind::Truncated))?;
                        self.stream.huffman.push(HuffSpec {
                            class,
                            slot,
                            counts,
                            values: values.to_vec(),
                        });
                        p += 17 + n;
                    }
                }
                0xDB => {
                    let mut p = 0;
                    while p < seg.len() {
                        let (pq, tq) = (seg[p] >> 4, usize::from(seg[p] & 3));
                        let size = if pq == 0 { 64 } else { 128 };
                        let body = seg
                            .get(p + 1..p + 1 + size)
                            .ok_or_else(|| corrupt("short DQT").with_kind(crate::ErrorKind::Truncated))?;
                        for k in 0..64 {
                            self.stream.qt[tq][NATURAL_ORDER[k]] = if pq == 0 {
                                u16::from(body[k])
                            } else {
                                u16::from_be_bytes([body[2 * k], body[2 * k + 1]])
                            };
                        }
                        p += 1 + size;
                    }
                }
                0xDD => {
                    self.stream.restart_interval = usize::from(u16::from_be_bytes([
                        *seg.first().unwrap_or(&0),
                        *seg.get(1).unwrap_or(&0),
                    ]));
                }
                0xEE if seg.starts_with(b"Adobe") => self.stream.adobe_transform = seg.get(11).copied(),
                0xDA => {
                    let Some(frame) = frame else {
                        let Some(Assumed {
                            width,
                            height,
                            sampling,
                        }) = self.assumed
                        else {
                            return Err(corrupt("SOS before SOF"));
                        };
                        return Ok(Next::Frame(assumed_frame(seg, width, height, sampling)?));
                    };
                    let scan = self.read_scan(seg, frame, next)?;
                    self.at = next;
                    return Ok(Next::Scan(scan));
                }
                _ => {}
            }
            self.at = next;
        }
    }

    /// The next scan of a partial decode: a segment that fails to parse is skipped up to the next known marker, a second
    /// SOF ends the stream.
    fn next_scan_lenient(&mut self, frame: &Frame) -> Option<Scan> {
        loop {
            let before = self.at;
            match self.next(Some(frame)) {
                Ok(Next::Scan(s)) => return Some(s),
                Ok(Next::End | Next::Frame(_)) => return None,
                Err(_) => {
                    self.at = self.next_known_marker(before.max(self.at) + 2);
                    if self.at >= self.data.len() {
                        return None;
                    }
                }
            }
        }
    }

    fn read_scan(&self, seg: &[u8], frame: &Frame, start: usize) -> Result<Scan> {
        let ns = usize::from(
            *seg.first()
                .ok_or_else(|| corrupt("short SOS").with_kind(crate::ErrorKind::Truncated))?,
        );
        if ns == 0 || ns > MAX_COMPS_IN_SCAN || ns > frame.comps.len() {
            return Err(corrupt("SOS component count"));
        }
        let tail = seg
            .get(1 + 2 * ns..1 + 2 * ns + 3)
            .ok_or_else(|| corrupt("short SOS").with_kind(crate::ErrorKind::Truncated))?;
        let mut comps = Vec::with_capacity(ns);
        let (mut td, mut ta) = ([0; MAX_COMPS_IN_SCAN], [0; MAX_COMPS_IN_SCAN]);
        for k in 0..ns {
            let (id, t) = (seg[1 + 2 * k], seg[2 + 2 * k]);
            let ci = frame
                .comps
                .iter()
                .position(|c| c.id == id)
                .ok_or_else(|| corrupt("SOS names an unknown component"))?;
            if comps.contains(&ci) {
                return Err(corrupt("SOS names a component twice"));
            }
            comps.push(ci);
            td[k] = usize::from(t >> 4 & 3);
            ta[k] = usize::from(t & 3);
        }
        Ok(Scan {
            comps,
            td,
            ta,
            ss: usize::from(tail[0]),
            se: usize::from(tail[1]),
            ah: u32::from(tail[2] >> 4),
            al: u32::from(tail[2] & 15),
            start,
            restart_interval: self.stream.restart_interval,
            tables: self.stream.huffman.len(),
        })
    }

    /// Moves past the entropy-coded data that `bits` stopped in, to the next marker that is not `RSTn`.
    fn skip_entropy(&mut self, from: usize) {
        let d = self.data;
        self.at = (from..d.len().saturating_sub(1))
            .find(|&i| d[i] == 0xFF && !matches!(d[i + 1], 0x00 | 0xFF | 0xD0..=0xD7))
            .unwrap_or(d.len());
    }
}

/// A baseline frame named by the components of the first SOS, for a stream whose SOF is gone.
fn assumed_frame(sos: &[u8], width: usize, height: usize, sampling: (usize, usize)) -> Result<Frame> {
    let ns = usize::from(
        *sos.first()
            .ok_or_else(|| corrupt("short SOS").with_kind(crate::ErrorKind::Truncated))?,
    );
    if !matches!(ns, 1 | 3) || sos.len() < 1 + 2 * ns {
        return Err(corrupt("SOS component count"));
    }
    let comps = (0..ns)
        .map(|k| Component {
            id: sos[1 + 2 * k],
            h: if k == 0 && ns == 3 { sampling.0 } else { 1 },
            v: if k == 0 && ns == 3 { sampling.1 } else { 1 },
            tq: usize::from(k > 0),
            ssize: 8,
            plane: Vec::new(),
            stride: 0,
            strip_rows: 0,
            width: 0,
            height: 0,
        })
        .collect();
    Ok(Frame {
        width,
        height,
        process: Process::Sequential,
        comps,
    })
}

fn read_frame(seg: &[u8], marker: u8) -> Result<Frame> {
    if seg.len() < 6 || seg[0] != 8 {
        return Err(unsupported("precision other than 8"));
    }
    let height = usize::from(u16::from_be_bytes([seg[1], seg[2]]));
    let width = usize::from(u16::from_be_bytes([seg[3], seg[4]]));
    let n = usize::from(seg[5]);
    if width == 0 || height == 0 || seg.len() < 6 + 3 * n {
        return Err(unsupported("DNL or short SOF"));
    }
    let mut comps = Vec::with_capacity(n);
    for c in 0..n {
        let s = &seg[6 + 3 * c..9 + 3 * c];
        if !(1..=4).contains(&(s[1] >> 4)) || !(1..=4).contains(&(s[1] & 15)) {
            return Err(corrupt("sampling factor outside 1..=4"));
        }
        comps.push(Component {
            id: s[0],
            h: usize::from(s[1] >> 4),
            v: usize::from(s[1] & 15),
            tq: usize::from(s[2] & 3),
            ssize: 8,
            plane: Vec::new(),
            stride: 0,
            strip_rows: 0,
            width: 0,
            height: 0,
        });
    }
    Ok(Frame {
        width,
        height,
        process: if marker == 0xC2 {
            Process::Progressive
        } else {
            Process::Sequential
        },
        comps,
    })
}

fn read_header(data: &[u8], partial: bool, assumed: Option<Assumed>) -> Result<(Frame, Parser<'_>, Scan)> {
    let has_soi = data.starts_with(&[0xFF, 0xD8]);
    if !has_soi && !partial {
        return Err(corrupt("no SOI"));
    }
    let mut parser = Parser {
        data,
        at: 2,
        stream: Stream {
            qt: [[0; 64]; 4],
            huffman: Vec::new(),
            restart_interval: 0,
            adobe_transform: None,
        },
        partial,
        assumed,
    };
    if !has_soi {
        parser.at = parser.next_known_marker(0);
    }
    let mut frame = None;
    let scan = loop {
        match parser.next(frame.as_ref())? {
            Next::Frame(_) if frame.is_some() => return Err(corrupt("second SOF")),
            Next::Frame(f) => frame = Some(f),
            Next::Scan(s) => break s,
            Next::End => return Err(corrupt("no scan")),
        }
    };
    let frame = frame.ok_or_else(|| corrupt("no SOF"))?;
    if partial {
        parser.stream.default_missing_quant(&frame);
    }
    check_layout(&frame, &parser.stream)?;
    Ok((frame, parser, scan))
}

fn check_layout(frame: &Frame, stream: &Stream) -> Result<()> {
    check_layout_of(frame, stream.adobe_transform)
}

fn check_layout_of(frame: &Frame, adobe_transform: Option<u8>) -> Result<()> {
    match frame.comps.len() {
        1 => Ok(()),
        3 | 4 => {
            let c = &frame.comps;
            let (max_h, max_v) = (c[0].h, c[0].v);
            let divides = |c: &Component| max_h.is_multiple_of(c.h) && max_v.is_multiple_of(c.v);
            if c.iter().any(|c| c.h > max_h || c.v > max_v || !divides(c)) {
                return Err(unsupported("sampling factors"));
            }
            if c.len() == 3 && adobe_transform == Some(0) && c[1..].iter().any(|c| (c.h, c.v) != (max_h, max_v)) {
                return Err(unsupported("subsampled RGB JPEG (Adobe transform 0)"));
            }
            Ok(())
        }
        _ => Err(unsupported("component count")),
    }
}

pub(crate) fn decode(data: &[u8], scale: Scale, limits: &Limits) -> Result<Image> {
    decode_with(data, scale, limits, Damage::Tolerate, 1, None)
}

/// With [`Damage::Keep`], a single interleaved sequential scan that ends early or breaks keeps its decoded MCUs and the rest is mid gray; multi-scan and progressive files keep the scans decoded before the damage.
pub(crate) fn decode_with(
    data: &[u8],
    scale: Scale,
    limits: &Limits,
    damage: Damage,
    threads: usize,
    assumed: Option<Assumed>,
) -> Result<Image> {
    decode_into(
        data,
        scale,
        limits,
        damage,
        threads,
        assumed,
        Target::Pixels,
        Vec::new(),
    )
    .map(Decoded::into_image)
}

/// `decode_with` writing `target` into `buffer`, whose allocation the result takes over.
#[allow(clippy::too_many_arguments)]
pub(crate) fn decode_into(
    data: &[u8],
    scale: Scale,
    limits: &Limits,
    damage: Damage,
    threads: usize,
    assumed: Option<Assumed>,
    target: Target,
    buffer: Vec<u8>,
) -> Result<Decoded> {
    #[cfg(target_arch = "x86_64")]
    if crate::cpu::cpu_has!("avx2") && crate::cpu::cpu_has!("bmi2") && crate::cpu::cpu_has!("lzcnt") {
        // SAFETY: the CPU supports what `decode_avx2` is compiled for.
        #[expect(unsafe_code)]
        return unsafe { decode_avx2(data, scale, limits, damage, threads, assumed, target, buffer) };
    }
    decode_impl::<false>(data, scale, limits, damage, threads, assumed, target, buffer)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt")]
#[allow(clippy::too_many_arguments)]
fn decode_avx2(
    data: &[u8],
    scale: Scale,
    limits: &Limits,
    damage: Damage,
    threads: usize,
    assumed: Option<Assumed>,
    target: Target,
    buffer: Vec<u8>,
) -> Result<Decoded> {
    decode_impl::<true>(data, scale, limits, damage, threads, assumed, target, buffer)
}

#[cfg_attr(not(test), expect(dead_code))]
pub(crate) fn decode_portable(data: &[u8], scale: Scale, limits: &Limits) -> Result<Image> {
    decode_impl::<false>(
        data,
        scale,
        limits,
        Damage::Tolerate,
        1,
        None,
        Target::Pixels,
        Vec::new(),
    )
    .map(Decoded::into_image)
}

/// The MCU grid and per-component geometry shared by the sequential and the buffered paths.
struct Geometry {
    gray: bool,
    max_h: usize,
    max_v: usize,
    mcus_x: usize,
    mcus_y: usize,
}

impl Geometry {
    /// Blocks per MCU of component `c` (gray images have 1x1 MCUs whatever the SOF says).
    fn mcu_blocks(&self, c: &Component) -> (usize, usize) {
        if self.gray { (1, 1) } else { (c.h, c.v) }
    }
}

/// Output geometry, per-component scaled sizes and sample planes, and the row writer for `frame` at `scale` that
/// writes into `buffer` (its capacity is reused).
fn prepare(
    frame: &mut Frame,
    scale: Scale,
    (rgb, adobe_transform): (bool, Option<u8>),
    target: Target,
    buffer: Vec<u8>,
) -> (Geometry, Output) {
    let (w, h) = (frame.width, frame.height);
    let gray = frame.comps.len() == 1;
    let max_h = frame.comps.iter().map(|c| c.h).max().unwrap_or(1);
    let max_v = frame.comps.iter().map(|c| c.v).max().unwrap_or(1);
    let min_ss = scale.numerator() as usize;
    // jdmaster.c: a component gets a larger scaled DCT when that avoids upsampling it.
    for c in &mut frame.comps {
        let mut ssize = min_ss;
        while ssize < 8
            && (max_h * min_ss).is_multiple_of(c.h * ssize * 2)
            && (max_v * min_ss).is_multiple_of(c.v * ssize * 2)
        {
            ssize *= 2;
        }
        c.ssize = ssize;
    }
    let (mcus_x, mcus_y) = if gray {
        (w.div_ceil(8), h.div_ceil(8))
    } else {
        (w.div_ceil(8 * max_h), h.div_ceil(8 * max_v))
    };
    let geo = Geometry {
        gray,
        max_h,
        max_v,
        mcus_x,
        mcus_y,
    };
    for c in &mut frame.comps {
        let (bw, bv) = geo.mcu_blocks(c);
        c.stride = mcus_x * bw * c.ssize;
        c.strip_rows = bv * c.ssize;
        c.plane = vec![0; c.stride * c.strip_rows * RING];
        c.width = (w * c.h * c.ssize).div_ceil(max_h * 8);
        c.height = (h * c.v * c.ssize).div_ceil(max_v * 8);
    }

    let (out_w, out_h) = (scale.scaled(w as u32) as usize, scale.scaled(h as u32) as usize);
    let widest = frame.comps.iter().map(|c| c.width).max().unwrap_or(0) + 2;
    let expand: [(usize, usize); 4] = core::array::from_fn(|k| {
        frame.comps.get(k).map_or((1, 1), |c| {
            (max_h * min_ss / (c.h * c.ssize), max_v * min_ss / (c.v * c.ssize))
        })
    });
    let mut planes = Vec::new();
    let rgba = target == Target::Rgba;
    let stored = target == Target::CmykStored;
    let cmyk = (frame.comps.len() == 4 && target != Target::Planes).then_some(CmykLayout {
        ycck: adobe_transform == Some(2) && !stored,
        inverted: adobe_transform.is_some() && !stored,
    });
    let color_channels = match (gray, cmyk) {
        (true, _) => 1,
        (_, Some(_)) => 4,
        _ => 3,
    };
    let mut len = out_w * out_h * if rgba { 4 } else { color_channels };
    if target == Target::Planes {
        len = 0;
        for c in &frame.comps {
            planes.push(PlaneRect {
                offset: len,
                width: c.width,
                height: c.height,
                strip_rows: c.strip_rows,
            });
            len += c.width * c.height;
        }
    }
    let mut pixels = buffer;
    pixels.clear();
    pixels.resize(len, 0);
    let out = Output {
        mcu_base: 0,
        width: out_w,
        height: out_h,
        luma_strip: frame.comps[0].strip_rows,
        gray,
        rgb,
        keep_ycc: target == Target::YccStored,
        rgba,
        staging: if rgba || cmyk.is_some() {
            vec![0; out_w * color_channels]
        } else {
            Vec::new()
        },
        do_fancy: min_ss > 1,
        expand,
        cmyk,
        keep_inks: target.keeps_inks(),
        planes,
        pixels,
        rows: core::array::from_fn(|_| vec![0; out_w + 2]),
        scratch: Scratch {
            sums: vec![0; widest],
            even: vec![0; widest],
            odd: vec![0; widest],
        },
    };
    (geo, out)
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn decode_impl<const AVX2: bool>(
    data: &[u8],
    scale: Scale,
    limits: &Limits,
    damage: Damage,
    threads: usize,
    assumed: Option<Assumed>,
    target: Target,
    buffer: Vec<u8>,
) -> Result<Decoded> {
    let threads = crate::threading::resolve(threads);
    let (mut frame, mut parser, first) = read_header(data, damage.keeps(), assumed)?;
    limits.check(frame.width as u32, frame.height as u32, frame.comps.len(), 1)?;
    let rgb = parser.stream.adobe_transform == Some(0) && frame.comps.len() == 3;
    check_target(rgb, frame.comps.len(), target)?;
    let (geo, mut out) = prepare(&mut frame, scale, (rgb, parser.stream.adobe_transform), target, buffer);
    let in_frame_order = first.comps.iter().copied().eq(0..frame.comps.len());
    if frame.process == Process::Sequential && in_frame_order {
        let banded = !damage.keeps()
            && threads > 1
            && decode_sequential_banded::<AVX2>(data, &frame, &geo, &parser.stream, &first, &mut out, damage, threads)?
                .is_some();
        if !banded {
            decode_sequential::<AVX2>(data, &mut frame, &geo, &parser.stream, &first, &mut out, damage)?;
        }
    } else {
        decode_buffered::<AVX2>(&mut frame, &geo, &mut parser, first, limits, &mut out, damage, threads)?;
    }
    Ok(out.finish())
}

fn check_target(rgb: bool, components: usize, target: Target) -> Result<()> {
    if rgb && target == Target::Planes {
        return Err(unsupported("YCbCr planes of an RGB JPEG (Adobe transform 0)"));
    }
    if components == 4 && target == Target::Planes {
        return Err(unsupported("YCbCr planes of a four-component JPEG"));
    }
    if components != 4 && target.keeps_inks() {
        return Err(unsupported("ink amounts of a stream without four components"));
    }
    Ok(())
}

/// Dequantised IDCT of one block into its component's ring of MCU rows.
#[inline(always)]
fn put_block<const AVX2: bool>(c: &mut Component, q: &Quant, block: &[i16; 64], dc_only: bool, at: (usize, usize)) {
    let (my, bx_row) = at;
    let at = (my % RING) * c.strip_rows * c.stride + bx_row;
    if dc_only {
        // What every islow/reduced IDCT gives for a DC-only block (their `dcval` shortcuts).
        let v = clamp_sample(descale(i32::from(block[0]) * q.q32[0], 3));
        if c.ssize == 8 {
            for r in 0..8 {
                let row = at + r * c.stride;
                c.plane[row..row + 8].copy_from_slice(&[v; 8]);
            }
        } else {
            for r in 0..c.ssize {
                c.plane[at + r * c.stride..at + r * c.stride + c.ssize].fill(v);
            }
        }
    } else {
        idct::<AVX2>(block, &q.q32, &q.q16, c.ssize, &mut c.plane[at..], c.stride);
    }
}

struct Quant {
    q32: [i32; 64],
    /// 16-bit copy for the pmaddwd IDCT (as libjpeg-turbo's SIMD dequantisation: the product is kept in 16 bits).
    q16: [i16; 64],
}

impl Quant {
    fn new(q: &[u16; 64]) -> Self {
        Self {
            q32: q.map(i32::from),
            q16: q.map(|v| v as i16),
        }
    }
}

/// The quantised coefficients of one component, blocks in raster order, each in natural order.
pub(super) struct CoefComp {
    pub id: u8,
    pub h: usize,
    pub v: usize,
    pub blocks_w: usize,
    pub blocks_h: usize,
    pub quant: [u16; 64],
    pub blocks: Vec<[i16; 64]>,
}

pub(super) struct Coefficients {
    pub width: usize,
    pub height: usize,
    pub precision: u8,
    pub comps: Vec<CoefComp>,
}

/// Entropy-decodes every scan of a Huffman stream (sequential or progressive) into coefficient blocks without the IDCT,
/// for the lossless transformations.
pub(super) fn read_coefficients(data: &[u8], limits: &Limits) -> Result<Coefficients> {
    read_coefficients_with(data, limits, Damage::Tolerate)
}

pub(super) fn read_coefficients_with(data: &[u8], limits: &Limits, damage: Damage) -> Result<Coefficients> {
    let (frame, mut parser, first) = read_header(data, false, None)?;
    limits.check(frame.width as u32, frame.height as u32, frame.comps.len(), 2)?;
    let gray = frame.comps.len() == 1;
    let max_h = frame.comps.iter().map(|c| c.h).max().unwrap_or(1);
    let max_v = frame.comps.iter().map(|c| c.v).max().unwrap_or(1);
    let (mcus_x, mcus_y) = if gray {
        (frame.width.div_ceil(8), frame.height.div_ceil(8))
    } else {
        (frame.width.div_ceil(8 * max_h), frame.height.div_ceil(8 * max_v))
    };
    let geo = Geometry {
        gray,
        max_h,
        max_v,
        mcus_x,
        mcus_y,
    };
    let zigzag = frame.process == Process::Progressive;
    let Collected {
        planes,
        quant: latched,
        widths,
        ..
    } = collect_coefficients(&frame, &geo, &mut parser, first, limits, damage)?;
    let comps = frame
        .comps
        .iter()
        .zip(planes)
        .zip(latched.iter().zip(&widths))
        .map(|((c, plane), (quant, &blocks_w))| {
            let (h, v) = geo.mcu_blocks(c);
            let blocks = plane
                .blocks
                .iter()
                .zip(&plane.ac_nonzero)
                .map(|(block, &ac)| {
                    if !zigzag {
                        return *block;
                    }
                    let mut natural = [0_i16; 64];
                    natural[0] = block[0];
                    let mut m = ac;
                    while m != 0 {
                        let z = m.trailing_zeros() as usize & 63;
                        natural[NATURAL_ORDER[z] & 63] = block[z];
                        m &= m - 1;
                    }
                    natural
                })
                .collect();
            CoefComp {
                id: c.id,
                h,
                v,
                blocks_w,
                blocks_h: mcus_y * v,
                quant: quant.unwrap_or([0; 64]),
                blocks,
            }
        })
        .collect();
    Ok(Coefficients {
        precision: 8,
        width: frame.width,
        height: frame.height,
        comps,
    })
}

/// Pixels of coefficients entropy-decoded elsewhere (arithmetic streams): the same IDCT, upsampling and colour
/// conversion as the Huffman path. Layouts and colour transforms the fast path refuses stay `Unsupported`.
pub(super) fn decode_coefficients(
    coefficients: Coefficients,
    adobe_transform: Option<u8>,
    scale: Scale,
    limits: &Limits,
    target: Target,
) -> Result<Decoded> {
    if coefficients.precision != 8 {
        return Err(unsupported("precision other than 8"));
    }
    #[cfg(target_arch = "x86_64")]
    if crate::cpu::cpu_has!("avx2") && crate::cpu::cpu_has!("bmi2") && crate::cpu::cpu_has!("lzcnt") {
        // SAFETY: the CPU supports what `coefficients_avx2` is compiled for.
        #[expect(unsafe_code)]
        return unsafe { coefficients_avx2(coefficients, adobe_transform, scale, limits, target) };
    }
    coefficients_impl::<false>(coefficients, adobe_transform, scale, limits, target)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt")]
fn coefficients_avx2(
    c: Coefficients,
    adobe_transform: Option<u8>,
    scale: Scale,
    limits: &Limits,
    target: Target,
) -> Result<Decoded> {
    coefficients_impl::<true>(c, adobe_transform, scale, limits, target)
}

#[inline(always)]
fn coefficients_impl<const AVX2: bool>(
    coefficients: Coefficients,
    adobe_transform: Option<u8>,
    scale: Scale,
    limits: &Limits,
    target: Target,
) -> Result<Decoded> {
    let mut frame = Frame {
        width: coefficients.width,
        height: coefficients.height,
        process: Process::Sequential,
        comps: coefficients
            .comps
            .iter()
            .map(|c| Component {
                id: c.id,
                h: c.h,
                v: c.v,
                tq: 0,
                ssize: 8,
                plane: Vec::new(),
                stride: 0,
                strip_rows: 0,
                width: 0,
                height: 0,
            })
            .collect(),
    };
    check_layout_of(&frame, adobe_transform)?;
    limits.check(frame.width as u32, frame.height as u32, frame.comps.len(), 1)?;
    let rgb = adobe_transform == Some(0) && frame.comps.len() == 3;
    check_target(rgb, frame.comps.len(), target)?;
    let (geo, mut out) = prepare(&mut frame, scale, (rgb, adobe_transform), target, Vec::new());
    let mut widths = Vec::with_capacity(frame.comps.len());
    let mut planes = Vec::with_capacity(frame.comps.len());
    let mut quants = Vec::with_capacity(frame.comps.len());
    for (c, source) in frame.comps.iter().zip(coefficients.comps) {
        let (bw, bv) = geo.mcu_blocks(c);
        let (blocks_w, blocks_h) = (geo.mcus_x * bw, geo.mcus_y * bv);
        if source.blocks_w != blocks_w || source.blocks.len() < blocks_w * blocks_h {
            return Err(unsupported("coefficient layout"));
        }
        quants.push(Quant::new(&source.quant));
        widths.push(blocks_w);
        planes.push(Plane {
            ac_nonzero: vec![0; source.blocks.len()],
            blocks: source.blocks,
        });
    }
    emit_buffered::<AVX2>(&mut frame, &geo, &planes, &quants, &widths, false, &mut out, 1);
    Ok(out.finish())
}

/// One interleaved scan holding every component, decoded and written out MCU row by MCU row.
#[inline(always)]
fn decode_sequential<const AVX2: bool>(
    data: &[u8],
    frame: &mut Frame,
    geo: &Geometry,
    stream: &Stream,
    scan: &Scan,
    out: &mut Output,
    damage: Damage,
) -> Result<()> {
    let partial = damage.keeps();
    let n = frame.comps.len();
    let dcs: Vec<Huffman> = (0..n)
        .map(|k| stream.table(0, scan.td[k], scan.tables))
        .collect::<Result<_>>()?;
    let acs: Vec<Huffman> = (0..n)
        .map(|k| stream.table(1, scan.ta[k], scan.tables))
        .collect::<Result<_>>()?;
    let quants: Vec<Quant> = frame.comps.iter().map(|c| Quant::new(&stream.qt[c.tq])).collect();
    let mut bits = Bits {
        data,
        at: scan.start,
        acc: 0,
        count: 0,
        marker: None,
        padded: 0,
    };
    let mut preds = [0_i32; MAX_COMPS_IN_SCAN];
    let restart = scan.restart_interval;
    let mut next_rst = 0_u8;
    let mut failed = false;
    let mut resume: Option<(usize, u8)> = None;
    let mut fresh = false;
    let mut first_failed_row: Option<usize> = None;
    for my in 0..geo.mcus_y {
        for mx in 0..geo.mcus_x {
            let index = my * geo.mcus_x + mx;
            if let Some((at, number)) = resume
                && index >= at
            {
                resume = None;
                failed = false;
                fresh = true;
                preds = [0; MAX_COMPS_IN_SCAN];
                next_rst = (number + 1) & 7;
            }
            if !failed {
                let mut step = Ok(());
                if restart != 0 && index != 0 && index.is_multiple_of(restart) {
                    if fresh {
                        fresh = false;
                    } else {
                        step = bits.restart(next_rst);
                        next_rst = (next_rst + 1) & 7;
                        preds = [0; MAX_COMPS_IN_SCAN];
                    }
                }
                if step.is_ok() {
                    let tables = (dcs.as_slice(), acs.as_slice(), quants.as_slice());
                    step = decode_mcu::<AVX2>(&mut bits, &mut frame.comps, geo, tables, &mut preds, (mx, my));
                }
                if step.is_ok() && damage != Damage::Tolerate && bits.overrun() {
                    step = Err(corrupt("truncated scan").with_kind(crate::ErrorKind::Truncated));
                }
                if let Err(e) = step {
                    if !partial || index == 0 {
                        return Err(e);
                    }
                    failed = true;
                    first_failed_row.get_or_insert(my);
                    if restart != 0
                        && let Some(number) = bits.find_restart()
                    {
                        // The marker ends interval `index / restart` unless whole intervals were lost with it.
                        let interval = index / restart;
                        let skipped = (usize::from(number) + 8 - interval % 8) % 8;
                        resume = Some(((interval + 1 + skipped) * restart, number));
                        bits.restart(number)?;
                    }
                }
            }
            if failed {
                gray_mcu(frame, geo, (mx, my));
            }
        }
        if my > 0 {
            out.emit::<AVX2>(&frame.comps, my - 1);
        }
    }
    out.emit::<AVX2>(&frame.comps, geo.mcus_y - 1);
    if partial {
        record_extent(frame, first_failed_row, out.height);
    }
    Ok(())
}

/// Reports the output rows above the first MCU row that was not read.
fn record_extent(frame: &Frame, first_failed_row: Option<usize>, height: usize) {
    let max_v = frame.comps.iter().map(|c| c.v).max().unwrap_or(1);
    let upsampling_reach = usize::from(frame.comps.iter().any(|c| c.v < max_v));
    let valid = first_failed_row.map_or(height, |row| {
        (row * frame.comps[0].strip_rows)
            .saturating_sub(upsampling_reach)
            .min(height)
    });
    crate::report::record_rows(valid, height);
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Offsets of the `RSTn` markers of the scan that starts at `start`, in order; `None` when a marker is out of sequence.
fn restart_offsets(data: &[u8], start: usize) -> Option<Vec<usize>> {
    let mut offsets = Vec::new();
    let mut at = start;
    while let Some(found) = data.get(at..)?.iter().position(|&b| b == 0xFF) {
        at += found;
        match *data.get(at + 1)? {
            0x00 => at += 2,
            0xFF => at += 1,
            m @ 0xD0..=0xD7 => {
                if usize::from(m - 0xD0) != offsets.len() % 8 {
                    return None;
                }
                offsets.push(at);
                at += 2;
            }
            _ => break,
        }
    }
    Some(offsets)
}

/// A sequential scan with restart intervals decoded in bands of MCU rows on several threads: every band starts at a
/// restart boundary at or above the MCU row before its first row (the chroma upsampling needs it), decodes through the
/// first row of the next band and writes only its own pixel rows. `Ok(None)` when the layout does not allow it
/// (the caller decodes serially), `Ok(Some(()))` when the output is complete.
fn decode_sequential_banded<const AVX2: bool>(
    data: &[u8],
    frame: &Frame,
    geo: &Geometry,
    stream: &Stream,
    scan: &Scan,
    out: &mut Output,
    damage: Damage,
    threads: usize,
) -> Result<Option<()>> {
    let restart = scan.restart_interval;
    // the entropy decoding of every coefficient dominates a scaled decode, so the source decides, not the output
    let big = frame.width * frame.height >= crate::threading::MIN_PARALLEL_BYTES / 3;
    if restart == 0 || !big || geo.mcus_y < 4 {
        return Ok(None);
    }
    let intervals = (geo.mcus_x * geo.mcus_y).div_ceil(restart);
    let step_rows = restart / gcd(restart, geo.mcus_x);
    let wanted = geo.mcus_y.div_ceil(crate::threading::resolve(threads));
    let per_band = wanted.div_ceil(step_rows) * step_rows;
    if intervals < 2 || per_band >= geo.mcus_y || 2 * step_rows > per_band {
        return Ok(None);
    }
    let Some(markers) = restart_offsets(data, scan.start) else {
        return Ok(None);
    };
    if markers.len() + 1 < intervals {
        return Ok(None);
    }
    let n = frame.comps.len();
    let dcs: Vec<Huffman> = (0..n)
        .map(|k| stream.table(0, scan.td[k], scan.tables))
        .collect::<Result<_>>()?;
    let acs: Vec<Huffman> = (0..n)
        .map(|k| stream.table(1, scan.ta[k], scan.tables))
        .collect::<Result<_>>()?;
    let quants: Vec<Quant> = frame.comps.iter().map(|c| Quant::new(&stream.qt[c.tq])).collect();
    let bands: Vec<(usize, usize)> = (0..geo.mcus_y)
        .step_by(per_band)
        .map(|first| (first, (first + per_band).min(geo.mcus_y)))
        .collect();
    let shared_out = &*out;
    let done = crate::threading::map_parallel(&bands, threads, |&(m0, m1)| -> Result<Output> {
        let first_row = if m0 == 0 { 0 } else { m0 - step_rows };
        let interval = first_row * geo.mcus_x / restart;
        let at = if interval == 0 {
            scan.start
        } else {
            markers[interval - 1]
        };
        let mut bits = Bits {
            data,
            at,
            acc: 0,
            count: 0,
            marker: None,
            padded: 0,
        };
        let mut comps = frame.comps.clone();
        let mut local = shared_out.band(m0..m1);
        let mut preds = [0_i32; MAX_COMPS_IN_SCAN];
        let mut next_rst = if interval == 0 { 0 } else { ((interval - 1) % 8) as u8 };
        let mut mcu_count = first_row * geo.mcus_x;
        for my in first_row..=m1.min(geo.mcus_y - 1) {
            for mx in 0..geo.mcus_x {
                if mcu_count != 0 && mcu_count.is_multiple_of(restart) {
                    bits.restart(next_rst)?;
                    next_rst = (next_rst + 1) & 7;
                    preds = [0; MAX_COMPS_IN_SCAN];
                }
                let tables = (dcs.as_slice(), acs.as_slice(), quants.as_slice());
                decode_mcu::<AVX2>(&mut bits, &mut comps, geo, tables, &mut preds, (mx, my))?;
                if damage == Damage::Reject && bits.overrun() {
                    return Err(corrupt("truncated scan").with_kind(crate::ErrorKind::Truncated));
                }
                mcu_count += 1;
            }
            if my > m0 {
                local.emit::<AVX2>(&comps, my - 1);
            }
        }
        if m1 == geo.mcus_y {
            local.emit::<AVX2>(&comps, geo.mcus_y - 1);
        }
        Ok(local)
    });
    for band in done {
        out.merge(&band?);
    }
    Ok(Some(()))
}

#[inline(always)]
fn decode_mcu<const AVX2: bool>(
    bits: &mut Bits<'_>,
    comps: &mut [Component],
    geo: &Geometry,
    tables: (&[Huffman], &[Huffman], &[Quant]),
    preds: &mut [i32; MAX_COMPS_IN_SCAN],
    (mx, my): (usize, usize),
) -> Result<()> {
    let (dcs, acs, quants) = tables;
    for (ci, c) in comps.iter_mut().enumerate() {
        let (bh, bv) = geo.mcu_blocks(c);
        for yy in 0..bv {
            for xx in 0..bh {
                let mut block = [0; 64];
                let (dc, dc_only) = decode_block(bits, &dcs[ci], &acs[ci], preds[ci], &mut block)?;
                preds[ci] = dc;
                let at = yy * c.ssize * c.stride + (mx * bh + xx) * c.ssize;
                put_block::<AVX2>(c, &quants[ci], &block, dc_only, (my, at));
            }
        }
    }
    Ok(())
}

fn gray_mcu(frame: &mut Frame, geo: &Geometry, (mx, my): (usize, usize)) {
    for c in &mut frame.comps {
        let (bh, _) = geo.mcu_blocks(c);
        let width = bh * c.ssize;
        for row in 0..c.strip_rows {
            let at = ((my % RING) * c.strip_rows + row) * c.stride + mx * width;
            c.plane[at..at + width].fill(128);
        }
    }
}

/// Runs every scan into whole-image coefficient planes (progressive ones in zigzag order); also returns the
/// quantisation table each component had when its first scan started and the blocks per row of every plane.
/// The coefficients of a whole file.
struct Collected {
    planes: Vec<Plane>,
    /// The quantisation table each component had at its first scan.
    quant: Vec<Option<[u16; 64]>>,
    /// Blocks per row of every plane.
    widths: Vec<usize>,
    /// Leading MCU rows of which the first scan of every component was read.
    valid_mcu_rows: usize,
}

fn collect_coefficients(
    frame: &Frame,
    geo: &Geometry,
    parser: &mut Parser<'_>,
    first: Scan,
    limits: &Limits,
    damage: Damage,
) -> Result<Collected> {
    let partial = damage.keeps();
    let widths: Vec<usize> = frame.comps.iter().map(|c| geo.mcus_x * geo.mcu_blocks(c).0).collect();
    let blocks: u64 = frame
        .comps
        .iter()
        .zip(&widths)
        .map(|(c, &bw)| (bw * geo.mcus_y * geo.mcu_blocks(c).1) as u64)
        .sum();
    let bytes = blocks * (128 + 8);
    if bytes > limits.max_bytes {
        return Err(Error::LimitExceeded {
            what: "DCT coefficient bytes",
            value: bytes,
            limit: limits.max_bytes,
        });
    }
    let mut coefs: Vec<Plane> = frame
        .comps
        .iter()
        .zip(&widths)
        .map(|(c, &bw)| {
            let n = bw * geo.mcus_y * geo.mcu_blocks(c).1;
            Plane {
                blocks: vec![[0; 64]; n],
                ac_nonzero: vec![0; n],
            }
        })
        .collect();
    let mut latched: Vec<Option<[u16; 64]>> = vec![None; frame.comps.len()];
    let mut scan = Some(first);
    let mut scans = 0;
    let mut broken = vec![false; frame.comps.len()];
    let mut valid_mcu_rows = vec![0; frame.comps.len()];
    while let Some(s) = scan {
        scans += 1;
        if scans > MAX_SCANS {
            return Err(corrupt(format!("more than {MAX_SCANS} scans")));
        }
        let mut stop_at = s.start;
        // A refinement adds bits to coefficients a lost scan never set, which would only add noise.
        let skip = partial && s.ah != 0 && s.comps.iter().any(|&ci| broken[ci]);
        if !skip {
            for &ci in &s.comps {
                latched[ci].get_or_insert(parser.stream.qt[frame.comps[ci].tq]);
            }
            let mut bits = Bits {
                data: parser.data,
                at: s.start,
                acc: 0,
                count: 0,
                marker: None,
                padded: 0,
            };
            let failed_row = Cell::new(None);
            let decoded = decode_scan(
                frame,
                geo,
                &parser.stream,
                &s,
                &widths,
                &mut coefs,
                &mut bits,
                partial.then_some(&failed_row),
            );
            if s.ss == 0 && s.ah == 0 {
                let rows = match (failed_row.get(), &decoded) {
                    (Some(row), _) => row,
                    (None, Ok(())) => geo.mcus_y,
                    (None, Err(_)) => 0,
                };
                for &ci in &s.comps {
                    valid_mcu_rows[ci] = rows;
                }
            }
            if partial && (decoded.is_err() || bits.overrun()) {
                for &ci in &s.comps {
                    broken[ci] = true;
                }
            } else {
                decoded?;
                if damage == Damage::Reject && bits.overrun() {
                    return Err(corrupt("truncated scan").with_kind(crate::ErrorKind::Truncated));
                }
            }
            stop_at = bits.at;
        }
        parser.skip_entropy(stop_at);
        scan = if partial {
            parser.next_scan_lenient(frame)
        } else {
            match parser.next(Some(frame))? {
                Next::Scan(s) => Some(s),
                Next::End => None,
                Next::Frame(_) => return Err(corrupt("second SOF")),
            }
        };
    }
    Ok(Collected {
        planes: coefs,
        quant: latched,
        widths,
        valid_mcu_rows: valid_mcu_rows.into_iter().min().unwrap_or(0),
    })
}

/// Every scan into a whole-image coefficient buffer (progressive in zigzag order, sequential with several scans in
/// natural order), then the IDCT and output MCU row by MCU row.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn decode_buffered<const AVX2: bool>(
    frame: &mut Frame,
    geo: &Geometry,
    parser: &mut Parser<'_>,
    first: Scan,
    limits: &Limits,
    out: &mut Output,
    damage: Damage,
    threads: usize,
) -> Result<()> {
    let read = collect_coefficients(&*frame, geo, parser, first, limits, damage)?;
    let zigzag = frame.process == Process::Progressive;
    let quants: Vec<Quant> = read.quant.iter().map(|q| Quant::new(&q.unwrap_or([0; 64]))).collect();
    emit_buffered::<AVX2>(frame, geo, &read.planes, &quants, &read.widths, zigzag, out, threads);
    if damage.keeps() {
        let failed_row = (read.valid_mcu_rows < geo.mcus_y).then_some(read.valid_mcu_rows);
        record_extent(frame, failed_row, out.height);
    }
    Ok(())
}

/// The IDCT and output, MCU row by MCU row, of whole-image coefficient planes; with `threads` above 1 the MCU rows
/// are split in bands, each band rebuilds the two rows it needs above it and writes its own pixel rows.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn emit_buffered<const AVX2: bool>(
    frame: &mut Frame,
    geo: &Geometry,
    coefs: &[Plane],
    quants: &[Quant],
    widths: &[usize],
    zigzag: bool,
    out: &mut Output,
    threads: usize,
) {
    let threads = crate::threading::resolve(threads);
    let big = out.width * out.height >= crate::threading::MIN_PARALLEL_BYTES / 3;
    if threads < 2 || !big || geo.mcus_y < 2 * threads {
        emit_band::<AVX2>(
            &mut frame.comps,
            geo,
            (coefs, quants, widths, zigzag),
            out,
            0..geo.mcus_y,
        );
        return;
    }
    let per_band = geo.mcus_y.div_ceil(threads);
    let bands: Vec<core::ops::Range<usize>> = (0..geo.mcus_y)
        .step_by(per_band)
        .map(|first| first..(first + per_band).min(geo.mcus_y))
        .collect();
    let shared_out = &*out;
    let comps = &frame.comps;
    let done = crate::threading::map_parallel(&bands, threads, |band| {
        let mut local = shared_out.band(band.clone());
        let mut local_comps = comps.clone();
        emit_band::<AVX2>(
            &mut local_comps,
            geo,
            (coefs, quants, widths, zigzag),
            &mut local,
            band.clone(),
        );
        local
    });
    for band in done {
        out.merge(&band);
    }
}

/// IDCT of the MCU rows `rows` (plus the one above, which the chroma upsampling of the first row needs) and the
/// output of exactly those rows.
#[inline(always)]
fn emit_band<const AVX2: bool>(
    comps: &mut [Component],
    geo: &Geometry,
    source: (&[Plane], &[Quant], &[usize], bool),
    out: &mut Output,
    rows: core::ops::Range<usize>,
) {
    let (coefs, quants, widths, zigzag) = source;
    let last = (rows.end).min(geo.mcus_y - 1);
    for my in rows.start.saturating_sub(1)..=last {
        for (ci, c) in comps.iter_mut().enumerate() {
            let bv = geo.mcu_blocks(c).1;
            let bw = widths[ci];
            for yy in 0..bv {
                let row = (my * bv + yy) * bw..(my * bv + yy + 1) * bw;
                let plane = &coefs[ci];
                for (bx, (block, &ac)) in plane.blocks[row.clone()].iter().zip(&plane.ac_nonzero[row]).enumerate() {
                    let at = yy * c.ssize * c.stride + bx * c.ssize;
                    if zigzag {
                        let mut natural = [0_i16; 64];
                        natural[0] = block[0];
                        let mut m = ac;
                        while m != 0 {
                            let z = m.trailing_zeros() as usize & 63;
                            natural[NATURAL_ORDER[z] & 63] = block[z];
                            m &= m - 1;
                        }
                        put_block::<AVX2>(c, &quants[ci], &natural, ac == 0, (my, at));
                    } else {
                        let dc_only = block[1..].iter().all(|&v| v == 0);
                        put_block::<AVX2>(c, &quants[ci], block, dc_only, (my, at));
                    }
                }
            }
        }
        if my > rows.start {
            out.emit::<AVX2>(comps, my - 1);
        }
    }
    if rows.end == geo.mcus_y {
        out.emit::<AVX2>(comps, geo.mcus_y - 1);
    }
}

/// Progressive scans keep blocks in zigzag order (band positions are indices, non-zero masks are contiguous);
/// libjpeg's `jpeg_natural_order` maps the 16 positions past the end to the last coefficient, so does this.
#[inline(always)]
fn zz(k: usize) -> usize {
    k.min(63)
}

/// One component's blocks; progressive scans also track which AC positions (zigzag bits) are non-zero.
struct Plane {
    blocks: Vec<[i16; 64]>,
    ac_nonzero: Vec<u64>,
}

/// Bits `from..=to` (empty when `from > to`; `to` <= 63).
#[inline(always)]
fn band_mask(from: usize, to: usize) -> u64 {
    if from > to {
        return 0;
    }
    (u64::MAX >> (63 - to)) & (u64::MAX << from)
}

/// What one block of a scan does to the coefficient buffer.
trait ScanBlocks {
    /// `k`: the component's position in the scan.
    fn block(&mut self, bits: &mut Bits<'_>, block: &mut [i16; 64], ac_nonzero: &mut u64, k: usize) -> Result<()>;
    fn restart(&mut self);
}

struct SequentialBlocks {
    dc: Vec<Huffman>,
    ac: Vec<Huffman>,
    preds: [i32; MAX_COMPS_IN_SCAN],
}

impl ScanBlocks for SequentialBlocks {
    #[inline(always)]
    fn block(&mut self, bits: &mut Bits<'_>, block: &mut [i16; 64], _: &mut u64, k: usize) -> Result<()> {
        self.preds[k] = decode_block(bits, &self.dc[k], &self.ac[k], self.preds[k], block)?.0;
        Ok(())
    }

    fn restart(&mut self) {
        self.preds = [0; MAX_COMPS_IN_SCAN];
    }
}

struct DcFirst {
    dc: Vec<Huffman>,
    preds: [i32; MAX_COMPS_IN_SCAN],
    al: u32,
}

impl ScanBlocks for DcFirst {
    #[inline(always)]
    fn block(&mut self, bits: &mut Bits<'_>, block: &mut [i16; 64], _: &mut u64, k: usize) -> Result<()> {
        let s = u32::from(bits.symbol(&self.dc[k])?);
        if s > 16 {
            return Err(corrupt("DC category above 16"));
        }
        self.preds[k] = self.preds[k].wrapping_add(bits.receive(s));
        block[0] = (self.preds[k] << self.al) as i16;
        Ok(())
    }

    fn restart(&mut self) {
        self.preds = [0; MAX_COMPS_IN_SCAN];
    }
}

struct DcRefine {
    p1: i16,
}

impl ScanBlocks for DcRefine {
    #[inline(always)]
    fn block(&mut self, bits: &mut Bits<'_>, block: &mut [i16; 64], _: &mut u64, _: usize) -> Result<()> {
        if bits.bit() {
            block[0] |= self.p1;
        }
        Ok(())
    }

    fn restart(&mut self) {}
}

struct AcFirst {
    ac: Huffman,
    ss: usize,
    se: usize,
    al: u32,
    eobrun: u32,
}

impl ScanBlocks for AcFirst {
    #[inline(always)]
    fn block(&mut self, bits: &mut Bits<'_>, block: &mut [i16; 64], nonzero: &mut u64, _: usize) -> Result<()> {
        if self.eobrun > 0 {
            self.eobrun -= 1;
            return Ok(());
        }
        let mut k = self.ss;
        while k <= self.se {
            if bits.count < AC_BITS {
                bits.fill();
            }
            let (value, advance, len) = self.ac.ac[(bits.acc >> (64 - AC_BITS)) as usize];
            if len > 0 {
                bits.consume(u32::from(len));
                if advance == EOB {
                    break;
                }
                // ZRL stores its zero at a position that is still zero.
                k += usize::from(advance);
                let v = (i32::from(value) << self.al) as i16;
                block[zz(k - 1)] = v;
                *nonzero |= u64::from(v != 0) << zz(k - 1);
                continue;
            }
            let sym = bits.symbol(&self.ac)?;
            let (r, s) = (u32::from(sym >> 4), u32::from(sym & 15));
            if s != 0 {
                k += r as usize;
                let v = (bits.receive(s) << self.al) as i16;
                block[zz(k)] = v;
                *nonzero |= u64::from(v != 0) << zz(k);
                k += 1;
            } else if r == 15 {
                k += 16;
            } else {
                self.eobrun = (1 << r) - 1;
                if r > 0 {
                    self.eobrun += bits.bits(r);
                }
                break;
            }
        }
        Ok(())
    }

    fn restart(&mut self) {
        self.eobrun = 0;
    }
}

struct AcRefine {
    ac: Huffman,
    ss: usize,
    se: usize,
    p1: i16,
    m1: i16,
    eobrun: u32,
}

impl AcRefine {
    /// A correction bit for each already non-zero coefficient in `mask`, in order: 1 grows its magnitude by `p1`.
    #[inline(always)]
    fn correct_all(&self, bits: &mut Bits<'_>, block: &mut [i16; 64], mut mask: u64) {
        while mask != 0 {
            let coef = &mut block[mask.trailing_zeros() as usize & 63];
            if bits.bit() && *coef & self.p1 == 0 {
                *coef = coef.wrapping_add(if *coef >= 0 { self.p1 } else { self.m1 });
            }
            mask &= mask - 1;
        }
    }
}

impl ScanBlocks for AcRefine {
    #[inline(always)]
    fn block(&mut self, bits: &mut Bits<'_>, block: &mut [i16; 64], ac_nonzero: &mut u64, _: usize) -> Result<()> {
        let se = self.se;
        let mut k = self.ss;
        // Positions are only refined or newly set behind `k`, so the mask stays right for everything ahead.
        let nonzero = *ac_nonzero;
        if self.eobrun == 0 {
            while k <= se {
                let sym = bits.symbol(&self.ac)?;
                let (r, s) = (sym >> 4, sym & 15);
                let mut value = 0;
                if s != 0 {
                    value = if bits.bit() { self.p1 } else { self.m1 };
                } else if r != 15 {
                    self.eobrun = 1 << r;
                    if r > 0 {
                        self.eobrun += bits.bits(u32::from(r));
                    }
                    break;
                }
                // Stop at the (r + 1)-th zero coefficient, refining the non-zero ones on the way.
                let mut zeros = !nonzero & band_mask(k, se);
                for _ in 0..r {
                    zeros &= zeros.wrapping_sub(1);
                }
                let target = if zeros == 0 {
                    se + 1
                } else {
                    zeros.trailing_zeros() as usize
                };
                self.correct_all(bits, block, nonzero & band_mask(k, target.min(se)));
                k = target;
                if value != 0 {
                    block[zz(k)] = value;
                    *ac_nonzero |= 1 << zz(k);
                }
                k += 1;
            }
        }
        if self.eobrun > 0 {
            self.correct_all(bits, block, nonzero & band_mask(k, se));
            self.eobrun -= 1;
        }
        Ok(())
    }

    fn restart(&mut self) {
        self.eobrun = 0;
    }
}

/// One scan into the coefficient buffer: `jdphuff.c` for progressive scans, `jdhuff.c` for sequential ones.
fn decode_scan(
    frame: &Frame,
    geo: &Geometry,
    stream: &Stream,
    scan: &Scan,
    widths: &[usize],
    coefs: &mut [Plane],
    bits: &mut Bits<'_>,
    failed_row: Option<&Cell<Option<usize>>>,
) -> Result<()> {
    let ns = scan.comps.len();
    let table =
        |class: u8, k: usize| stream.table(class, if class == 0 { scan.td[k] } else { scan.ta[k] }, scan.tables);
    let tables = |class: u8| (0..ns).map(|k| table(class, k)).collect::<Result<Vec<_>>>();
    let walk = Walk {
        frame,
        geo,
        scan,
        widths,
        failed_row,
    };
    if frame.process == Process::Sequential {
        let mut d = SequentialBlocks {
            dc: tables(0)?,
            ac: tables(1)?,
            preds: [0; MAX_COMPS_IN_SCAN],
        };
        return walk.run(&mut d, coefs, bits);
    }
    let dc_band = scan.ss == 0;
    let bad = if dc_band {
        scan.se != 0
    } else {
        scan.ss > scan.se || scan.se > 63 || ns != 1
    } || (scan.ah != 0 && scan.al + 1 != scan.ah)
        || scan.al > 13;
    if bad {
        return Err(corrupt(format!(
            "bad progression Ss={} Se={} Ah={} Al={}",
            scan.ss, scan.se, scan.ah, scan.al
        )));
    }
    let (ss, se, al) = (scan.ss, scan.se, scan.al);
    match (dc_band, scan.ah) {
        (true, 0) => walk.run(
            &mut DcFirst {
                dc: tables(0)?,
                preds: [0; MAX_COMPS_IN_SCAN],
                al,
            },
            coefs,
            bits,
        ),
        (true, _) => walk.run(&mut DcRefine { p1: 1 << al }, coefs, bits),
        (false, 0) => walk.run(
            &mut AcFirst {
                ac: table(1, 0)?,
                ss,
                se,
                al,
                eobrun: 0,
            },
            coefs,
            bits,
        ),
        (false, _) => walk.run(
            &mut AcRefine {
                ac: table(1, 0)?,
                ss,
                se,
                p1: 1 << al,
                m1: -1 << al,
                eobrun: 0,
            },
            coefs,
            bits,
        ),
    }
}

/// The block order of a scan: MCU by MCU when interleaved, the component's own block grid when not.
struct Walk<'s> {
    frame: &'s Frame,
    geo: &'s Geometry,
    scan: &'s Scan,
    widths: &'s [usize],
    /// A partial decode: a damaged stretch is skipped up to the next restart marker instead of ending the scan, and the
    /// first MCU row that was not read completely is stored here.
    failed_row: Option<&'s Cell<Option<usize>>>,
}

impl Walk<'_> {
    fn partial(&self) -> bool {
        self.failed_row.is_some()
    }

    fn fail(&self, mcu_row: usize) {
        if let Some(row) = self.failed_row
            && row.get().is_none()
        {
            row.set(Some(mcu_row));
        }
    }

    /// A partial decode does not take blocks that were read from the zero padding after the end of the data.
    fn check_overrun(&self, bits: &Bits<'_>) -> Result<()> {
        if self.partial() && bits.overrun() {
            return Err(corrupt("truncated scan").with_kind(crate::ErrorKind::Truncated));
        }
        Ok(())
    }

    fn clear_mcu(&self, coefs: &mut [Plane], mx: usize, my: usize) {
        for &ci in &self.scan.comps {
            let (h, v) = self.geo.mcu_blocks(&self.frame.comps[ci]);
            let stride = self.widths[ci];
            let plane = &mut coefs[ci];
            for yy in 0..v {
                let at = (my * v + yy) * stride + mx * h;
                plane.blocks[at..at + h].fill([0; 64]);
                plane.ac_nonzero[at..at + h].fill(0);
            }
        }
    }

    fn run<D: ScanBlocks>(&self, d: &mut D, coefs: &mut [Plane], bits: &mut Bits<'_>) -> Result<()> {
        let interval = self.scan.restart_interval;
        let mut resync = Resync::default();
        let (frame, geo) = (self.frame, self.geo);
        // `Ok(Some(index))` when the next MCU is to be decoded, `Ok(None)` while skipping a damaged stretch
        let enter = |bits: &mut Bits<'_>, d: &mut D, resync: &mut Resync| -> Result<Option<usize>> {
            let index = resync.index;
            resync.index += 1;
            if let Some((at, number)) = resync.resume {
                if index < at {
                    return Ok(None);
                }
                resync.resume = None;
                resync.fresh = true;
                resync.next_rst = (number + 1) & 7;
                d.restart();
            }
            if interval != 0 && index != 0 && index.is_multiple_of(interval) {
                if resync.fresh {
                    resync.fresh = false;
                } else {
                    bits.restart(resync.next_rst)?;
                    resync.next_rst = (resync.next_rst + 1) & 7;
                    d.restart();
                }
            }
            Ok(Some(index))
        };
        let partial = self.partial();
        let damaged = |bits: &mut Bits<'_>, resync: &mut Resync, error: Error, index: usize| -> Result<()> {
            if !partial || interval == 0 {
                return Err(error);
            }
            let Some(number) = bits.find_restart() else {
                return Err(error);
            };
            // The marker ends interval `index / interval` unless whole intervals were lost with it.
            let current = index / interval;
            let skipped = (usize::from(number) + 8 - current % 8) % 8;
            resync.resume = Some(((current + 1 + skipped) * interval, number));
            bits.restart(number)
        };
        if let [ci] = self.scan.comps[..] {
            let c = &frame.comps[ci];
            let bw = (frame.width * c.h).div_ceil(geo.max_h * 8);
            let bh = (frame.height * c.v).div_ceil(geo.max_v * 8);
            let stride = self.widths[ci];
            let (_, v) = geo.mcu_blocks(c);
            let plane = &mut coefs[ci];
            for by in 0..bh {
                let row = by * stride..by * stride + bw;
                for (block, nz) in plane.blocks[row.clone()].iter_mut().zip(&mut plane.ac_nonzero[row]) {
                    let entered = enter(bits, d, &mut resync).inspect_err(|_| self.fail(by / v));
                    let Some(index) = entered? else {
                        continue;
                    };
                    let step = d.block(bits, block, nz, 0).and_then(|()| self.check_overrun(bits));
                    if let Err(e) = step {
                        if partial && bits.overrun() {
                            *block = [0; 64];
                            *nz = 0;
                        }
                        self.fail(by / v);
                        damaged(bits, &mut resync, e, index)?;
                    }
                }
            }
            return Ok(());
        }
        for my in 0..geo.mcus_y {
            for mx in 0..geo.mcus_x {
                let Some(index) = enter(bits, d, &mut resync).inspect_err(|_| self.fail(my))? else {
                    continue;
                };
                let mcu = (|| -> Result<()> {
                    for (k, &ci) in self.scan.comps.iter().enumerate() {
                        let (h, v) = geo.mcu_blocks(&frame.comps[ci]);
                        let stride = self.widths[ci];
                        for yy in 0..v {
                            let at = (my * v + yy) * stride + mx * h;
                            let plane = &mut coefs[ci];
                            for (block, nz) in plane.blocks[at..at + h]
                                .iter_mut()
                                .zip(&mut plane.ac_nonzero[at..at + h])
                            {
                                d.block(bits, block, nz, k)?;
                            }
                        }
                    }
                    self.check_overrun(bits)
                })();
                if let Err(e) = mcu {
                    if partial && bits.overrun() {
                        self.clear_mcu(coefs, mx, my);
                    }
                    self.fail(my);
                    damaged(bits, &mut resync, e, index)?;
                }
            }
        }
        Ok(())
    }
}

/// Where a scan is among its restart intervals while it skips a damaged stretch.
#[derive(Default)]
struct Resync {
    /// MCUs seen so far.
    index: usize,
    next_rst: u8,
    /// First MCU to decode again and the number of the restart marker that precedes it.
    resume: Option<(usize, u8)>,
    /// The restart marker in front of the current MCU was already consumed.
    fresh: bool,
}

/// Work buffers for one chroma row: column sums and the even/odd output samples of the fancy filters.
#[derive(Clone)]
struct Scratch {
    sums: Vec<u16>,
    even: Vec<u8>,
    odd: Vec<u8>,
}

/// One output row of a chroma component upsampled by (`he`, `ve`), `jdsample.c` style.
#[inline(always)]
fn upsample_row<const AVX2: bool>(
    c: &Component,
    y: usize,
    he: usize,
    ve: usize,
    do_fancy: bool,
    out: &mut [u8],
    scratch: &mut Scratch,
) {
    let row = |r: usize| &c.row(r)[..c.width];
    let dw = c.width;
    match (he, ve) {
        (1, 1) => out.copy_from_slice(&c.row(y)[..out.len()]),
        (2, 1) if do_fancy && dw > 2 => {
            let src = row(y);
            if (AVX2 || !cfg!(target_arch = "x86_64")) && dw >= 18 {
                upsample_fancy_simd::<false>(src, src, out);
                return;
            }
            let (even, odd) = (&mut scratch.even[..dw], &mut scratch.odd[..dw]);
            even[0] = src[0];
            for i in 1..dw {
                even[i] = ((u16::from(src[i]) * 3 + u16::from(src[i - 1]) + 1) >> 2) as u8;
            }
            for i in 0..dw - 1 {
                odd[i] = ((u16::from(src[i]) * 3 + u16::from(src[i + 1]) + 2) >> 2) as u8;
            }
            odd[dw - 1] = src[dw - 1];
            interleave(even, odd, out);
        }
        (2, 2) if do_fancy && dw > 2 => {
            let r = y / 2;
            // Upper output row of a pair blends with the row above, the lower one with the row below; the image
            // edge repeats its own row.
            let other = if y.is_multiple_of(2) {
                r.saturating_sub(1)
            } else {
                (r + 1).min(c.height - 1)
            };
            let (near, far) = (row(r), row(other));
            if (AVX2 || !cfg!(target_arch = "x86_64")) && dw >= 18 {
                upsample_fancy_simd::<true>(near, far, out);
                return;
            }
            let sums = &mut scratch.sums[..dw];
            for i in 0..dw {
                sums[i] = u16::from(near[i]) * 3 + u16::from(far[i]);
            }
            let (even, odd) = (&mut scratch.even[..dw], &mut scratch.odd[..dw]);
            even[0] = ((sums[0] * 4 + 8) >> 4) as u8;
            for i in 1..dw {
                even[i] = ((sums[i] * 3 + sums[i - 1] + 8) >> 4) as u8;
            }
            for i in 0..dw - 1 {
                odd[i] = ((sums[i] * 3 + sums[i + 1] + 7) >> 4) as u8;
            }
            odd[dw - 1] = ((sums[dw - 1] * 4 + 7) >> 4) as u8;
            interleave(even, odd, out);
        }
        (1, 2) if do_fancy => {
            let r = y / 2;
            let (other, bias) = if y.is_multiple_of(2) {
                (r.saturating_sub(1), 1)
            } else {
                ((r + 1).min(c.height - 1), 2)
            };
            let (near, far) = (row(r), row(other));
            for ((o, &n), &f) in out.iter_mut().zip(near).zip(far) {
                *o = ((u16::from(n) * 3 + u16::from(f) + bias) >> 2) as u8;
            }
        }
        _ => {
            let src = row(y / ve);
            if he == 2 {
                let tail = out.len() / 2;
                let (pairs, remainder) = out.as_chunks_mut::<2>();
                for (pair, &v) in pairs.iter_mut().zip(src) {
                    *pair = [v, v];
                }
                if let (Some(last), Some(&v)) = (remainder.first_mut(), src.get(tail)) {
                    *last = v;
                }
            } else {
                for (chunk, &v) in out.chunks_mut(he).zip(src) {
                    chunk.fill(v);
                }
            }
        }
    }
}

/// Fancy h2v1/h2v2 upsampling of one row with the AVX2 kernel for the inner part (`dw >= 18`); writes `out` completely.
#[inline(always)]
fn upsample_fancy_simd<const V2: bool>(near: &[u8], far: &[u8], out: &mut [u8]) {
    let dw = near.len();
    let sum = |i: usize| {
        if V2 {
            u16::from(near[i]) * 3 + u16::from(far[i])
        } else {
            u16::from(near[i])
        }
    };
    let even = |i: usize| {
        if V2 {
            if i == 0 {
                (sum(0) * 4 + 8) >> 4
            } else {
                (sum(i) * 3 + sum(i - 1) + 8) >> 4
            }
        } else if i == 0 {
            sum(0)
        } else {
            (sum(i) * 3 + sum(i - 1) + 1) >> 2
        }
    };
    let odd = |i: usize| {
        if V2 {
            if i == dw - 1 {
                (sum(i) * 4 + 7) >> 4
            } else {
                (sum(i) * 3 + sum(i + 1) + 7) >> 4
            }
        } else if i == dw - 1 {
            sum(i)
        } else {
            (sum(i) * 3 + sum(i + 1) + 2) >> 2
        }
    };
    out[0] = even(0) as u8;
    if out.len() > 1 {
        out[1] = odd(0) as u8;
    }
    #[cfg(target_arch = "x86_64")]
    // SAFETY: `AVX2` is only true inside `decode_avx2`, which runs after the CPU check.
    #[expect(unsafe_code)]
    let done = unsafe { super::simd_x86::upsample_h2_fancy::<V2>(near, far, out) };
    #[cfg(not(target_arch = "x86_64"))]
    let done = upsample_h2_fancy_inner::<V2>(near, far, out);
    for i in done..dw {
        if 2 * i < out.len() {
            out[2 * i] = even(i) as u8;
        }
        if 2 * i + 1 < out.len() {
            out[2 * i + 1] = odd(i) as u8;
        }
    }
}

/// The inner pairs `1..` of `upsample_fancy_simd` as one loop LLVM vectorizes (NEON); returns the first pair left.
#[cfg_attr(target_arch = "x86_64", allow(dead_code))]
#[inline(always)]
fn upsample_h2_fancy_inner<const V2: bool>(near: &[u8], far: &[u8], out: &mut [u8]) -> usize {
    let pairs = out.as_chunks_mut::<2>().0;
    let end = pairs.len().min(near.len() - 1);
    if end <= 1 {
        return 1;
    }
    let taps = near
        .iter()
        .zip(far)
        .zip(near[1..].iter().zip(&far[1..]))
        .zip(near[2..].iter().zip(&far[2..]));
    for (p, (((&n0, &f0), (&n1, &f1)), (&n2, &f2))) in pairs[1..end].iter_mut().zip(taps) {
        *p = if V2 {
            let s = |n: u8, f: u8| u16::from(n) * 3 + u16::from(f);
            let (a, b, c) = (s(n0, f0), s(n1, f1), s(n2, f2));
            [((b * 3 + a + 8) >> 4) as u8, ((b * 3 + c + 7) >> 4) as u8]
        } else {
            let (a, b, c) = (u16::from(n0), u16::from(n1), u16::from(n2));
            [((b * 3 + a + 1) >> 2) as u8, ((b * 3 + c + 2) >> 2) as u8]
        };
    }
    end
}

#[inline(always)]
fn interleave(even: &[u8], odd: &[u8], out: &mut [u8]) {
    let n = out.len();
    let pairs = n / 2;
    for ((o, &e), &d) in out.as_chunks_mut::<2>().0.iter_mut().zip(even).zip(odd).take(pairs) {
        o[0] = e;
        o[1] = d;
    }
    if n % 2 == 1 {
        out[n - 1] = even[pairs];
    }
}

/// `jdcolor.c` `ycc_rgb_convert` with its fixed-point tables (computed inline, identical values).
#[inline(always)]
fn ycc_to_rgb<const AVX2: bool>(y: &[u8], cb: &[u8], cr: &[u8], out: &mut [u8]) {
    #[cfg(not(target_arch = "x86_64"))]
    if !AVX2 {
        ycc_to_rgb_per_pixel(y, cb, cr, out);
        return;
    }
    const N: usize = 16;
    #[inline(always)]
    fn block(y: &[u8], cb: &[u8], cr: &[u8], out: &mut [u8]) {
        let (mut yy, mut uu, mut vv) = ([0_i32; N], [0_i32; N], [0_i32; N]);
        for k in 0..N {
            yy[k] = i32::from(y[k]);
            uu[k] = i32::from(cb[k]) - 128;
            vv[k] = i32::from(cr[k]) - 128;
        }
        let (mut r, mut g, mut b) = ([0_u8; N], [0_u8; N], [0_u8; N]);
        for k in 0..N {
            let cr_r = (91881 * vv[k] + 32768) >> 16;
            let cb_b = (116130 * uu[k] + 32768) >> 16;
            let g_off = (-22554 * uu[k] + 32768 - 46802 * vv[k]) >> 16;
            r[k] = (yy[k] + cr_r).clamp(0, 255) as u8;
            g[k] = (yy[k] + g_off).clamp(0, 255) as u8;
            b[k] = (yy[k] + cb_b).clamp(0, 255) as u8;
        }
        for (k, px) in out.as_chunks_mut::<3>().0.iter_mut().enumerate().take(N) {
            px[0] = r[k];
            px[1] = g[k];
            px[2] = b[k];
        }
    }
    let n = y.len();
    #[cfg(target_arch = "x86_64")]
    let done = if AVX2 {
        // SAFETY: `AVX2` is only true inside `decode_avx2`, which runs after the CPU check.
        #[expect(unsafe_code)]
        unsafe {
            super::simd_x86::ycc_to_rgb(y, cb, cr, out)
        }
    } else {
        0
    };
    #[cfg(not(target_arch = "x86_64"))]
    let done = 0;
    let full = n / N;
    for blk in done / N..full {
        let at = blk * N;
        block(
            &y[at..at + N],
            &cb[at..at + N],
            &cr[at..at + N],
            &mut out[at * 3..(at + N) * 3],
        );
    }
    let at = full * N;
    if at < n {
        let rest = n - at;
        let (mut ty, mut tb, mut tr, mut to) = ([0_u8; N], [128_u8; N], [128_u8; N], [0_u8; N * 3]);
        ty[..rest].copy_from_slice(&y[at..]);
        tb[..rest].copy_from_slice(&cb[at..n]);
        tr[..rest].copy_from_slice(&cr[at..n]);
        block(&ty, &tb, &tr, &mut to);
        out[at * 3..n * 3].copy_from_slice(&to[..rest * 3]);
    }
}

/// The same as the blocked `ycc_to_rgb`, as one loop over pixels: LLVM vectorizes its 3-byte stores into
/// interleaved ones (NEON `vst3`) where the blocked form ends in a byte store per sample.
#[cfg_attr(target_arch = "x86_64", allow(dead_code))]
#[inline(always)]
fn ycc_to_rgb_per_pixel(y: &[u8], cb: &[u8], cr: &[u8], out: &mut [u8]) {
    // The constants above 2^15 split off whole multiples of 2^16 (91881 = 2^16 + 26345, 116130 = 2^17 - 14942,
    // -46802 = -2^16 + 18734), so the products are 16x16 bit and the sums stay in i16.
    #[inline(always)]
    fn high(x: i32) -> i16 {
        ((x + 32768) >> 16) as i16
    }
    for (px, ((&y, &cb), &cr)) in out.as_chunks_mut::<3>().0.iter_mut().zip(y.iter().zip(cb).zip(cr)) {
        let (y, u, v) = (i16::from(y), i16::from(cb) - 128, i16::from(cr) - 128);
        let (wu, wv) = (i32::from(u), i32::from(v));
        px[0] = (y + v + high(26345 * wv)).clamp(0, 255) as u8;
        px[1] = (y - v + high(-22554 * wu + 18734 * wv)).clamp(0, 255) as u8;
        px[2] = (y + 2 * u + high(-14942 * wu)).clamp(0, 255) as u8;
    }
}

pub(super) const CONST_BITS: i32 = 13;
pub(super) const PASS1_BITS: i32 = 2;

#[inline(always)]
pub(super) fn descale(x: i32, n: i32) -> i32 {
    x.wrapping_add(1 << (n - 1)) >> n
}

#[inline(always)]
pub(super) fn clamp_sample(x: i32) -> u8 {
    x.saturating_add(128).clamp(0, 255) as u8
}

/// Dequantise + inverse DCT of `block` to a `ssize` x `ssize` block at `out` (rows `stride` apart).
#[inline(always)]
fn idct<const AVX2: bool>(
    block: &[i16; 64],
    q: &[i32; 64],
    #[cfg_attr(not(target_arch = "x86_64"), allow(unused_variables))] q16: &[i16; 64],
    ssize: usize,
    out: &mut [u8],
    stride: usize,
) {
    match ssize {
        8 => {
            #[cfg(target_arch = "x86_64")]
            if AVX2 {
                // SAFETY: `AVX2` is only true inside `decode_avx2`, which runs after the CPU check.
                #[expect(unsafe_code)]
                unsafe {
                    super::simd_x86::idct_islow_madd(block, q16, out, stride);
                };
                return;
            }
            idct_8x8(block, q, out, stride);
        }
        4 => {
            #[cfg(target_arch = "x86_64")]
            if AVX2 {
                // SAFETY: `AVX2` is only true inside `decode_avx2`, which runs after the CPU check.
                #[expect(unsafe_code)]
                unsafe {
                    super::simd_x86::idct_4x4(block, q, out, stride);
                };
                return;
            }
            idct_4x4(block, q, out, stride);
        }
        14 => super::idct_small::idct_14x14(block, q, out, stride),
        12 => super::idct_small::idct_12x12(block, q, out, stride),
        10 => super::idct_small::idct_10x10(block, q, out, stride),
        7 => super::idct_small::idct_7x7(block, q, out, stride),
        6 => super::idct_small::idct_6x6(block, q, out, stride),
        5 => super::idct_small::idct_5x5(block, q, out, stride),
        3 => super::idct_small::idct_3x3(block, q, out, stride),
        2 => idct_2x2(block, q, out, stride),
        _ => out[0] = clamp_sample(descale(i32::from(block[0]) * q[0], 3)),
    }
}

/// `jpeg_idct_islow` (without the zero shortcuts, which give the same numbers).
#[inline(always)]
pub(crate) fn idct_8x8(block: &[i16; 64], q: &[i32; 64], out: &mut [u8], stride: usize) {
    const F0_298: Wrapping<i32> = Wrapping(2446);
    const F0_390: Wrapping<i32> = Wrapping(3196);
    const F0_541: Wrapping<i32> = Wrapping(4433);
    const F0_765: Wrapping<i32> = Wrapping(6270);
    const F0_899: Wrapping<i32> = Wrapping(7373);
    const F1_175: Wrapping<i32> = Wrapping(9633);
    const F1_501: Wrapping<i32> = Wrapping(12299);
    const F1_847: Wrapping<i32> = Wrapping(15137);
    const F1_961: Wrapping<i32> = Wrapping(16069);
    const F2_053: Wrapping<i32> = Wrapping(16819);
    const F2_562: Wrapping<i32> = Wrapping(20995);
    const F3_072: Wrapping<i32> = Wrapping(25172);
    // One 8-point IDCT; returns the 8 outputs before the final descale.
    #[inline(always)]
    fn one(i: [Wrapping<i32>; 8]) -> [Wrapping<i32>; 8] {
        let z2 = i[2];
        let z3 = i[6];
        let z1 = (z2 + z3) * F0_541;
        let tmp2 = z1 - z3 * F1_847;
        let tmp3 = z1 + z2 * F0_765;
        let tmp0 = (i[0] + i[4]) << CONST_BITS as usize;
        let tmp1 = (i[0] - i[4]) << CONST_BITS as usize;
        let tmp10 = tmp0 + tmp3;
        let tmp13 = tmp0 - tmp3;
        let tmp11 = tmp1 + tmp2;
        let tmp12 = tmp1 - tmp2;
        let (t0, t1, t2, t3) = (i[7], i[5], i[3], i[1]);
        let z1 = t0 + t3;
        let z2 = t1 + t2;
        let z3 = t0 + t2;
        let z4 = t1 + t3;
        let z5 = (z3 + z4) * F1_175;
        let t0 = t0 * F0_298;
        let t1 = t1 * F2_053;
        let t2 = t2 * F3_072;
        let t3 = t3 * F1_501;
        let z1 = -z1 * F0_899;
        let z2 = -z2 * F2_562;
        let z3 = -z3 * F1_961 + z5;
        let z4 = -z4 * F0_390 + z5;
        let t0 = t0 + z1 + z3;
        let t1 = t1 + z2 + z4;
        let t2 = t2 + z2 + z3;
        let t3 = t3 + z1 + z4;
        [
            tmp10 + t3,
            tmp11 + t2,
            tmp12 + t1,
            tmp13 + t0,
            tmp13 - t0,
            tmp12 - t1,
            tmp11 - t2,
            tmp10 - t3,
        ]
    }
    let mut ws = [[Wrapping(0_i32); 8]; 8];
    for col in 0..8 {
        let mut v = [Wrapping(0_i32); 8];
        for r in 0..8 {
            v[r] = Wrapping(i32::from(block[r * 8 + col])) * Wrapping(q[r * 8 + col]);
        }
        let o = one(v);
        for r in 0..8 {
            ws[r][col] = Wrapping(descale(o[r].0, CONST_BITS - PASS1_BITS));
        }
    }
    for r in 0..8 {
        let o = one(ws[r]);
        let dst = &mut out[r * stride..r * stride + 8];
        for c in 0..8 {
            dst[c] = clamp_sample(descale(o[c].0, CONST_BITS + PASS1_BITS + 3));
        }
    }
}

/// `jpeg_idct_4x4` (`jidctred.c`).
#[inline(always)]
fn idct_4x4(block: &[i16; 64], q: &[i32; 64], out: &mut [u8], stride: usize) {
    const F0_211: Wrapping<i32> = Wrapping(1730);
    const F0_509: Wrapping<i32> = Wrapping(4176);
    const F0_601: Wrapping<i32> = Wrapping(4926);
    const F0_765: Wrapping<i32> = Wrapping(6270);
    const F0_899: Wrapping<i32> = Wrapping(7373);
    const F1_061: Wrapping<i32> = Wrapping(8697);
    const F1_451: Wrapping<i32> = Wrapping(11893);
    const F1_847: Wrapping<i32> = Wrapping(15137);
    const F2_172: Wrapping<i32> = Wrapping(17799);
    const F2_562: Wrapping<i32> = Wrapping(20995);
    #[inline(always)]
    fn one(i: [Wrapping<i32>; 8]) -> [Wrapping<i32>; 4] {
        let tmp0 = i[0] << (CONST_BITS as usize + 1);
        let tmp2 = i[2] * F1_847 - i[6] * F0_765;
        let tmp10 = tmp0 + tmp2;
        let tmp12 = tmp0 - tmp2;
        let (z1, z2, z3, z4) = (i[7], i[5], i[3], i[1]);
        let tmp0 = -z1 * F0_211 + z2 * F1_451 - z3 * F2_172 + z4 * F1_061;
        let tmp2 = -z1 * F0_509 - z2 * F0_601 + z3 * F0_899 + z4 * F2_562;
        [tmp10 + tmp2, tmp12 + tmp0, tmp12 - tmp0, tmp10 - tmp2]
    }
    let mut ws = [[Wrapping(0_i32); 8]; 4];
    for col in 0..8 {
        if col == 4 {
            continue;
        }
        let mut v = [Wrapping(0_i32); 8];
        for r in 0..8 {
            v[r] = Wrapping(i32::from(block[r * 8 + col])) * Wrapping(q[r * 8 + col]);
        }
        let o = one(v);
        for r in 0..4 {
            ws[r][col] = Wrapping(descale(o[r].0, CONST_BITS - PASS1_BITS + 1));
        }
    }
    for r in 0..4 {
        let o = one(ws[r]);
        for c in 0..4 {
            out[r * stride + c] = clamp_sample(descale(o[c].0, CONST_BITS + PASS1_BITS + 3 + 1));
        }
    }
}

/// `jpeg_idct_2x2` (`jidctred.c`).
#[inline(always)]
fn idct_2x2(block: &[i16; 64], q: &[i32; 64], out: &mut [u8], stride: usize) {
    const F0_720: Wrapping<i32> = Wrapping(5906);
    const F0_850: Wrapping<i32> = Wrapping(6967);
    const F1_272: Wrapping<i32> = Wrapping(10426);
    const F3_624: Wrapping<i32> = Wrapping(29692);
    #[inline(always)]
    fn one(i: [Wrapping<i32>; 8]) -> [Wrapping<i32>; 2] {
        let tmp10 = i[0] << (CONST_BITS as usize + 2);
        let tmp0 = -i[7] * F0_720 + i[5] * F0_850 - i[3] * F1_272 + i[1] * F3_624;
        [tmp10 + tmp0, tmp10 - tmp0]
    }
    let mut ws = [[Wrapping(0_i32); 8]; 2];
    for col in [0, 1, 3, 5, 7] {
        let mut v = [Wrapping(0_i32); 8];
        for r in [0, 1, 3, 5, 7] {
            v[r] = Wrapping(i32::from(block[r * 8 + col])) * Wrapping(q[r * 8 + col]);
        }
        let o = one(v);
        for r in 0..2 {
            ws[r][col] = Wrapping(descale(o[r].0, CONST_BITS - PASS1_BITS + 2));
        }
    }
    for r in 0..2 {
        let o = one(ws[r]);
        for c in 0..2 {
            out[r * stride + c] = clamp_sample(descale(o[c].0, CONST_BITS + PASS1_BITS + 3 + 2));
        }
    }
}

/// Fuzz entry: the AVX2 IDCT kernels and the YCbCr conversion must equal the scalar ones for any coefficients, quantiser and samples.
#[cfg(all(feature = "fuzzing", target_arch = "x86_64"))]
#[doc(hidden)]
pub fn fuzz_avx2_kernels_match_scalar(data: &[u8]) {
    if !crate::cpu::cpu_has!("avx2") || data.len() < 64 + 64 + 3 {
        return;
    }
    let (coefs, rest) = data.split_at(64);
    let (qs, pixels) = rest.split_at(64);
    // The madd kernel keeps 16-bit intermediates like libjpeg-turbo's: exact for blocks of real 8-bit data, whose
    // unclamped IDCT output stays near -128..127; blocks far outside may differ from the scalar IDCT, never unsafely.
    let mut block = [0_i16; 64];
    for (v, c) in block.iter_mut().zip(coefs) {
        *v = i16::from(*c as i8);
    }
    let q: [u16; 64] = core::array::from_fn(|i| u16::from(qs[i] % 8) + 1);
    let basis = |x: usize, u: usize| {
        let c = if u == 0 { core::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
        0.5 * c * ((2 * x + 1) as f64 * u as f64 * core::f64::consts::PI / 16.0).cos()
    };
    let realistic = (0..64).all(|p| {
        let (y, x) = (p / 8, p % 8);
        let s: f64 = (0..64)
            .map(|k| f64::from(block[k]) * f64::from(q[k]) * basis(y, k / 8) * basis(x, k % 8))
            .sum();
        s.abs() <= 1024.0
    });
    if !realistic {
        return;
    }
    let quant = Quant::new(&q);
    let (mut scalar, mut simd) = ([0_u8; 64], [0_u8; 64]);
    idct_8x8(&block, &quant.q32, &mut scalar, 8);
    // SAFETY: AVX2 support was checked above.
    #[expect(unsafe_code)]
    unsafe {
        super::simd_x86::idct_islow_madd(&block, &quant.q16, &mut simd, 8);
    }
    assert_eq!(scalar, simd, "8x8");
    let (mut scalar, mut simd) = ([0_u8; 64], [0_u8; 64]);
    idct_4x4(&block, &quant.q32, &mut scalar, 8);
    // SAFETY: AVX2 support was checked above.
    #[expect(unsafe_code)]
    unsafe {
        super::simd_x86::idct_4x4(&block, &quant.q32, &mut simd, 8);
    }
    assert_eq!(scalar, simd, "4x4");
    let n = pixels.len() / 3;
    let (y, rest) = pixels.split_at(n);
    let (cb, rest) = rest.split_at(n);
    let cr = &rest[..n];
    let (mut scalar, mut simd) = (vec![0_u8; n * 3], vec![0_u8; n * 3]);
    ycc_to_rgb::<false>(y, cb, cr, &mut scalar);
    ycc_to_rgb::<true>(y, cb, cr, &mut simd);
    assert_eq!(scalar, simd, "{n} pixels");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ColorType, Subsampling};

    #[test]
    fn inverse_transforms_take_any_coefficient() {
        const WIDEST_QUANT: i32 = u16::MAX as i32;
        let mut wild = [0_i16; 64];
        for (i, v) in wild.iter_mut().enumerate() {
            *v = if i % 3 == 0 { i16::MIN } else { i16::MAX };
        }
        let mut flat = [0_i16; 64];
        flat[0] = 80;
        for (side, transform) in [
            (8, idct_8x8 as fn(&[i16; 64], &[i32; 64], &mut [u8], usize)),
            (4, idct_4x4),
            (2, idct_2x2),
        ] {
            let mut out = [0_u8; 64];
            transform(&wild, &[WIDEST_QUANT; 64], &mut out, side);
            transform(&flat, &[1; 64], &mut out, side);
            assert!(out[..side * side].iter().all(|&v| v == 138), "{side}: {out:?}");
        }
    }

    #[test]
    fn per_pixel_ycc_matches_libjpeg_tables_for_every_input() {
        let cb: Vec<u8> = (0..=255).collect();
        let mut out = [0_u8; 256 * 3];
        for y in 0..=255_u8 {
            for cr in 0..=255_u8 {
                ycc_to_rgb_per_pixel(&[y; 256], &cb, &[cr; 256], &mut out);
                for (u, px) in out.as_chunks::<3>().0.iter().enumerate() {
                    let (y, u, v) = (i32::from(y), u as i32 - 128, i32::from(cr) - 128);
                    let want = [
                        y + ((91881 * v + 32768) >> 16),
                        y + ((-22554 * u + 32768 - 46802 * v) >> 16),
                        y + ((116130 * u + 32768) >> 16),
                    ]
                    .map(|c| c.clamp(0, 255) as u8);
                    assert_eq!(*px, want, "y {y} cb {u} cr {v}");
                }
            }
        }
    }

    fn photo(w: u32, h: u32, channels: usize, seed: u32) -> Vec<u8> {
        let mut s = seed | 1;
        (0..w as usize * h as usize * channels)
            .map(|i| {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                let x = (i / channels) as u32 % w;
                let y = (i / channels) as u32 / w;
                (((x * 3 + y * 5 + (i % channels) as u32 * 40) % 256) ^ (s & 15)) as u8
            })
            .collect()
    }

    fn check_scales(jpeg: &[u8], what: &str) {
        for scale in Scale::ALL.into_iter().chain([Scale::Eighth]) {
            let fast = decode(jpeg, scale, &Limits::default())
                .map_err(|e| format!("{what}: {e}"))
                .unwrap();
            let portable = decode_portable(jpeg, scale, &Limits::default()).unwrap();
            assert_eq!(fast, portable, "{what} {scale:?}: AVX2 vs portable");
        }
    }

    /// libjpeg-turbo progressive files (successive approximation: DC and AC refinement scans, EOB runs).
    #[test]
    fn successive_approximation_matches_portable() {
        for (name, jpeg) in [
            (
                "gray q95",
                &include_bytes!("../../../tests/data/progressive-gray-q95.jpg")[..],
            ),
            (
                "4:2:0 q95",
                &include_bytes!("../../../tests/data/progressive-420-q95.jpg")[..],
            ),
            (
                "4:2:0 q50",
                &include_bytes!("../../../tests/data/progressive-420-q50.jpg")[..],
            ),
        ] {
            check_scales(jpeg, name);
        }
    }

    #[test]
    fn garbage_after_progressive_headers_is_an_error_or_an_image() {
        let jpeg = include_bytes!("../../../tests/data/progressive-420-q95.jpg");
        let mut s = 0x1234_5678_u32;
        for cut in (100..jpeg.len()).step_by(97) {
            let mut bytes = jpeg[..cut].to_vec();
            for _ in 0..64 {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                bytes.push(s as u8);
            }
            let _ = decode(&bytes, Scale::Full, &Limits::default());
            let _ = decode_portable(&bytes, Scale::Half, &Limits::default());
        }
    }

    /// Every (Y, Cb, Cr): the AVX2 color conversion against the portable one.
    #[test]
    fn color_conversion_is_exact_for_every_input() {
        #[cfg(target_arch = "x86_64")]
        if crate::cpu::cpu_has!("avx2") {
            let y: Vec<u8> = (0..=255).collect();
            let (mut fast, mut portable) = (vec![0; 256 * 3], vec![0; 256 * 3]);
            for cb in 0..=255 {
                for cr in 0..=255 {
                    let (cbs, crs) = ([cb; 256], [cr; 256]);
                    ycc_to_rgb::<true>(&y, &cbs, &crs, &mut fast);
                    ycc_to_rgb::<false>(&y, &cbs, &crs, &mut portable);
                    assert_eq!(fast, portable, "Cb {cb} Cr {cr}");
                }
            }
        }
    }

    #[test]
    fn avx2_matches_portable_path() {
        for (w, h, color, sub) in [
            (1, 1, ColorType::Gray, Subsampling::S420),
            (9, 7, ColorType::Rgb, Subsampling::S420),
            (33, 17, ColorType::Rgb, Subsampling::S422),
            (40, 41, ColorType::Rgb, Subsampling::S444),
            (130, 66, ColorType::Gray, Subsampling::S420),
            (257, 129, ColorType::Rgb, Subsampling::S420),
        ] {
            let img = Image::from_u8(w, h, color, photo(w, h, color.channels(), w ^ h)).unwrap();
            for q in [30, 90, 100] {
                let jpeg = img
                    .encode(crate::Encode::Jpeg {
                        quality: q,
                        subsampling: sub,
                    })
                    .unwrap();
                for scale in Scale::ALL.into_iter().chain([Scale::Eighth]) {
                    let fast = decode(&jpeg, scale, &Limits::default()).unwrap();
                    let portable = decode_portable(&jpeg, scale, &Limits::default()).unwrap();
                    assert_eq!(
                        fast, portable,
                        "{w}x{h} {color:?} {sub:?} q{q} {scale:?}: AVX2 vs portable"
                    );
                }
            }
        }
    }

    /// The AVX2 fancy upsampling against the portable one, for every width around the kernel's block size.
    #[cfg(target_arch = "x86_64")]
    #[test]
    fn avx2_upsampling_matches_portable() {
        if !crate::cpu::cpu_has!("avx2") {
            return;
        }
        for (sub, color) in [(Subsampling::S420, ColorType::Rgb), (Subsampling::S422, ColorType::Rgb)] {
            for w in (1..80).chain([130, 257, 513]) {
                let h = 21;
                let img = Image::from_u8(w, h, color, photo(w, h, 3, w)).unwrap();
                let jpeg = img
                    .encode(crate::Encode::Jpeg {
                        quality: 85,
                        subsampling: sub,
                    })
                    .unwrap();
                for scale in [Scale::Full, Scale::Half] {
                    let fast = decode(&jpeg, scale, &Limits::default()).unwrap();
                    let portable = decode_portable(&jpeg, scale, &Limits::default()).unwrap();
                    assert_eq!(fast, portable, "{w}x{h} {sub:?} {scale:?}");
                }
            }
        }
    }

    #[cfg(target_arch = "x86_64")]
    fn avx2_available() -> bool {
        crate::cpu::cpu_has!("avx2")
    }

    #[cfg(target_arch = "x86_64")]
    fn xorshift(state: &mut u32) -> u32 {
        *state ^= *state << 13;
        *state ^= *state >> 17;
        *state ^= *state << 5;
        *state
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn avx2_idct_kernels_match_the_scalar_ones() {
        if !avx2_available() {
            return;
        }
        let mut state = 0x1234_5679_u32;
        for round in 0..2000 {
            let mut block = [0_i16; 64];
            let live = if round % 3 == 0 { 1 } else { 64 };
            for v in block.iter_mut().take(live) {
                *v = (xorshift(&mut state) % 63) as i16 - 31;
            }
            let q: [u16; 64] = core::array::from_fn(|_| (xorshift(&mut state) % 32 + 1) as u16);
            let quant = Quant::new(&q);
            let (mut scalar, mut simd) = ([0_u8; 64], [0_u8; 64]);
            idct_8x8(&block, &quant.q32, &mut scalar, 8);
            // SAFETY: the CPU supports AVX2 (checked above).
            #[expect(unsafe_code)]
            unsafe {
                super::super::simd_x86::idct_islow_madd(&block, &quant.q16, &mut simd, 8);
            }
            assert_eq!(scalar, simd, "8x8 round {round}");
            let (mut scalar, mut simd) = ([0_u8; 64], [0_u8; 64]);
            idct_4x4(&block, &quant.q32, &mut scalar, 8);
            // SAFETY: the CPU supports AVX2 (checked above).
            #[expect(unsafe_code)]
            unsafe {
                super::super::simd_x86::idct_4x4(&block, &quant.q32, &mut simd, 8);
            }
            assert_eq!(scalar, simd, "4x4 round {round}");
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn avx2_colour_conversion_matches_the_scalar_one() {
        if !avx2_available() {
            return;
        }
        let mut state = 0x9E37_79B9_u32;
        for n in [1, 15, 16, 17, 31, 32, 100, 257] {
            let bytes: Vec<u8> = (0..n * 3).map(|_| xorshift(&mut state) as u8).collect();
            let (y, rest) = bytes.split_at(n);
            let (cb, cr) = rest.split_at(n);
            let (mut scalar, mut simd) = (vec![0_u8; n * 3], vec![0_u8; n * 3]);
            ycc_to_rgb::<false>(y, cb, cr, &mut scalar);
            ycc_to_rgb::<true>(y, cb, cr, &mut simd);
            assert_eq!(scalar, simd, "{n} pixels");
        }
    }
}
