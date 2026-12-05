//! Least significant bit first bit sink.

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

    pub(crate) fn flag(&mut self, value: bool) {
        self.put(1, u64::from(value));
    }

    pub(crate) fn pad_to_byte(&mut self) {
        if self.used > 0 {
            self.put(8 - self.used, 0);
        }
    }

    pub(crate) fn is_aligned(&self) -> bool {
        self.used == 0
    }

    /// Appends whole bytes; the sink must be byte aligned.
    pub(crate) fn append(&mut self, bytes: &[u8]) {
        debug_assert!(self.is_aligned());
        self.bytes.extend_from_slice(bytes);
    }

    /// Appends all bits of `other` (including its unfinished byte).
    pub(crate) fn append_bits(&mut self, other: BitSink) {
        let (bytes, acc, used) = (other.bytes, other.acc, other.used);
        for b in bytes {
            self.put(8, u64::from(b));
        }
        self.put(used, acc);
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
        unreachable!("value {value} not representable");
    }
}
