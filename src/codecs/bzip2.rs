//! bzip2 decompression (the `BZh` stream format: Huffman coded move-to-front symbols of a Burrows-Wheeler transformed
//! block, run-length coded twice). Used by MIFF files written with `compression=BZip`. Randomised blocks (bzip2 0.9.0
//! and older) and concatenated streams are refused; every block's CRC is checked.

const BLOCK_MAGIC: u64 = 0x3141_5926_5359;
const END_MAGIC: u64 = 0x1772_4538_5090;
const MAX_CODE_LEN: usize = 20;

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u64,
    count: u32,
}

impl Bits<'_> {
    fn read(&mut self, n: u32) -> Result<u32, &'static str> {
        while self.count < n {
            let b = *self.data.get(self.pos).ok_or("truncated bzip2 data")?;
            self.pos += 1;
            self.buf = (self.buf << 8) | u64::from(b);
            self.count += 8;
        }
        self.count -= n;
        let v = (self.buf >> self.count) & ((1u64 << n) - 1);
        self.buf &= (1u64 << self.count) - 1;
        Ok(v as u32)
    }

    fn bit(&mut self) -> Result<u32, &'static str> {
        self.read(1)
    }

    fn read48(&mut self) -> Result<u64, &'static str> {
        let hi = u64::from(self.read(24)?);
        Ok(hi << 24 | u64::from(self.read(24)?))
    }

    fn read32(&mut self) -> Result<u32, &'static str> {
        let hi = self.read(16)?;
        Ok(hi << 16 | self.read(16)?)
    }
}

struct Table {
    counts: [u32; MAX_CODE_LEN + 1],
    symbols: Vec<u16>,
    max_len: usize,
}

impl Table {
    fn new(lengths: &[u8]) -> Self {
        let mut counts = [0u32; MAX_CODE_LEN + 1];
        for &l in lengths {
            counts[usize::from(l)] += 1;
        }
        let max_len = lengths.iter().copied().max().map_or(1, usize::from);
        let mut symbols = Vec::with_capacity(lengths.len());
        for len in 1..=max_len {
            for (symbol, &l) in lengths.iter().enumerate() {
                if usize::from(l) == len {
                    symbols.push(symbol as u16);
                }
            }
        }
        Self {
            counts,
            symbols,
            max_len,
        }
    }

    fn decode(&self, bits: &mut Bits) -> Result<usize, &'static str> {
        let (mut code, mut first, mut index) = (0i64, 0i64, 0i64);
        for len in 1..=self.max_len {
            code |= i64::from(bits.bit()?);
            let count = i64::from(self.counts[len]);
            if code - count < first {
                return self
                    .symbols
                    .get((index + code - first) as usize)
                    .map(|&s| usize::from(s))
                    .ok_or("bad bzip2 Huffman code");
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("bad bzip2 Huffman code")
    }
}

fn crc_table() -> [u32; 256] {
    std::array::from_fn(|i| {
        (0..8).fold((i as u32) << 24, |c, _| {
            if c & 0x8000_0000 != 0 {
                (c << 1) ^ 0x04C1_1DB7
            } else {
                c << 1
            }
        })
    })
}

/// Decompresses one bzip2 stream; fails if the output would exceed `limit` bytes.
pub(crate) fn decompress(data: &[u8], limit: usize) -> Result<Vec<u8>, &'static str> {
    if data.len() < 4 || &data[..3] != b"BZh" || !(b'1'..=b'9').contains(&data[3]) {
        return Err("not a bzip2 stream");
    }
    let block_max = usize::from(data[3] - b'0') * 100_000;
    let mut bits = Bits {
        data,
        pos: 4,
        buf: 0,
        count: 0,
    };
    let crc_table = crc_table();
    let mut out = Vec::new();
    let mut combined = 0u32;
    loop {
        match bits.read48()? {
            END_MAGIC => {
                if bits.read32()? != combined {
                    return Err("bzip2 stream CRC mismatch");
                }
                return Ok(out);
            }
            BLOCK_MAGIC => {}
            _ => return Err("bad bzip2 block magic"),
        }
        let stored_crc = bits.read32()?;
        if bits.bit()? != 0 {
            return Err("randomised bzip2 blocks are not supported");
        }
        let orig_ptr = bits.read(24)? as usize;
        let block = read_block(&mut bits, block_max)?;
        if !block.is_empty() && orig_ptr >= block.len() {
            return Err("bad bzip2 origin pointer");
        }
        let start = out.len();
        unrle(&inverse_bwt(&block, orig_ptr), &mut out, limit)?;
        if out.len() > limit {
            return Err("bzip2 output exceeds the limit");
        }
        let crc = !out[start..]
            .iter()
            .fold(u32::MAX, |c, &b| (c << 8) ^ crc_table[usize::from((c >> 24) as u8 ^ b)]);
        if crc != stored_crc {
            return Err("bzip2 block CRC mismatch");
        }
        combined = combined.rotate_left(1) ^ crc;
    }
}

/// The Huffman, move-to-front and zero-run stages: the last column of the sorted rotations.
fn read_block(bits: &mut Bits, block_max: usize) -> Result<Vec<u8>, &'static str> {
    let used_groups = bits.read(16)?;
    let mut seq_to_unseq: Vec<u8> = Vec::new();
    for i in 0..16u32 {
        if used_groups & (0x8000 >> i) != 0 {
            let used = bits.read(16)?;
            for j in 0..16u32 {
                if used & (0x8000 >> j) != 0 {
                    seq_to_unseq.push((i * 16 + j) as u8);
                }
            }
        }
    }
    let in_use = seq_to_unseq.len();
    if in_use == 0 {
        return Err("bzip2 block without symbols");
    }
    let alpha = in_use + 2;
    let groups = bits.read(3)? as usize;
    if !(2..=6).contains(&groups) {
        return Err("bad number of bzip2 tables");
    }
    let selector_count = bits.read(15)? as usize;
    if selector_count == 0 {
        return Err("bzip2 block without selectors");
    }
    let mut order: Vec<u8> = (0..groups as u8).collect();
    let mut selectors = Vec::with_capacity(selector_count);
    for _ in 0..selector_count {
        let mut j = 0usize;
        while bits.bit()? == 1 {
            j += 1;
            if j >= groups {
                return Err("bad bzip2 selector");
            }
        }
        let v = order.remove(j);
        order.insert(0, v);
        selectors.push(usize::from(v));
    }
    let mut tables = Vec::with_capacity(groups);
    for _ in 0..groups {
        let mut len = bits.read(5)? as i32;
        let mut lengths = Vec::with_capacity(alpha);
        for _ in 0..alpha {
            loop {
                if !(1..=MAX_CODE_LEN as i32).contains(&len) {
                    return Err("bad bzip2 code length");
                }
                if bits.bit()? == 0 {
                    break;
                }
                len += if bits.bit()? == 0 { 1 } else { -1 };
            }
            lengths.push(len as u8);
        }
        tables.push(Table::new(&lengths));
    }

    let end_of_block = in_use + 1;
    let mut mtf: Vec<u8> = (0..in_use).map(|v| v as u8).collect();
    let mut block: Vec<u8> = Vec::new();
    let (mut run, mut weight) = (0usize, 1usize);
    let (mut group_left, mut selector_at) = (0, 0);
    loop {
        if group_left == 0 {
            selector_at += 1;
            group_left = 50;
        }
        group_left -= 1;
        let table = tables
            .get(*selectors.get(selector_at - 1).ok_or("ran out of bzip2 selectors")?)
            .ok_or("bad bzip2 selector")?;
        let symbol = table.decode(bits)?;
        if symbol <= 1 {
            run += (symbol + 1) * weight;
            weight <<= 1;
            if run > block_max {
                return Err("bzip2 run is longer than the block");
            }
            continue;
        }
        if run > 0 {
            if block.len() + run > block_max {
                return Err("bzip2 block is too long");
            }
            let byte = seq_to_unseq[usize::from(mtf[0])];
            block.resize(block.len() + run, byte);
            run = 0;
            weight = 1;
        }
        if symbol == end_of_block {
            return Ok(block);
        }
        let index = symbol - 1;
        if index >= mtf.len() || block.len() >= block_max {
            return Err("bad bzip2 symbol");
        }
        let v = mtf.remove(index);
        mtf.insert(0, v);
        block.push(seq_to_unseq[usize::from(v)]);
    }
}

fn inverse_bwt(block: &[u8], orig_ptr: usize) -> Vec<u8> {
    let n = block.len();
    let mut next = vec![0u32; n];
    let mut start = [0usize; 256];
    for &b in block {
        start[usize::from(b)] += 1;
    }
    let mut sum = 0;
    for s in &mut start {
        let count = *s;
        *s = sum;
        sum += count;
    }
    for (i, &b) in block.iter().enumerate() {
        let slot = &mut start[usize::from(b)];
        next[*slot] = i as u32;
        *slot += 1;
    }
    let mut out = Vec::with_capacity(n);
    if n == 0 {
        return out;
    }
    let mut pos = next[orig_ptr] as usize;
    for _ in 0..n {
        out.push(block[pos]);
        pos = next[pos] as usize;
    }
    out
}

/// Undoes the initial run-length coding: four equal bytes are followed by a count of further repeats.
fn unrle(data: &[u8], out: &mut Vec<u8>, limit: usize) -> Result<(), &'static str> {
    let (mut last, mut same) = (None::<u8>, 0usize);
    let mut bytes = data.iter();
    while let Some(&b) = bytes.next() {
        if same == 4 {
            let repeat = usize::from(b);
            if out.len() + repeat > limit {
                return Err("bzip2 output exceeds the limit");
            }
            out.resize(out.len() + repeat, last.unwrap_or(0));
            same = 0;
            last = None;
            continue;
        }
        if out.len() >= limit {
            return Err("bzip2 output exceeds the limit");
        }
        out.push(b);
        if last == Some(b) {
            same += 1;
        } else {
            last = Some(b);
            same = 1;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::decompress;

    #[test]
    fn empty_stream() {
        let empty = [b'B', b'Z', b'h', b'9', 0x17, 0x72, 0x45, 0x38, 0x50, 0x90, 0, 0, 0, 0];
        assert_eq!(decompress(&empty, 10).unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn rejects_garbage() {
        assert!(decompress(b"BZh9", 10).is_err());
        assert!(decompress(b"not bzip2 at all", 10).is_err());
    }
}
