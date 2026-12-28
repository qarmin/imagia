//! Zstandard decompression (RFC 8878): frames of raw, RLE and compressed blocks with Huffman coded literals and FSE
//! coded sequences. Used by TIFF compression 50000. Dictionaries are refused; the content checksum is verified when present.

use crate::prelude::*;

const MAGIC: u32 = 0xFD2F_B528;
const SKIPPABLE_MASK: u32 = 0xFFFF_FFF0;
const SKIPPABLE: u32 = 0x184D_2A50;
const MAX_BLOCK: usize = 128 << 10;
const HUF_MAX_BITS: u32 = 11;

mod enc;
mod huff;
mod xxh;
pub use enc::compress;

use crate::codecs::fail::Fail;

const LL_DEFAULT: [i16; 36] = [
    4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1, 1, 1, 1, 1, -1, -1, -1, -1,
];
const ML_DEFAULT: [i16; 53] = [
    1, 4, 3, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1, -1,
];
const OF_DEFAULT: [i16; 29] = [
    1, 1, 1, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1,
];
/// (baseline, extra bits) of the literal length codes from 16 on; codes below 16 are their own value.
const LL_CODES: [(u32, u32); 20] = [
    (16, 1),
    (18, 1),
    (20, 1),
    (22, 1),
    (24, 2),
    (28, 2),
    (32, 3),
    (40, 3),
    (48, 4),
    (64, 6),
    (128, 7),
    (256, 8),
    (512, 9),
    (1024, 10),
    (2048, 11),
    (4096, 12),
    (8192, 13),
    (16384, 14),
    (32768, 15),
    (65536, 16),
];
/// (baseline, extra bits) of the match length codes from 32 on; codes below 32 are 3 more than their value.
const ML_CODES: [(u32, u32); 21] = [
    (35, 1),
    (37, 1),
    (39, 1),
    (41, 1),
    (43, 2),
    (47, 2),
    (51, 3),
    (59, 3),
    (67, 4),
    (83, 4),
    (99, 5),
    (131, 7),
    (259, 8),
    (515, 9),
    (1027, 10),
    (2051, 11),
    (4099, 12),
    (8195, 13),
    (16387, 14),
    (32771, 15),
    (65539, 16),
];

/// Little-endian bit reader for FSE table descriptions.
struct Forward<'a> {
    data: &'a [u8],
    bit: usize,
}

impl Forward<'_> {
    fn peek(&self, n: u32) -> u32 {
        let byte = self.bit / 8;
        let mut word = [0_u8; 8];
        let avail = self.data.len().saturating_sub(byte).min(8);
        word[..avail].copy_from_slice(&self.data[byte..byte + avail]);
        ((u64::from_le_bytes(word) >> (self.bit % 8)) & ((1 << n) - 1)) as u32
    }

    fn take(&mut self, n: u32) -> Result<u32, Fail> {
        if self.bit + n as usize > self.data.len() * 8 {
            return Err(Fail::truncated("truncated FSE table description"));
        }
        let v = self.peek(n);
        self.bit += n as usize;
        Ok(v)
    }
}

/// Reader of the backward bit streams: the last byte holds a marker bit above the first bits; fields are read from the
/// end towards the start, missing bits beyond the start read as zeros (`remaining` goes negative).
struct Backward<'a> {
    data: &'a [u8],
    remaining: isize,
}

impl<'a> Backward<'a> {
    fn new(data: &'a [u8]) -> Result<Self, Fail> {
        let last = *data.last().ok_or("empty bit stream")?;
        if last == 0 {
            return Err("bit stream without its end marker".into());
        }
        let remaining = (data.len() * 8) as isize - last.leading_zeros() as isize - 1;
        Ok(Self { data, remaining })
    }

    #[inline]
    fn extract(&self, lo: usize, n: u32) -> u64 {
        let byte = lo / 8;
        let mut word = [0_u8; 8];
        let avail = self.data.len().saturating_sub(byte).min(8);
        word[..avail].copy_from_slice(&self.data[byte..byte + avail]);
        (u64::from_le_bytes(word) >> (lo % 8)) & ((1_u64 << n) - 1)
    }

    #[inline]
    fn peek(&self, n: u32) -> u64 {
        if n == 0 {
            return 0;
        }
        let lo = self.remaining - n as isize;
        if lo >= 0 {
            self.extract(lo as usize, n)
        } else if self.remaining > 0 {
            self.extract(0, self.remaining as u32) << (-lo)
        } else {
            0
        }
    }

    #[inline]
    fn take(&mut self, n: u32) -> u64 {
        let v = self.peek(n);
        self.remaining -= n as isize;
        v
    }
}

#[derive(Clone, Copy, Default)]
struct FseEntry {
    symbol: u8,
    bits: u8,
    baseline: u16,
}

#[derive(Clone)]
struct Fse {
    log: u32,
    table: Vec<FseEntry>,
}

impl Fse {
    fn from_counts(counts: &[i16], log: u32) -> Result<Self, Fail> {
        let size = 1_usize << log;
        let mut table = vec![FseEntry::default(); size];
        let mut next = vec![0_u32; counts.len()];
        let mut high = size - 1;
        for (s, &c) in counts.iter().enumerate() {
            if c == -1 {
                table[high].symbol = s as u8;
                high = high.wrapping_sub(1);
                next[s] = 1;
            } else {
                next[s] = c.max(0) as u32;
            }
        }
        let step = (size >> 1) + (size >> 3) + 3;
        let mask = size - 1;
        let mut pos = 0;
        for (s, &c) in counts.iter().enumerate() {
            for _ in 0..c.max(0) {
                table[pos].symbol = s as u8;
                loop {
                    pos = (pos + step) & mask;
                    if pos <= high || high == usize::MAX {
                        break;
                    }
                }
            }
        }
        if pos != 0 {
            return Err("FSE counts do not fill the table".into());
        }
        for entry in &mut table {
            let s = usize::from(entry.symbol);
            let state = next[s];
            next[s] += 1;
            if state == 0 {
                return Err("bad FSE counts".into());
            }
            let bits = log - state.ilog2();
            entry.bits = bits as u8;
            entry.baseline = ((state << bits) - size as u32) as u16;
        }
        Ok(Self { log, table })
    }

    /// Reads a table description; returns the table and the bytes used.
    fn read(data: &[u8], max_log: u32, max_symbol: usize) -> Result<(Self, usize), Fail> {
        let mut r = Forward { data, bit: 0 };
        let log = r.take(4)? + 5;
        if log > max_log {
            return Err("FSE accuracy too high".into());
        }
        let mut remaining = (1_i32 << log) + 1;
        let mut threshold = 1_i32 << log;
        let mut bits = log + 1;
        let mut counts: Vec<i16> = Vec::new();
        while remaining > 1 {
            if counts.len() > max_symbol {
                return Err("too many FSE symbols".into());
            }
            let max = 2 * threshold - 1 - remaining;
            let low = r.peek(bits - 1) as i32;
            let value = if low < max {
                r.take(bits - 1)?;
                low
            } else {
                let v = r.take(bits)? as i32;
                if v >= threshold { v - max } else { v }
            };
            let count = value - 1;
            remaining -= count.abs();
            counts.push(count as i16);
            if count == 0 {
                loop {
                    let repeat = r.take(2)?;
                    counts.extend(core::iter::repeat_n(0, repeat as usize));
                    if repeat != 3 {
                        break;
                    }
                }
            }
            while remaining < threshold && bits > 1 {
                bits -= 1;
                threshold >>= 1;
            }
        }
        if remaining != 1 || counts.len() > max_symbol + 1 {
            return Err("bad FSE table description".into());
        }
        Ok((Self::from_counts(&counts, log)?, r.bit.div_ceil(8)))
    }

    fn rle(symbol: u8) -> Self {
        Self {
            log: 0,
            table: vec![FseEntry {
                symbol,
                bits: 0,
                baseline: 0,
            }],
        }
    }
}

struct State<'t> {
    fse: &'t Fse,
    state: usize,
}

impl<'t> State<'t> {
    fn new(fse: &'t Fse, r: &mut Backward<'_>) -> Self {
        Self {
            fse,
            state: r.take(fse.log) as usize,
        }
    }

    #[inline]
    fn symbol(&self) -> u8 {
        self.fse.table[self.state].symbol
    }

    #[inline]
    fn update(&mut self, r: &mut Backward<'_>) {
        let e = self.fse.table[self.state];
        self.state = usize::from(e.baseline) + r.take(u32::from(e.bits)) as usize;
    }
}

#[derive(Clone)]
struct Huffman {
    bits: u32,
    /// (symbol, code length) per `bits`-bit prefix.
    table: Vec<(u8, u8)>,
}

impl Huffman {
    /// Reads a tree description; returns the table and the bytes used.
    fn read(data: &[u8]) -> Result<(Self, usize), Fail> {
        let header = *data.first().ok_or("missing Huffman tree")?;
        let (mut weights, used) = if header < 128 {
            let size = usize::from(header);
            let stream = data.get(1..1 + size).ok_or(Fail::truncated("truncated Huffman tree"))?;
            let (fse, table_len) = Fse::read(stream, 6, 255)?;
            let mut r = Backward::new(
                stream
                    .get(table_len..)
                    .ok_or(Fail::truncated("truncated Huffman tree"))?,
            )?;
            let mut a = State::new(&fse, &mut r);
            let mut b = State::new(&fse, &mut r);
            let mut w = Vec::new();
            loop {
                if w.len() > 255 {
                    return Err("too many Huffman weights".into());
                }
                w.push(a.symbol());
                a.update(&mut r);
                if r.remaining < 0 {
                    w.push(b.symbol());
                    break;
                }
                w.push(b.symbol());
                b.update(&mut r);
                if r.remaining < 0 {
                    w.push(a.symbol());
                    break;
                }
            }
            (w, 1 + size)
        } else {
            let count = usize::from(header - 127);
            let bytes = data
                .get(1..1 + count.div_ceil(2))
                .ok_or(Fail::truncated("truncated Huffman tree"))?;
            let w = (0..count)
                .map(|i| {
                    if i % 2 == 0 {
                        bytes[i / 2] >> 4
                    } else {
                        bytes[i / 2] & 15
                    }
                })
                .collect();
            (w, 1 + count.div_ceil(2))
        };
        if weights.len() > 255 || weights.iter().any(|&w| w > HUF_MAX_BITS as u8) {
            return Err("bad Huffman weights".into());
        }
        let total: u32 = weights.iter().filter(|&&w| w > 0).map(|&w| 1 << (w - 1)).sum();
        if total == 0 {
            return Err("empty Huffman tree".into());
        }
        let bits = 32 - total.leading_zeros();
        let left = (1 << bits) - total;
        if !left.is_power_of_two() || bits > HUF_MAX_BITS {
            return Err("bad Huffman weights".into());
        }
        weights.push(left.trailing_zeros() as u8 + 1);
        let mut table = vec![(0_u8, 0_u8); 1 << bits];
        let mut pos = 0;
        for w in 1..=bits as u8 {
            for (s, _) in weights.iter().enumerate().filter(|&(_, &x)| x == w) {
                let span = 1_usize << (w - 1);
                table[pos..pos + span].fill((s as u8, (bits + 1 - u32::from(w)) as u8));
                pos += span;
            }
        }
        Ok((Self { bits, table }, used))
    }

    fn decode_stream(&self, data: &[u8], out: &mut Vec<u8>, count: usize) -> Result<(), Fail> {
        let mut r = Backward::new(data)?;
        for _ in 0..count {
            let (s, n) = self.table[r.peek(self.bits) as usize];
            r.remaining -= isize::from(n);
            out.push(s);
        }
        if r.remaining != 0 {
            return Err("Huffman stream size mismatch".into());
        }
        Ok(())
    }
}

#[derive(Default)]
struct Frame {
    huffman: Option<Huffman>,
    ll: Option<Fse>,
    of: Option<Fse>,
    ml: Option<Fse>,
    reps: [usize; 3],
}

fn le(data: &[u8], n: usize) -> Result<u64, Fail> {
    let b = data.get(..n).ok_or(Fail::truncated("truncated zstd header"))?;
    Ok(b.iter().rev().fold(0, |v, &x| (v << 8) | u64::from(x)))
}

/// Decompresses all frames; stops once `limit` bytes are out.
pub(crate) fn decompress(data: &[u8], limit: usize) -> Result<Vec<u8>, Fail> {
    let mut out = Vec::new();
    decompress_into(data, limit, &mut out)?;
    Ok(out)
}

/// [`decompress`] with the error of the crate.
pub fn decompress_to_vec(data: &[u8], limit: usize) -> crate::Result<Vec<u8>> {
    decompress(data, limit).map_err(|fail| fail.into_error("zstd"))
}

/// What a damaged or cut stream gives before it fails, at most `limit` bytes.
pub fn decompress_partial(data: &[u8], limit: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let _ = decompress_into(data, limit, &mut out);
    out.truncate(limit);
    out
}

fn decompress_into(data: &[u8], limit: usize, out: &mut Vec<u8>) -> Result<(), Fail> {
    let mut at = 0;
    while at < data.len() && out.len() < limit {
        let magic = le(&data[at..], 4)? as u32;
        if magic & SKIPPABLE_MASK == SKIPPABLE {
            let size = le(data.get(at + 4..).unwrap_or_default(), 4)? as usize;
            at = size.saturating_add(at + 8);
            continue;
        }
        if magic != MAGIC {
            return Err("not a zstd frame".into());
        }
        at = frame(data, at + 4, out, limit)?;
    }
    out.truncate(limit);
    Ok(())
}

fn frame(data: &[u8], mut at: usize, out: &mut Vec<u8>, limit: usize) -> Result<usize, Fail> {
    let descriptor = *data.get(at).ok_or(Fail::truncated("truncated zstd header"))?;
    at += 1;
    let single = descriptor & 0x20 != 0;
    if descriptor & 0x08 != 0 {
        return Err("reserved zstd frame bit".into());
    }
    if !single {
        at += 1;
    }
    let dict_bytes = [0, 1, 2, 4][usize::from(descriptor & 3)];
    if dict_bytes > 0 && le(data.get(at..).unwrap_or_default(), dict_bytes)? != 0 {
        return Err("zstd dictionaries are not supported".into());
    }
    at += dict_bytes;
    let fcs_bytes = match descriptor >> 6 {
        0 => usize::from(single),
        1 => 2,
        2 => 4,
        _ => 8,
    };
    at += fcs_bytes;
    let start = out.len();
    let mut state = Frame {
        reps: [1, 4, 8],
        ..Frame::default()
    };
    let mut finished = false;
    loop {
        let header = le(data.get(at..).unwrap_or_default(), 3)? as usize;
        at += 3;
        let last = header & 1 != 0;
        let size = header >> 3;
        match (header >> 1) & 3 {
            0 => {
                out.extend_from_slice(data.get(at..at + size).ok_or(Fail::truncated("truncated zstd block"))?);
                at += size;
            }
            1 => {
                if size > MAX_BLOCK {
                    return Err("zstd block too large".into());
                }
                let b = *data.get(at).ok_or(Fail::truncated("truncated zstd block"))?;
                out.resize(out.len() + size, b);
                at += 1;
            }
            2 => {
                if size > MAX_BLOCK {
                    return Err("zstd block too large".into());
                }
                let block = data.get(at..at + size).ok_or(Fail::truncated("truncated zstd block"))?;
                let before = out.len();
                if let Err(e) = compressed_block(block, out, start, &mut state) {
                    out.truncate(before);
                    return Err(e);
                }
                at += size;
            }
            _ => return Err("reserved zstd block type".into()),
        }
        if last {
            finished = true;
            break;
        }
        if out.len() >= limit {
            break;
        }
    }
    if descriptor & 4 != 0 {
        let stored = le(data.get(at..).unwrap_or_default(), 4)?;
        at += 4;
        if finished && xxh::xxh64(&out[start..]) & 0xFFFF_FFFF != stored {
            return Err(Fail::checksum("zstd content checksum mismatch"));
        }
    }
    Ok(at)
}

fn literals(block: &[u8], state: &mut Frame) -> Result<(Vec<u8>, usize), Fail> {
    let b0 = *block.first().ok_or("empty zstd block")?;
    let kind = b0 & 3;
    let format = (b0 >> 2) & 3;
    if kind < 2 {
        let (size, header) = match format {
            0 | 2 => (usize::from(b0 >> 3), 1),
            1 => ((le(block, 2)? >> 4) as usize, 2),
            _ => ((le(block, 3)? >> 4) as usize, 3),
        };
        if size > MAX_BLOCK {
            return Err("too many literals".into());
        }
        return if kind == 0 {
            let lit = block
                .get(header..header + size)
                .ok_or(Fail::truncated("truncated literals"))?;
            Ok((lit.to_vec(), header + size))
        } else {
            let b = *block.get(header).ok_or(Fail::truncated("truncated literals"))?;
            Ok((vec![b; size], header + 1))
        };
    }
    let (header, field) = match format {
        0 | 1 => (3, 10),
        2 => (4, 14),
        _ => (5, 18),
    };
    let h = le(block, header)?;
    let mask = (1_u64 << field) - 1;
    let regen = ((h >> 4) & mask) as usize;
    let comp = ((h >> (4 + field)) & mask) as usize;
    if regen > MAX_BLOCK {
        return Err("too many literals".into());
    }
    let mut body = block
        .get(header..header + comp)
        .ok_or(Fail::truncated("truncated literals"))?;
    if kind == 2 {
        let (tree, used) = Huffman::read(body)?;
        state.huffman = Some(tree);
        body = &body[used..];
    }
    let tree = state
        .huffman
        .as_ref()
        .ok_or("treeless literals without a previous tree")?;
    let mut lit = Vec::with_capacity(regen);
    if format == 0 {
        tree.decode_stream(body, &mut lit, regen)?;
    } else {
        let sizes = [
            le(body, 2)? as usize,
            le(&body[2..], 2)? as usize,
            le(&body[4..], 2)? as usize,
        ];
        let mut rest = body.get(6..).ok_or(Fail::truncated("truncated literals"))?;
        let each = regen.div_ceil(4);
        let last = regen.checked_sub(3 * each).ok_or("too few literals for four streams")?;
        for s in sizes {
            let stream = rest.get(..s).ok_or(Fail::truncated("truncated literal stream"))?;
            tree.decode_stream(stream, &mut lit, each)?;
            rest = &rest[s..];
        }
        tree.decode_stream(rest, &mut lit, last)?;
    }
    Ok((lit, header + comp))
}

fn table(
    mode: u8,
    data: &[u8],
    slot: &mut Option<Fse>,
    default: (&[i16], u32),
    max_log: u32,
    max_symbol: usize,
) -> Result<usize, Fail> {
    match mode {
        0 => {
            *slot = Some(Fse::from_counts(default.0, default.1)?);
            Ok(0)
        }
        1 => {
            *slot = Some(Fse::rle(
                *data.first().ok_or(Fail::truncated("truncated sequence table"))?,
            ));
            Ok(1)
        }
        2 => {
            let (fse, used) = Fse::read(data, max_log, max_symbol)?;
            *slot = Some(fse);
            Ok(used)
        }
        _ => slot
            .as_ref()
            .map(|_| 0)
            .ok_or(Fail::from("repeated sequence table without a previous one")),
    }
}

/// Turns an offset value (repeat codes 1 to 3, otherwise the offset plus 3) into the offset and updates the history of the last three.
pub(super) fn resolve_offset(value: usize, lit_len: usize, reps: &mut [usize; 3]) -> Result<usize, &'static str> {
    if value > 3 {
        let offset = value - 3;
        *reps = [offset, reps[0], reps[1]];
        return Ok(offset);
    }
    match value - 1 + usize::from(lit_len == 0) {
        0 => Ok(reps[0]),
        1 => {
            *reps = [reps[1], reps[0], reps[2]];
            Ok(reps[0])
        }
        2 => {
            *reps = [reps[2], reps[0], reps[1]];
            Ok(reps[0])
        }
        _ => {
            let offset = reps[0].checked_sub(1).filter(|&o| o > 0).ok_or("zero repeat offset")?;
            *reps = [offset, reps[0], reps[1]];
            Ok(offset)
        }
    }
}

fn compressed_block(block: &[u8], out: &mut Vec<u8>, frame_start: usize, state: &mut Frame) -> Result<(), Fail> {
    let (lit, used) = literals(block, state)?;
    let mut rest = &block[used..];
    let b0 = *rest.first().ok_or("missing sequence count")?;
    let (count, header) = match b0 {
        0 => {
            out.extend_from_slice(&lit);
            return Ok(());
        }
        1..128 => (usize::from(b0), 1),
        128..255 => (
            (usize::from(b0 - 128) << 8) + usize::from(*rest.get(1).ok_or(Fail::truncated("truncated"))?),
            2,
        ),
        255 => (le(&rest[1..], 2)? as usize + 0x7F00, 3),
    };
    rest = rest.get(header..).ok_or(Fail::truncated("truncated sequences"))?;
    let modes = *rest.first().ok_or(Fail::truncated("truncated sequences"))?;
    if modes & 3 != 0 {
        return Err("reserved sequence mode bits".into());
    }
    rest = &rest[1..];
    let n = table(modes >> 6, rest, &mut state.ll, (&LL_DEFAULT, 6), 9, 35)?;
    rest = &rest[n..];
    let n = table((modes >> 4) & 3, rest, &mut state.of, (&OF_DEFAULT, 5), 8, 31)?;
    rest = &rest[n..];
    let n = table((modes >> 2) & 3, rest, &mut state.ml, (&ML_DEFAULT, 6), 9, 52)?;
    rest = &rest[n..];
    let (Some(ll_t), Some(of_t), Some(ml_t)) = (&state.ll, &state.of, &state.ml) else {
        return Err("missing sequence tables".into());
    };
    let mut r = Backward::new(rest)?;
    let mut ll = State::new(ll_t, &mut r);
    let mut of = State::new(of_t, &mut r);
    let mut ml = State::new(ml_t, &mut r);
    let mut lit_at = 0;
    let block_start = out.len();
    let reps = &mut state.reps;
    for i in 0..count {
        let of_code = u32::from(of.symbol());
        let ll_code = usize::from(ll.symbol());
        let ml_code = usize::from(ml.symbol());
        if of_code > 31 || ll_code > 35 || ml_code > 52 {
            return Err("bad sequence code".into());
        }
        let offset_value = (1_u64 << of_code) as usize + r.take(of_code) as usize;
        let match_len = if ml_code < 32 {
            ml_code + 3
        } else {
            let (base, bits) = ML_CODES[ml_code - 32];
            (base + r.take(bits) as u32) as usize
        };
        let lit_len = if ll_code < 16 {
            ll_code
        } else {
            let (base, bits) = LL_CODES[ll_code - 16];
            (base + r.take(bits) as u32) as usize
        };
        if i + 1 < count {
            ll.update(&mut r);
            ml.update(&mut r);
            of.update(&mut r);
        }
        let offset = resolve_offset(offset_value, lit_len, reps)?;
        if out.len() - block_start + lit_len + match_len > MAX_BLOCK {
            return Err("zstd block content too large".into());
        }
        let literals = lit
            .get(lit_at..lit_at + lit_len)
            .ok_or("sequence beyond the literals")?;
        out.extend_from_slice(literals);
        lit_at += lit_len;
        if offset > out.len() - frame_start {
            return Err("zstd offset beyond the frame".into());
        }
        let from = out.len() - offset;
        if offset >= match_len {
            out.extend_from_within(from..from + match_len);
        } else {
            for k in 0..match_len {
                out.push(out[from + k]);
            }
        }
    }
    if r.remaining != 0 {
        return Err("sequence stream size mismatch".into());
    }
    out.extend_from_slice(&lit[lit_at..]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;

    #[test]
    fn a_cut_frame_is_truncated_and_a_bad_content_checksum_is_reported() {
        let data: Vec<u8> = (0..5000_u32).map(|i| (i * i / 7) as u8).collect();
        let frame = compress(&data);
        for cut in [3, 12] {
            let err = decompress(&frame[..frame.len() - cut], data.len()).unwrap_err();
            assert_eq!(err.into_error("test").kind(), ErrorKind::Truncated, "cut {cut}");
        }
        let mut bad = frame;
        let last = bad.len() - 1;
        bad[last] ^= 0xFF;
        if let Err(err) = decompress(&bad, data.len()) {
            assert_eq!(err.into_error("test").kind(), ErrorKind::BadChecksum);
        }
    }

    #[test]
    fn default_distributions_fill_their_tables() {
        for (counts, log) in [(&LL_DEFAULT[..], 6), (&ML_DEFAULT[..], 6), (&OF_DEFAULT[..], 5)] {
            let sum: i32 = counts.iter().map(|&c| i32::from(c.abs())).sum();
            assert_eq!(sum, 1 << log);
            Fse::from_counts(counts, log).unwrap();
        }
    }

    #[test]
    fn raw_and_rle_blocks() {
        let mut f = MAGIC.to_le_bytes().to_vec();
        f.push(0x20);
        f.push(8);
        f.extend_from_slice(&[(3 << 3) as u8, 0, 0]);
        f.extend_from_slice(b"abc");
        f.extend_from_slice(&[(5 << 3 | 2 | 1) as u8, 0, 0, b'z']);
        assert_eq!(decompress(&f, 100).unwrap(), b"abczzzzz");
        let mut two = f.clone();
        two.extend_from_slice(&(SKIPPABLE | 3).to_le_bytes());
        two.extend_from_slice(&2_u32.to_le_bytes());
        two.extend_from_slice(b"..");
        two.extend_from_slice(&f);
        assert_eq!(decompress(&two, 100).unwrap(), b"abczzzzzabczzzzz");
        assert_eq!(decompress(&two, 10).unwrap(), b"abczzzzzab");
    }

    #[test]
    fn a_skippable_frame_of_nearly_4_gib_ends_the_stream() {
        let mut data = SKIPPABLE.to_le_bytes().to_vec();
        data.extend_from_slice(&0u32.wrapping_sub(8).to_le_bytes());
        assert_eq!(decompress(&data, 100).unwrap(), b"");
    }
}
