//! PIZ: a bitmap-reduced alphabet, a 2D Haar wavelet per channel and a canonical Huffman code with run-length symbols.

use crate::{Error, Result};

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
                .ok_or_else(|| corrupt("truncated Huffman data"))?;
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

fn huffman_decode(data: &[u8], n_raw: usize) -> Result<Vec<u16>> {
    if data.len() < 20 {
        return Err(corrupt("short Huffman header"));
    }
    let word = |at: usize| u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize;
    let (min, max, n_bits) = (word(0), word(4), word(12));
    if min > max || max > 65536 {
        return Err(corrupt("bad Huffman symbol range"));
    }
    let body = &data[20..];
    if n_bits > body.len().saturating_mul(8) {
        return Err(corrupt("Huffman data shorter than announced"));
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
    while out.len() < n_raw {
        let mut value = 0u64;
        let mut symbol = None;
        for l in 1..=MAX_CODE_LEN {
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
        return Err(corrupt("short PIZ block"));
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
        bitmap[min_non_zero..=max_non_zero]
            .copy_from_slice(packed.get(at..at + n).ok_or_else(|| corrupt("truncated PIZ bitmap"))?);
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
        .ok_or_else(|| corrupt("truncated PIZ block"))?;
    at += 4;
    let huffman = packed
        .get(at..at.checked_add(length).ok_or_else(|| corrupt("bad PIZ length"))?)
        .ok_or_else(|| corrupt("truncated PIZ block"))?;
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
