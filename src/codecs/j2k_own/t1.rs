//! Tier-1 code-block coding of JPEG 2000 (T.800 annex D): significance propagation, magnitude refinement and cleanup
//! passes over the bit planes of a block, in the default code-block style (one MQ codeword, no bypass, no reset,
//! no vertical causal contexts, no segmentation symbols). The passes are written once and run by the encoder, which
//! supplies the bits to code, and by the decoder, which returns the decoded ones.

use super::mq::{ContextStates, Decoder, Encoder, RUN_CONTEXT, UNIFORM_CONTEXT};
use crate::prelude::*;

/// Code-block style bits of the COD marker that change only the context modelling (T.800 table A.19).
pub(crate) const STYLE_RESET: u8 = 0x02;
pub(crate) const STYLE_CAUSAL: u8 = 0x08;
pub(crate) const STYLE_SEGMENTATION: u8 = 0x20;

pub(crate) const STYLE_TERMINATE_ALL: u8 = 0x04;
pub(crate) const STYLE_BYPASS: u8 = 0x01;
pub(crate) const STYLE_PREDICTABLE: u8 = 0x10;
/// High-throughput block coding (ITU-T T.814): the cleanup pass is one codeword segment, `SigProp` and `MagRef` share the next.
pub(crate) const STYLE_HT: u8 = 0x40;

/// Codeword segment of coding pass `pass` (counted from the first cleanup pass) and how many passes still fit into it.
pub(crate) fn segment_of(pass: u32, style: u8) -> (usize, u32) {
    if style & STYLE_HT != 0 {
        return match pass {
            0 => (0, 1),
            1 | 2 => (1, 3 - pass),
            _ => (pass as usize - 1, 1),
        };
    }
    if style & STYLE_TERMINATE_ALL != 0 {
        (pass as usize, 1)
    } else if style & STYLE_BYPASS != 0 {
        if pass < 10 {
            return (0, 10 - pass);
        }
        let (round, step) = ((pass - 10) / 3, (pass - 10) % 3);
        if step < 2 {
            (1 + 2 * round as usize, 2 - step)
        } else {
            (2 + 2 * round as usize, 1)
        }
    } else {
        (0, u32::MAX)
    }
}

/// Bypassed passes are significance and refinement passes after the first four bit planes, coded as raw bits.
fn is_raw(pass: u32, style: u8) -> bool {
    style & STYLE_BYPASS != 0 && pass >= 10 && (pass - 10) % 3 < 2
}

struct RawBits<'a> {
    data: &'a [u8],
    pos: usize,
    current: u8,
    left: u8,
}

impl<'a> RawBits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            current: 0,
            left: 0,
        }
    }

    fn bit(&mut self) -> u8 {
        if self.left == 0 {
            let stuffed = self.current == 0xFF;
            self.current = self.data.get(self.pos).copied().unwrap_or(0xFF);
            self.pos += 1;
            self.left = if stuffed { 7 } else { 8 };
        }
        self.left -= 1;
        (self.current >> self.left) & 1
    }
}

/// Subband orientation: selects the significance context table.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Orientation {
    Ll,
    Hl,
    Lh,
    Hh,
}

trait BitIo {
    /// Codes `bit` (encoder) or ignores it and returns the next decoded bit (decoder).
    fn code(&mut self, states: &mut ContextStates, cx: usize, bit: u8) -> u8;

    /// Called after every coding pass; the decoder of terminated passes switches to the next codeword here.
    fn end_pass(&mut self) {}

    /// Whether the current pass codes raw bits without contexts (selective bypass).
    fn raw(&self) -> bool {
        false
    }
}

impl BitIo for Encoder {
    fn code(&mut self, states: &mut ContextStates, cx: usize, bit: u8) -> u8 {
        self.encode(states, cx, bit);
        bit
    }
}

impl BitIo for Decoder<'_> {
    fn code(&mut self, states: &mut ContextStates, cx: usize, _bit: u8) -> u8 {
        self.decode(states, cx)
    }
}

pub(super) fn zero_coding_context(orientation: Orientation, h: u8, v: u8, d: u8) -> usize {
    let (h, v) = if orientation == Orientation::Hl { (v, h) } else { (h, v) };
    if orientation == Orientation::Hh {
        let hv = h + v;
        return match (d, hv) {
            (3.., _) => 8,
            (2, 1..) => 7,
            (2, 0) => 6,
            (1, 2..) => 5,
            (1, 1) => 4,
            (1, 0) => 3,
            (0, 2..) => 2,
            (0, 1) => 1,
            _ => 0,
        };
    }
    match (h, v, d) {
        (2, _, _) => 8,
        (1, 1.., _) => 7,
        (1, 0, 1..) => 6,
        (1, 0, 0) => 5,
        (0, 2, _) => 4,
        (0, 1, _) => 3,
        (0, 0, 2..) => 2,
        (0, 0, 1) => 1,
        _ => 0,
    }
}

/// Context and XOR bit of the sign coding for the horizontal and vertical contributions (each -1, 0 or 1).
pub(super) fn sign_context(h: i32, v: i32) -> (usize, u8) {
    match (h, v) {
        (1, 1) => (13, 0),
        (1, 0) => (12, 0),
        (1, -1) => (11, 0),
        (0, 1) => (10, 0),
        (0, 0) => (9, 0),
        (0, -1) => (10, 1),
        (-1, 1) => (11, 1),
        (-1, 0) => (12, 1),
        _ => (13, 1),
    }
}

struct Block<'t> {
    w: usize,
    h: usize,
    stride: usize,
    orientation: Orientation,
    style: u8,
    significant: Vec<bool>,
    /// Significant neighbours per cell packed as horizontal | vertical << 2 | diagonal << 4, kept up to date by `become_significant`.
    neighbours: Vec<u8>,
    negative: Vec<bool>,
    visited: Vec<bool>,
    refined: Vec<bool>,
    magnitude: Vec<u32>,
    /// Bit plane of the last bit decoded for each sample, for the mid-point reconstruction.
    last_plane: Vec<u8>,
    /// Coefficients to encode (sign-magnitude source); `None` while decoding.
    truth: Option<&'t [i32]>,
    /// While encoding with rate-distortion tracking: the squared error left after each pass (the first entry is before any pass).
    remaining: Option<Vec<f64>>,
    /// Zero coding context for every packed neighbour byte.
    zero_context: [u8; 256],
}

impl<'t> Block<'t> {
    fn new(w: usize, h: usize, orientation: Orientation, style: u8, truth: Option<&'t [i32]>) -> Self {
        let stride = w + 2;
        let cells = stride * (h + 2);
        Self {
            w,
            h,
            stride,
            orientation,
            style,
            significant: vec![false; cells],
            neighbours: vec![0; cells],
            negative: vec![false; cells],
            visited: vec![false; cells],
            refined: vec![false; cells],
            magnitude: vec![0; w * h],
            last_plane: vec![0; w * h],
            truth,
            remaining: None,
            zero_context: core::array::from_fn(|n| {
                zero_coding_context(orientation, (n & 3) as u8, ((n >> 2) & 3) as u8, (n >> 4) as u8) as u8
            }),
        }
    }

    fn cell(&self, x: usize, y: usize) -> usize {
        (y + 1) * self.stride + x + 1
    }

    /// Vertically causal context: the stripe below is not visible from the last row of a stripe.
    fn hides_below(&self, y: usize) -> bool {
        self.style & STYLE_CAUSAL != 0 && y % 4 == 3
    }

    #[inline]
    fn counts(&self, c: usize) -> (u8, u8, u8) {
        let n = self.neighbours[c];
        (n & 3, (n >> 2) & 3, n >> 4)
    }

    fn contribution(&self, c: usize) -> i32 {
        match (self.significant[c], self.negative[c]) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) => -1,
        }
    }

    fn wanted_bit(&self, x: usize, y: usize, plane: u32) -> u8 {
        self.truth
            .map_or(0, |t| ((t[y * self.w + x].unsigned_abs() >> plane) & 1) as u8)
    }

    fn wanted_sign(&self, x: usize, y: usize) -> u8 {
        self.truth.map_or(0, |t| u8::from(t[y * self.w + x] < 0))
    }

    fn code_sign(&mut self, io: &mut impl BitIo, states: &mut ContextStates, x: usize, y: usize) {
        let c = self.cell(x, y);
        let st = self.stride;
        let h = (self.contribution(c - 1) + self.contribution(c + 1)).clamp(-1, 1);
        let below = if self.hides_below(y) {
            0
        } else {
            self.contribution(c + st)
        };
        let v = (self.contribution(c - st) + below).clamp(-1, 1);
        let (cx, xor) = sign_context(h, v);
        let xor = if io.raw() { 0 } else { xor };
        let sign = io.code(states, cx, self.wanted_sign(x, y) ^ xor) ^ xor;
        self.negative[c] = sign == 1;
    }

    fn become_significant(&mut self, io: &mut impl BitIo, states: &mut ContextStates, x: usize, y: usize, plane: u32) {
        let c = self.cell(x, y);
        self.significant[c] = true;
        let st = self.stride;
        self.neighbours[c - 1] += 1;
        self.neighbours[c + 1] += 1;
        self.neighbours[c + st] += 4;
        self.neighbours[c + st - 1] += 16;
        self.neighbours[c + st + 1] += 16;
        if y == 0 || !self.hides_below(y - 1) {
            self.neighbours[c - st] += 4;
            self.neighbours[c - st - 1] += 16;
            self.neighbours[c - st + 1] += 16;
        }
        self.magnitude[y * self.w + x] |= 1 << plane;
        self.last_plane[y * self.w + x] = plane as u8;
        self.code_sign(io, states, x, y);
    }

    fn significance_pass(&mut self, io: &mut impl BitIo, states: &mut ContextStates, plane: u32) {
        for y0 in (0..self.h).step_by(4) {
            for x in 0..self.w {
                for y in y0..(y0 + 4).min(self.h) {
                    let c = self.cell(x, y);
                    if self.significant[c] {
                        continue;
                    }
                    let n = self.neighbours[c];
                    if n == 0 {
                        continue;
                    }
                    let cx = usize::from(self.zero_context[usize::from(n)]);
                    self.visited[c] = true;
                    if io.code(states, cx, self.wanted_bit(x, y, plane)) == 1 {
                        self.become_significant(io, states, x, y, plane);
                    }
                }
            }
        }
    }

    fn refinement_pass(&mut self, io: &mut impl BitIo, states: &mut ContextStates, plane: u32) {
        for y0 in (0..self.h).step_by(4) {
            for x in 0..self.w {
                for y in y0..(y0 + 4).min(self.h) {
                    let c = self.cell(x, y);
                    if !self.significant[c] || self.visited[c] {
                        continue;
                    }
                    let cx = if self.refined[c] {
                        16
                    } else {
                        let (h, v, d) = self.counts(c);
                        if h + v + d > 0 { 15 } else { 14 }
                    };
                    let bit = io.code(states, cx, self.wanted_bit(x, y, plane));
                    self.magnitude[y * self.w + x] |= u32::from(bit) << plane;
                    self.last_plane[y * self.w + x] = plane as u8;
                    self.refined[c] = true;
                }
            }
        }
    }

    fn cleanup_pass(&mut self, io: &mut impl BitIo, states: &mut ContextStates, plane: u32) {
        for y0 in (0..self.h).step_by(4) {
            for x in 0..self.w {
                let mut start = y0;
                let full = y0 + 4 <= self.h;
                let quiet = full
                    && (y0..y0 + 4).all(|y| {
                        let c = self.cell(x, y);
                        let (h, v, d) = self.counts(c);
                        !self.significant[c] && !self.visited[c] && h + v + d == 0
                    });
                if quiet {
                    let any = (y0..y0 + 4).any(|y| self.wanted_bit(x, y, plane) == 1);
                    if io.code(states, RUN_CONTEXT, u8::from(any)) == 0 {
                        continue;
                    }
                    let first = (y0..y0 + 4)
                        .find(|&y| self.wanted_bit(x, y, plane) == 1)
                        .map_or(0, |y| y - y0);
                    let high = io.code(states, UNIFORM_CONTEXT, (first >> 1) as u8 & 1);
                    let low = io.code(states, UNIFORM_CONTEXT, first as u8 & 1);
                    let at = y0 + usize::from(high << 1 | low);
                    self.become_significant(io, states, x, at, plane);
                    start = at + 1;
                }
                for y in start..(y0 + 4).min(self.h) {
                    let c = self.cell(x, y);
                    if self.significant[c] || self.visited[c] {
                        continue;
                    }
                    let cx = usize::from(self.zero_context[usize::from(self.neighbours[c])]);
                    if io.code(states, cx, self.wanted_bit(x, y, plane)) == 1 {
                        self.become_significant(io, states, x, y, plane);
                    }
                }
            }
        }
        self.visited.fill(false);
    }

    /// Runs `passes` coding passes starting with the cleanup pass of bit plane `numbps - 1`.
    fn run(&mut self, io: &mut impl BitIo, states: &mut ContextStates, numbps: u32, passes: u32) {
        let mut plane = numbps;
        let mut kind = 2;
        for pass in 0..passes {
            if pass == 0 || kind == 0 {
                if plane == 0 {
                    break;
                }
                plane -= 1;
            }
            match kind {
                0 => self.significance_pass(io, states, plane),
                1 => self.refinement_pass(io, states, plane),
                _ => self.cleanup_pass(io, states, plane),
            }
            if kind == 2 && self.style & STYLE_SEGMENTATION != 0 {
                for symbol in [1, 0, 1, 0] {
                    io.code(states, UNIFORM_CONTEXT, symbol);
                }
            }
            if self.style & STYLE_RESET != 0 {
                *states = ContextStates::new();
            }
            if self.remaining.is_some() {
                let error = self.squared_error();
                self.remaining.get_or_insert_with(Vec::new).push(error);
            }
            io.end_pass();
            kind = (kind + 1) % 3;
        }
    }

    /// Squared distance of the mid-point reconstruction from the coefficients being encoded.
    fn squared_error(&self) -> f64 {
        let Some(truth) = self.truth else { return 0.0 };
        truth
            .iter()
            .zip(&self.magnitude)
            .zip(&self.last_plane)
            .map(|((&t, &m), &plane)| {
                let recon = match (m, plane) {
                    (0, _) | (_, 0) => f64::from(m),
                    (_, plane) => f64::from(m) + f64::from(1u32 << (plane - 1)),
                };
                let error = f64::from(t.unsigned_abs()) - recon;
                error * error
            })
            .sum()
    }

    /// Twice the value with half a unit of the last decoded plane added (the reconstruction mid-point).
    fn signed_half(&self) -> Vec<i32> {
        (0..self.h)
            .flat_map(|y| (0..self.w).map(move |x| (x, y)))
            .map(|(x, y)| {
                let i = y * self.w + x;
                let m = self.magnitude[i];
                let doubled = if m == 0 {
                    0
                } else {
                    (2 * m + (1 << self.last_plane[i])) as i32
                };
                if self.negative[self.cell(x, y)] {
                    -doubled
                } else {
                    doubled
                }
            })
            .collect()
    }

    fn signed(&self) -> Vec<i32> {
        (0..self.h)
            .flat_map(|y| (0..self.w).map(move |x| (x, y)))
            .map(|(x, y)| {
                let m = self.magnitude[y * self.w + x] as i32;
                if self.negative[self.cell(x, y)] { -m } else { m }
            })
            .collect()
    }
}

/// Decodes the passes of every codeword segment: MQ passes with a fresh decoder per segment, raw passes with bits.
struct SegmentedDecoder<'a> {
    segments: &'a [&'a [u8]],
    style: u8,
    pass: u32,
    segment: usize,
    raw_pass: bool,
    decoder: Decoder<'a>,
    raw: RawBits<'a>,
}

impl<'a> SegmentedDecoder<'a> {
    fn new(segments: &'a [&'a [u8]], style: u8) -> Self {
        let first = segments.first().copied().unwrap_or(&[]);
        Self {
            segments,
            style,
            pass: 0,
            segment: 0,
            raw_pass: false,
            decoder: Decoder::new(first),
            raw: RawBits::new(first),
        }
    }
}

impl BitIo for SegmentedDecoder<'_> {
    fn code(&mut self, states: &mut ContextStates, cx: usize, _bit: u8) -> u8 {
        if self.raw_pass {
            self.raw.bit()
        } else {
            self.decoder.decode(states, cx)
        }
    }

    fn end_pass(&mut self) {
        self.pass += 1;
        let (segment, _) = segment_of(self.pass, self.style);
        if segment != self.segment {
            self.segment = segment;
            let data = self.segments.get(segment).copied().unwrap_or(&[]);
            self.decoder = Decoder::new(data);
            self.raw = RawBits::new(data);
        }
        self.raw_pass = is_raw(self.pass, self.style);
    }

    fn raw(&self) -> bool {
        self.raw_pass
    }
}

/// Like `decode_block`, with every value doubled and a half unit of its last decoded bit plane added.
pub(crate) fn decode_block_half(
    segments: &[&[u8]],
    w: usize,
    h: usize,
    orientation: Orientation,
    style: u8,
    numbps: u32,
    passes: u32,
) -> Vec<i32> {
    if style & (STYLE_BYPASS | STYLE_CAUSAL) == 0 {
        return super::t1_fast::decode_block_half(segments, w, h, orientation, style, numbps, passes);
    }
    decode_block_half_generic(segments, w, h, orientation, style, numbps, passes)
}

/// The decoder on the shared encoder and decoder block model: every style, and the oracle of the fast one.
pub(super) fn decode_block_half_generic(
    segments: &[&[u8]],
    w: usize,
    h: usize,
    orientation: Orientation,
    style: u8,
    numbps: u32,
    passes: u32,
) -> Vec<i32> {
    let mut block = Block::new(w, h, orientation, style, None);
    let mut states = ContextStates::new();
    let mut decoder = SegmentedDecoder::new(segments, style);
    block.run(&mut decoder, &mut states, numbps.min(31), passes);
    block.signed_half()
}

/// Decodes a `w` x `h` block of `numbps` magnitude bit planes from `passes` coding passes; `segments` holds one
/// codeword, or one per pass with the termination style.
/// Returns the coefficients with their signs; planes below the decoded passes stay zero.
pub(crate) fn decode_block(
    segments: &[&[u8]],
    w: usize,
    h: usize,
    orientation: Orientation,
    style: u8,
    numbps: u32,
    passes: u32,
) -> Vec<i32> {
    let mut block = Block::new(w, h, orientation, style, None);
    let mut states = ContextStates::new();
    let mut decoder = SegmentedDecoder::new(segments, style);
    block.run(&mut decoder, &mut states, numbps.min(31), passes);
    block.signed()
}

/// Encodes a block: returns the codeword, the number of magnitude bit planes and the number of coding passes.
pub(crate) fn encode_block(
    coefficients: &[i32],
    w: usize,
    h: usize,
    orientation: Orientation,
    style: u8,
) -> (Vec<u8>, u32, u32) {
    if style == 0 && w > 0 && h > 0 {
        return super::t1_fast::encode_block(coefficients, w, h, orientation);
    }
    encode_block_generic(coefficients, w, h, orientation, style)
}

/// The encoder on the shared block model: every style, and the oracle of the fast one. The segments of a block with
/// the termination or bypass style are joined (the lengths are lost, so only single codeword styles round trip).
pub(super) fn encode_block_generic(
    coefficients: &[i32],
    w: usize,
    h: usize,
    orientation: Orientation,
    style: u8,
) -> (Vec<u8>, u32, u32) {
    let (segments, numbps, passes, _) = encode_block_segments(coefficients, w, h, orientation, style);
    (segments.concat(), numbps, passes)
}

/// Raw (bypass) bits, most significant first; the byte after a 0xFF carries 7 bits (T.800 D.6).
struct RawWriter {
    out: Vec<u8>,
    current: u8,
    used: u8,
    capacity: u8,
}

impl RawWriter {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            current: 0,
            used: 0,
            capacity: 8,
        }
    }

    fn bit(&mut self, bit: u8) {
        self.current = (self.current << 1) | bit;
        self.used += 1;
        if self.used == self.capacity {
            self.out.push(self.current);
            self.capacity = if self.current == 0xFF { 7 } else { 8 };
            self.current = 0;
            self.used = 0;
        }
    }

    fn len_estimate(&self) -> u32 {
        (self.out.len() + usize::from(self.used > 0)) as u32
    }

    /// Pads the last byte with alternating 0 and 1 bits and drops a trailing 0xFF (a segment must not end with one).
    fn finish(mut self) -> Vec<u8> {
        let mut pad = 0;
        while self.used != 0 {
            self.bit(pad);
            pad ^= 1;
        }
        if self.out.last() == Some(&0xFF) {
            self.out.pop();
        }
        self.out
    }
}

/// Encoder that ends a codeword segment where `segment_of` does: MQ segments are flushed, raw ones padded.
struct SegmentedEncoder {
    style: u8,
    pass: u32,
    mq: Encoder,
    raw: RawWriter,
    raw_pass: bool,
    segments: Vec<Vec<u8>>,
    /// Per pass: bytes of its codeword segment needed to decode it (an estimate until the segment is closed).
    pass_ends: Vec<u32>,
}

impl SegmentedEncoder {
    fn new(style: u8) -> Self {
        Self {
            style,
            pass: 0,
            mq: Encoder::new(),
            raw: RawWriter::new(),
            raw_pass: false,
            segments: Vec::new(),
            pass_ends: Vec::new(),
        }
    }

    fn terminate(&mut self) {
        let bytes = if self.raw_pass {
            core::mem::replace(&mut self.raw, RawWriter::new()).finish()
        } else {
            let mq = core::mem::replace(&mut self.mq, Encoder::new());
            if self.style & STYLE_PREDICTABLE != 0 {
                mq.finish_predictable()
            } else {
                mq.finish()
            }
        };
        self.segments.push(bytes);
    }
}

impl BitIo for SegmentedEncoder {
    fn code(&mut self, states: &mut ContextStates, cx: usize, bit: u8) -> u8 {
        if self.raw_pass {
            self.raw.bit(bit);
        } else {
            self.mq.encode(states, cx, bit);
        }
        bit
    }

    fn end_pass(&mut self) {
        let (_, room) = segment_of(self.pass, self.style);
        self.pass += 1;
        // The bytes written so far plus the ones still pending in the coder registers.
        let estimate = if self.raw_pass {
            self.raw.len_estimate()
        } else {
            self.mq.len_estimate()
        };
        self.pass_ends.push(estimate);
        if room == 1 {
            self.terminate();
            self.raw_pass = is_raw(self.pass, self.style);
        }
    }

    fn raw(&self) -> bool {
        self.raw_pass
    }
}

/// Encodes a block into its codeword segments: one without the termination and bypass styles, otherwise as many as
/// `segment_of` gives for the coded passes. Returns the segments, the number of magnitude bit planes, the passes and
/// for each pass the bytes of its segment that decode it (the segment length for the last pass of a segment).
pub(crate) fn encode_block_segments(
    coefficients: &[i32],
    w: usize,
    h: usize,
    orientation: Orientation,
    style: u8,
) -> (Vec<Vec<u8>>, u32, u32, Vec<u32>) {
    let (segments, numbps, passes, pass_ends, _) = encode_block_measured(coefficients, w, h, orientation, style, false);
    (segments, numbps, passes, pass_ends)
}

/// [`encode_block_segments`] that, with `measure`, also returns the squared error left after each pass (the entry before the first pass included, so `passes + 1` values; empty without `measure`).
pub(crate) fn encode_block_measured(
    coefficients: &[i32],
    w: usize,
    h: usize,
    orientation: Orientation,
    style: u8,
    measure: bool,
) -> (Vec<Vec<u8>>, u32, u32, Vec<u32>, Vec<f64>) {
    let largest = coefficients.iter().map(|c| c.unsigned_abs()).max().unwrap_or(0);
    let numbps = 32 - largest.leading_zeros();
    if numbps == 0 {
        return (Vec::new(), 0, 0, Vec::new(), Vec::new());
    }
    let passes = 3 * numbps - 2;
    let mut block = Block::new(w, h, orientation, style, Some(coefficients));
    if measure {
        let start = block.squared_error();
        block.remaining = Some(vec![start]);
    }
    let mut states = ContextStates::new();
    let mut encoder = SegmentedEncoder::new(style);
    block.run(&mut encoder, &mut states, numbps, passes);
    if segment_of(passes - 1, style).1 != 1 {
        encoder.terminate();
    }
    let mut pass_ends = encoder.pass_ends;
    for pass in 0..passes as usize {
        let (segment, _) = segment_of(pass as u32, style);
        let length = encoder.segments[segment].len() as u32;
        let previous = if pass > 0 && segment_of(pass as u32 - 1, style).0 == segment {
            pass_ends[pass - 1]
        } else {
            0
        };
        let last = segment_of(pass as u32, style).1 == 1 || pass as u32 == passes - 1;
        pass_ends[pass] = if last {
            length
        } else {
            pass_ends[pass].clamp(previous, length)
        };
    }
    (
        encoder.segments,
        numbps,
        passes,
        pass_ends,
        block.remaining.unwrap_or_default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lcg(state: &mut u64) -> u32 {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (*state >> 33) as u32
    }

    fn block(w: usize, h: usize, seed: u64, scale: u32) -> Vec<i32> {
        let mut s = seed;
        (0..w * h)
            .map(|_| {
                let m = (lcg(&mut s) % (scale + 1)) >> (lcg(&mut s) % 6);
                if lcg(&mut s).is_multiple_of(2) {
                    m as i32
                } else {
                    -(m as i32)
                }
            })
            .collect()
    }

    #[test]
    fn blocks_round_trip_in_every_orientation() {
        for orientation in [Orientation::Ll, Orientation::Hl, Orientation::Lh, Orientation::Hh] {
            for (w, h) in [(1usize, 1usize), (4, 4), (5, 7), (3, 9), (16, 16), (64, 64), (32, 5)] {
                for scale in [1u32, 7, 255, 4000] {
                    let coefficients = block(w, h, (w * 31 + h) as u64 + u64::from(scale), scale);
                    for style in [0, STYLE_RESET, STYLE_CAUSAL, STYLE_SEGMENTATION, 0x2A] {
                        let (data, numbps, passes) = encode_block(&coefficients, w, h, orientation, style);
                        let decoded = decode_block(&[&data], w, h, orientation, style, numbps, passes);
                        assert_eq!(decoded, coefficients, "{w}x{h} scale {scale} style {style:#x}");
                    }
                }
            }
        }
    }

    #[test]
    fn fast_decoder_equals_the_generic_one() {
        for orientation in [Orientation::Ll, Orientation::Hl, Orientation::Lh, Orientation::Hh] {
            for (w, h) in [
                (1usize, 1usize),
                (4, 4),
                (5, 7),
                (3, 9),
                (16, 16),
                (64, 64),
                (32, 5),
                (7, 64),
            ] {
                for scale in [1u32, 7, 255, 4000, 1 << 20] {
                    let coefficients = block(w, h, (w * 31 + h) as u64 + u64::from(scale), scale);
                    for style in [0, STYLE_RESET, STYLE_SEGMENTATION, STYLE_RESET | STYLE_SEGMENTATION] {
                        let (data, numbps, passes) = encode_block(&coefficients, w, h, orientation, style);
                        for used in [passes, passes.saturating_sub(1), passes / 2, 1] {
                            let segments = [&data[..]];
                            assert_eq!(
                                super::super::t1_fast::decode_block_half(
                                    &segments,
                                    w,
                                    h,
                                    orientation,
                                    style,
                                    numbps,
                                    used
                                ),
                                decode_block_half_generic(&segments, w, h, orientation, style, numbps, used),
                                "{w}x{h} scale {scale} style {style:#x} passes {used}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn fast_encoder_equals_the_generic_one() {
        for orientation in [Orientation::Ll, Orientation::Hl, Orientation::Lh, Orientation::Hh] {
            for (w, h) in [
                (1usize, 1usize),
                (4, 4),
                (5, 7),
                (3, 9),
                (16, 16),
                (64, 64),
                (32, 5),
                (7, 64),
            ] {
                for scale in [1u32, 7, 255, 4000, 1 << 20] {
                    let coefficients = block(w, h, (w * 17 + h) as u64 + u64::from(scale), scale);
                    assert_eq!(
                        super::super::t1_fast::encode_block(&coefficients, w, h, orientation),
                        encode_block_generic(&coefficients, w, h, orientation, 0),
                        "{w}x{h} scale {scale}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_block_cut_after_any_pass_decodes_to_the_measured_error() {
        for (w, h, scale) in [
            (1usize, 1usize, 7u32),
            (5, 7, 1),
            (16, 16, 255),
            (64, 64, 4000),
            (33, 6, 1 << 16),
        ] {
            let coefficients = block(w, h, u64::from(scale) + 5, scale);
            let measured = super::super::t1_fast::encode_block_measured(&coefficients, w, h, Orientation::Hl, false);
            assert_eq!(measured.remaining.len(), measured.passes as usize + 1);
            let distance = |passes: u32, segment: &[u8]| -> i64 {
                let decoded = decode_block_half(&[segment], w, h, Orientation::Hl, 0, measured.numbps, passes);
                let quarters: i64 = coefficients
                    .iter()
                    .zip(decoded)
                    .filter(|&(&c, _)| c != 0)
                    .map(|(&c, d)| i64::from(2 * c + c.signum() - d).pow(2))
                    .sum();
                quarters
            };
            for passes in 1..=measured.passes {
                let index = passes as usize - 1;
                let cut = measured.cuts[index].pieces(&measured.data).concat();
                assert_eq!(cut.len(), measured.cuts[index].len() as usize);
                assert_ne!(cut.last(), Some(&0xFF), "{w}x{h} pass {passes}");
                let expected = distance(passes, &measured.data);
                assert_eq!(distance(passes, &cut), expected, "{w}x{h} cut after pass {passes}");
                assert_eq!(
                    distance(passes, &measured.data[..measured.pass_ends[index] as usize]),
                    expected,
                    "{w}x{h} prefix of pass {passes}"
                );
                assert_eq!(
                    measured.remaining[passes as usize] * 4.0,
                    expected as f64,
                    "{w}x{h} pass {passes}"
                );
            }
        }
    }

    #[test]
    fn zero_block_has_no_passes() {
        let (data, numbps, passes) = encode_block(&[0; 16], 4, 4, Orientation::Ll, 0);
        assert!(data.is_empty() && numbps == 0 && passes == 0);
    }

    #[test]
    fn fewer_passes_give_a_coarser_block() {
        let coefficients = block(8, 8, 3, 200);
        let (data, numbps, passes) = encode_block(&coefficients, 8, 8, Orientation::Hh, 0);
        let coarse = decode_block(&[&data], 8, 8, Orientation::Hh, 0, numbps, passes - 3);
        for (c, f) in coarse.iter().zip(&coefficients) {
            assert!(c.unsigned_abs() <= f.unsigned_abs(), "{c} vs {f}");
        }
    }
}
