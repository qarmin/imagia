//! What the encoder and decoder share: parameters, context statistics, prediction and the bit-stuffed bit streams.

use super::corrupt;
use crate::{Result, prelude::*};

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
    /// MAXVAL when lossless and RANGE a power of two: wrapping into range keeps the low bits. Zero otherwise.
    low_bits: i32,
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
            low_bits: if near == 0 && (maxval + 1).count_ones() == 1 {
                maxval
            } else {
                0
            },
            quant,
        })
    }

    #[inline(always)]
    pub fn q(&self, d: i32) -> i32 {
        i32::from(self.quant[(d + self.maxval) as usize])
    }

    /// Lossless with a power-of-two range: wrapping into range is a mask and the error step is 1.
    #[inline(always)]
    pub fn lossless(&self) -> bool {
        self.low_bits != 0
    }

    #[inline(always)]
    pub fn mask(&self) -> i32 {
        self.low_bits
    }

    #[inline(always)]
    pub fn med(a: i32, b: i32, c: i32) -> i32 {
        (a + b - c).clamp(a.min(b), a.max(b))
    }

    #[inline(always)]
    pub fn modulo_range(&self, mut e: i32) -> i32 {
        if self.low_bits != 0 {
            let half = (self.range + 1) / 2;
            return ((e + half) & self.low_bits) - half;
        }
        if e < 0 {
            e += self.range;
        }
        if e >= (self.range + 1) / 2 {
            e -= self.range;
        }
        e
    }

    #[inline(always)]
    pub fn quantize_error(&self, e: i32) -> i32 {
        if self.near == 0 {
            e
        } else if e > 0 {
            (e + self.near) / (2 * self.near + 1)
        } else {
            -(self.near - e) / (2 * self.near + 1)
        }
    }

    #[inline(always)]
    pub fn reconstruct(&self, px: i32, err: i32) -> i32 {
        if self.low_bits != 0 {
            return (px + err) & self.low_bits;
        }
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

#[derive(Clone, Copy)]
pub(super) struct Regular {
    pub a: i32,
    pub b: i32,
    pub c: i32,
    pub n: i32,
}

pub(super) struct Stats {
    pub regular: [Regular; 365],
    run_a: [i32; 2],
    run_n: [i32; 2],
    pub nn: [i32; 2],
}

/// The Golomb parameter: the smallest k with `n << k >= a` (T.87 A.5.1), from the bit lengths instead of a loop.
#[inline(always)]
fn golomb_k(a: i32, n: i32) -> u32 {
    let (a, n) = (a as u32, n as u32);
    let k = n.leading_zeros().saturating_sub(a.leading_zeros());
    k + u32::from((n << k) < a)
}

impl Stats {
    pub fn new(range: i32) -> Self {
        let a = ((range + 32) / 64).max(2);
        Self {
            regular: [Regular { a, b: 0, c: 0, n: 1 }; 365],
            run_a: [a; 2],
            run_n: [1; 2],
            nn: [0; 2],
        }
    }

    pub fn run_n(&self, ri: usize) -> i32 {
        self.run_n[ri]
    }

    #[inline(always)]
    pub fn golomb_k(&self, ctx: usize) -> u32 {
        let r = &self.regular[ctx];
        golomb_k(r.a, r.n)
    }

    /// Regular-mode update with the sign-adjusted, modulo-reduced error.
    #[inline(always)]
    pub fn update<const LL: bool>(&mut self, ctx: usize, err: i32, params: &Params) {
        let r = &mut self.regular[ctx];
        r.b += if LL { err } else { err * (2 * params.near + 1) };
        r.a += err.abs();
        if r.n == params.reset {
            r.a >>= 1;
            r.b >>= 1;
            r.n >>= 1;
        }
        r.n += 1;
        let n = r.n;
        if r.b <= -n {
            r.b += n;
            if r.c > -128 {
                r.c -= 1;
            }
            if r.b <= -n {
                r.b = -n + 1;
            }
        } else if r.b > 0 {
            r.b -= n;
            if r.c < 127 {
                r.c += 1;
            }
            if r.b > 0 {
                r.b = 0;
            }
        }
    }

    pub fn update_run(&mut self, ri: usize, err: i32, mapped: i32, params: &Params) {
        if err < 0 {
            self.nn[ri] += 1;
        }
        self.run_a[ri] += (mapped + 1 - ri as i32) >> 1;
        if self.run_n[ri] == params.reset {
            self.run_a[ri] >>= 1;
            self.run_n[ri] >>= 1;
            self.nn[ri] >>= 1;
        }
        self.run_n[ri] += 1;
    }

    pub fn run_k(&self, ri: usize) -> u32 {
        let n = self.run_n[ri];
        let temp = self.run_a[ri] + if ri == 1 { n >> 1 } else { 0 };
        golomb_k(temp, n)
    }

    pub fn run_map(&self, ri: usize, err: i32, k: u32) -> bool {
        let half_ok = 2 * self.nn[ri] >= self.run_n[ri];
        (k == 0 && err > 0 && !half_ok) || (err < 0 && half_ok) || (err < 0 && k != 0)
    }
}

/// Whether any of the four bytes is 0xFF.
#[inline(always)]
fn has_ff(w: u32) -> bool {
    let x = !w;
    x.wrapping_sub(0x0101_0101) & !x & 0x8080_8080 != 0
}

/// Bit stuffing of T.87 A.1: the byte after an 0xFF carries seven bits under a zero.
pub(super) struct BitWriter {
    pub out: Vec<u8>,
    /// The bits not written yet are the low `n`; what is above them is stale.
    acc: u64,
    n: u32,
    after_ff: bool,
}

impl BitWriter {
    pub fn new() -> Self {
        Self {
            out: Vec::new(),
            acc: 0,
            n: 0,
            after_ff: false,
        }
    }

    /// The low `len` bits of `value` (nothing above them), `len` at most 32.
    #[inline(always)]
    pub fn put(&mut self, value: u32, len: u32) {
        self.acc = (self.acc << len) | u64::from(value);
        self.n += len;
        if self.n >= 32 {
            self.flush();
        }
    }

    #[inline(always)]
    fn flush(&mut self) {
        if !self.after_ff {
            let word = (self.acc >> (self.n - 32)) as u32;
            if !has_ff(word) {
                self.out.extend_from_slice(&word.to_be_bytes());
                self.n -= 32;
                return;
            }
        }
        self.flush_bytes();
    }

    /// Byte by byte around an 0xFF; leaves fewer than 8 bits.
    #[cold]
    fn flush_bytes(&mut self) {
        while self.n >= 8 {
            let byte = if self.after_ff {
                self.n -= 7;
                (self.acc >> self.n) as u8 & 0x7F
            } else {
                self.n -= 8;
                (self.acc >> self.n) as u8
            };
            self.after_ff = byte == 0xFF;
            self.out.push(byte);
        }
    }

    pub fn finish(mut self) -> Vec<u8> {
        self.take()
    }

    /// Pads the current byte and returns everything written so far; the writer starts afresh (restart intervals).
    pub fn take(&mut self) -> Vec<u8> {
        self.flush_bytes();
        if self.n > 0 || self.after_ff {
            let width = if self.after_ff { 7 } else { 8 };
            let mask = (1u64 << width) - 1;
            // fewer than 8 bits are pending, so the padded byte ends in a zero and cannot be 0xFF
            self.out.push(((self.acc << (width - self.n)) & mask) as u8);
        }
        self.acc = 0;
        self.n = 0;
        self.after_ff = false;
        core::mem::take(&mut self.out)
    }

    #[inline]
    pub fn zeros(&mut self, mut count: u32) {
        while count > 32 {
            self.put(0, 32);
            count -= 32;
        }
        self.put(0, count);
    }

    #[inline(always)]
    pub fn golomb(&mut self, mapped: u32, k: u32, limit: u32, qbpp: u32) {
        let escape = limit - qbpp - 1;
        let high = mapped >> k;
        if high < escape {
            let low = (1 << k) | (mapped & ((1 << k) - 1));
            if high + k < 32 {
                self.put(low, high + k + 1);
            } else {
                self.zeros(high);
                self.put(low, k + 1);
            }
        } else {
            self.zeros(escape);
            self.put((1 << qbpp) | (mapped - 1), qbpp + 1);
        }
    }
}

pub(super) struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    /// The next bit is the top one; below the `valid` bits everything is zero.
    acc: u64,
    valid: u32,
    /// How many of the valid bits are zeros made up past the end of the data or a marker.
    made_up: u64,
    after_ff: bool,
    ended: bool,
}

impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            acc: 0,
            valid: 0,
            made_up: 0,
            after_ff: false,
            ended: false,
        }
    }

    /// Whether bits were read past the end of the coded data.
    #[inline]
    pub fn overrun(&self) -> bool {
        u64::from(self.valid) < self.made_up
    }

    /// Afterwards more than 32 bits are valid.
    #[inline(always)]
    fn fill(&mut self) {
        if self.valid <= 32 {
            self.refill();
        }
    }

    #[inline(always)]
    fn refill(&mut self) {
        if !self.after_ff
            && !self.ended
            && let Some(bytes) = self.data.get(self.pos..self.pos + 4)
        {
            let word = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            if !has_ff(word) {
                self.acc |= u64::from(word) << (32 - self.valid);
                self.valid += 32;
                self.pos += 4;
                return;
            }
        }
        self.refill_bytes();
    }

    #[cold]
    fn refill_bytes(&mut self) {
        while self.valid <= 56 {
            if self.ended {
                self.valid += 8;
                self.made_up += 8;
                continue;
            }
            match self.data.get(self.pos) {
                None => self.ended = true,
                Some(&byte) if self.after_ff => {
                    self.acc |= u64::from(byte) << (57 - self.valid);
                    self.valid += 7;
                    self.pos += 1;
                    self.after_ff = false;
                }
                Some(0xFF) => match self.data.get(self.pos + 1) {
                    Some(&next) if next < 0x80 => {
                        self.acc |= 0xFF << (56 - self.valid);
                        self.valid += 8;
                        self.pos += 1;
                        self.after_ff = true;
                    }
                    _ => self.ended = true,
                },
                Some(&byte) => {
                    self.acc |= u64::from(byte) << (56 - self.valid);
                    self.valid += 8;
                    self.pos += 1;
                }
            }
        }
    }

    #[inline(always)]
    pub fn bit(&mut self) -> bool {
        self.fill();
        let bit = self.acc >> 63 == 1;
        self.acc <<= 1;
        self.valid -= 1;
        bit
    }

    /// `len` bits, at most 32.
    #[inline(always)]
    pub fn read(&mut self, len: u32) -> u32 {
        self.fill();
        // two shifts, so that a length of zero is no shift by 64
        let value = ((self.acc >> 1) >> (63 - len)) as u32;
        self.acc = (self.acc << (len - len.min(1))) << len.min(1);
        self.valid -= len;
        value
    }

    /// The value `BitWriter::golomb` wrote with the same `k`, `limit` and `qbpp`.
    #[inline(always)]
    pub fn golomb(&mut self, k: u32, limit: u32, qbpp: u32) -> Result<u32> {
        let escape = limit - qbpp - 1;
        self.fill();
        let zeros = self.acc.leading_zeros();
        if zeros < escape && zeros + 1 + k <= self.valid {
            let rest = (self.acc << zeros) << 1;
            let low = ((rest >> 1) >> (63 - k)) as u32;
            self.acc = rest << k;
            self.valid -= zeros + 1 + k;
            return Ok((zeros << k) | low);
        }
        self.golomb_slow(k, escape, qbpp)
    }

    #[cold]
    fn golomb_slow(&mut self, k: u32, escape: u32, qbpp: u32) -> Result<u32> {
        let mut zeros = 0;
        loop {
            self.fill();
            if self.acc != 0 {
                let here = self.acc.leading_zeros();
                zeros += here;
                self.acc = (self.acc << here) << 1;
                self.valid -= here + 1;
                break;
            }
            zeros += self.valid;
            self.acc = 0;
            self.valid = 0;
            if zeros > escape {
                break;
            }
        }
        if zeros < escape {
            Ok((zeros << k) | self.read(k))
        } else if zeros == escape {
            Ok(self.read(qbpp) + 1)
        } else if self.overrun() {
            Err(corrupt("truncated scan").with_kind(crate::ErrorKind::Truncated))
        } else {
            Err(corrupt("bad Golomb code"))
        }
    }
}
