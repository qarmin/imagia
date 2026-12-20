//! PIZ: a bitmap-reduced alphabet, a 2D Haar wavelet per channel and a canonical Huffman code with run-length symbols.

use crate::{Error, Result, prelude::*};

fn corrupt(m: &str) -> Error {
    Error::corrupt("exr", m)
}

const BITMAP_SIZE: usize = 8192;
const MAX_CODE_LEN: usize = 58;
const SHORT_ZEROCODE_RUN: u64 = 59;
const LONG_ZEROCODE_RUN: u64 = 63;
const SHORTEST_LONG_RUN: u64 = 2 + LONG_ZEROCODE_RUN - SHORT_ZEROCODE_RUN;

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    buffer: u64,
    count: u32,
}

impl Bits<'_> {
    fn get(&mut self, n: u32) -> Result<u64> {
        while self.count < n {
            let byte = *self
                .data
                .get(self.at)
                .ok_or_else(|| corrupt("truncated Huffman data").with_kind(crate::ErrorKind::Truncated))?;
            self.at += 1;
            self.buffer = (self.buffer << 8) | u64::from(byte);
            self.count += 8;
        }
        self.count -= n;
        Ok((self.buffer >> self.count) & ((1u64 << n) - 1))
    }
}

struct Code {
    first: [u64; MAX_CODE_LEN + 1],
    count: [usize; MAX_CODE_LEN + 1],
    offset: [usize; MAX_CODE_LEN + 1],
    symbols: Vec<u32>,
}

fn read_table(bits: &mut Bits, min: usize, max: usize) -> Result<Vec<u8>> {
    let mut lengths = vec![0u8; max + 1];
    let mut i = min;
    while i <= max {
        let l = bits.get(6)?;
        if l >= SHORT_ZEROCODE_RUN {
            let run = if l == LONG_ZEROCODE_RUN {
                bits.get(8)? + SHORTEST_LONG_RUN
            } else {
                l - SHORT_ZEROCODE_RUN + 2
            } as usize;
            if i + run > max + 1 {
                return Err(corrupt("Huffman table run too long"));
            }
            i += run;
        } else {
            lengths[i] = l as u8;
            i += 1;
        }
    }
    Ok(lengths)
}

fn build_code(lengths: &[u8]) -> Result<Code> {
    let mut count = [0usize; MAX_CODE_LEN + 1];
    for &l in lengths {
        count[usize::from(l)] += 1;
    }
    let mut first = [0u64; MAX_CODE_LEN + 1];
    let mut c = 0u64;
    for l in (1..=MAX_CODE_LEN).rev() {
        let next = u64::midpoint(c, count[l] as u64);
        first[l] = c;
        c = next;
    }
    let mut offset = [0usize; MAX_CODE_LEN + 1];
    let mut total = 0;
    for l in 1..=MAX_CODE_LEN {
        offset[l] = total;
        total += count[l];
    }
    let mut fill = offset;
    let mut symbols = vec![0u32; total];
    for (symbol, &l) in lengths.iter().enumerate() {
        if l > 0 {
            symbols[fill[usize::from(l)]] = symbol as u32;
            fill[usize::from(l)] += 1;
        }
    }
    if total == 0 {
        return Err(corrupt("empty Huffman table"));
    }
    Ok(Code {
        first,
        count,
        offset,
        symbols,
    })
}

const LUT_BITS: u32 = 12;

/// `symbol << 8 | length` for every code of at most `LUT_BITS` bits, indexed by the next `LUT_BITS` bits; 0 for longer codes.
fn build_lut(code: &Code) -> Vec<u32> {
    let mut lut = vec![0u32; 1 << LUT_BITS];
    for l in 1..=(LUT_BITS as usize).min(MAX_CODE_LEN) {
        for i in 0..code.count[l] {
            let value = (code.first[l] + i as u64) << (LUT_BITS as usize - l);
            let entry = code.symbols[code.offset[l] + i] << 8 | l as u32;
            for slot in lut.iter_mut().skip(value as usize).take(1 << (LUT_BITS as usize - l)) {
                *slot = entry;
            }
        }
    }
    lut
}

pub(super) fn huffman_decode(data: &[u8], n_raw: usize) -> Result<Vec<u16>> {
    if data.len() < 20 {
        return Err(corrupt("short Huffman header").with_kind(crate::ErrorKind::BadHeader));
    }
    let word = |at: usize| u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize;
    let (min, max, n_bits) = (word(0), word(4), word(12));
    if min > max || max > 65536 {
        return Err(corrupt("bad Huffman symbol range"));
    }
    let body = &data[20..];
    if n_bits > body.len().saturating_mul(8) {
        return Err(corrupt("Huffman data shorter than announced").with_kind(crate::ErrorKind::Truncated));
    }
    let mut bits = Bits {
        data: body,
        at: 0,
        buffer: 0,
        count: 0,
    };
    let lengths = read_table(&mut bits, min, max)?;
    let code = build_code(&lengths)?;
    let table_bits = bits.at * 8 - bits.count as usize;
    let mut bits = Bits {
        data: &body[table_bits.div_ceil(8)..],
        at: 0,
        buffer: 0,
        count: 0,
    };
    let mut out: Vec<u16> = Vec::with_capacity(n_raw);
    let run_symbol = max as u32;
    let lut = build_lut(&code);
    while out.len() < n_raw {
        while bits.count < 32 && bits.at < bits.data.len() {
            bits.buffer = (bits.buffer << 8) | u64::from(bits.data[bits.at]);
            bits.at += 1;
            bits.count += 8;
        }
        let mut fast = None;
        if bits.count >= LUT_BITS {
            let entry = lut[((bits.buffer >> (bits.count - LUT_BITS)) & ((1 << LUT_BITS) - 1)) as usize];
            if entry != 0 {
                bits.count -= entry & 0xFF;
                fast = Some(entry >> 8);
            }
        }
        let mut value = 0u64;
        let mut symbol = fast;
        for l in 1..=if fast.is_some() { 0 } else { MAX_CODE_LEN } {
            value = (value << 1) | bits.get(1)?;
            if code.count[l] > 0 && value >= code.first[l] && value - code.first[l] < code.count[l] as u64 {
                symbol = Some(code.symbols[code.offset[l] + (value - code.first[l]) as usize]);
                break;
            }
        }
        let symbol = symbol.ok_or_else(|| corrupt("invalid Huffman code"))?;
        if symbol == run_symbol {
            let repeat = bits.get(8)? as usize;
            let last = *out.last().ok_or_else(|| corrupt("run without a value"))?;
            if out.len() + repeat > n_raw {
                return Err(corrupt("Huffman run too long"));
            }
            out.resize(out.len() + repeat, last);
        } else {
            out.push(symbol as u16);
        }
    }
    Ok(out)
}

fn decode14(l: u16, h: u16) -> (u16, u16) {
    let (ls, hs) = (i32::from(l as i16), i32::from(h as i16));
    let a = ls + (hs & 1) + (hs >> 1);
    (a as i16 as u16, (a - hs) as i16 as u16)
}

fn decode16(l: u16, h: u16) -> (u16, u16) {
    let (m, d) = (i32::from(l), i32::from(h));
    let b = (m - (d >> 1)) & 0xFFFF;
    let a = (d + b - 0x8000) & 0xFFFF;
    (a as u16, b as u16)
}

/// Inverse wavelet of one channel plane (`nx` by `ny` values of `step` interleaved u16s each, starting at `base`).
fn wavelet_decode(data: &mut [u16], base: usize, nx: usize, ox: usize, ny: usize, oy: usize, max_value: usize) {
    let transform = if max_value < 1 << 14 { decode14 } else { decode16 };
    let n = nx.min(ny);
    let mut p = 1;
    while p <= n {
        p <<= 1;
    }
    p >>= 1;
    let mut p2 = p;
    p >>= 1;
    while p >= 1 {
        let (ox1, ox2, oy1, oy2) = (ox * p, ox * p2, oy * p, oy * p2);
        let mut py = 0;
        let ey = oy * (ny - p2);
        while py <= ey {
            let mut px = py;
            let ex = py + ox * (nx - p2);
            while px <= ex {
                let (i00, i01, i10, i11) = (base + px, base + px + ox1, base + px + oy1, base + px + oy1 + ox1);
                let (a00, a10) = transform(data[i00], data[i10]);
                let (a01, a11) = transform(data[i01], data[i11]);
                (data[i00], data[i01]) = transform(a00, a01);
                (data[i10], data[i11]) = transform(a10, a11);
                px += ox2;
            }
            if nx & p != 0 {
                let (i00, i10) = (base + px, base + px + oy1);
                let (a, b) = transform(data[i00], data[i10]);
                (data[i00], data[i10]) = (a, b);
            }
            py += oy2;
        }
        if ny & p != 0 {
            let mut px = py;
            let ex = py + ox * (nx - p2);
            while px <= ex {
                let (i00, i01) = (base + px, base + px + ox1);
                let (a, b) = transform(data[i00], data[i01]);
                (data[i00], data[i01]) = (a, b);
                px += ox2;
            }
        }
        p2 = p;
        p >>= 1;
    }
}

/// `sizes` holds the number of u16 per sample of each channel (1 for HALF, 2 for FLOAT and UINT); the result is in
/// scanline order, channel by channel.
pub(super) fn decode(packed: &[u8], sizes: &[usize], w: usize, h: usize) -> Result<Vec<u8>> {
    let total: usize = sizes.iter().map(|s| s * w * h).sum();
    if packed.len() < 4 {
        return Err(corrupt("short PIZ block").with_kind(crate::ErrorKind::Truncated));
    }
    let min_non_zero = usize::from(u16::from_le_bytes([packed[0], packed[1]]));
    let max_non_zero = usize::from(u16::from_le_bytes([packed[2], packed[3]]));
    let mut at = 4;
    let mut bitmap = vec![0u8; BITMAP_SIZE];
    if min_non_zero <= max_non_zero {
        if max_non_zero >= BITMAP_SIZE {
            return Err(corrupt("bad PIZ bitmap range"));
        }
        let n = max_non_zero - min_non_zero + 1;
        bitmap[min_non_zero..=max_non_zero].copy_from_slice(
            packed
                .get(at..at + n)
                .ok_or_else(|| corrupt("truncated PIZ bitmap").with_kind(crate::ErrorKind::Truncated))?,
        );
        at += n;
    }
    let mut lut = Vec::with_capacity(65536);
    for i in 0..65536usize {
        if i == 0 || bitmap[i >> 3] & (1 << (i & 7)) != 0 {
            lut.push(i as u16);
        }
    }
    let max_value = lut.len() - 1;
    lut.resize(65536, 0);
    let length = packed
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        .ok_or_else(|| corrupt("truncated PIZ block").with_kind(crate::ErrorKind::Truncated))?;
    at += 4;
    let huffman = packed
        .get(at..at.checked_add(length).ok_or_else(|| corrupt("bad PIZ length"))?)
        .ok_or_else(|| corrupt("truncated PIZ block").with_kind(crate::ErrorKind::Truncated))?;
    let mut tmp = huffman_decode(huffman, total)?;
    let mut base = 0;
    for &size in sizes {
        for j in 0..size {
            wavelet_decode(&mut tmp, base + j, w, size, h, w * size, max_value);
        }
        base += size * w * h;
    }
    for v in &mut tmp {
        *v = lut[usize::from(*v)];
    }
    let mut out = Vec::with_capacity(total * 2);
    let mut starts = Vec::with_capacity(sizes.len());
    let mut acc = 0;
    for &size in sizes {
        starts.push(acc);
        acc += size * w * h;
    }
    for y in 0..h {
        for (c, &size) in sizes.iter().enumerate() {
            let row = starts[c] + y * w * size;
            for v in &tmp[row..row + w * size] {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    Ok(out)
}

fn encode14(a: u16, b: u16) -> (u16, u16) {
    let (a, b) = (i32::from(a as i16), i32::from(b as i16));
    (((a + b) >> 1) as i16 as u16, (a - b) as i16 as u16)
}

fn encode16(a: u16, b: u16) -> (u16, u16) {
    let ao = (i32::from(a) + 0x8000) & 0xFFFF;
    let b = i32::from(b);
    let mut m = (ao + b) >> 1;
    let d = ao - b;
    if d < 0 {
        m = (m + 0x8000) & 0xFFFF;
    }
    (m as u16, (d & 0xFFFF) as u16)
}

fn wavelet_encode(data: &mut [u16], base: usize, nx: usize, ox: usize, ny: usize, oy: usize, max_value: usize) {
    let transform = if max_value < 1 << 14 { encode14 } else { encode16 };
    let n = nx.min(ny);
    let (mut p, mut p2) = (1, 2);
    while p2 <= n {
        let (ox1, ox2, oy1, oy2) = (ox * p, ox * p2, oy * p, oy * p2);
        let mut py = 0;
        let ey = oy * (ny - p2);
        while py <= ey {
            let mut px = py;
            let ex = py + ox * (nx - p2);
            while px <= ex {
                let (i00, i01, i10, i11) = (base + px, base + px + ox1, base + px + oy1, base + px + oy1 + ox1);
                let (a00, a01) = transform(data[i00], data[i01]);
                let (a10, a11) = transform(data[i10], data[i11]);
                (data[i00], data[i10]) = transform(a00, a10);
                (data[i01], data[i11]) = transform(a01, a11);
                px += ox2;
            }
            if nx & p != 0 {
                let (i00, i10) = (base + px, base + px + oy1);
                (data[i00], data[i10]) = transform(data[i00], data[i10]);
            }
            py += oy2;
        }
        if ny & p != 0 {
            let mut px = py;
            let ex = py + ox * (nx - p2);
            while px <= ex {
                let (i00, i01) = (base + px, base + px + ox1);
                (data[i00], data[i01]) = transform(data[i00], data[i01]);
                px += ox2;
            }
        }
        p = p2;
        p2 <<= 1;
    }
}

/// Huffman code lengths (at most `MAX_CODE_LEN`) for symbols with non-zero counts.
fn code_lengths(counts: &[u64]) -> Vec<u8> {
    let mut nodes: Vec<(u64, Option<usize>)> = Vec::new();
    let mut parent: Vec<usize> = Vec::new();
    let mut heap = alloc::collections::BinaryHeap::new();
    for (symbol, &count) in counts.iter().enumerate() {
        if count > 0 {
            heap.push(core::cmp::Reverse((count, nodes.len(), symbol)));
            nodes.push((count, Some(symbol)));
            parent.push(usize::MAX);
        }
    }
    while heap.len() > 1 {
        let (Some(core::cmp::Reverse((c1, n1, _))), Some(core::cmp::Reverse((c2, n2, _)))) = (heap.pop(), heap.pop())
        else {
            break;
        };
        let id = nodes.len();
        nodes.push((c1 + c2, None));
        parent.push(usize::MAX);
        parent[n1] = id;
        parent[n2] = id;
        heap.push(core::cmp::Reverse((c1 + c2, id, usize::MAX)));
    }
    let mut lengths = vec![0u8; counts.len()];
    for (id, &(_, symbol)) in nodes.iter().enumerate() {
        if let Some(symbol) = symbol {
            let (mut depth, mut at) = (0u8, id);
            while parent[at] != usize::MAX {
                depth += 1;
                at = parent[at];
            }
            lengths[symbol] = depth.max(1);
        }
    }
    lengths
}

struct BitWriter {
    out: Vec<u8>,
    buffer: u64,
    count: u32,
    total: usize,
}

impl BitWriter {
    fn put(&mut self, value: u64, n: u32) {
        self.buffer = (self.buffer << n) | value;
        self.count += n;
        self.total += n as usize;
        while self.count >= 8 {
            self.count -= 8;
            self.out.push((self.buffer >> self.count) as u8);
        }
        self.buffer &= (1u64 << self.count) - 1;
    }

    fn finish(mut self) -> (Vec<u8>, usize) {
        if self.count > 0 {
            let pad = 8 - self.count;
            self.put(0, pad);
            self.total -= pad as usize;
        }
        (self.out, self.total)
    }
}

pub(super) fn huffman_encode(data: &[u16]) -> Vec<u8> {
    let mut counts = vec![0u64; 65537];
    for &v in data {
        counts[usize::from(v)] += 1;
    }
    let min = counts.iter().position(|&c| c > 0).unwrap_or(0);
    let max_symbol = counts.iter().rposition(|&c| c > 0).unwrap_or(0);
    let run_symbol = max_symbol + 1;
    counts[run_symbol] = 1;
    let lengths = code_lengths(&counts);
    let mut count = [0u64; MAX_CODE_LEN + 1];
    for &l in &lengths {
        count[usize::from(l)] += 1;
    }
    let mut first = [0u64; MAX_CODE_LEN + 1];
    let mut c = 0u64;
    for l in (1..=MAX_CODE_LEN).rev() {
        first[l] = c;
        c = u64::midpoint(c, count[l]);
    }
    let mut codes = vec![0u64; lengths.len()];
    for (symbol, &l) in lengths.iter().enumerate() {
        if l > 0 {
            codes[symbol] = first[usize::from(l)];
            first[usize::from(l)] += 1;
        }
    }
    let mut table = BitWriter {
        out: Vec::new(),
        buffer: 0,
        count: 0,
        total: 0,
    };
    let mut i = min;
    while i <= run_symbol {
        if lengths[i] == 0 {
            let mut run = 1;
            while i + run <= run_symbol && lengths[i + run] == 0 && run < 255 + SHORTEST_LONG_RUN as usize {
                run += 1;
            }
            if run >= 2 {
                if run >= SHORTEST_LONG_RUN as usize {
                    table.put(LONG_ZEROCODE_RUN, 6);
                    table.put((run - SHORTEST_LONG_RUN as usize) as u64, 8);
                } else {
                    table.put(run as u64 - 2 + SHORT_ZEROCODE_RUN, 6);
                }
                i += run;
                continue;
            }
        }
        table.put(u64::from(lengths[i]), 6);
        i += 1;
    }
    let (table, _) = table.finish();
    let mut body = BitWriter {
        out: Vec::new(),
        buffer: 0,
        count: 0,
        total: 0,
    };
    let mut at = 0;
    while at < data.len() {
        let symbol = usize::from(data[at]);
        let mut repeat = 0;
        while at + 1 + repeat < data.len() && usize::from(data[at + 1 + repeat]) == symbol && repeat < 255 {
            repeat += 1;
        }
        let plain = u32::from(lengths[symbol]) * (repeat as u32 + 1);
        let with_run = u32::from(lengths[symbol]) + u32::from(lengths[run_symbol]) + 8;
        body.put(codes[symbol], u32::from(lengths[symbol]));
        if repeat > 0 && with_run < plain {
            body.put(codes[run_symbol], u32::from(lengths[run_symbol]));
            body.put(repeat as u64, 8);
        } else {
            for _ in 0..repeat {
                body.put(codes[symbol], u32::from(lengths[symbol]));
            }
        }
        at += 1 + repeat;
    }
    let (body, n_bits) = body.finish();
    let mut out = Vec::with_capacity(20 + table.len() + body.len());
    for word in [min, run_symbol, table.len(), n_bits, 0] {
        out.extend_from_slice(&(word as u32).to_le_bytes());
    }
    out.extend_from_slice(&table);
    out.extend_from_slice(&body);
    out
}

/// Inverse of `decode`: `raw` is in scanline order, channel by channel (`sizes` as in `decode`).
pub(super) fn encode(raw: &[u8], sizes: &[usize], w: usize, h: usize) -> Vec<u8> {
    let total: usize = sizes.iter().map(|s| s * w * h).sum();
    let mut tmp = vec![0u16; total];
    let mut starts = Vec::with_capacity(sizes.len());
    let mut acc = 0;
    for &size in sizes {
        starts.push(acc);
        acc += size * w * h;
    }
    let mut at = 0;
    for y in 0..h {
        for (c, &size) in sizes.iter().enumerate() {
            let row = starts[c] + y * w * size;
            for slot in &mut tmp[row..row + w * size] {
                *slot = u16::from_le_bytes([raw[at], raw[at + 1]]);
                at += 2;
            }
        }
    }
    let mut bitmap = vec![0u8; BITMAP_SIZE];
    for &v in &tmp {
        bitmap[usize::from(v) >> 3] |= 1 << (v & 7);
    }
    bitmap[0] &= !1;
    let mut forward = vec![0u16; 65536];
    let mut max_value = 0usize;
    for i in 1..65536usize {
        if bitmap[i >> 3] & (1 << (i & 7)) != 0 {
            max_value += 1;
            forward[i] = max_value as u16;
        }
    }
    for v in &mut tmp {
        *v = forward[usize::from(*v)];
    }
    let mut base = 0;
    for &size in sizes {
        for j in 0..size {
            wavelet_encode(&mut tmp, base + j, w, size, h, w * size, max_value);
        }
        base += size * w * h;
    }
    let huffman = huffman_encode(&tmp);
    let first = bitmap.iter().position(|&b| b != 0);
    let last = bitmap.iter().rposition(|&b| b != 0);
    let mut out = Vec::new();
    if let (Some(first), Some(last)) = (first, last) {
        out.extend_from_slice(&(first as u16).to_le_bytes());
        out.extend_from_slice(&(last as u16).to_le_bytes());
        out.extend_from_slice(&bitmap[first..=last]);
    } else {
        out.extend_from_slice(&((BITMAP_SIZE - 1) as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out.extend_from_slice(&(huffman.len() as u32).to_le_bytes());
    out.extend_from_slice(&huffman);
    out
}
