//! What the encoder and decoder share: parameters, context statistics, prediction and the bit-stuffed bit streams.

use super::corrupt;
use crate::Result;

pub(super) const J: [u32; 32] = [
    0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 9, 10, 11, 12, 13, 14, 15,
];

#[derive(Clone, Copy)]
pub(super) struct Preset {
    pub maxval: i32,
    pub t1: i32,
    pub t2: i32,
    pub t3: i32,
    pub reset: i32,
}

impl Preset {
    pub fn default_for(maxval: i32, near: i32) -> Self {
        let clamp = |v: i32, lo: i32, hi: i32| v.max(lo).min(hi);
        let (t1, t2, t3);
        if maxval >= 128 {
            let factor = (maxval.min(4095) + 128) / 256;
            t1 = clamp(factor + 2 + 3 * near, near + 1, maxval);
            t2 = clamp(factor * (7 - 3) + 3 + 5 * near, t1, maxval);
            t3 = clamp(factor * (21 - 4) + 4 + 7 * near, t2, maxval);
        } else {
            let factor = 256 / (maxval + 1);
            t1 = clamp((3 / factor + 3 * near).max(2), near + 1, maxval);
            t2 = clamp((7 / factor + 5 * near).max(3), t1, maxval);
            t3 = clamp((21 / factor + 7 * near).max(4), t2, maxval);
        }
        Self {
            maxval,
            t1,
            t2,
            t3,
            reset: 64,
        }
    }
}

pub(super) struct Params {
    pub maxval: i32,
    pub near: i32,
    pub range: i32,
    pub qbpp: u32,
    pub limit: u32,
    pub reset: i32,
    quant: Vec<i8>,
}

impl Params {
    pub fn new(preset: Preset, near: i32) -> Result<Self> {
        let Preset {
            maxval,
            t1,
            t2,
            t3,
            reset,
        } = preset;
        if !(1..=65535).contains(&maxval)
            || near < 0
            || near > (maxval / 2).min(255)
            || !(near < t1 && t1 <= t2 && t2 <= t3 && t3 <= maxval)
            || !(3..=maxval.max(255)).contains(&reset)
        {
            return Err(corrupt("bad coding parameters"));
        }
        let range = (maxval + 2 * near) / (2 * near + 1) + 1;
        let bpp = (32 - (maxval as u32).leading_zeros()).max(2);
        let quant = (-maxval..=maxval)
            .map(|d| {
                (if d <= -t3 {
                    -4
                } else if d <= -t2 {
                    -3
                } else if d <= -t1 {
                    -2
                } else if d < -near {
                    -1
                } else if d <= near {
                    0
                } else if d < t1 {
                    1
                } else if d < t2 {
                    2
                } else if d < t3 {
                    3
                } else {
                    4
                }) as i8
            })
            .collect();
        Ok(Self {
            maxval,
            near,
            range,
            qbpp: 32 - ((range - 1) as u32).leading_zeros(),
            limit: 2 * (bpp + bpp.max(8)),
            reset,
            quant,
        })
    }

    /// Sign-folded context number (0 is run mode) and the sign.
    pub fn context(&self, a: i32, b: i32, c: i32, d: i32) -> (usize, i32) {
        let q = |v: i32| i32::from(self.quant[(v + self.maxval) as usize]);
        let (mut q1, mut q2, mut q3) = (q(d - b), q(b - c), q(c - a));
        let mut sign = 1;
        if q1 < 0 || (q1 == 0 && (q2 < 0 || (q2 == 0 && q3 < 0))) {
            (q1, q2, q3, sign) = (-q1, -q2, -q3, -1);
        }
        ((81 * q1 + 9 * q2 + q3) as usize, sign)
    }

    pub fn med(a: i32, b: i32, c: i32) -> i32 {
        if c >= a.max(b) {
            a.min(b)
        } else if c <= a.min(b) {
            a.max(b)
        } else {
            a + b - c
        }
    }

    pub fn modulo_range(&self, mut e: i32) -> i32 {
        if e < 0 {
            e += self.range;
        }
        if e >= (self.range + 1) / 2 {
            e -= self.range;
        }
        e
    }

    pub fn quantize_error(&self, e: i32) -> i32 {
        if self.near == 0 {
            e
        } else if e > 0 {
            (e + self.near) / (2 * self.near + 1)
        } else {
            -(self.near - e) / (2 * self.near + 1)
        }
    }

    pub fn reconstruct(&self, px: i32, err: i32) -> i32 {
        let mut v = px + err * (2 * self.near + 1);
        if v < -self.near {
            v += self.range * (2 * self.near + 1);
        } else if v > self.maxval + self.near {
            v -= self.range * (2 * self.near + 1);
        }
        v.clamp(0, self.maxval)
    }

    pub fn is_near(&self, a: i32, b: i32) -> bool {
        (a - b).abs() <= self.near
    }
}

pub(super) struct Stats {
    pub a: [i32; 367],
    pub b: [i32; 367],
    pub c: [i32; 365],
    pub n: [i32; 367],
    pub nn: [i32; 2],
}

impl Stats {
    pub fn new(range: i32) -> Self {
        Self {
            a: [((range + 32) / 64).max(2); 367],
            b: [0; 367],
            c: [0; 365],
            n: [1; 367],
            nn: [0; 2],
        }
    }

    pub fn golomb_k(&self, ctx: usize) -> u32 {
        let (n, a) = (self.n[ctx], self.a[ctx]);
        let mut k = (a.max(1).ilog2()).saturating_sub(n.max(1).ilog2());
        if (n << k) < a {
            k += 1;
        }
        k
    }

    /// Regular-mode update with the sign-adjusted, modulo-reduced error.
    #[inline(always)]
    pub fn update(&mut self, ctx: usize, err: i32, params: &Params) {
        self.b[ctx] += err * (2 * params.near + 1);
        self.a[ctx] += err.abs();
        if self.n[ctx] == params.reset {
            self.a[ctx] >>= 1;
            self.b[ctx] >>= 1;
            self.n[ctx] >>= 1;
        }
        self.n[ctx] += 1;
        let n = self.n[ctx];
        if self.b[ctx] <= -n {
            self.b[ctx] += n;
            if self.c[ctx] > -128 {
                self.c[ctx] -= 1;
            }
            if self.b[ctx] <= -n {
                self.b[ctx] = -n + 1;
            }
        } else if self.b[ctx] > 0 {
            self.b[ctx] -= n;
            if self.c[ctx] < 127 {
                self.c[ctx] += 1;
            }
            if self.b[ctx] > 0 {
                self.b[ctx] = 0;
            }
        }
    }

    pub fn update_run(&mut self, ri: usize, err: i32, mapped: i32, params: &Params) {
        let ctx = 365 + ri;
        if err < 0 {
            self.nn[ri] += 1;
        }
        self.a[ctx] += (mapped + 1 - ri as i32) >> 1;
        if self.n[ctx] == params.reset {
            self.a[ctx] >>= 1;
            self.n[ctx] >>= 1;
            self.nn[ri] >>= 1;
        }
        self.n[ctx] += 1;
    }

    pub fn run_k(&self, ri: usize) -> u32 {
        let ctx = 365 + ri;
        let temp = self.a[ctx] + if ri == 1 { self.n[ctx] >> 1 } else { 0 };
        let mut k = 0;
        while (self.n[ctx] << k) < temp {
            k += 1;
        }
        k
    }

    pub fn run_map(&self, ri: usize, err: i32, k: u32) -> bool {
        let ctx = 365 + ri;
        let half_ok = 2 * self.nn[ri] >= self.n[ctx];
        (k == 0 && err > 0 && !half_ok) || (err < 0 && half_ok) || (err < 0 && k != 0)
    }
}

pub(super) struct BitWriter {
    pub out: Vec<u8>,
    cur: u32,
    free: u32,
}

impl BitWriter {
    pub fn new() -> Self {
        Self {
            out: Vec::new(),
            cur: 0,
            free: 8,
        }
    }

    pub fn put(&mut self, value: u32, mut n: u32) {
        while n > 0 {
            let take = n.min(self.free);
            let chunk = (value >> (n - take)) & ((1 << take) - 1);
            self.cur = (self.cur << take) | chunk;
            self.free -= take;
            n -= take;
            if self.free == 0 {
                self.out.push(self.cur as u8);
                self.free = if self.cur == 0xFF { 7 } else { 8 };
                self.cur = 0;
            }
        }
    }

    pub fn finish(mut self) -> Vec<u8> {
        self.take()
    }

    /// Pads the current byte and returns everything written so far; the writer starts afresh (restart intervals).
    pub fn take(&mut self) -> Vec<u8> {
        let whole = if self.out.last() == Some(&0xFF) { 7 } else { 8 };
        if self.free != whole {
            self.out.push((self.cur << self.free) as u8);
        }
        if self.out.last() == Some(&0xFF) {
            self.out.push(0);
        }
        self.cur = 0;
        self.free = 8;
        std::mem::take(&mut self.out)
    }
}

pub(super) struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    acc: u64,
    bits: u32,
    prev_ff: bool,
    padding: u32,
}

impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            acc: 0,
            bits: 0,
            prev_ff: false,
            padding: 0,
        }
    }

    /// Zero bits read after the data ended or a marker was reached.
    pub fn overrun(&self) -> u32 {
        self.padding - self.padding.min(self.bits)
    }

    fn fill(&mut self) {
        if !self.prev_ff && self.bits > 0 && self.pos + 8 <= self.data.len() {
            let bytes = ((64 - self.bits) / 8).min(7);
            let mut word = [0u8; 8];
            word.copy_from_slice(&self.data[self.pos..self.pos + 8]);
            let word = u64::from_be_bytes(word) & (!0u64 << (64 - 8 * bytes));
            let inverted = !word;
            let has_ff_byte = (inverted.wrapping_sub(0x0101_0101_0101_0101) & !inverted & 0x8080_8080_8080_8080) != 0;
            if !has_ff_byte {
                self.acc = (self.acc << (8 * bytes)) | (word >> (64 - 8 * bytes));
                self.bits += 8 * bytes;
                self.pos += bytes as usize;
                return;
            }
        }
        while self.bits <= 48 {
            match self.data.get(self.pos) {
                Some(&b) if self.prev_ff && b < 0x80 => {
                    self.acc = (self.acc << 7) | u64::from(b);
                    self.bits += 7;
                    self.pos += 1;
                    self.prev_ff = false;
                }
                Some(&b) if !self.prev_ff && !(b == 0xFF && self.data.get(self.pos + 1).is_none_or(|&n| n >= 0x80)) => {
                    self.acc = (self.acc << 8) | u64::from(b);
                    self.bits += 8;
                    self.pos += 1;
                    self.prev_ff = b == 0xFF;
                }
                _ => {
                    self.acc <<= 8;
                    self.bits += 8;
                    self.padding += 8;
                }
            }
        }
    }

    #[inline(always)]
    pub fn read(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        if self.bits < n {
            self.fill();
        }
        self.bits -= n;
        ((self.acc >> self.bits) & ((1u64 << n) - 1)) as u32
    }

    pub fn bit(&mut self) -> bool {
        self.read(1) == 1
    }

    /// Counts zero bits up to and including the next one bit; `None` when the stream ends first.
    pub fn zeros(&mut self, limit: u32) -> Option<u32> {
        let mut count = 0;
        loop {
            if self.bits == 0 {
                self.fill();
            }
            let leading = (self.acc << (64 - self.bits)).leading_zeros();
            if leading < self.bits {
                self.bits -= leading + 1;
                count += leading;
                return (count <= limit).then_some(count);
            }
            count += self.bits;
            self.bits = 0;
            if count > limit || self.overrun() > 64 {
                return None;
            }
        }
    }
}

impl BitWriter {
    pub fn zeros(&mut self, mut n: u32) {
        while n >= 8 {
            self.put(0, 8);
            n -= 8;
        }
        self.put(0, n);
    }

    pub fn golomb(&mut self, mapped: u32, k: u32, limit: u32, qbpp: u32) {
        let high = mapped >> k;
        if high < limit - qbpp - 1 {
            self.zeros(high);
            self.put(1, 1);
            self.put(mapped & ((1 << k) - 1), k);
        } else {
            self.zeros(limit - qbpp - 1);
            self.put(1, 1);
            self.put(mapped - 1, qbpp);
        }
    }
}

impl BitReader<'_> {
    #[inline(always)]
    pub fn golomb(&mut self, k: u32, limit: u32, qbpp: u32) -> Result<u32> {
        let high = self.zeros(limit).ok_or_else(|| corrupt("bad Golomb code"))?;
        if high >= limit - qbpp - 1 {
            Ok(self.read(qbpp) + 1)
        } else if k == 0 {
            Ok(high)
        } else {
            Ok((high << k) + self.read(k))
        }
    }
}
