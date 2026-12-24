//! Least significant bit first bit sink.

use crate::prelude::*;
#[derive(Default)]
pub(crate) struct BitSink {
    bytes: Vec<u8>,
    acc: u64,
    used: u32,
}

impl BitSink {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn put(&mut self, n: u32, value: u64) {
        debug_assert!(n <= 32 && (n == 64 || value >> n == 0), "{value} does not fit {n} bits");
        self.acc |= value << self.used;
        self.used += n;
        while self.used >= 8 {
            self.bytes.push(self.acc as u8);
            self.acc >>= 8;
            self.used -= 8;
        }
    }

    pub(crate) fn bit_len(&self) -> usize {
        self.bytes.len() * 8 + self.used as usize
    }

    pub(crate) fn flag(&mut self, value: bool) {
        self.put(1, u64::from(value));
    }

    pub(crate) fn pad_to_byte(&mut self) {
        if self.used > 0 {
            self.put(8 - self.used, 0);
        }
    }

    /// Appends all bits of `other` (including its unfinished byte).
    pub(crate) fn append_bits(&mut self, other: Self) {
        let (bytes, acc, used) = (other.bytes, other.acc, other.used);
        for b in bytes {
            self.put(8, u64::from(b));
        }
        self.put(used, acc);
    }

    /// Appends the bits of `data` in `range`, counted from the least significant bit of the first byte.
    pub(crate) fn copy_bits(&mut self, data: &[u8], range: core::ops::Range<usize>) {
        for at in range {
            self.put(1, u64::from(data[at >> 3] >> (at & 7) & 1));
        }
    }

    /// The variable length U64 of the specification.
    pub(crate) fn u64_value(&mut self, value: u64) {
        match value {
            0 => self.put(2, 0),
            1..=16 => {
                self.put(2, 1);
                self.put(4, value - 1);
            }
            17..=272 => {
                self.put(2, 2);
                self.put(8, value - 17);
            }
            _ => {
                self.put(2, 3);
                self.put(12, value & 0xFFF);
                let (mut rest, mut shift) = (value >> 12, 12);
                loop {
                    self.flag(rest != 0);
                    if rest == 0 {
                        break;
                    }
                    if shift == 60 {
                        self.put(4, rest);
                        break;
                    }
                    self.put(8, rest & 0xFF);
                    rest >>= 8;
                    shift += 8;
                }
            }
        }
    }

    /// Calls `part` with the bit count and the value of each piece, in order.
    pub(crate) fn for_each_part(&self, mut part: impl FnMut(u32, u64)) {
        for &byte in &self.bytes {
            part(8, u64::from(byte));
        }
        part(self.used, self.acc);
    }

    pub(crate) fn finish(mut self) -> Vec<u8> {
        self.pad_to_byte();
        self.bytes
    }

    /// Writes an unsigned 32 bit value with the four-way selector coding of the format: `dist` is (bits, offset) per selector, `None` meaning the value equals the offset.
    pub(crate) fn u32_dist(&mut self, value: u32, dist: [(u32, u32); 4]) {
        for (selector, &(bits, offset)) in dist.iter().enumerate() {
            let max = if bits == 0 { 0 } else { (1u64 << bits) - 1 };
            if value >= offset && u64::from(value - offset) <= max {
                self.put(2, selector as u64);
                self.put(bits, u64::from(value - offset));
                return;
            }
        }
        panic!("value {value} not representable");
    }
}
