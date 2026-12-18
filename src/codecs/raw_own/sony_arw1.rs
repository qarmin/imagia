//! The older compressed Sony ARW (DSLR-A200 to A390): one bit stream for the whole strip, rows not byte aligned. The
//! image is walked column by column from the last to the first; in each column the even rows come first, then the odd
//! rows, and every sample is the running sum of the decoded differences (a single predictor for the whole image). A
//! difference is a prefix coded category (its bit length) followed by that many bits in the T.81 sign convention. The
//! stream holds eight rows more than the directory's height. Layout and code found with `tmp/scratch/python`
//! hypotheses tested against `LibRaw`'s mosaic (see `docs/FORMATS.md`).

use super::corrupt;
use crate::Result;

/// Prefix code of each difference category 0 to 12 as (code, length); only the all-zero 11-bit pattern is no code.
const CODES: [(u16, u8); 13] = [
    (0b011, 3),
    (0b11, 2),
    (0b10, 2),
    (0b010, 3),
    (0b001, 3),
    (0b0001, 4),
    (0b00001, 5),
    (0b000001, 6),
    (0b0000001, 7),
    (0b00000001, 8),
    (0b000000001, 9),
    (0b0000000001, 10),
    (0b00000000001, 11),
];
const PEEK: u32 = 11;

/// Decoder table indexed by the next ten bits: (category, code length), length 0 for no code.
fn table() -> Vec<(u8, u8)> {
    let mut table = vec![(0_u8, 0_u8); 1 << PEEK];
    for (category, &(code, len)) in CODES.iter().enumerate() {
        let first = usize::from(code) << (PEEK - u32::from(len));
        for slot in &mut table[first..first + (1 << (PEEK - u32::from(len)))] {
            *slot = (category as u8, len);
        }
    }
    table
}

struct Bits<'a> {
    data: &'a [u8],
    next: usize,
    buffer: u64,
    count: u32,
}

impl Bits<'_> {
    fn refill(&mut self) {
        while self.count <= 56 {
            let byte = self.data.get(self.next).copied().unwrap_or(0);
            self.next += 1;
            self.buffer |= u64::from(byte) << (56 - self.count);
            self.count += 8;
        }
    }

    fn take(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let value = (self.buffer >> (64 - n)) as u32;
        self.buffer <<= n;
        self.count -= n;
        value
    }

    fn peek(&self, n: u32) -> usize {
        (self.buffer >> (64 - n)) as usize
    }

    fn exhausted(&self) -> bool {
        self.next > self.data.len() + 8
    }
}

/// Decodes `width` x `rows` samples (12 bits) from the strip.
pub(super) fn decode(data: &[u8], width: usize, rows: usize) -> Result<Vec<u16>> {
    let table = table();
    let mut out = vec![0_u16; width * rows];
    let mut bits = Bits {
        data,
        next: 0,
        buffer: 0,
        count: 0,
    };
    let mut sum = 0_i32;
    for col in (0..width).rev() {
        for row in (0..rows).step_by(2).chain((1..rows).step_by(2)) {
            bits.refill();
            let (category, len) = table[bits.peek(PEEK)];
            if len == 0 {
                return Err(corrupt("Sony ARW prefix code"));
            }
            bits.take(u32::from(len));
            let category = u32::from(category);
            if category > 0 {
                let extra = bits.take(category) as i32;
                sum += if extra < 1 << (category - 1) {
                    extra - (1 << category) + 1
                } else {
                    extra
                };
            }
            out[row * width + col] = (sum & 0xFFF) as u16;
        }
        if bits.exhausted() {
            return Err(corrupt("Sony ARW stream ends early").with_kind(crate::ErrorKind::Truncated));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_all_zero_pattern_has_no_code() {
        let table = table();
        assert_eq!(table.iter().filter(|&&(_, len)| len == 0).count(), 1);
        assert_eq!(table[0].1, 0);
    }

    #[test]
    fn differences_run_down_the_columns_even_rows_first() {
        let mut stream = Vec::new();
        let push = |code: (u16, u8), extra: Option<(u32, u32)>, bits: &mut Vec<bool>| {
            for i in (0..code.1).rev() {
                bits.push(code.0 >> i & 1 == 1);
            }
            if let Some((value, n)) = extra {
                for i in (0..n).rev() {
                    bits.push(value >> i & 1 == 1);
                }
            }
        };
        let mut bits = Vec::new();
        push(CODES[2], Some((3, 2)), &mut bits);
        for _ in 0..3 {
            push(CODES[0], None, &mut bits);
        }
        while bits.len() % 8 != 0 {
            bits.push(false);
        }
        for byte in bits.chunks(8) {
            stream.push(byte.iter().fold(0_u8, |a, &b| a << 1 | u8::from(b)));
        }
        let out = decode(&stream, 1, 4).unwrap();
        assert_eq!(out, [3, 3, 3, 3]);
    }
}
