//! ASTC (Adaptive Scalable Texture Compression, Khronos Data Format Specification chapter 23) 2D blocks in the LDR
//! profile, decoded to 8-bit RGBA as the top 8 bits of the 16-bit interpolation (linear or sRGB endpoint expansion),
//! and the `.astc` file of ARM's astcenc (16-byte header, blocks in row-major order). Blocks the LDR profile does not
//! allow (reserved modes, too many weights or colour values) decode to the error colour, magenta, as do the texels of
//! partitions with HDR endpoints. The HDR profile (`decode_float`, KTX HDR formats) gives half-float values, NaN for
//! illegal blocks and for negative void-extent colours, as astcenc does.

use imagia::{ColorType, CustomInfo, FloatImage, Image, Result};

use crate::Options;
#[cfg(feature = "astc")]
use crate::support::{corrupt, unsupported};

#[cfg(feature = "astc")]
#[cfg(feature = "astc")]
pub mod enc;
pub use enc::encode;

#[cfg(feature = "astc")]
const CODEC: &str = "astc";
#[cfg(feature = "astc")]
pub(crate) const MAGIC: [u8; 4] = [0x13, 0xAB, 0xA1, 0x5C];
const ERROR: [u8; 4] = [255, 0, 255, 255];

/// An integer sequence encoding range: `bits` plain bits per value plus an optional trit or quint.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Packing {
    Bits,
    Trit,
    Quint,
}

#[derive(Clone, Copy, Debug)]
struct Range {
    bits: u32,
    packing: Packing,
}

const RANGES: [Range; 21] = {
    const fn r(bits: u32, packing: Packing) -> Range {
        Range { bits, packing }
    }
    use Packing::{Bits, Quint, Trit};
    [
        r(1, Bits),
        r(0, Trit),
        r(2, Bits),
        r(0, Quint),
        r(1, Trit),
        r(3, Bits),
        r(1, Quint),
        r(2, Trit),
        r(4, Bits),
        r(2, Quint),
        r(3, Trit),
        r(5, Bits),
        r(3, Quint),
        r(4, Trit),
        r(6, Bits),
        r(4, Quint),
        r(5, Trit),
        r(7, Bits),
        r(5, Quint),
        r(6, Trit),
        r(8, Bits),
    ]
};

/// The lowest colour range a valid block may use (0..5).
const MIN_COLOUR_RANGE: usize = 4;

impl Range {
    fn stream_bits(self, count: u32) -> u32 {
        count * self.bits
            + match self.packing {
                Packing::Bits => 0,
                Packing::Trit => (8 * count).div_ceil(5),
                Packing::Quint => (7 * count).div_ceil(3),
            }
    }
}

/// Reads `n` bits from position `at` of a 128-bit block, zero beyond `end` (the end of an integer sequence; bits of a
/// last partial trit or quint group past it count as zero even where the block has unused bits there).
fn bits(block: u128, at: u32, n: u32, end: u32) -> u32 {
    if n == 0 || at >= end {
        return 0;
    }
    let n = n.min(end - at);
    ((block >> at) & ((1u128 << n) - 1)) as u32
}

/// One decoded integer sequence value: the plain low bits and the trit or quint above them.
#[derive(Clone, Copy, Default)]
struct Value {
    low: u32,
    high: u32,
}

fn trits(t: u32) -> [u32; 5] {
    let bit = |v: u32, i: u32| (v >> i) & 1;
    let (c, t4, t3) = if (t >> 2) & 7 == 7 {
        (((t >> 5) & 7) << 2 | (t & 3), 2, 2)
    } else {
        let c = t & 0x1F;
        if (t >> 5) & 3 == 3 {
            (c, 2, bit(t, 7))
        } else {
            (c, bit(t, 7), (t >> 5) & 3)
        }
    };
    let (t2, t1, t0) = if c & 3 == 3 {
        (2, bit(c, 4), (bit(c, 3) << 1) | (bit(c, 2) & !bit(c, 3) & 1))
    } else if (c >> 2) & 3 == 3 {
        (2, 2, c & 3)
    } else {
        (bit(c, 4), (c >> 2) & 3, (bit(c, 1) << 1) | (bit(c, 0) & !bit(c, 1) & 1))
    };
    [t0, t1, t2, t3, t4]
}

fn quints(q: u32) -> [u32; 3] {
    let bit = |v: u32, i: u32| (v >> i) & 1;
    if (q >> 1) & 3 == 3 && (q >> 5).trailing_zeros() >= 2 {
        let q2 = (bit(q, 0) << 2) | ((bit(q, 4) & !bit(q, 0) & 1) << 1) | (bit(q, 3) & !bit(q, 0) & 1);
        return [4, 4, q2];
    }
    let (q2, c) = if (q >> 1) & 3 == 3 {
        (4, (((q >> 3) & 3) << 3) | ((!(q >> 5) & 3) << 1) | bit(q, 0))
    } else {
        ((q >> 5) & 3, q & 0x1F)
    };
    let (q1, q0) = if c & 7 == 5 {
        (4, (c >> 3) & 3)
    } else {
        ((c >> 3) & 3, c & 7)
    };
    [q0, q1, q2]
}

/// Decodes `count` values of `range` starting at bit `start` of `block`, reading no further than `end`.
fn integer_sequence(block: u128, start: u32, end: u32, count: usize, range: Range, out: &mut [Value]) {
    let b = range.bits;
    let mut at = start;
    let mut read = |n: u32| {
        let v = bits(block, at, n, end);
        at += n;
        v
    };
    match range.packing {
        Packing::Bits => {
            for value in out.iter_mut().take(count) {
                value.low = read(b);
            }
        }
        Packing::Trit => {
            for group in out[..count].chunks_mut(5) {
                let mut low = [0u32; 5];
                let mut t = 0;
                for (i, shift, n) in [(0, 0, 2), (1, 2, 2), (2, 4, 1), (3, 5, 2), (4, 7, 1)] {
                    low[i] = read(b);
                    t |= read(n) << shift;
                }
                let high = trits(t);
                for (i, value) in group.iter_mut().enumerate() {
                    *value = Value {
                        low: low[i],
                        high: high[i],
                    };
                }
            }
        }
        Packing::Quint => {
            for group in out[..count].chunks_mut(3) {
                let mut low = [0u32; 3];
                let mut q = 0;
                for (i, shift, n) in [(0, 0, 3), (1, 3, 2), (2, 5, 2)] {
                    low[i] = read(b);
                    q |= read(n) << shift;
                }
                let high = quints(q);
                for (i, value) in group.iter_mut().enumerate() {
                    *value = Value {
                        low: low[i],
                        high: high[i],
                    };
                }
            }
        }
    }
}

/// Replicates the `from` low bits of `v` up to `to` bits.
fn replicate(v: u32, from: u32, to: u32) -> u32 {
    let mut out = 0;
    let mut filled = 0;
    while filled < to {
        out = (out << from) | v;
        filled += from;
    }
    out >> (filled - to)
}

/// The `B` term of the trit/quint unquantisation: bits of `m` placed by a pattern (most significant first, `0` empty,
/// letters `a`.. the bits of `m` from the lowest up).
fn spread(m: u32, pattern: &[u8]) -> u32 {
    pattern.iter().fold(0, |acc, &p| {
        let bit = if p == b'0' { 0 } else { (m >> (p - b'a')) & 1 };
        (acc << 1) | bit
    })
}

fn unquantise_colour(v: Value, range: Range) -> u8 {
    let b = range.bits;
    if range.packing == Packing::Bits {
        return replicate(v.low, b, 8) as u8;
    }
    let a = if v.low & 1 == 1 { 0x1FF } else { 0 };
    let (pattern, c): (&[u8], u32) = match (range.packing, b) {
        (Packing::Trit, 1) => (b"000000000", 204),
        (Packing::Trit, 2) => (b"b000b0bb0", 93),
        (Packing::Trit, 3) => (b"cb000cbcb", 44),
        (Packing::Trit, 4) => (b"dcb000dcb", 22),
        (Packing::Trit, 5) => (b"edcb000ed", 11),
        (Packing::Trit, _) => (b"fedcb000f", 5),
        (_, 1) => (b"000000000", 113),
        (_, 2) => (b"b0000bb00", 54),
        (_, 3) => (b"cb0000cbc", 26),
        (_, 4) => (b"dcb0000dc", 13),
        (_, _) => (b"edcb0000e", 6),
    };
    let t = (v.high * c + spread(v.low, pattern)) ^ a;
    ((a & 0x80) | (t >> 2)) as u8
}

fn unquantise_weight(v: Value, range: Range) -> u32 {
    let b = range.bits;
    let w = match (range.packing, b) {
        (Packing::Bits, _) => replicate(v.low, b, 6),
        (Packing::Trit, 0) => [0, 32, 63][v.high as usize],
        (Packing::Quint, 0) => [0, 16, 32, 47, 63][v.high as usize],
        (packing, _) => {
            let a = if v.low & 1 == 1 { 0x7F } else { 0 };
            let (pattern, c): (&[u8], u32) = match (packing, b) {
                (Packing::Trit, 1) => (b"0000000", 50),
                (Packing::Trit, 2) => (b"b000b0b", 23),
                (Packing::Trit, _) => (b"cb000cb", 11),
                (_, 1) => (b"0000000", 28),
                (_, _) => (b"b0000b0", 13),
            };
            let t = (v.high * c + spread(v.low, pattern)) ^ a;
            (a & 0x20) | (t >> 2)
        }
    };
    if w > 32 { w + 1 } else { w }
}

fn hash52(mut p: u32) -> u32 {
    p ^= p >> 15;
    p = p.wrapping_sub(p << 17);
    p = p.wrapping_add(p << 7);
    p = p.wrapping_add(p << 4);
    p ^= p >> 5;
    p = p.wrapping_add(p << 16);
    p ^= p >> 7;
    p ^= p >> 3;
    p ^= p << 6;
    p ^= p >> 17;
    p
}

fn partition_of(seed: u32, x: u32, y: u32, partitions: u32, small: bool) -> usize {
    let (x, y) = if small { (x << 1, y << 1) } else { (x, y) };
    let seed = seed + (partitions - 1) * 1024;
    let rnum = hash52(seed);
    let mut s = [
        rnum & 0xF,
        (rnum >> 4) & 0xF,
        (rnum >> 8) & 0xF,
        (rnum >> 12) & 0xF,
        (rnum >> 16) & 0xF,
        (rnum >> 20) & 0xF,
        (rnum >> 24) & 0xF,
        (rnum >> 28) & 0xF,
        (rnum >> 18) & 0xF,
        (rnum >> 22) & 0xF,
        (rnum >> 26) & 0xF,
        rnum.rotate_left(2) & 0xF,
    ];
    for v in &mut s {
        *v *= *v;
    }
    let (sh1, sh2) = if seed & 1 == 1 {
        (if seed & 2 != 0 { 4 } else { 5 }, if partitions == 3 { 6 } else { 5 })
    } else {
        (if partitions == 3 { 6 } else { 5 }, if seed & 2 != 0 { 4 } else { 5 })
    };
    let sh3 = if seed & 0x10 != 0 { sh1 } else { sh2 };
    for (i, v) in s.iter_mut().enumerate() {
        *v >>= match i {
            0..8 if i % 2 == 0 => sh1,
            0..8 => sh2,
            _ => sh3,
        };
    }
    let a = (s[0] * x + s[1] * y + (rnum >> 14)) & 0x3F;
    let b = (s[2] * x + s[3] * y + (rnum >> 10)) & 0x3F;
    let c = if partitions < 3 {
        0
    } else {
        (s[4] * x + s[5] * y + (rnum >> 6)) & 0x3F
    };
    let d = if partitions < 4 {
        0
    } else {
        (s[6] * x + s[7] * y + (rnum >> 2)) & 0x3F
    };
    if a >= b && a >= c && a >= d {
        0
    } else if b >= c && b >= d {
        1
    } else if c >= d {
        2
    } else {
        3
    }
}

/// Moves the top bit of `b` into `a` and makes `a` a signed 6-bit offset.
fn bit_transfer_signed(a: &mut i32, b: &mut i32) {
    *b >>= 1;
    *b |= *a & 0x80;
    *a >>= 1;
    *a &= 0x3F;
    if *a & 0x20 != 0 {
        *a -= 0x40;
    }
}

fn blue_contract(r: i32, g: i32, b: i32, a: i32) -> [i32; 4] {
    [(r + b) >> 1, (g + b) >> 1, b, a]
}

/// The two RGBA endpoints of a partition: 8-bit values for LDR channels, 12-bit logarithmic values for HDR ones.
#[derive(Clone, Copy, Debug)]
struct Endpoints {
    ends: [[u16; 4]; 2],
    hdr: [bool; 4],
}

fn endpoints(mode: u32, v: &[u8]) -> Endpoints {
    let ints: [i32; 8] = std::array::from_fn(|i| v.get(i).map_or(0, |&x| i32::from(x)));
    let hdr12 = |c: i32| c.clamp(0, 0xFFF) as u16;
    let opaque = |rgb: [[i32; 3]; 2]| Endpoints {
        ends: rgb.map(|[r, g, b]| [hdr12(r), hdr12(g), hdr12(b), 0x780]),
        hdr: [true; 4],
    };
    match mode {
        2 | 3 => {
            let (y0, y1) = if mode == 2 {
                hdr_luminance_large(ints)
            } else {
                hdr_luminance_small(ints)
            };
            opaque([[y0; 3], [y1; 3]])
        }
        7 => opaque(hdr_rgb_scale(ints)),
        11 => opaque(hdr_rgb(ints)),
        14 | 15 => {
            let mut e = opaque(hdr_rgb(ints));
            if mode == 14 {
                e.ends[0][3] = ints[6] as u16;
                e.ends[1][3] = ints[7] as u16;
                e.hdr[3] = false;
            } else {
                let (a0, a1) = hdr_alpha(ints[6], ints[7]);
                e.ends[0][3] = a0;
                e.ends[1][3] = a1;
            }
            e
        }
        _ => Endpoints {
            ends: ldr_endpoints(mode, ints).map(|e| e.map(u16::from)),
            hdr: [false; 4],
        },
    }
}

fn hdr_luminance_large(v: [i32; 8]) -> (i32, i32) {
    if v[1] >= v[0] {
        (v[0] << 4, v[1] << 4)
    } else {
        ((v[1] << 4) + 8, (v[0] << 4) - 8)
    }
}

fn hdr_luminance_small(v: [i32; 8]) -> (i32, i32) {
    let (y0, d) = if v[0] & 0x80 != 0 {
        (((v[1] & 0xE0) << 4) | ((v[0] & 0x7F) << 2), (v[1] & 0x1F) << 2)
    } else {
        (((v[1] & 0xF0) << 4) | ((v[0] & 0x7F) << 1), (v[1] & 0x0F) << 1)
    };
    (y0, (y0 + d).min(0xFFF))
}

/// Sets bit `to` of `target` from `bit` when mode bit `mode` is in `mask`.
fn place(target: &mut i32, mode_bit: u32, mask: u32, bit: i32, to: u32) {
    if mode_bit & mask != 0 {
        *target |= bit << to;
    }
}

fn hdr_rgb_scale(v: [i32; 8]) -> [[i32; 3]; 2] {
    let mode_value = ((v[0] & 0xC0) >> 6) | ((v[1] & 0x80) >> 5) | ((v[2] & 0x80) >> 4);
    let (major, mode) = if mode_value & 0xC != 0xC {
        (mode_value >> 2, mode_value & 3)
    } else if mode_value != 0xF {
        (mode_value & 3, 4)
    } else {
        (0, 5)
    };
    let (mut red, mut green, mut blue, mut scale) = (v[0] & 0x3F, v[1] & 0x1F, v[2] & 0x1F, v[3] & 0x1F);
    let bit = |value: i32, i: u32| (value >> i) & 1;
    let (x0, x1, x2, x3) = (bit(v[1], 6), bit(v[1], 5), bit(v[2], 6), bit(v[2], 5));
    let (x4, x5, x6) = (bit(v[3], 7), bit(v[3], 6), bit(v[3], 5));
    let one_hot = 1u32 << mode;
    place(&mut green, one_hot, 0x30, x0, 6);
    place(&mut green, one_hot, 0x3A, x1, 5);
    place(&mut blue, one_hot, 0x30, x2, 6);
    place(&mut blue, one_hot, 0x3A, x3, 5);
    place(&mut scale, one_hot, 0x3D, x6, 5);
    place(&mut scale, one_hot, 0x2D, x5, 6);
    place(&mut scale, one_hot, 0x04, x4, 7);
    place(&mut red, one_hot, 0x3B, x4, 6);
    place(&mut red, one_hot, 0x04, x3, 6);
    place(&mut red, one_hot, 0x10, x5, 7);
    place(&mut red, one_hot, 0x0F, x2, 7);
    place(&mut red, one_hot, 0x05, x1, 8);
    place(&mut red, one_hot, 0x0A, x0, 8);
    place(&mut red, one_hot, 0x05, x0, 9);
    place(&mut red, one_hot, 0x02, x6, 9);
    place(&mut red, one_hot, 0x01, x3, 10);
    place(&mut red, one_hot, 0x02, x5, 10);
    let shift = [1, 1, 2, 3, 4, 5][mode as usize];
    red <<= shift;
    green <<= shift;
    blue <<= shift;
    scale <<= shift;
    if mode != 5 {
        green = red - green;
        blue = red - blue;
    }
    let mut e1 = [red, green, blue];
    if major > 0 {
        e1.swap(0, major as usize);
    }
    [e1.map(|c| c - scale), e1]
}

fn hdr_rgb(v: [i32; 8]) -> [[i32; 3]; 2] {
    let major = ((v[4] & 0x80) >> 7) | ((v[5] & 0x80) >> 6);
    if major == 3 {
        return [
            [v[0] << 4, v[2] << 4, (v[4] & 0x7F) << 5],
            [v[1] << 4, v[3] << 4, (v[5] & 0x7F) << 5],
        ];
    }
    let mode = (((v[1] & 0x80) >> 7) | ((v[2] & 0x80) >> 6) | ((v[3] & 0x80) >> 5)) as u32;
    let mut a = v[0] | ((v[1] & 0x40) << 2);
    let (mut b0, mut b1, mut c) = (v[2] & 0x3F, v[3] & 0x3F, v[1] & 0x3F);
    let (mut d0, mut d1) = (v[4] & 0x7F, v[5] & 0x7F);
    let bit = |value: i32, i: u32| (value >> i) & 1;
    let (x0, x1, x2, x3, x4, x5) = (
        bit(v[2], 6),
        bit(v[3], 6),
        bit(v[4], 6),
        bit(v[5], 6),
        bit(v[4], 5),
        bit(v[5], 5),
    );
    let one_hot = 1u32 << mode;
    place(&mut a, one_hot, 0xA4, x0, 9);
    place(&mut a, one_hot, 0x08, x2, 9);
    place(&mut a, one_hot, 0x50, x4, 9);
    place(&mut a, one_hot, 0x50, x5, 10);
    place(&mut a, one_hot, 0xA0, x1, 10);
    place(&mut a, one_hot, 0xC0, x2, 11);
    place(&mut c, one_hot, 0x04, x1, 6);
    place(&mut c, one_hot, 0xE8, x3, 6);
    place(&mut c, one_hot, 0x20, x2, 7);
    place(&mut b0, one_hot, 0x5B, x0, 6);
    place(&mut b1, one_hot, 0x5B, x1, 6);
    place(&mut b0, one_hot, 0x12, x2, 7);
    place(&mut b1, one_hot, 0x12, x3, 7);
    let d_bits = [7, 6, 7, 6, 5, 6, 5, 6][mode as usize];
    let sign_extend = |d: i32| {
        let d = d & ((1 << d_bits) - 1);
        (d << (32 - d_bits)) >> (32 - d_bits)
    };
    d0 = sign_extend(d0);
    d1 = sign_extend(d1);
    let shift = (mode >> 1) ^ 3;
    a <<= shift;
    b0 <<= shift;
    b1 <<= shift;
    c <<= shift;
    d0 <<= shift;
    d1 <<= shift;
    let mut e1 = [a, a - b0, a - b1];
    let mut e0 = [a - c, a - b0 - c - d0, a - b1 - c - d1];
    if major > 0 {
        e1.swap(0, major as usize);
        e0.swap(0, major as usize);
    }
    [e0, e1]
}

fn hdr_alpha(v6: i32, v7: i32) -> (u16, u16) {
    let selector = ((v6 >> 7) & 1) | ((v7 >> 6) & 2);
    let (mut a0, mut a1) = (v6 & 0x7F, v7 & 0x7F);
    if selector == 3 {
        return ((a0 << 5) as u16, (a1 << 5) as u16);
    }
    a0 |= (a1 << (selector + 1)) & 0x780;
    a1 &= 0x3F >> selector;
    a1 ^= 32 >> selector;
    a1 -= 32 >> selector;
    a0 <<= 4 - selector;
    a1 <<= 4 - selector;
    a1 += a0;
    (a0 as u16, a1.clamp(0, 0xFFF) as u16)
}

/// The two RGBA endpoints of an LDR colour endpoint mode.
fn ldr_endpoints(mode: u32, mut v: [i32; 8]) -> [[u8; 4]; 2] {
    let (e0, e1) = match mode {
        0 => ([v[0], v[0], v[0], 255], [v[1], v[1], v[1], 255]),
        1 => {
            let l0 = (v[0] >> 2) | (v[1] & 0xC0);
            let l1 = (l0 + (v[1] & 0x3F)).min(255);
            ([l0, l0, l0, 255], [l1, l1, l1, 255])
        }
        4 => ([v[0], v[0], v[0], v[2]], [v[1], v[1], v[1], v[3]]),
        5 => {
            let [v0, v1, v2, v3, ..] = &mut v;
            bit_transfer_signed(v1, v0);
            bit_transfer_signed(v3, v2);
            let l = *v0 + *v1;
            ([*v0, *v0, *v0, *v2], [l, l, l, *v2 + *v3])
        }
        6 => (
            [(v[0] * v[3]) >> 8, (v[1] * v[3]) >> 8, (v[2] * v[3]) >> 8, 255],
            [v[0], v[1], v[2], 255],
        ),
        8 | 12 => {
            let alpha = mode == 12;
            let (a0, a1) = if alpha { (v[6], v[7]) } else { (255, 255) };
            if v[1] + v[3] + v[5] >= v[0] + v[2] + v[4] {
                ([v[0], v[2], v[4], a0], [v[1], v[3], v[5], a1])
            } else {
                (blue_contract(v[1], v[3], v[5], a1), blue_contract(v[0], v[2], v[4], a0))
            }
        }
        9 | 13 => {
            let alpha = mode == 13;
            for pair in 0..if alpha { 4 } else { 3 } {
                let (low, high) = v.split_at_mut(2 * pair + 1);
                bit_transfer_signed(&mut high[0], &mut low[2 * pair]);
            }
            let (a0, a1) = if alpha { (v[6], v[6] + v[7]) } else { (255, 255) };
            if v[1] + v[3] + v[5] >= 0 {
                ([v[0], v[2], v[4], a0], [v[0] + v[1], v[2] + v[3], v[4] + v[5], a1])
            } else {
                (
                    blue_contract(v[0] + v[1], v[2] + v[3], v[4] + v[5], a1),
                    blue_contract(v[0], v[2], v[4], a0),
                )
            }
        }
        _ => (
            [(v[0] * v[3]) >> 8, (v[1] * v[3]) >> 8, (v[2] * v[3]) >> 8, v[4]],
            [v[0], v[1], v[2], v[5]],
        ),
    };
    let clamp = |e: [i32; 4]| e.map(|c| c.clamp(0, 255) as u8);
    [clamp(e0), clamp(e1)]
}

/// Weight grid size, weight range, dual plane flag of an 11-bit block mode; `None` for reserved modes.
fn block_mode(mode: u32) -> Option<(u32, u32, usize, bool)> {
    let bit = |i: u32| (mode >> i) & 1;
    let (a, b) = ((mode >> 5) & 3, (mode >> 7) & 3);
    let (w, h, r, high, dual) = if mode & 3 != 0 {
        let r = bit(4) | (mode & 3) << 1;
        let (w, h) = match (mode >> 2) & 3 {
            0 => (b + 4, a + 2),
            1 => (b + 8, a + 2),
            2 => (a + 2, b + 8),
            _ if bit(8) == 0 => (a + 2, (b & 1) + 6),
            _ => ((b & 1) + 2, a + 2),
        };
        (w, h, r, bit(9), bit(10) == 1)
    } else {
        if mode.trailing_zeros() >= 4 {
            return None;
        }
        let r = bit(4) | ((mode >> 2) & 3) << 1;
        match (mode >> 7) & 3 {
            0 => (12, a + 2, r, bit(9), bit(10) == 1),
            1 => (a + 2, 12, r, bit(9), bit(10) == 1),
            2 => (a + 6, ((mode >> 9) & 3) + 6, r, 0, false),
            _ => match a {
                0 => (6, 10, r, bit(9), bit(10) == 1),
                1 => (10, 6, r, bit(9), bit(10) == 1),
                _ => return None,
            },
        }
    };
    Some((w, h, (r as usize - 2) + 6 * high as usize, dual))
}

/// The decode profile: LDR (endpoints expanded linearly or for sRGB, HDR content is an error) or HDR.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Profile {
    Ldr,
    LdrSrgb,
    Hdr,
}

/// Block footprint and decode profile of an ASTC texture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Footprint {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) profile: Profile,
}

/// One decoded channel: a 16-bit LDR interpolation result or half-float bits from HDR endpoints.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sample {
    Unorm(u16),
    Half(u16),
}

/// One decoded texel: RGBA, or the error colour of an illegal block or of HDR content in the LDR profile.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Texel {
    Error,
    Rgba([Sample; 4]),
}

/// The 12-bit-mantissa logarithmic value of an HDR interpolation as half-float bits.
fn lns_to_half(c: u32) -> u16 {
    let (e, m) = (c >> 11, c & 0x7FF);
    let mt = if m < 512 {
        3 * m
    } else if m >= 1536 {
        5 * m - 2048
    } else {
        4 * m - 512
    };
    ((e << 10) + (mt >> 3)).min(0x7BFF) as u16
}

fn unorm16_to_half(v: u16) -> u16 {
    if v == 0xFFFF {
        return 0x3C00;
    }
    if v < 4 {
        return v << 8;
    }
    let lz = v.leading_zeros();
    let shifted = (u32::from(v) << (lz + 1)) & 0xFFFF;
    ((shifted >> 6) | ((14 - lz) << 10)) as u16
}

fn half_to_f32(h: u16) -> f32 {
    let sign = if h >> 15 == 1 { -1.0 } else { 1.0 };
    let (exp, mant) = (i32::from((h >> 10) & 31), f32::from(h & 0x3FF));
    match exp {
        0 => sign * mant * 2f32.powi(-24),
        31 if mant == 0.0 => sign * f32::INFINITY,
        31 => f32::NAN,
        _ => sign * (1.0 + mant / 1024.0) * 2f32.powi(exp - 15),
    }
}

/// Decodes one 16-byte block into `width * height` texels in row-major order.
fn decode_block(data: &[u8], footprint: Footprint, out: &mut [Texel]) {
    let (bw, bh) = (footprint.width, footprint.height);
    let texels = (bw * bh) as usize;
    let hdr_profile = footprint.profile == Profile::Hdr;
    let fail = |out: &mut [Texel]| out[..texels].fill(Texel::Error);
    let block = u128::from_le_bytes(data[..16].try_into().expect("16-byte block"));
    let mode = (block & 0x7FF) as u32;
    if mode & 0x1FF == 0x1FC {
        let hdr = mode & 0x200 != 0;
        let extent = |at: u32| bits(block, at, 13, 128);
        let all_ones = (0..4).all(|i| extent(12 + 13 * i) == 0x1FFF);
        let valid = all_ones || (extent(12) < extent(25) && extent(38) < extent(51));
        if (hdr && !hdr_profile) || !valid || (mode >> 10) & 1 == 0 || bits(block, 11, 1, 128) == 0 {
            return fail(out);
        }
        let colour = std::array::from_fn(|i| {
            let v = bits(block, 64 + 16 * i as u32, 16, 128) as u16;
            match (hdr, v >> 15) {
                (true, 1) => Sample::Half(0x7FFF),
                (true, _) => Sample::Half(v),
                (false, _) => Sample::Unorm(v),
            }
        });
        return out[..texels].fill(Texel::Rgba(colour));
    }
    let Some((gw, gh, weight_range, dual)) = block_mode(mode) else {
        return fail(out);
    };
    let planes = if dual { 2 } else { 1 };
    let weight_count = gw * gh * planes;
    let weight_range = RANGES[weight_range];
    let weight_bits = weight_range.stream_bits(weight_count);
    let partitions = bits(block, 11, 2, 128) + 1;
    if gw > bw || gh > bh || weight_count > 64 || !(24..=96).contains(&weight_bits) || (dual && partitions == 4) {
        return fail(out);
    }
    let mut below_weights = 128 - weight_bits;
    let mut modes = [0u32; 4];
    let colour_start = if partitions == 1 {
        modes[0] = bits(block, 13, 4, 128);
        17
    } else {
        let selector = bits(block, 23, 6, 128);
        if selector.trailing_zeros() >= 2 {
            modes.fill(selector >> 2);
        } else {
            let extra = 3 * partitions - 4;
            below_weights -= extra;
            let combined = (selector | bits(block, below_weights, extra, 128) << 6) >> 2;
            let class = (selector & 3) - 1;
            for (i, m) in modes.iter_mut().enumerate().take(partitions as usize) {
                let i = i as u32;
                *m = ((class + ((combined >> i) & 1)) << 2) | ((combined >> (partitions + 2 * i)) & 3);
            }
        }
        29
    };
    let plane2_channel = if dual {
        below_weights -= 2;
        Some(bits(block, below_weights, 2, 128) as usize)
    } else {
        None
    };
    let value_count: u32 = modes[..partitions as usize].iter().map(|m| ((m >> 2) + 1) * 2).sum();
    if value_count > 18 || below_weights < colour_start {
        return fail(out);
    }
    let colour_bits = below_weights - colour_start;
    let Some(colour_range) = (MIN_COLOUR_RANGE..RANGES.len())
        .rev()
        .find(|&r| RANGES[r].stream_bits(value_count) <= colour_bits)
    else {
        return fail(out);
    };
    let mut values = [Value::default(); 18];
    integer_sequence(
        block,
        colour_start,
        colour_start + RANGES[colour_range].stream_bits(value_count),
        value_count as usize,
        RANGES[colour_range],
        &mut values,
    );
    let mut ends = [Endpoints {
        ends: [[0; 4]; 2],
        hdr: [false; 4],
    }; 4];
    let mut at = 0;
    for (p, &m) in modes[..partitions as usize].iter().enumerate() {
        let n = (((m >> 2) + 1) * 2) as usize;
        let v: [u8; 8] = std::array::from_fn(|i| {
            if i < n {
                unquantise_colour(values[at + i], RANGES[colour_range])
            } else {
                0
            }
        });
        at += n;
        ends[p] = endpoints(m, &v[..n]);
    }
    let mut raw = [Value::default(); 64];
    integer_sequence(
        block.reverse_bits(),
        0,
        weight_bits,
        weight_count as usize,
        weight_range,
        &mut raw,
    );
    let grid: [u32; 64] = std::array::from_fn(|i| unquantise_weight(raw[i], weight_range));
    let partition_seed = bits(block, 13, 10, 128);
    let small = texels < 31;
    let ds = (1024 + bw / 2) / (bw - 1);
    let dt = (1024 + bh / 2) / (bh - 1);
    let weight_at = |index: usize, plane: usize| grid.get(index * planes as usize + plane).copied().unwrap_or(0);
    for y in 0..bh {
        for x in 0..bw {
            let gs = (ds * x * (gw - 1) + 32) >> 6;
            let gt = (dt * y * (gh - 1) + 32) >> 6;
            let (js, fs, jt, ft) = (gs >> 4, gs & 0xF, gt >> 4, gt & 0xF);
            let w11 = (fs * ft + 8) >> 4;
            let (w10, w01) = (ft - w11, fs - w11);
            let w00 = 16 + w11 - fs - ft;
            let v0 = (js + jt * gw) as usize;
            let gw = gw as usize;
            let infill = |plane: usize| {
                (weight_at(v0, plane) * w00
                    + weight_at(v0 + 1, plane) * w01
                    + weight_at(v0 + gw, plane) * w10
                    + weight_at(v0 + gw + 1, plane) * w11
                    + 8)
                    >> 4
            };
            let (first, second) = (infill(0), if dual { infill(1) } else { 0 });
            let p = if partitions > 1 {
                partition_of(partition_seed, x, y, partitions, small)
            } else {
                0
            };
            let e = ends[p];
            if !hdr_profile && e.hdr.contains(&true) {
                out[(y * bw + x) as usize] = Texel::Error;
                continue;
            }
            let samples = std::array::from_fn(|c| {
                let w = if plane2_channel == Some(c) { second } else { first };
                let [e0, e1] = [e.ends[0][c], e.ends[1][c]].map(u32::from);
                let lerp = |a: u32, b: u32| (a * (64 - w) + b * w + 32) >> 6;
                if e.hdr[c] {
                    Sample::Half(lns_to_half(lerp(e0 << 4, e1 << 4)))
                } else if footprint.profile == Profile::LdrSrgb {
                    Sample::Unorm(lerp((e0 << 8) | 0x80, (e1 << 8) | 0x80) as u16)
                } else {
                    Sample::Unorm(lerp(e0 * 257, e1 * 257) as u16)
                }
            });
            out[(y * bw + x) as usize] = Texel::Rgba(samples);
        }
    }
}

/// Decodes `w` x `h` texels of 16-byte ASTC blocks in row-major order into four samples each through `convert`.
fn decode_grid<T: Copy + Default + Send>(
    codec: &'static str,
    footprint: Footprint,
    data: &[u8],
    (w, h): (usize, usize),
    threads: usize,
    convert: impl Fn(Texel) -> [T; 4] + Sync,
) -> Result<Vec<T>> {
    let (bw, bh) = (footprint.width as usize, footprint.height as usize);
    let blocks_x = w.div_ceil(bw);
    let size = blocks_x
        .checked_mul(h.div_ceil(bh))
        .and_then(|n| n.checked_mul(16))
        .ok_or_else(|| corrupt(codec, "block data size overflow"))?;
    let blocks = data.get(..size).ok_or_else(|| corrupt(codec, "truncated block data"))?;
    let mut out = vec![T::default(); w * h * 4];
    let threads = if w * h >= crate::threads::MIN_PARALLEL_BYTES / 16 {
        threads
    } else {
        1
    };
    crate::threads::for_each_chunk_mut(&mut out, bh * w * 4, threads, |by, rows| {
        let height = rows.len() / (w * 4);
        let mut texels = [Texel::Error; 144];
        for bx in 0..blocks_x {
            decode_block(&blocks[(by * blocks_x + bx) * 16..][..16], footprint, &mut texels);
            for y in 0..height {
                for x in 0..bw.min(w - bx * bw) {
                    let at = (y * w + bx * bw + x) * 4;
                    rows[at..at + 4].copy_from_slice(&convert(texels[y * bw + x]));
                }
            }
        }
    });
    Ok(out)
}

/// 8-bit RGBA: the top 8 bits of LDR samples (HDR samples, only possible in the HDR profile, clamped to 0..1).
pub(crate) fn decode_blocks(
    codec: &'static str,
    footprint: Footprint,
    data: &[u8],
    w: usize,
    h: usize,
    threads: usize,
) -> Result<Image> {
    let rgba = decode_grid(codec, footprint, data, (w, h), threads, |texel| match texel {
        Texel::Error => ERROR,
        Texel::Rgba(samples) => samples.map(|s| match s {
            Sample::Unorm(v) => (v >> 8) as u8,
            Sample::Half(v) => (half_to_f32(v).clamp(0.0, 1.0) * 255.0).round() as u8,
        }),
    })?;
    Image::from_u8(w as u32, h as u32, ColorType::Rgba, rgba)
}

/// Float RGBA in the HDR profile: half floats as they are, LDR samples through the specification's unorm16 to
/// half conversion, illegal blocks as NaN (astcenc's all-ones half pattern).
pub(crate) fn decode_blocks_float(
    codec: &'static str,
    footprint: Footprint,
    data: &[u8],
    w: usize,
    h: usize,
    threads: usize,
) -> Result<FloatImage> {
    let footprint = Footprint {
        profile: Profile::Hdr,
        ..footprint
    };
    let rgba = decode_grid(codec, footprint, data, (w, h), threads, |texel| match texel {
        Texel::Error => [f32::NAN; 4],
        Texel::Rgba(samples) => samples.map(|s| match s {
            Sample::Unorm(v) => half_to_f32(unorm16_to_half(v)),
            Sample::Half(v) => half_to_f32(v),
        }),
    })?;
    FloatImage::new(w as u32, h as u32, ColorType::Rgba, rgba)
}

/// The 2D block footprints in the order of the GL and Vulkan format lists (0 = 4x4 .. 13 = 12x12).
pub(super) const SIZES: [(u32, u32); 14] = [
    (4, 4),
    (5, 4),
    (5, 5),
    (6, 5),
    (6, 6),
    (8, 5),
    (8, 6),
    (8, 8),
    (10, 5),
    (10, 6),
    (10, 8),
    (10, 10),
    (12, 10),
    (12, 12),
];

#[cfg(feature = "ktx")]
pub(super) fn footprint_of(index: u32, profile: Profile) -> Option<Footprint> {
    let &(width, height) = SIZES.get(index as usize)?;
    Some(Footprint { width, height, profile })
}

/// The block footprint and size of an astcenc `.astc` file: magic, block width, height and depth, then 24-bit image
/// width, height and depth.
#[cfg(feature = "astc")]
fn header(bytes: &[u8], options: &Options, profile: Profile) -> Result<(Footprint, usize, usize)> {
    if bytes.len() < 16 || bytes[..4] != MAGIC {
        return Err(corrupt(CODEC, "bad magic or truncated header"));
    }
    let (bw, bh, bd) = (u32::from(bytes[4]), u32::from(bytes[5]), bytes[6]);
    let size = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], 0]);
    let (w, h) = (size(7), size(10));
    if bd > 1 {
        return Err(unsupported(CODEC, "3D block footprints"));
    }
    if !SIZES.contains(&(bw, bh)) {
        return Err(unsupported(CODEC, format!("block footprint {bw}x{bh}")));
    }
    if w == 0 || h == 0 {
        return Err(corrupt(CODEC, "zero width or height"));
    }
    options
        .limits
        .check(w, h, 4, if profile == Profile::Hdr { 4 } else { 1 })?;
    let footprint = Footprint {
        width: bw,
        height: bh,
        profile,
    };
    Ok((footprint, w as usize, h as usize))
}

/// Size and layout of the picture [`decode`] returns: RGBA, 8 bits.
#[cfg(feature = "astc")]
pub fn info(bytes: &[u8], options: &Options) -> Result<CustomInfo> {
    let (_, w, h) = header(bytes, options, Profile::Ldr)?;
    Ok(CustomInfo {
        width: w as u32,
        height: h as u32,
        bits: 8,
        channels: 4,
    })
}

/// The LDR profile decode (`astcenc -dl`).
#[cfg(feature = "astc")]
pub fn decode(bytes: &[u8], options: &Options) -> Result<Image> {
    let (footprint, w, h) = header(bytes, options, Profile::Ldr)?;
    decode_blocks(CODEC, footprint, &bytes[16..], w, h, options.threads)
}

/// The HDR profile decode (`astcenc -dh`).
#[cfg(feature = "astc")]
pub fn decode_float(bytes: &[u8], options: &Options) -> Result<FloatImage> {
    let (footprint, w, h) = header(bytes, options, Profile::Hdr)?;
    decode_blocks_float(CODEC, footprint, &bytes[16..], w, h, options.threads)
}
