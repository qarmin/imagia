//! Panasonic RW2 `RawFormat` 8 (GH6, GH7, G9 II, S1 II): the sensor is cut into vertical stripes (two on every sample),
//! each one a separate bit stream. Tags of the raw IFD describe them: `0x0044` the byte offsets, `0x0045` the first
//! column, `0x0046` the used bits (all lists of 32-bit values after a 16-bit count), `0x0047` the widths and `0x0048`
//! the heights (16-bit values), `0x0040` a Huffman table of 17 pairs (code length, code) for the bit counts 0 to 16.
//!
//! A stream is read from the least significant bit of every byte, a code from its first bit on. A value is a Huffman
//! symbol `n` followed by `n` bits, the first of them the most significant, in the JPEG difference form (a leading 0
//! bit means negative: value minus `2^n - 1`). The samples come in pairs of rows, column by column and upper row first.
//! The first four of the stream are the samples themselves; every other one is the difference to the sample two columns
//! to the left, in the first two columns of the later row pairs to the sample two rows above. Found by decoding the
//! first row pair of a GH6 file with the table and comparing it with `rawler`'s output (`LibRaw` reads garbage from
//! these files), then the rest of the stripe.

use super::{
    corrupt,
    tiff::{Ifd, Tiff},
    unsupported,
};
use crate::Result;

const HUFFMAN: u16 = 0x0040;
const OFFSETS: u16 = 0x0044;
const LEFTS: u16 = 0x0045;
const BIT_COUNTS: u16 = 0x0046;
const WIDTHS: u16 = 0x0047;
const HEIGHTS: u16 = 0x0048;
const LOOKUP_BITS: u32 = 12;
const SYMBOLS: usize = 17;

struct Stripe {
    offset: usize,
    left: usize,
    width: usize,
    height: usize,
    bits: usize,
}

fn list<const UNIT: usize>(tiff: &Tiff<'_>, ifd: &Ifd, tag: u16) -> Result<Vec<usize>> {
    let entry = ifd.get(tag).ok_or_else(|| unsupported("RW2 stripe tags"))?;
    let bytes = tiff.bytes(entry);
    let count = bytes
        .get(..2)
        .map_or(0, |c| usize::from(u16::from_le_bytes([c[0], c[1]])));
    let values = bytes
        .get(2..2 + count * UNIT)
        .ok_or_else(|| corrupt("RW2 stripe tag"))?;
    Ok(values
        .as_chunks::<UNIT>()
        .0
        .iter()
        .map(|c| c.iter().rev().fold(0_usize, |v, &b| v << 8 | usize::from(b)))
        .collect())
}

/// Lookup indexed by the next 12 stream bits (the first bit lowest): the symbol and the code length. The table of the
/// 14-bit files lists the unused symbols 15 and 16 with codes that start with the 8-bit code of symbol 14, the shorter
/// code wins.
fn lookup(tiff: &Tiff<'_>, ifd: &Ifd) -> Result<Vec<(u8, u8)>> {
    let entry = ifd.get(HUFFMAN).ok_or_else(|| unsupported("RW2 Huffman table"))?;
    let bytes = tiff.bytes(entry);
    let count = bytes
        .get(..2)
        .map_or(0, |c| usize::from(u16::from_le_bytes([c[0], c[1]])));
    if count != SYMBOLS || bytes.len() < 2 + count * 4 {
        return Err(unsupported("RW2 Huffman table size"));
    }
    let pairs: Vec<(u32, u32)> = bytes[2..]
        .as_chunks::<4>()
        .0
        .iter()
        .take(count)
        .map(|p| {
            (
                u32::from(u16::from_le_bytes([p[0], p[1]])),
                u32::from(u16::from_le_bytes([p[2], p[3]])),
            )
        })
        .collect();
    build_lookup(&pairs)
}

/// `(length, code)` per symbol.
fn build_lookup(pairs: &[(u32, u32)]) -> Result<Vec<(u8, u8)>> {
    let mut table = vec![(u8::MAX, 0_u8); 1 << LOOKUP_BITS];
    let mut by_length: Vec<_> = pairs.iter().enumerate().collect();
    by_length.sort_by_key(|(_, (length, _))| *length);
    for (symbol, &(length, code)) in by_length {
        if length == 0 || length > LOOKUP_BITS || code >> length != 0 {
            return Err(corrupt("RW2 Huffman code"));
        }
        let first = (code.reverse_bits() >> (32 - length)) as usize;
        for index in (first..1 << LOOKUP_BITS).step_by(1 << length) {
            if table[index].0 == u8::MAX {
                table[index] = (symbol as u8, length as u8);
            }
        }
    }
    Ok(table)
}

struct Bits<'a> {
    data: &'a [u8],
    next: usize,
    window: u64,
    held: u32,
    used: usize,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Self {
        Bits {
            data,
            next: 0,
            window: 0,
            held: 0,
            used: 0,
        }
    }

    fn peek(&mut self, count: u32) -> u32 {
        while self.held < count {
            let byte = self.data.get(self.next).copied().unwrap_or(0);
            self.next += 1;
            self.window |= u64::from(byte) << self.held;
            self.held += 8;
        }
        (self.window & ((1_u64 << count) - 1)) as u32
    }

    fn skip(&mut self, count: u32) {
        self.window >>= count;
        self.held -= count;
        self.used += count as usize;
    }

    fn value(&mut self, table: &[(u8, u8)]) -> Result<i32> {
        let (symbol, length) = table[self.peek(LOOKUP_BITS) as usize];
        if symbol == u8::MAX {
            return Err(corrupt("RW2 Huffman code"));
        }
        self.skip(u32::from(length));
        let count = u32::from(symbol);
        if count == 0 {
            return Ok(0);
        }
        let value = (self.peek(count).reverse_bits() >> (32 - count)) as i32;
        self.skip(count);
        Ok(if value >> (count - 1) == 0 {
            value - ((1 << count) - 1)
        } else {
            value
        })
    }
}

fn stripes(tiff: &Tiff<'_>, ifd: &Ifd) -> Result<Vec<Stripe>> {
    let offsets = list::<4>(tiff, ifd, OFFSETS)?;
    let lefts = list::<4>(tiff, ifd, LEFTS)?;
    let bits = list::<4>(tiff, ifd, BIT_COUNTS)?;
    let widths = list::<2>(tiff, ifd, WIDTHS)?;
    let heights = list::<2>(tiff, ifd, HEIGHTS)?;
    let count = offsets.len();
    if count == 0
        || [lefts.len(), bits.len(), widths.len(), heights.len()]
            .iter()
            .any(|&n| n != count)
    {
        return Err(corrupt("RW2 stripe tags"));
    }
    Ok((0..count)
        .map(|i| Stripe {
            offset: offsets[i],
            left: lefts[i],
            width: widths[i],
            height: heights[i],
            bits: bits[i],
        })
        .collect())
}

pub(super) fn decode(tiff: &Tiff<'_>, ifd: &Ifd, width: usize, height: usize, partial: bool) -> Result<Vec<u16>> {
    let table = lookup(tiff, ifd)?;
    let mut samples = vec![0_u16; width * height];
    let stripes = stripes(tiff, ifd)?;
    if stripes.iter().map(|s| (s.width * s.height) as u64).sum::<u64>() > (width * height) as u64 {
        return Err(corrupt("RW2 stripes overlap"));
    }
    for stripe in stripes {
        let Stripe {
            offset,
            left,
            width: columns,
            height: rows,
            bits,
        } = stripe;
        if columns < 2 || rows < 2 || rows % 2 != 0 || left.saturating_add(columns) > width || rows > height {
            return Err(corrupt("RW2 stripe geometry"));
        }
        let end = offset.saturating_add(bits.div_ceil(8)).min(tiff.data.len());
        let Some(data) = tiff.data.get(offset..end) else {
            return Err(corrupt("RW2 stripe offset"));
        };
        if data.len() < bits.div_ceil(8) && !partial {
            return Err(corrupt("RW2 data too short").with_kind(crate::ErrorKind::Truncated));
        }
        let mut reader = Bits::new(data);
        'rows: for pair in 0..rows / 2 {
            for column in 0..columns {
                for row in [2 * pair, 2 * pair + 1] {
                    let difference = match reader.value(&table) {
                        Ok(v) if reader.used <= bits => v,
                        _ if partial => break 'rows,
                        Ok(_) => return Err(corrupt("RW2 data too short").with_kind(crate::ErrorKind::Truncated)),
                        Err(e) => return Err(e),
                    };
                    let at = row * width + left + column;
                    let base = if column >= 2 {
                        i32::from(samples[at - 2])
                    } else if pair > 0 {
                        i32::from(samples[at - 2 * width])
                    } else {
                        0
                    };
                    samples[at] = (base + difference).clamp(0, 65535) as u16;
                }
            }
        }
    }
    Ok(samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: [(u32, u32); SYMBOLS] = [
        (10, 0x3FE),
        (11, 0x7FE),
        (8, 0xFE),
        (9, 0x1FE),
        (7, 0x7E),
        (4, 0xE),
        (4, 0xC),
        (3, 4),
        (3, 2),
        (2, 0),
        (3, 3),
        (3, 5),
        (4, 0xD),
        (5, 0x1E),
        (6, 0x3E),
        (12, 0xFFE),
        (12, 0xFFF),
    ];

    #[test]
    fn values_come_lsb_first_with_msb_first_extra_bits() {
        let table = build_lookup(&TABLE).unwrap();
        let mut reader = Bits::new(&[0x1B, 0xC5, 0x5B, 0x24, 0x9B, 0x15, 0x1B, 0xF9]);
        let values: Vec<i32> = (0..4).map(|_| reader.value(&table).unwrap()).collect();
        assert_eq!(values, [2211, 2596, 2472, 2207]);
        assert_eq!(reader.used, 64);
    }

    #[test]
    fn negative_values_use_the_jpeg_form() {
        let table = build_lookup(&TABLE).unwrap();
        // symbol 5 ('1110' read first bit first), extra bits 01011: 11 - 31 = -20
        let bits = [1, 1, 1, 0, 0, 1, 0, 1, 1];
        let mut byte = [0_u8; 2];
        for (i, b) in bits.iter().enumerate() {
            byte[i / 8] |= b << (i % 8);
        }
        assert_eq!(Bits::new(&byte).value(&table).unwrap(), -20);
    }
}
