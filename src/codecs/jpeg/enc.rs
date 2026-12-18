// Derived from libjpeg-turbo (IJG License and Modified BSD License; copyright of the Independent JPEG Group authors and
// the libjpeg-turbo Project). Texts: LICENSE_THIRD_PARTY (libjpeg-turbo-LICENSE.md) and LICENSE_THIRD_PARTY (libjpeg-IJG-README.txt), details in
// LICENSE_THIRD_PARTY. This port was changed (Rust, no libjpeg API, SIMD kernels) and is not endorsed by the original authors.

//! Baseline JPEG encoder: libjpeg-turbo's default compression path in Rust (`jccolor.c` RGB->YCbCr,
//! `jcsample.c` downsampling, `jfdctint.c` islow DCT, `jcdctmgr.c` reciprocal quantisation, `jchuff.c` with
//! the standard Huffman tables, `jcmarker.c`), so the output is byte-identical to `tj3Compress8` with the same
//! quality and subsampling. The loops are written over 8 lanes so the compiler vectorises them.

use super::arith_enc::{Cond, TableCond};
use crate::{ColorType, Error, Image, Result, Subsampling};

const CODEC: &str = "jpeg";

pub(super) const LUMA_QUANT: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51,
    87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64, 78, 87, 103, 121, 120, 101,
    72, 92, 95, 98, 112, 100, 103, 99,
];
pub(super) const CHROMA_QUANT: [u16; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99, 47, 66, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99,
];

/// Zigzag position -> natural (row-major) position.
pub(crate) const NATURAL_ORDER: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21,
    28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54,
    47, 55, 62, 63,
];

pub(super) const DC_LUMA_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
pub(super) const DC_CHROMA_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
pub(super) const DC_VALUES: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
pub(super) const AC_LUMA_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d];
pub(super) const AC_LUMA_VALUES: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14,
    0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09,
    0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a,
    0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65,
    0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88,
    0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9,
    0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca,
    0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea,
    0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];
pub(super) const AC_CHROMA_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 0x77];
pub(super) const AC_CHROMA_VALUES: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32,
    0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16,
    0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39,
    0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64,
    0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86,
    0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7,
    0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8,
    0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9,
    0xea, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa,
];

/// `jpeg_quality_scaling` + `jpeg_add_quant_table` with `force_baseline`.
#[inline(always)]
fn scaled_table(base: &[u16; 64], quality: u8) -> [u16; 64] {
    let q = i64::from(quality.clamp(1, 100));
    let scale = if q < 50 { 5000 / q } else { 200 - q * 2 };
    base.map(|b| ((i64::from(b) * scale + 50) / 100).clamp(1, 255) as u16)
}

/// `compute_reciprocal` for 16-bit DCTELEM (libjpeg-turbo's SIMD build): x / divisor rounded = ((x + corr) * recip) >> shift.
#[derive(Clone, Copy)]
struct Divisors {
    recip: [u32; 64],
    corr: [u32; 64],
    shift: [u32; 64],
    /// `jsimd_quantize` tables: reciprocal, correction and `1 << (32 - shift)`.
    simd: [[u16; 64]; 3],
}

fn divisors(table: &[u16; 64]) -> Divisors {
    let mut d = Divisors {
        recip: [0; 64],
        corr: [0; 64],
        shift: [0; 64],
        simd: [[0; 64]; 3],
    };
    for (i, &q) in table.iter().enumerate() {
        let divisor = u32::from(q) << 3;
        let b = divisor.ilog2();
        let mut r = 16 + b;
        let mut fq = (1_u32 << r) / divisor;
        let fr = (1_u32 << r) % divisor;
        let mut c = divisor / 2;
        if fr == 0 {
            fq >>= 1;
            r -= 1;
        } else if fr <= divisor / 2 {
            c += 1;
        } else {
            fq += 1;
        }
        d.recip[i] = fq;
        d.corr[i] = c;
        d.shift[i] = r;
        d.simd[0][i] = fq as u16;
        d.simd[1][i] = c as u16;
        d.simd[2][i] = (1_u32 << (32 - r)) as u16;
    }
    d
}

struct HuffmanCodes {
    /// Per symbol: its code shifted left by the symbol's size (low nibble) and that total length, so the
    /// size bits of the value can be or-ed straight in.
    codes: [(u32, u32); 256],
}

impl HuffmanCodes {
    fn new(bits: &[u8; 16], values: &[u8]) -> Self {
        let mut codes = [(0_u32, 0_u32); 256];
        let (mut code, mut k) = (0_u32, 0_usize);
        for len in 1..=16_u32 {
            for _ in 0..bits[len as usize - 1] {
                let size = u32::from(values[k] & 15);
                codes[usize::from(values[k])] = (code << size, len + size);
                code += 1;
                k += 1;
            }
            code <<= 1;
        }
        Self { codes }
    }
}

/// Entropy-coded segment writer, `jchuff.c` style: a 64-bit buffer filled from the top and emptied eight bytes
/// at a time (0xFF gets a stuffed 0x00), into a buffer grown ahead of time; the end is padded with ones.
struct BitWriter {
    out: Vec<u8>,
    len: usize,
    acc: u64,
    free: i32,
}

impl BitWriter {
    fn new(out: Vec<u8>) -> Self {
        let len = out.len();
        Self {
            out,
            len,
            acc: 0,
            free: 64,
        }
    }

    /// Room for one MCU of the worst case (each block at most 64 * 27 bits, doubled for stuffing).
    #[inline(always)]
    fn reserve(&mut self, blocks: usize) {
        let need = self.len + blocks * 512 + 16;
        if self.out.len() < need {
            self.out.resize(need.max(self.out.len() * 2), 0);
        }
    }

    #[inline(always)]
    fn flush_word(&mut self, word: u64) {
        let bytes = word.to_be_bytes();
        if (!word).wrapping_sub(0x0101_0101_0101_0101) & word & 0x8080_8080_8080_8080 == 0 {
            self.out[self.len..self.len + 8].copy_from_slice(&bytes);
            self.len += 8;
        } else {
            for b in bytes {
                self.out[self.len] = b;
                self.len += 1;
                if b == 0xFF {
                    self.out[self.len] = 0;
                    self.len += 1;
                }
            }
        }
    }

    /// Appends `len` bits of `value` (exactly that many significant, len <= 32) to the accumulator `acc` with
    /// `free` bits left; the caller holds both in locals so they stay in registers across a block.
    #[inline(always)]
    fn put(&mut self, acc: &mut u64, free: &mut i32, value: u32, len: u32) {
        let value = u64::from(value);
        *free -= len as i32;
        if *free >= 0 {
            *acc = (*acc << len) | value;
        } else {
            let fits = (len as i32 + *free) as u32;
            let word = if fits == 0 {
                *acc
            } else {
                (*acc << fits) | (value >> (-*free) as u32)
            };
            self.flush_word(word);
            *free += 64;
            *acc = value;
        }
    }

    /// Pads the entropy-coded data to a byte boundary with ones and writes the marker `RSTn`.
    fn restart(&mut self, n: u8) {
        self.reserve(1);
        let used = 64 - self.free as u32;
        let pad = (8 - used % 8) % 8;
        let total = used + pad;
        if total > 0 {
            let mut word = if pad > 0 {
                (self.acc << pad) | ((1_u64 << pad) - 1)
            } else {
                self.acc
            };
            if total < 64 {
                word <<= 64 - total;
            }
            for b in word.to_be_bytes().into_iter().take((total / 8) as usize) {
                self.out[self.len] = b;
                self.len += 1;
                if b == 0xFF {
                    self.out[self.len] = 0;
                    self.len += 1;
                }
            }
        }
        self.out[self.len] = 0xFF;
        self.out[self.len + 1] = 0xD0 + (n & 7);
        self.len += 2;
        self.acc = 0;
        self.free = 64;
    }

    fn finish(mut self) -> Vec<u8> {
        let used = 64 - self.free as u32;
        let pad = (8 - used % 8) % 8;
        let total = used + pad;
        let mut word = if pad > 0 {
            (self.acc << pad) | ((1_u64 << pad) - 1)
        } else {
            self.acc
        };
        if total < 64 && total > 0 {
            word <<= 64 - total;
        }
        for b in word.to_be_bytes().into_iter().take((total / 8) as usize) {
            self.out[self.len] = b;
            self.len += 1;
            if b == 0xFF {
                self.out[self.len] = 0;
                self.len += 1;
            }
        }
        self.out.truncate(self.len);
        self.out
    }
}

#[inline(always)]
pub(super) fn nbits(v: i32) -> u32 {
    32 - v.unsigned_abs().leading_zeros()
}

struct Component {
    h: usize,
    v: usize,
    table: usize,
    width_in_blocks: usize,
    height_in_blocks: usize,
    /// The current MCU row of this component (8 * v rows), padded to whole blocks, `stride` = `width_in_blocks` * 8.
    plane: Vec<u8>,
    stride: usize,
}

/// Natural position -> zigzag position.
const ZIGZAG_OF: [usize; 64] = {
    let mut z = [0; 64];
    let mut k = 0;
    while k < 64 {
        z[NATURAL_ORDER[k]] = k;
        k += 1;
    }
    z
};

/// One block: samples from the strip at block column `bx`, block row `by` within the strip -> quantised
/// coefficients in zigzag order (AC ones below zero minus one, as `encode_block` emits them) and their size
/// categories; returns which coefficients are not zero.
#[inline(always)]
fn fdct_quantize<const AVX2: bool>(
    c: &Component,
    bx: usize,
    by: usize,
    div: &Divisors,
    out: &mut [i16; 64],
    sizes: &mut [u8; 64],
) -> u64 {
    if let Some(v) = flat_block(c, bx, by) {
        // The DCT of a constant block is exact: DC = 64 * (v - 128), every AC coefficient zero.
        let x = 64 * (i32::from(v) - 128);
        let q = ((x.unsigned_abs() + div.corr[0]) * div.recip[0]) >> div.shift[0];
        let dc = if x < 0 { -(q as i16) } else { q as i16 };
        *out = [0; 64];
        out[0] = dc;
        *sizes = [0; 64];
        sizes[0] = nbits(i32::from(dc)) as u8;
        return u64::from(dc != 0);
    }
    #[cfg(target_arch = "x86_64")]
    if AVX2 {
        let mut natural = [0_i16; 64];
        // SAFETY: `AVX2` is only true inside `encode_avx2`, which runs after `is_x86_feature_detected!("avx2")`.
        #[expect(unsafe_code)]
        return unsafe {
            super::simd_x86::fdct_quantize_natural(
                &c.plane,
                by * 8 * c.stride + bx * 8,
                c.stride,
                &div.simd,
                &mut natural,
            );
            super::simd_x86::zigzag_sizes(&natural, out, sizes)
        };
    }
    let mut m = [[0_i32; 8]; 8];
    for (row, line) in m.iter_mut().enumerate() {
        let at = (by * 8 + row) * c.stride + bx * 8;
        let src = &c.plane[at..at + 8];
        for col in 0..8 {
            line[col] = i32::from(src[col]) - 128;
        }
    }
    // Pass 1 works on rows: lanes are rows, so feed it the transpose.
    let mut t = transpose(&m);
    fdct_pass(&mut t, true);
    let mut w = transpose(&t);
    fdct_pass(&mut w, false);
    // w[k][col] = coefficient at row k, column col.
    let mut natural = [0_i16; 64];
    for (k, row) in w.iter().enumerate() {
        for (col, &x) in row.iter().enumerate() {
            let i = k * 8 + col;
            let a = x.unsigned_abs();
            let q = ((a + div.corr[i]) * div.recip[i]) >> div.shift[i];
            natural[i] = if x < 0 { -(q as i16) } else { q as i16 };
        }
    }
    for i in 0..64 {
        out[ZIGZAG_OF[i]] = natural[i];
    }
    for (size, &v) in sizes.iter_mut().zip(out.iter()) {
        *size = nbits(i32::from(v)) as u8;
    }
    let nonzero = nonzero_mask(out);
    for v in &mut out[1..] {
        *v += *v >> 15;
    }
    nonzero
}

/// The unquantised DCT of a block in zigzag order, scaled by 8 like the input of the quantiser.
fn fdct_raw(c: &Component, bx: usize, by: usize) -> [i16; 64] {
    let mut m = [[0_i32; 8]; 8];
    for (row, line) in m.iter_mut().enumerate() {
        let at = (by * 8 + row) * c.stride + bx * 8;
        for (col, v) in line.iter_mut().enumerate() {
            *v = i32::from(c.plane[at + col]) - 128;
        }
    }
    let mut t = transpose(&m);
    fdct_pass(&mut t, true);
    let mut w = transpose(&t);
    fdct_pass(&mut w, false);
    let mut out = [0_i16; 64];
    for (k, row) in w.iter().enumerate() {
        for (col, &x) in row.iter().enumerate() {
            out[ZIGZAG_OF[k * 8 + col]] = x as i16;
        }
    }
    out
}

/// The sample of a block whose 64 samples are all equal (blank areas of documents are made of them).
#[inline(always)]
fn flat_block(c: &Component, bx: usize, by: usize) -> Option<u8> {
    let at = by * 8 * c.stride + bx * 8;
    let v = c.plane[at];
    let row = u64::from_ne_bytes([v; 8]);
    (0..8)
        .all(|r| {
            let start = at + r * c.stride;
            c.plane[start..start + 8]
                .as_array::<8>()
                .is_some_and(|b| u64::from_ne_bytes(*b) == row)
        })
        .then_some(v)
}

/// Bit k set when zigzag coefficient k is not zero.
#[inline(always)]
fn nonzero_mask(zz: &[i16; 64]) -> u64 {
    let mut mask = 0_u64;
    for group in 0..8 {
        let mut bits = 0_u64;
        for i in 0..8 {
            bits |= u64::from(zz[group * 8 + i] != 0) << i;
        }
        mask |= bits << (group * 8);
    }
    mask
}

#[inline(always)]
fn transpose(m: &[[i32; 8]; 8]) -> [[i32; 8]; 8] {
    let mut t = [[0_i32; 8]; 8];
    for r in 0..8 {
        for c in 0..8 {
            t[c][r] = m[r][c];
        }
    }
    t
}

const CONST_BITS: i32 = 13;
const PASS1_BITS: i32 = 2;

/// One pass of `jpeg_fdct_islow` on 8 lanes: `d[k][lane]` is element k of each lane's 8-point vector.
#[inline(always)]
fn fdct_pass(d: &mut [[i32; 8]; 8], first: bool) {
    const F0_298: i32 = 2446;
    const F0_390: i32 = 3196;
    const F0_541: i32 = 4433;
    const F0_765: i32 = 6270;
    const F0_899: i32 = 7373;
    const F1_175: i32 = 9633;
    const F1_501: i32 = 12299;
    const F1_847: i32 = 15137;
    const F1_961: i32 = 16069;
    const F2_053: i32 = 16819;
    const F2_562: i32 = 20995;
    const F3_072: i32 = 25172;
    let (shift_even0, shift_odd) = if first {
        (0, CONST_BITS - PASS1_BITS)
    } else {
        (PASS1_BITS, CONST_BITS + PASS1_BITS)
    };
    let round = |x: i32, s: i32| (x + (1 << (s - 1))) >> s;
    let src = *d;
    for l in 0..8 {
        let tmp0 = src[0][l] + src[7][l];
        let tmp7 = src[0][l] - src[7][l];
        let tmp1 = src[1][l] + src[6][l];
        let tmp6 = src[1][l] - src[6][l];
        let tmp2 = src[2][l] + src[5][l];
        let tmp5 = src[2][l] - src[5][l];
        let tmp3 = src[3][l] + src[4][l];
        let tmp4 = src[3][l] - src[4][l];
        let tmp10 = tmp0 + tmp3;
        let tmp13 = tmp0 - tmp3;
        let tmp11 = tmp1 + tmp2;
        let tmp12 = tmp1 - tmp2;
        if first {
            d[0][l] = (tmp10 + tmp11) << PASS1_BITS;
            d[4][l] = (tmp10 - tmp11) << PASS1_BITS;
        } else {
            d[0][l] = round(tmp10 + tmp11, shift_even0);
            d[4][l] = round(tmp10 - tmp11, shift_even0);
        }
        let z1 = (tmp12 + tmp13) * F0_541;
        d[2][l] = round(z1 + tmp13 * F0_765, shift_odd);
        d[6][l] = round(z1 - tmp12 * F1_847, shift_odd);
        let z1 = tmp4 + tmp7;
        let z2 = tmp5 + tmp6;
        let z3 = tmp4 + tmp6;
        let z4 = tmp5 + tmp7;
        let z5 = (z3 + z4) * F1_175;
        let tmp4 = tmp4 * F0_298;
        let tmp5 = tmp5 * F2_053;
        let tmp6 = tmp6 * F3_072;
        let tmp7 = tmp7 * F1_501;
        let z1 = -z1 * F0_899;
        let z2 = -z2 * F2_562;
        let z3 = -z3 * F1_961 + z5;
        let z4 = -z4 * F0_390 + z5;
        d[7][l] = round(tmp4 + z1 + z3, shift_odd);
        d[5][l] = round(tmp5 + z2 + z4, shift_odd);
        d[3][l] = round(tmp6 + z2 + z3, shift_odd);
        d[1][l] = round(tmp7 + z1 + z4, shift_odd);
    }
}

/// A block of an MCU: its place in the strip, or a dummy one repeating the DC of slot `dc_from`.
#[derive(Clone, Copy)]
enum Slot {
    Block { bx: usize, by: usize },
    Dummy { dc_from: usize },
}

/// Blocks whose DCTs run before their Huffman coding: an MCU holds at most 4 luma + 2 chroma blocks.
const BATCH: usize = 6;

/// `jchuff.c` `encode_one_block` (coefficients in zigzag order) with a bit mask of the non-zero AC coefficients.
#[inline(always)]
fn encode_block(
    w: &mut BitWriter,
    zz: &[i16; 64],
    sizes: &[u8; 64],
    nonzero: u64,
    last_dc: &mut i32,
    dc: &HuffmanCodes,
    ac: &HuffmanCodes,
) {
    let (mut acc, mut free) = (w.acc, w.free);
    let dc_value = i32::from(zz[0]);
    let diff = dc_value - *last_dc;
    *last_dc = dc_value;
    let n = nbits(diff);
    let (code, len) = dc.codes[(n & 0xFF) as usize];
    let extra = if diff < 0 { diff - 1 } else { diff } as u32;
    w.put(&mut acc, &mut free, code | (extra & ((1_u32 << n) - 1)), len);

    // Bit i of `rest` is coefficient `at + 1 + i`; at most 63 bits, so the shift below stays below 64.
    let mut rest = nonzero >> 1;
    let mut at = 0_u32;
    while rest != 0 {
        let mut run = rest.trailing_zeros();
        rest >>= run + 1;
        at += run + 1;
        while run > 15 {
            let (code, len) = ac.codes[0xF0];
            w.put(&mut acc, &mut free, code, len);
            run -= 16;
        }
        let adjusted = i32::from(zz[(at & 63) as usize]);
        let n = u32::from(sizes[(at & 63) as usize]);
        let (code, len) = ac.codes[(((run << 4) | n) & 0xFF) as usize];
        w.put(&mut acc, &mut free, code | (adjusted as u32 & ((1_u32 << n) - 1)), len);
    }
    if at != 63 {
        let (code, len) = ac.codes[0x00];
        w.put(&mut acc, &mut free, code, len);
    }
    w.acc = acc;
    w.free = free;
}

fn segment(out: &mut Vec<u8>, marker: u8, payload: &[u8]) {
    out.extend_from_slice(&[0xFF, marker]);
    out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(payload);
}

/// Full-resolution Y/Cb/Cr of one input row (`jccolor.c` fixed point, identical to its tables), 16 pixels at a
/// time so the arithmetic runs on vectors.
#[inline(always)]
fn rgb_to_ycc<const C: usize>(rgb: &[u8], y: &mut [u8], cb: &mut [u8], cr: &mut [u8]) {
    const N: usize = 16;
    #[inline(always)]
    fn convert(r: &[i32; N], g: &[i32; N], b: &[i32; N], yy: &mut [u8], uu: &mut [u8], vv: &mut [u8]) {
        for k in 0..N {
            yy[k] = ((19595 * r[k] + 38470 * g[k] + 7471 * b[k] + 32768) >> 16) as u8;
            uu[k] = ((-11059 * r[k] - 21709 * g[k] + 32768 * b[k] + (128 << 16) + 32767) >> 16) as u8;
            vv[k] = ((32768 * r[k] - 27439 * g[k] - 5329 * b[k] + (128 << 16) + 32767) >> 16) as u8;
        }
    }
    let n = y.len();
    let full = n / N;
    let (mut r, mut g, mut b) = ([0_i32; N], [0_i32; N], [0_i32; N]);
    for blk in 0..full {
        let px: &[u8] = &rgb[blk * N * C..(blk + 1) * N * C];
        for k in 0..N {
            r[k] = i32::from(px[k * C]);
            g[k] = i32::from(px[k * C + 1]);
            b[k] = i32::from(px[k * C + 2]);
        }
        let at = blk * N;
        convert(&r, &g, &b, &mut y[at..at + N], &mut cb[at..at + N], &mut cr[at..at + N]);
    }
    let rest = n - full * N;
    if rest > 0 {
        let at = full * N;
        for k in 0..N {
            let p = (at + k.min(rest - 1)) * C;
            r[k] = i32::from(rgb[p]);
            g[k] = i32::from(rgb[p + 1]);
            b[k] = i32::from(rgb[p + 2]);
        }
        let (mut yy, mut uu, mut vv) = ([0_u8; N], [0_u8; N], [0_u8; N]);
        convert(&r, &g, &b, &mut yy, &mut uu, &mut vv);
        y[at..].copy_from_slice(&yy[..rest]);
        cb[at..].copy_from_slice(&uu[..rest]);
        cr[at..].copy_from_slice(&vv[..rest]);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entropy {
    Standard,
    Optimized,
    /// `Optimized` with the levels re-chosen by `trellis::optimise`.
    Trellis,
    /// `Progressive` with the levels re-chosen like `Trellis`.
    ProgressiveTrellis,
    Progressive,
    Arithmetic,
    ArithmeticProgressive,
}

pub(crate) fn encode(image: &Image, quality: u8, subsampling: Subsampling) -> Result<Vec<u8>> {
    encode_with(image, quality, subsampling, Entropy::Standard, 0)
}

/// Sequential arithmetic coding (SOF9, default conditioning): smaller than Huffman, rarely supported by viewers.
pub(crate) fn encode_arithmetic(image: &Image, quality: u8, subsampling: Subsampling) -> Result<Vec<u8>> {
    encode_with(image, quality, subsampling, Entropy::Arithmetic, 0)
}

/// Progressive arithmetic coding (SOF10): the progressive scan script with arithmetic coded scans.
pub(crate) fn encode_arithmetic_progressive(image: &Image, quality: u8, subsampling: Subsampling) -> Result<Vec<u8>> {
    encode_with(image, quality, subsampling, Entropy::ArithmeticProgressive, 0)
}

/// Progressive scans (the libjpeg default script) with optimal Huffman tables per scan.
pub(crate) fn encode_progressive(image: &Image, quality: u8, subsampling: Subsampling) -> Result<Vec<u8>> {
    encode_with(image, quality, subsampling, Entropy::Progressive, 0)
}

/// Like `encode` with per-image optimal Huffman tables (libjpeg's `optimize_coding`): two passes, smaller files.
pub(crate) fn encode_optimized(image: &Image, quality: u8, subsampling: Subsampling) -> Result<Vec<u8>> {
    encode_with(image, quality, subsampling, Entropy::Optimized, 0)
}

/// Like `encode_optimized` with rate distortion optimised quantisation: smaller files at a slightly larger error.
pub(crate) fn encode_trellis(image: &Image, quality: u8, subsampling: Subsampling) -> Result<Vec<u8>> {
    encode_with(image, quality, subsampling, Entropy::Trellis, 0)
}

/// Progressive scans with rate distortion optimised quantisation.
pub(crate) fn encode_progressive_trellis(image: &Image, quality: u8, subsampling: Subsampling) -> Result<Vec<u8>> {
    encode_with(image, quality, subsampling, Entropy::ProgressiveTrellis, 0)
}

/// Sequential Huffman JPEG with a restart marker every `interval` MCUs (`optimize` picks per-image tables).
pub(crate) fn encode_restart(
    image: &Image,
    quality: u8,
    subsampling: Subsampling,
    interval: u16,
    optimize: bool,
) -> Result<Vec<u8>> {
    let entropy = if optimize {
        Entropy::Optimized
    } else {
        Entropy::Standard
    };
    encode_with(image, quality, subsampling, entropy, usize::from(interval))
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Offset of the first entropy-coded byte (just after the SOS segment) of a JPEG written by this encoder.
fn scan_start(jpeg: &[u8]) -> Option<usize> {
    let mut at = 2;
    loop {
        if *jpeg.get(at)? != 0xFF {
            return None;
        }
        let len = usize::from(u16::from_be_bytes([*jpeg.get(at + 2)?, *jpeg.get(at + 3)?]));
        if *jpeg.get(at + 1)? == 0xDA {
            return Some(at + 2 + len);
        }
        at += 2 + len;
    }
}

/// Writes `height` into the SOF0 segment of `header`.
fn set_frame_height(header: &mut [u8], height: u16) -> Option<()> {
    let mut at = 2;
    loop {
        if *header.get(at)? != 0xFF {
            return None;
        }
        let len = usize::from(u16::from_be_bytes([*header.get(at + 2)?, *header.get(at + 3)?]));
        if *header.get(at + 1)? == 0xC0 {
            header.get_mut(at + 5..at + 7)?.copy_from_slice(&height.to_be_bytes());
            return Some(());
        }
        at += 2 + len;
    }
}

/// `encode_restart` with standard tables on up to `threads` threads: bands of whole restart-aligned MCU rows are
/// encoded as separate JPEGs and their scans joined with the restart markers renumbered, so the bytes equal those of
/// the single-thread encoder. Optimised tables need the whole picture first and stay serial.
pub(crate) fn encode_restart_threaded(
    image: &Image,
    quality: u8,
    subsampling: Subsampling,
    interval: u16,
    optimize: bool,
    threads: usize,
) -> Result<Vec<u8>> {
    let serial = || encode_restart(image, quality, subsampling, interval, optimize);
    let threads = crate::threading::resolve(threads);
    let Some(samples) = image.as_u8().filter(|_| image.bits() == 8) else {
        return serial();
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    let (ymh, ymv) = match (image.color(), subsampling) {
        (ColorType::Gray, _) | (_, Subsampling::S444) => (1, 1),
        (_, Subsampling::S422) => (2, 1),
        (_, Subsampling::S420) => (2, 2),
    };
    if optimize
        || interval == 0
        || threads < 2
        || image.color() == ColorType::GrayAlpha
        || w * h < crate::threading::MIN_PARALLEL_BYTES / 3
    {
        return serial();
    }
    let interval_mcus = usize::from(interval);
    let (mcu_h, mcus_x) = (8 * ymv, w.div_ceil(8 * ymh));
    let mcus_y = h.div_ceil(mcu_h);
    let step_rows = interval_mcus / gcd(interval_mcus, mcus_x);
    let band_rows = mcus_y.div_ceil(threads).div_ceil(step_rows) * step_rows;
    if band_rows >= mcus_y {
        return serial();
    }
    let bands: Vec<(usize, usize)> = (0..h)
        .step_by(band_rows * mcu_h)
        .map(|y0| (y0, (y0 + band_rows * mcu_h).min(h)))
        .collect();
    let row_bytes = w * image.channels();
    let encoded = crate::threading::map_parallel(&bands, threads, |&(y0, y1)| {
        let part = Image::from_u8(
            w as u32,
            (y1 - y0) as u32,
            image.color(),
            samples[y0 * row_bytes..y1 * row_bytes].to_vec(),
        )?;
        encode_restart(&part, quality, subsampling, interval, false)
    });
    let mut files = Vec::with_capacity(encoded.len());
    for file in encoded {
        files.push(file?);
    }
    let first_start = scan_start(&files[0]).ok_or_else(|| Error::unsupported(CODEC, "unexpected JPEG layout"))?;
    let mut out = files[0][..first_start].to_vec();
    set_frame_height(
        &mut out,
        u16::try_from(h).map_err(|_| Error::unsupported(CODEC, "height above 65535"))?,
    )
    .ok_or_else(|| Error::unsupported(CODEC, "unexpected JPEG layout"))?;
    let mut marker = 0_u8;
    for (n, file) in files.iter().enumerate() {
        let start = scan_start(file).ok_or_else(|| Error::unsupported(CODEC, "unexpected JPEG layout"))?;
        let data = file
            .get(start..file.len().saturating_sub(2))
            .ok_or_else(|| Error::unsupported(CODEC, "unexpected JPEG layout"))?;
        if n > 0 {
            out.extend_from_slice(&[0xFF, 0xD0 + (marker & 7)]);
            marker = marker.wrapping_add(1);
        }
        let mut at = 0;
        while at < data.len() {
            if data[at] == 0xFF && data.get(at + 1).is_some_and(|m| (0xD0..=0xD7).contains(m)) {
                out.extend_from_slice(&[0xFF, 0xD0 + (marker & 7)]);
                marker = marker.wrapping_add(1);
                at += 2;
            } else if data[at] == 0xFF {
                out.extend_from_slice(&data[at..(at + 2).min(data.len())]);
                at += 2;
            } else {
                out.push(data[at]);
                at += 1;
            }
        }
    }
    out.extend_from_slice(&[0xFF, 0xD9]);
    Ok(out)
}

/// Arithmetic-coded JPEG (sequential, or progressive with `progressive`) with a restart marker every `interval` MCUs.
pub(crate) fn encode_arithmetic_restart(
    image: &Image,
    quality: u8,
    subsampling: Subsampling,
    interval: u16,
    progressive: bool,
) -> Result<Vec<u8>> {
    let entropy = if progressive {
        Entropy::ArithmeticProgressive
    } else {
        Entropy::Arithmetic
    };
    encode_with(image, quality, subsampling, entropy, usize::from(interval))
}

/// Progressive Huffman JPEG with a restart marker every `interval` MCUs (blocks in the single-component AC scans).
pub(crate) fn encode_progressive_restart(
    image: &Image,
    quality: u8,
    subsampling: Subsampling,
    interval: u16,
) -> Result<Vec<u8>> {
    encode_with(image, quality, subsampling, Entropy::Progressive, usize::from(interval))
}

fn encode_with(
    image: &Image,
    quality: u8,
    subsampling: Subsampling,
    entropy: Entropy,
    restart: usize,
) -> Result<Vec<u8>> {
    encode_with_cond(image, quality, subsampling, entropy, restart, Cond::DEFAULT)
}

/// Sequential (or progressive) arithmetic JPEG whose DAC segment carries non-default conditioning: DC thresholds 2^`dc_l` and 2^`dc_u`
/// (0 <= l <= u <= 15) and the AC band split `ac_kx` (1 to 63), for the luma tables and, when `chroma` is given, its own
/// `(dc_l, dc_u, ac_kx)` for the chroma tables.
pub(crate) fn encode_arithmetic_conditioned(
    image: &Image,
    quality: u8,
    subsampling: Subsampling,
    dc_l: u8,
    dc_u: u8,
    ac_kx: u8,
    chroma: Option<(u8, u8, u8)>,
    progressive: bool,
) -> Result<Vec<u8>> {
    let luma = TableCond { dc_l, dc_u, ac_kx };
    let chroma = chroma.map_or(luma, |(dc_l, dc_u, ac_kx)| TableCond { dc_l, dc_u, ac_kx });
    if [luma, chroma]
        .iter()
        .any(|c| c.dc_l > c.dc_u || c.dc_u > 15 || !(1..=63).contains(&c.ac_kx))
    {
        return Err(Error::unsupported(
            CODEC,
            "arithmetic conditioning needs 0 <= dc_l <= dc_u <= 15 and 1 <= ac_kx <= 63",
        ));
    }
    let cond = Cond([luma, chroma]);
    let entropy = if progressive {
        Entropy::ArithmeticProgressive
    } else {
        Entropy::Arithmetic
    };
    encode_with_cond(image, quality, subsampling, entropy, 0, cond)
}

fn encode_with_cond(
    image: &Image,
    quality: u8,
    subsampling: Subsampling,
    entropy: Entropy,
    restart: usize,
    cond: Cond,
) -> Result<Vec<u8>> {
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2")
        && std::is_x86_feature_detected!("bmi1")
        && std::is_x86_feature_detected!("bmi2")
        && std::is_x86_feature_detected!("lzcnt")
    {
        // SAFETY: the CPU supports AVX2, the only requirement of `encode_avx2`.
        #[expect(unsafe_code)]
        return unsafe { encode_avx2(image, quality, subsampling, entropy, restart, cond) };
    }
    encode_impl::<false>(image, quality, subsampling, entropy, restart, cond)
}

/// The same code as `encode_portable`, compiled with AVX2 so its lane loops become 256-bit vectors.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt")]
fn encode_avx2(
    image: &Image,
    quality: u8,
    subsampling: Subsampling,
    entropy: Entropy,
    restart: usize,
    cond: Cond,
) -> Result<Vec<u8>> {
    encode_impl::<true>(image, quality, subsampling, entropy, restart, cond)
}

#[cfg(any(test, feature = "fuzzing"))]
pub(crate) fn encode_portable(image: &Image, quality: u8, subsampling: Subsampling) -> Result<Vec<u8>> {
    encode_impl::<false>(image, quality, subsampling, Entropy::Standard, 0, Cond::DEFAULT)
}

/// Symbol counts of the DC differences and the AC (run, size) symbols of `stash`.
fn histograms(stash: &[Stored], restart: usize, blocks_per_interval: usize) -> ([[i64; 256]; 2], [[i64; 256]; 2]) {
    let mut dc_counts = [[0_i64; 256]; 2];
    let mut ac_counts = [[0_i64; 256]; 2];
    let mut last = [0_i32; 3];
    for (i, b) in stash.iter().enumerate() {
        if restart > 0 && i % blocks_per_interval == 0 {
            last = [0; 3];
        }
        let (t, ci) = (usize::from(b.table), usize::from(b.comp));
        let dc_value = i32::from(b.zz[0]);
        dc_counts[t][nbits(dc_value - last[ci]) as usize] += 1;
        last[ci] = dc_value;
        let mut rest = b.nonzero >> 1;
        let mut at = 0_u32;
        while rest != 0 {
            let mut run = rest.trailing_zeros();
            rest >>= run + 1;
            at += run + 1;
            while run > 15 {
                ac_counts[t][0xF0] += 1;
                run -= 16;
            }
            ac_counts[t][((run << 4) | u32::from(b.sizes[(at & 63) as usize])) as usize] += 1;
        }
        if at != 63 {
            ac_counts[t][0] += 1;
        }
    }
    (dc_counts, ac_counts)
}

/// Re-chooses the AC levels of every stored block from its unquantised coefficients `raws`, pricing symbols with the
/// optimal tables of the plain quantisation.
fn apply_trellis(
    stash: &mut [Stored],
    raws: &[[i16; 64]],
    tables: &[[u16; 64]; 2],
    tables_used: usize,
    restart: usize,
    blocks_per_interval: usize,
) -> Result<()> {
    let (_, ac_counts) = histograms(stash, restart, blocks_per_interval);
    let lens: Vec<[f64; 256]> = (0..tables_used)
        .map(|t| {
            let (bits, values) = super::super::jpeg_huffman::optimal_table(&ac_counts[t])?;
            Ok(super::trellis::code_lengths(&bits, &values))
        })
        .collect::<Result<_>>()?;
    let steps = tables.map(|table| {
        let mut zz = [0_u16; 64];
        for (natural, &step) in table.iter().enumerate() {
            zz[ZIGZAG_OF[natural]] = step;
        }
        zz
    });
    for (b, raw) in stash.iter_mut().zip(raws) {
        let t = usize::from(b.table);
        let mut levels = b.zz;
        for v in &mut levels[1..] {
            *v += i16::from(*v < 0);
        }
        super::trellis::optimise(&mut levels, raw, &steps[t], &lens[t]);
        let mut nonzero = b.nonzero & 1;
        for k in 1..64 {
            b.sizes[k] = nbits(i32::from(levels[k])) as u8;
            nonzero |= u64::from(levels[k] != 0) << k;
            b.zz[k] = levels[k] + (levels[k] >> 15);
        }
        b.nonzero = nonzero;
    }
    Ok(())
}

/// `AVX2` is true only when called from `encode_avx2`, i.e. after the CPU check.
#[inline(always)]
fn encode_impl<const AVX2: bool>(
    image: &Image,
    quality: u8,
    subsampling: Subsampling,
    entropy: Entropy,
    restart: usize,
    cond: Cond,
) -> Result<Vec<u8>> {
    let optimize = entropy != Entropy::Standard;
    let trellis = matches!(entropy, Entropy::Trellis | Entropy::ProgressiveTrellis);
    let mut raws: Vec<[i16; 64]> = Vec::new();
    let progressive = matches!(
        entropy,
        Entropy::Progressive | Entropy::ProgressiveTrellis | Entropy::ArithmeticProgressive
    );
    let arithmetic = matches!(entropy, Entropy::ArithmeticProgressive);
    let samples = image.as_u8().filter(|_| image.bits() == 8).ok_or_else(|| {
        Error::unsupported(
            CODEC,
            "lossy JPEG takes 8-bit images; convert with ops::to_8bit or ops::window",
        )
    })?;
    let gray = match image.color() {
        ColorType::Gray => true,
        ColorType::Rgb | ColorType::Rgba => false,
        ColorType::GrayAlpha => return Err(Error::unsupported(CODEC, "gray with alpha; drop the alpha first")),
        ColorType::Cmyk => {
            return Err(Error::unsupported(
                CODEC,
                "CMYK in this JPEG mode; Encode::Jpeg and Encode::JpegYcck write it",
            ));
        }
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    let width = u16::try_from(w).map_err(|_| Error::unsupported(CODEC, "width above 65535"))?;
    let height = u16::try_from(h).map_err(|_| Error::unsupported(CODEC, "height above 65535"))?;
    let channels = image.channels();
    let (ymh, ymv) = match (gray, subsampling) {
        (true, _) | (false, Subsampling::S444) => (1, 1),
        (false, Subsampling::S422) => (2, 1),
        (false, Subsampling::S420) => (2, 2),
    };
    let tables = [scaled_table(&LUMA_QUANT, quality), scaled_table(&CHROMA_QUANT, quality)];
    let divs = [divisors(&tables[0]), divisors(&tables[1])];

    // Component geometry (jcmaster.c initial_setup) and planes padded to whole blocks.
    let comp_count = if gray { 1 } else { 3 };
    let mut comps: Vec<Component> = (0..comp_count)
        .map(|ci| {
            let (hs, vs) = if ci == 0 { (ymh, ymv) } else { (1, 1) };
            let cw = (w * hs).div_ceil(ymh);
            let ch = (h * vs).div_ceil(ymv);
            let width_in_blocks = cw.div_ceil(8);
            let height_in_blocks = ch.div_ceil(8);
            let stride = width_in_blocks * 8;
            Component {
                h: hs,
                v: vs,
                table: usize::from(ci > 0),
                width_in_blocks,
                height_in_blocks,
                plane: Vec::new(),
                stride,
            }
        })
        .collect();
    let mcu_w = 8 * ymh;
    let mcu_h = 8 * ymv;
    let mcus_x = w.div_ceil(mcu_w);
    let mcus_y = h.div_ceil(mcu_h);
    for c in &mut comps {
        c.plane = vec![0; c.stride * 8 * c.v];
    }
    let pad_w = comps.iter().map(|c| c.stride * ymh / c.h).max().unwrap_or(w).max(w);
    let mut chroma_rows = [vec![0_u8; pad_w * ymv], vec![0_u8; pad_w * ymv]];
    let geometry = Geometry {
        w,
        h,
        channels,
        ymh,
        ymv,
        pad_w,
    };

    let mut out = Vec::with_capacity(w * h / 4 + 1024);
    out.extend_from_slice(&[0xFF, 0xD8]);
    segment(&mut out, 0xE0, &[b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0]);
    for (t, table) in tables.iter().enumerate().take(if gray { 1 } else { 2 }) {
        let mut dqt = vec![t as u8];
        dqt.extend(NATURAL_ORDER.iter().map(|&n| table[n] as u8));
        segment(&mut out, 0xDB, &dqt);
    }
    if restart > 0 {
        segment(&mut out, 0xDD, &(restart as u16).to_be_bytes());
    }
    let mut sof = vec![8];
    sof.extend_from_slice(&height.to_be_bytes());
    sof.extend_from_slice(&width.to_be_bytes());
    sof.push(comp_count as u8);
    for (ci, c) in comps.iter().enumerate() {
        sof.extend_from_slice(&[ci as u8 + 1, ((c.h << 4) | c.v) as u8, c.table as u8]);
    }
    segment(
        &mut out,
        match entropy {
            Entropy::Progressive | Entropy::ProgressiveTrellis => 0xC2,
            Entropy::Arithmetic => 0xC9,
            Entropy::ArithmeticProgressive => 0xCA,
            _ => 0xC0,
        },
        &sof,
    );
    let write_tables = |out: &mut Vec<u8>, dc: &[([u8; 16], Vec<u8>); 2], ac: &[([u8; 16], Vec<u8>); 2]| {
        let dht = |out: &mut Vec<u8>, class_id: u8, bits: &[u8; 16], values: &[u8]| {
            let mut p = vec![class_id];
            p.extend_from_slice(bits);
            p.extend_from_slice(values);
            segment(out, 0xC4, &p);
        };
        dht(out, 0x00, &dc[0].0, &dc[0].1);
        dht(out, 0x10, &ac[0].0, &ac[0].1);
        if !gray {
            dht(out, 0x01, &dc[1].0, &dc[1].1);
            dht(out, 0x11, &ac[1].0, &ac[1].1);
        }
        let mut sos = vec![comp_count as u8];
        for ci in 0..comp_count {
            sos.extend_from_slice(&[ci as u8 + 1, if ci == 0 { 0x00 } else { 0x11 }]);
        }
        sos.extend_from_slice(&[0, 63, 0]);
        segment(out, 0xDA, &sos);
    };
    let standard_dc = [(DC_LUMA_BITS, DC_VALUES.to_vec()), (DC_CHROMA_BITS, DC_VALUES.to_vec())];
    let standard_ac = [
        (AC_LUMA_BITS, AC_LUMA_VALUES.to_vec()),
        (AC_CHROMA_BITS, AC_CHROMA_VALUES.to_vec()),
    ];
    if !optimize {
        write_tables(&mut out, &standard_dc, &standard_ac);
    }
    let codes_of = |dc: &[([u8; 16], Vec<u8>); 2], ac: &[([u8; 16], Vec<u8>); 2]| {
        (
            [
                HuffmanCodes::new(&dc[0].0, &dc[0].1),
                HuffmanCodes::new(&dc[1].0, &dc[1].1),
            ],
            [
                HuffmanCodes::new(&ac[0].0, &ac[0].1),
                HuffmanCodes::new(&ac[1].0, &ac[1].1),
            ],
        )
    };
    let (dc, ac) = codes_of(&standard_dc, &standard_ac);
    let mut stash: Vec<Stored> = Vec::new();
    let mut writer = BitWriter::new(out);
    let mut last_dc = [0_i32; 3];
    // All DCTs of a batch (an MCU, or a run of blocks of a gray image) come before their Huffman coding, so the
    // independent DCTs overlap in the CPU instead of each waiting behind the serial bit writer.
    let mut blocks = [[0_i16; 64]; BATCH];
    let mut sizes = [[0_u8; 64]; BATCH];
    let mut nonzero = [0_u64; BATCH];
    let single = comp_count == 1;
    let total_mcus = if single {
        comps[0].width_in_blocks * comps[0].height_in_blocks
    } else {
        mcus_x * mcus_y
    };
    let (mut mcu_done, mut restart_index) = (0_usize, 0_u8);
    if single {
        // A one-component scan is not interleaved: its MCU is one block, over the component's own blocks.
        for by in 0..comps[0].height_in_blocks {
            fill_strip::<AVX2>(&mut comps, samples, &geometry, by, &mut chroma_rows, true);
            let c = &comps[0];
            for first in (0..c.width_in_blocks).step_by(BATCH) {
                let n = BATCH.min(c.width_in_blocks - first);
                writer.reserve(n);
                for k in 0..n {
                    nonzero[k] = fdct_quantize::<AVX2>(c, first + k, 0, &divs[0], &mut blocks[k], &mut sizes[k]);
                }
                for k in 0..n {
                    if optimize {
                        if trellis {
                            raws.push(fdct_raw(c, first + k, 0));
                        }
                        stash.push(Stored {
                            comp: 0,
                            table: 0,
                            zz: blocks[k],
                            sizes: sizes[k],
                            nonzero: nonzero[k],
                        });
                    } else {
                        encode_block(
                            &mut writer,
                            &blocks[k],
                            &sizes[k],
                            nonzero[k],
                            &mut last_dc[0],
                            &dc[0],
                            &ac[0],
                        );
                        mcu_done += 1;
                        if restart > 0 && mcu_done % restart == 0 && mcu_done < total_mcus {
                            writer.restart(restart_index);
                            restart_index = (restart_index + 1) & 7;
                            last_dc = [0; 3];
                        }
                    }
                }
            }
        }
    } else {
        let mut owner = [0_usize; BATCH];
        let mut place = [Slot::Dummy { dc_from: 0 }; BATCH];
        #[cfg_attr(not(target_arch = "x86_64"), allow(unused_mut, unused_variables))]
        let mut natural = [[0_i16; 64]; BATCH];
        for my in 0..mcus_y {
            fill_strip::<AVX2>(&mut comps, samples, &geometry, my, &mut chroma_rows, false);
            for mx in 0..mcus_x {
                writer.reserve(ymh * ymv + 2);
                let mut n = 0;
                for (ci, c) in comps.iter().enumerate() {
                    let first = n;
                    for yy in 0..c.v {
                        let by = my * c.v + yy;
                        for xx in 0..c.h {
                            let bx = mx * c.h + xx;
                            place[n] = if by < c.height_in_blocks && bx < c.width_in_blocks {
                                Slot::Block { bx, by: yy }
                            } else {
                                // Dummy block: AC zero, DC of the preceding block of this component in the MCU (the
                                // last of the row above when it starts a row).
                                Slot::Dummy {
                                    dc_from: if xx > 0 {
                                        n - 1
                                    } else {
                                        first + yy.saturating_sub(1) * c.h + c.h - 1
                                    },
                                }
                            };
                            owner[n] = ci;
                            n += 1;
                        }
                    }
                }
                // All DCTs of the MCU first, then the zigzag passes: independent work back to back.
                #[cfg(target_arch = "x86_64")]
                if AVX2 {
                    for k in 0..n {
                        if let Slot::Block { bx, by } = place[k] {
                            let c = &comps[owner[k]];
                            // SAFETY: `AVX2` is only true inside `encode_avx2`, which runs after the CPU check.
                            #[expect(unsafe_code)]
                            unsafe {
                                super::simd_x86::fdct_quantize_natural(
                                    &c.plane,
                                    by * 8 * c.stride + bx * 8,
                                    c.stride,
                                    &divs[c.table].simd,
                                    &mut natural[k],
                                );
                            };
                        }
                    }
                }
                for k in 0..n {
                    nonzero[k] = match place[k] {
                        #[cfg(target_arch = "x86_64")]
                        // SAFETY: `AVX2` is only true inside `encode_avx2`, which runs after the CPU check.
                        #[expect(unsafe_code)]
                        Slot::Block { .. } if AVX2 => unsafe {
                            super::simd_x86::zigzag_sizes(&natural[k], &mut blocks[k], &mut sizes[k])
                        },
                        Slot::Block { bx, by } => {
                            let c = &comps[owner[k]];
                            fdct_quantize::<AVX2>(c, bx, by, &divs[c.table], &mut blocks[k], &mut sizes[k])
                        }
                        Slot::Dummy { dc_from } => {
                            let dc = if dc_from < k { blocks[dc_from][0] } else { 0 };
                            blocks[k] = [0; 64];
                            blocks[k][0] = dc;
                            0
                        }
                    };
                }
                for k in 0..n {
                    let (ci, t) = (owner[k], comps[owner[k]].table);
                    if optimize {
                        if trellis {
                            raws.push(match place[k] {
                                Slot::Block { bx, by } => fdct_raw(&comps[ci], bx, by),
                                Slot::Dummy { .. } => [0; 64],
                            });
                        }
                        stash.push(Stored {
                            comp: ci as u8,
                            table: t as u8,
                            zz: blocks[k],
                            sizes: sizes[k],
                            nonzero: nonzero[k],
                        });
                    } else {
                        encode_block(
                            &mut writer,
                            &blocks[k],
                            &sizes[k],
                            nonzero[k],
                            &mut last_dc[ci],
                            &dc[t],
                            &ac[t],
                        );
                    }
                }
                mcu_done += 1;
                if !optimize && restart > 0 && mcu_done % restart == 0 && mcu_done < total_mcus {
                    writer.restart(restart_index);
                    restart_index = (restart_index + 1) & 7;
                    last_dc = [0; 3];
                }
            }
        }
    }
    if trellis {
        let blocks_per_mcu = if single { 1 } else { ymh * ymv + 2 };
        let tables_used = if gray { 1 } else { 2 };
        apply_trellis(
            &mut stash,
            &raws,
            &tables,
            tables_used,
            restart,
            restart * blocks_per_mcu,
        )?;
    }
    if entropy == Entropy::Arithmetic {
        let mut out = writer.finish();
        let mut dac = Vec::new();
        for table in 0..comp_count.min(2) as u8 {
            let c = cond.0[usize::from(table)];
            dac.extend_from_slice(&[table, c.dc_u << 4 | c.dc_l, 0x10 | table, c.ac_kx]);
        }
        segment(&mut out, 0xCC, &dac);
        let mut sos = vec![comp_count as u8];
        for ci in 0..comp_count {
            sos.extend_from_slice(&[ci as u8 + 1, if ci == 0 { 0x00 } else { 0x11 }]);
        }
        sos.extend_from_slice(&[0, 63, 0]);
        segment(&mut out, 0xDA, &sos);
        let blocks_per_mcu = if single {
            1
        } else {
            comps.iter().map(|c| c.h * c.v).sum::<usize>()
        };
        out.extend_from_slice(&super::arith_enc::encode_scan(
            &stash,
            super::arith_enc::Restarts {
                interval: restart,
                blocks_per_mcu,
                cond,
            },
        ));
        out.extend_from_slice(&[0xFF, 0xD9]);
        return Ok(out);
    }
    if progressive {
        let mut out = writer.finish();
        let geo: Vec<super::prog::Geo> = comps
            .iter()
            .map(|c| super::prog::Geo {
                h: c.h,
                v: c.v,
                width_in_blocks: c.width_in_blocks,
                height_in_blocks: c.height_in_blocks,
                table: c.table as u8,
            })
            .collect();
        super::prog::append_scans(
            &mut out,
            &stash,
            &geo,
            (mcus_x, mcus_y),
            single,
            arithmetic,
            restart,
            cond,
            trellis,
        )?;
        out.extend_from_slice(&[0xFF, 0xD9]);
        return Ok(out);
    }
    if optimize {
        let blocks_per_mcu = if single { 1 } else { ymh * ymv + 2 };
        let blocks_per_interval = restart * blocks_per_mcu;
        let (dc_counts, ac_counts) = histograms(&stash, restart, blocks_per_interval);
        let tables_used = if gray { 1 } else { 2 };
        let mut dc_tables = standard_dc;
        let mut ac_tables = standard_ac;
        for t in 0..tables_used {
            dc_tables[t] = super::super::jpeg_huffman::optimal_table(&dc_counts[t])?;
            ac_tables[t] = super::super::jpeg_huffman::optimal_table(&ac_counts[t])?;
        }
        let mut out = writer.finish();
        write_tables(&mut out, &dc_tables, &ac_tables);
        let (dc, ac) = codes_of(&dc_tables, &ac_tables);
        let mut writer = BitWriter::new(out);
        let mut last_dc = [0_i32; 3];
        let mut restart_index = 0_u8;
        for (i, b) in stash.iter().enumerate() {
            if restart > 0 && i > 0 && i % blocks_per_interval == 0 {
                writer.restart(restart_index);
                restart_index = (restart_index + 1) & 7;
                last_dc = [0; 3];
            }
            writer.reserve(1);
            let t = usize::from(b.table);
            encode_block(
                &mut writer,
                &b.zz,
                &b.sizes,
                b.nonzero,
                &mut last_dc[usize::from(b.comp)],
                &dc[t],
                &ac[t],
            );
        }
        let mut out = writer.finish();
        out.extend_from_slice(&[0xFF, 0xD9]);
        return Ok(out);
    }
    let mut out = writer.finish();
    out.extend_from_slice(&[0xFF, 0xD9]);
    Ok(out)
}

pub(super) struct Stored {
    pub(super) comp: u8,
    pub(super) table: u8,
    pub(super) zz: [i16; 64],
    sizes: [u8; 64],
    pub(super) nonzero: u64,
}

struct Geometry {
    w: usize,
    h: usize,
    channels: usize,
    ymh: usize,
    ymv: usize,
    pad_w: usize,
}

/// One MCU row (`strip`) of every component: colour conversion, downsampling and edge padding as libjpeg-turbo
/// does them (`jcprepct.c`): rows past the image repeat the last one, columns past it the last column, chroma
/// rows past the downsampled height the last chroma row. `gray` strips are one block row of the only component.
#[inline(always)]
fn fill_strip<const AVX2: bool>(
    comps: &mut [Component],
    samples: &[u8],
    g: &Geometry,
    strip: usize,
    chroma_rows: &mut [Vec<u8>; 2],
    gray: bool,
) {
    let (w, h, pad_w) = (g.w, g.h, g.pad_w);
    if gray {
        let c = &mut comps[0];
        for j in 0..8 {
            let r = (strip * 8 + j).min(h - 1);
            let src = &samples[r * w..r * w + w];
            let dst = &mut c.plane[j * c.stride..(j + 1) * c.stride];
            dst[..w].copy_from_slice(src);
            let last = src[w - 1];
            dst[w..].fill(last);
        }
        return;
    }
    // One chroma row at a time (`ymv` image rows), like `jcprepct.c`: the full-resolution Cb/Cr rows it needs stay
    // in a buffer of `ymv` rows, so they are still in L1 when they are downsampled.
    #[expect(clippy::unreachable, reason = "three components are always present here")]
    let (luma, chroma) = comps.split_first_mut().unwrap_or_else(|| unreachable!());
    let [fcb, fcr] = chroma_rows;
    let ys = luma.stride;
    let chroma_h = h.div_ceil(g.ymv);
    for j in 0..8 {
        for t in 0..g.ymv {
            let k = j * g.ymv + t;
            let a = (strip * 8 * g.ymv + k).min(h - 1);
            let yr = &mut luma.plane[k * ys..(k + 1) * ys];
            let (cbr, crr) = (
                &mut fcb[t * pad_w..(t + 1) * pad_w],
                &mut fcr[t * pad_w..(t + 1) * pad_w],
            );
            convert_row::<AVX2>(
                &samples[a * w * g.channels..(a + 1) * w * g.channels],
                g.channels,
                w,
                [yr, cbr, crr],
            );
        }
        // Chroma rows past the downsampled height repeat the last real one (already in this strip).
        let last_real = chroma_h - 1 - strip * 8;
        for (ci, c) in chroma.iter_mut().enumerate() {
            if j > last_real {
                c.plane
                    .copy_within(last_real * c.stride..(last_real + 1) * c.stride, j * c.stride);
                continue;
            }
            let src = if ci == 0 { &fcb[..] } else { &fcr[..] };
            let dst = &mut c.plane[j * c.stride..(j + 1) * c.stride];
            match (g.ymh, g.ymv) {
                (1, 1) => dst.copy_from_slice(&src[..c.stride]),
                (2, 1) => {
                    let s = &src[..2 * c.stride];
                    #[cfg(target_arch = "x86_64")]
                    let done = if AVX2 {
                        // SAFETY: `AVX2` is only true inside `encode_avx2`, which runs after the CPU check.
                        #[expect(unsafe_code)]
                        unsafe {
                            super::simd_x86::downsample_h2v1(s, dst)
                        }
                    } else {
                        0
                    };
                    #[cfg(not(target_arch = "x86_64"))]
                    let done = 0;
                    for (x, (d, p)) in dst.iter_mut().zip(s.as_chunks::<2>().0).enumerate().skip(done) {
                        let bias = (x & 1) as u16;
                        *d = ((u16::from(p[0]) + u16::from(p[1]) + bias) >> 1) as u8;
                    }
                }
                _ => {
                    let (s0, s1) = (&src[..2 * c.stride], &src[pad_w..pad_w + 2 * c.stride]);
                    #[cfg(target_arch = "x86_64")]
                    let done = if AVX2 {
                        // SAFETY: `AVX2` is only true inside `encode_avx2`, which runs after the CPU check.
                        #[expect(unsafe_code)]
                        unsafe {
                            super::simd_x86::downsample_h2v2(s0, s1, dst)
                        }
                    } else {
                        0
                    };
                    #[cfg(not(target_arch = "x86_64"))]
                    let done = 0;
                    for (x, ((d, p0), p1)) in dst
                        .iter_mut()
                        .zip(s0.as_chunks::<2>().0)
                        .zip(s1.as_chunks::<2>().0)
                        .enumerate()
                        .skip(done)
                    {
                        let bias = 1 + (x & 1) as u16;
                        let sum = u16::from(p0[0]) + u16::from(p0[1]) + u16::from(p1[0]) + u16::from(p1[1]);
                        *d = ((sum + bias) >> 2) as u8;
                    }
                }
            }
        }
    }
}

/// One image row to Y/Cb/Cr rows, each padded to its length with its last sample.
#[inline(always)]
fn convert_row<const AVX2: bool>(src: &[u8], channels: usize, w: usize, rows: [&mut [u8]; 3]) {
    let [yr, cbr, crr] = rows;
    #[cfg(target_arch = "x86_64")]
    let done = if AVX2 {
        // SAFETY: `AVX2` is only true inside `encode_avx2`, which runs after the CPU check.
        #[expect(unsafe_code)]
        unsafe {
            if channels == 4 {
                super::simd_x86::rgb_to_ycc::<4>(src, &mut yr[..w], &mut cbr[..w], &mut crr[..w])
            } else {
                super::simd_x86::rgb_to_ycc::<3>(src, &mut yr[..w], &mut cbr[..w], &mut crr[..w])
            }
        }
    } else {
        0
    };
    #[cfg(not(target_arch = "x86_64"))]
    let done = 0;
    let src = &src[done * channels..];
    if channels == 4 {
        rgb_to_ycc::<4>(src, &mut yr[done..w], &mut cbr[done..w], &mut crr[done..w]);
    } else {
        rgb_to_ycc::<3>(src, &mut yr[done..w], &mut cbr[done..w], &mut crr[done..w]);
    }
    for row in [yr, cbr, crr] {
        let last = row[w - 1];
        row[w..].fill(last);
    }
}

/// Fuzz entry: the first bytes pick size, colour type, subsampling and quality, the rest are the samples; the vector
/// encoder must write the same bytes as the portable one.
#[cfg(feature = "fuzzing")]
#[doc(hidden)]
pub fn fuzz_avx2_matches_portable(data: &[u8]) {
    let [w, h, color, sub, quality, rest @ ..] = data else {
        return;
    };
    let (w, h) = (u32::from(*w % 64) + 1, u32::from(*h % 64) + 1);
    let color = [ColorType::Gray, ColorType::Rgb, ColorType::Rgba][usize::from(*color % 3)];
    let sub = [Subsampling::S420, Subsampling::S422, Subsampling::S444][usize::from(*sub % 3)];
    if rest.is_empty() {
        return;
    }
    let samples: Vec<u8> = (0..w as usize * h as usize * color.channels())
        .map(|i| rest[i % rest.len()])
        .collect();
    let Ok(image) = Image::from_u8(w, h, color, samples) else {
        return;
    };
    let quality = *quality % 100 + 1;
    assert_eq!(
        encode(&image, quality, sub).ok(),
        encode_portable(&image, quality, sub).ok(),
        "{w}x{h} {color:?} {sub:?} q{quality}"
    );
}

/// Fuzz entry: quality, table choice and a 24x8 plane of samples; the vector forward DCT, quantiser and zigzag must
/// match the portable kernel block by block.
#[cfg(feature = "fuzzing")]
#[doc(hidden)]
pub fn fuzz_avx2_fdct_matches_portable(data: &[u8]) {
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") {
        let [quality, table, rest @ ..] = data else { return };
        if rest.is_empty() {
            return;
        }
        let stride = 24;
        let plane: Vec<u8> = (0..stride * 8).map(|i| rest[i % rest.len()]).collect();
        let base = if table % 2 == 0 { &LUMA_QUANT } else { &CHROMA_QUANT };
        let div = divisors(&scaled_table(base, *quality % 100 + 1));
        let c = Component {
            h: 1,
            v: 1,
            table: 0,
            width_in_blocks: 3,
            height_in_blocks: 1,
            plane,
            stride,
        };
        for bx in 0..3 {
            let (mut fast, mut portable) = ([0_i16; 64], [0_i16; 64]);
            let (mut fast_sizes, mut portable_sizes) = ([0_u8; 64], [0_u8; 64]);
            let fast_mask = fdct_quantize::<true>(&c, bx, 0, &div, &mut fast, &mut fast_sizes);
            let portable_mask = fdct_quantize::<false>(&c, bx, 0, &div, &mut portable, &mut portable_sizes);
            // The vector path leaves the DC size and mask bit to the coder (it skips flat blocks early).
            assert_eq!(fast, portable, "block {bx}");
            assert_eq!(fast_sizes[1..], portable_sizes[1..], "block {bx}");
            assert_eq!(fast_mask >> 1, portable_mask >> 1, "block {bx}");
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    let _ = data;
}

/// Fuzz entry: arbitrary RGB and RGBA pixels; the vector colour conversion must match the portable one on every pixel
/// it converts.
#[cfg(feature = "fuzzing")]
#[doc(hidden)]
pub fn fuzz_avx2_ycc_matches_portable(data: &[u8]) {
    #[cfg(target_arch = "x86_64")]
    if std::is_x86_feature_detected!("avx2") {
        fn check<const C: usize>(data: &[u8]) {
            let pixels = data.len() / C;
            if pixels == 0 {
                return;
            }
            let mut fast = [vec![0_u8; pixels], vec![0_u8; pixels], vec![0_u8; pixels]];
            let mut portable = fast.clone();
            let [y, cb, cr] = &mut fast;
            // SAFETY: AVX2 was detected by the caller.
            #[expect(unsafe_code)]
            let done = unsafe { crate::codecs::jpeg::simd_x86::rgb_to_ycc::<C>(data, y, cb, cr) };
            let [y, cb, cr] = &mut portable;
            rgb_to_ycc::<C>(data, y, cb, cr);
            for plane in 0..3 {
                assert_eq!(fast[plane][..done], portable[plane][..done], "plane {plane} C {C}");
            }
        }
        check::<3>(data);
        check::<4>(data);
    }
    #[cfg(not(target_arch = "x86_64"))]
    let _ = data;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(n: usize, seed: u32) -> Vec<u8> {
        let mut s = seed | 1;
        (0..n)
            .map(|i| {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                // a gradient with noise, so blocks have both flat and busy parts
                ((i % 251) as u32 + (s & 63)) as u8
            })
            .collect()
    }

    /// Every (R, G, B), in both pixel layouts: the AVX2 color conversion against the portable one.
    #[test]
    fn color_conversion_is_exact_for_every_input() {
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            fn check<const C: usize>() {
                let mut rgb = vec![0_u8; 256 * C];
                let mut fast = [vec![0_u8; 256], vec![0_u8; 256], vec![0_u8; 256]];
                let mut portable = fast.clone();
                for r in 0..=255_u8 {
                    for g in 0..=255_u8 {
                        for (b, px) in rgb.as_chunks_mut::<C>().0.iter_mut().enumerate() {
                            px[..3].copy_from_slice(&[r, g, b as u8]);
                        }
                        let [y, cb, cr] = &mut fast;
                        // SAFETY: AVX2 was detected above.
                        #[expect(unsafe_code)]
                        let done = unsafe { crate::codecs::jpeg::simd_x86::rgb_to_ycc::<C>(&rgb, y, cb, cr) };
                        assert_eq!(done, 256);
                        let [y, cb, cr] = &mut portable;
                        rgb_to_ycc::<C>(&rgb, y, cb, cr);
                        assert_eq!(fast, portable, "R {r} G {g} C {C}");
                    }
                }
            }
            check::<3>();
            check::<4>();
        }
    }

    #[test]
    fn simd_and_portable_paths_write_the_same_bytes() {
        for (w, h, color, sub) in [
            (1, 1, ColorType::Gray, Subsampling::S420),
            (17, 9, ColorType::Rgb, Subsampling::S420),
            (33, 31, ColorType::Rgb, Subsampling::S422),
            (64, 48, ColorType::Rgba, Subsampling::S444),
            (129, 67, ColorType::Gray, Subsampling::S420),
            (250, 131, ColorType::Rgb, Subsampling::S420),
        ] {
            let mut samples = noise(w as usize * h as usize * color.channels(), w * h);
            // Constant blocks (each of a few levels) take the DC-only shortcut of the vector path.
            let flat = samples.len() / 3;
            for (i, v) in samples[..flat].iter_mut().enumerate() {
                *v = [0, 1, 127, 128, 254, 255][i / (w as usize * color.channels() * 8) % 6];
            }
            let img = Image::from_u8(w, h, color, samples).unwrap();
            for q in [1, 10, 75, 90, 100] {
                assert_eq!(
                    encode(&img, q, sub).unwrap(),
                    encode_portable(&img, q, sub).unwrap(),
                    "{w}x{h} {color:?} {sub:?} q{q}"
                );
            }
        }
    }

    #[test]
    fn avx2_forward_dct_and_zigzag_match_the_portable_kernels() {
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            let stride = 24;
            for quality in [1, 25, 50, 75, 95, 100] {
                for base in [&LUMA_QUANT, &CHROMA_QUANT] {
                    let div = divisors(&scaled_table(base, quality));
                    for seed in 1..40_u32 {
                        let mut plane = noise(stride * 8, seed);
                        if seed % 5 == 0 {
                            plane.fill((seed * 7) as u8);
                        }
                        let c = Component {
                            h: 1,
                            v: 1,
                            table: 0,
                            width_in_blocks: 3,
                            height_in_blocks: 1,
                            plane,
                            stride,
                        };
                        for bx in 0..3 {
                            let (mut fast, mut portable) = ([0_i16; 64], [0_i16; 64]);
                            let (mut fast_sizes, mut portable_sizes) = ([0_u8; 64], [0_u8; 64]);
                            let fast_mask = fdct_quantize::<true>(&c, bx, 0, &div, &mut fast, &mut fast_sizes);
                            let portable_mask =
                                fdct_quantize::<false>(&c, bx, 0, &div, &mut portable, &mut portable_sizes);
                            let context = format!("q{quality} seed {seed} block {bx}");
                            assert_eq!(fast, portable, "{context}");
                            assert_eq!(fast_sizes[1..], portable_sizes[1..], "{context}");
                            assert_eq!(fast_mask >> 1, portable_mask >> 1, "{context}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn avx2_downsampling_matches_the_scalar_formulas() {
        #[cfg(target_arch = "x86_64")]
        if std::is_x86_feature_detected!("avx2") {
            for outputs in [16_usize, 33, 64, 100] {
                let (s0, s1) = (noise(outputs * 2, 3), noise(outputs * 2, 5));
                let mut out = vec![0_u8; outputs];
                // SAFETY: AVX2 was detected above.
                #[expect(unsafe_code)]
                let done = unsafe { crate::codecs::jpeg::simd_x86::downsample_h2v1(&s0, &mut out) };
                assert_eq!(done, outputs / 16 * 16);
                for x in 0..done {
                    let expected = ((u16::from(s0[2 * x]) + u16::from(s0[2 * x + 1]) + (x & 1) as u16) >> 1) as u8;
                    assert_eq!(out[x], expected, "h2v1 {outputs} outputs, x {x}");
                }
                // SAFETY: AVX2 was detected above.
                #[expect(unsafe_code)]
                let done = unsafe { crate::codecs::jpeg::simd_x86::downsample_h2v2(&s0, &s1, &mut out) };
                assert_eq!(done, outputs / 16 * 16);
                for x in 0..done {
                    let sum = u16::from(s0[2 * x])
                        + u16::from(s0[2 * x + 1])
                        + u16::from(s1[2 * x])
                        + u16::from(s1[2 * x + 1]);
                    assert_eq!(
                        out[x],
                        ((sum + 1 + (x & 1) as u16) >> 2) as u8,
                        "h2v2 {outputs} outputs, x {x}"
                    );
                }
            }
        }
    }

    #[test]
    fn threaded_restart_encoder_writes_the_serial_bytes() {
        for (w, h, color, sub) in [
            (700u32, 640u32, ColorType::Rgb, Subsampling::S420),
            (651, 530, ColorType::Rgb, Subsampling::S444),
            (640, 600, ColorType::Gray, Subsampling::S420),
            (333, 777, ColorType::Rgba, Subsampling::S422),
        ] {
            let image = Image::from_u8(w, h, color, noise(w as usize * h as usize * color.channels(), w ^ h)).unwrap();
            for interval in [1u16, 7, 44, 100, 1000] {
                let serial = encode_restart(&image, 80, sub, interval, false).unwrap();
                for threads in [2, 3, 8] {
                    let threaded = encode_restart_threaded(&image, 80, sub, interval, false, threads).unwrap();
                    assert!(
                        serial == threaded,
                        "{w}x{h} {color:?} {sub:?} interval {interval} {threads} threads"
                    );
                }
            }
        }
    }
}
