//! Decoder-only tier-1 for the styles without selective bypass and vertically causal contexts. One flag word per sample
//! carries the significance and signs of the neighbours, so the contexts are table lookups; the result equals
//! `t1::decode_block_half` (tested against it).

use super::{
    mq::{ContextStates, Decoder, Encoder, RUN_CONTEXT, UNIFORM_CONTEXT},
    t1::{Orientation, STYLE_RESET, STYLE_SEGMENTATION, segment_of, sign_context, zero_coding_context},
};
use crate::{prelude::*, sync::OnceLock};

const NEIGHBOURS: u32 = 0xFF;
const N: u32 = 1;
const S: u32 = 2;
const W: u32 = 4;
const E: u32 = 8;
const NW: u32 = 16;
const NE: u32 = 32;
const SW: u32 = 64;
const SE: u32 = 128;
const SIGNS_SHIFT: u32 = 8;
const SIG: u32 = 1 << 12;
const VISITED: u32 = 1 << 13;
const REFINED: u32 = 1 << 14;
const NEG: u32 = 1 << 15;

struct Tables {
    zero: [u8; 256],
    sign: [(u8, u8); 256],
}

fn build_tables(orientation: Orientation) -> Tables {
    let zero = core::array::from_fn(|n| {
        let bit = |m: u32| u8::from(n as u32 & m != 0);
        let h = bit(W) + bit(E);
        let v = bit(N) + bit(S);
        let d = bit(NW) + bit(NE) + bit(SW) + bit(SE);
        zero_coding_context(orientation, h, v, d) as u8
    });
    let sign = core::array::from_fn(|i| {
        let contribution = |sig: usize| -> i32 {
            if i & (1 << sig) == 0 {
                0
            } else if i & (1 << (sig + 4)) != 0 {
                -1
            } else {
                1
            }
        };
        let h = (contribution(2) + contribution(3)).clamp(-1, 1);
        let v = (contribution(0) + contribution(1)).clamp(-1, 1);
        let (cx, xor) = sign_context(h, v);
        (cx as u8, xor)
    });
    Tables { zero, sign }
}

fn tables(orientation: Orientation) -> &'static Tables {
    static ALL: OnceLock<[Tables; 4]> = OnceLock::new();
    &ALL.get_or_init(|| [Orientation::Ll, Orientation::Hl, Orientation::Lh, Orientation::Hh].map(build_tables))
        [orientation as usize]
}

crate::sync::local_static! {
    static FLAGS_POOL: core::cell::RefCell<Vec<u32>> = core::cell::RefCell::new(Vec::new());
}

fn take_flags(len: usize) -> Vec<u32> {
    let mut v = FLAGS_POOL.with(|p| core::mem::take(&mut *p.borrow_mut()));
    v.clear();
    v.resize(len, 0);
    v
}

struct Fast<'a> {
    w: usize,
    h: usize,
    stride: usize,
    flags: Vec<u32>,
    values: Vec<i32>,
    tables: &'static Tables,
    states: ContextStates,
    mq: Decoder<'a>,
}

impl Fast<'_> {
    #[inline(always)]
    fn become_significant(&mut self, c: usize, i: usize, plane: u32) {
        let f = self.flags[c];
        let (cx, xor) = self.tables.sign[((f & 0xF) | ((f >> 4) & 0xF0)) as usize];
        let negative = u32::from(self.mq.decode(&mut self.states, usize::from(cx)) ^ xor);
        let st = self.stride;
        let neg = negative << SIGNS_SHIFT;
        let fl = &mut self.flags;
        let up = &mut fl[c - st - 1..c - st + 2];
        up[0] |= SE;
        up[1] |= S | (neg << 1);
        up[2] |= SW;
        let mid = &mut fl[c - 1..c + 2];
        mid[0] |= E | (neg << 3);
        mid[1] |= SIG | (negative << 15);
        mid[2] |= W | (neg << 2);
        let down = &mut fl[c + st - 1..c + st + 2];
        down[0] |= NE;
        down[1] |= N | neg;
        down[2] |= NW;
        self.values[i] = 3 << plane;
    }

    fn significance_pass(&mut self, plane: u32) {
        let (w, h, st) = (self.w, self.h, self.stride);
        for y0 in (0..h).step_by(4) {
            let rows = (h - y0).min(4);
            for x in 0..w {
                let mut c = (y0 + 1) * st + x + 1;
                let mut i = y0 * w + x;
                if rows == 4
                    && (self.flags[c] | self.flags[c + st] | self.flags[c + 2 * st] | self.flags[c + 3 * st])
                        & NEIGHBOURS
                        == 0
                {
                    continue;
                }
                for _ in 0..rows {
                    let f = self.flags[c];
                    if f & SIG == 0 && f & NEIGHBOURS != 0 {
                        let cx = usize::from(self.tables.zero[(f & NEIGHBOURS) as usize]);
                        self.flags[c] = f | VISITED;
                        if self.mq.decode(&mut self.states, cx) == 1 {
                            self.become_significant(c, i, plane);
                        }
                    }
                    c += st;
                    i += w;
                }
            }
        }
    }

    fn refinement_pass(&mut self, plane: u32) {
        let (w, h, st) = (self.w, self.h, self.stride);
        let half = 1i32 << plane;
        for y0 in (0..h).step_by(4) {
            let rows = (h - y0).min(4);
            for x in 0..w {
                let mut c = (y0 + 1) * st + x + 1;
                let mut i = y0 * w + x;
                if rows == 4
                    && (self.flags[c] | self.flags[c + st] | self.flags[c + 2 * st] | self.flags[c + 3 * st]) & SIG == 0
                {
                    continue;
                }
                for _ in 0..rows {
                    let f = self.flags[c];
                    if f & (SIG | VISITED) == SIG {
                        let cx = if f & REFINED != 0 {
                            16
                        } else if f & NEIGHBOURS != 0 {
                            15
                        } else {
                            14
                        };
                        let bit = self.mq.decode(&mut self.states, cx);
                        let v = &mut self.values[i];
                        *v = if bit == 1 {
                            v.wrapping_add(half)
                        } else {
                            v.wrapping_sub(half)
                        };
                        self.flags[c] = f | REFINED;
                    }
                    c += st;
                    i += w;
                }
            }
        }
    }

    fn cleanup_pass(&mut self, plane: u32) {
        let (w, h, st) = (self.w, self.h, self.stride);
        for y0 in (0..h).step_by(4) {
            let rows = (h - y0).min(4);
            for x in 0..w {
                let c0 = (y0 + 1) * st + x + 1;
                let i0 = y0 * w + x;
                let mut start = 0;
                if rows == 4 {
                    let any = self.flags[c0] | self.flags[c0 + st] | self.flags[c0 + 2 * st] | self.flags[c0 + 3 * st];
                    if any & (NEIGHBOURS | SIG | VISITED) == 0 {
                        if self.mq.decode(&mut self.states, RUN_CONTEXT) == 0 {
                            continue;
                        }
                        let high = self.mq.decode(&mut self.states, UNIFORM_CONTEXT);
                        let low = self.mq.decode(&mut self.states, UNIFORM_CONTEXT);
                        let at = usize::from(high << 1 | low);
                        self.become_significant(c0 + at * st, i0 + at * w, plane);
                        start = at + 1;
                    }
                }
                let mut c = c0 + start * st;
                let mut i = i0 + start * w;
                for _ in start..rows {
                    let f = self.flags[c];
                    if f & (SIG | VISITED) != 0 {
                        self.flags[c] = f & !VISITED;
                    } else {
                        let cx = usize::from(self.tables.zero[(f & NEIGHBOURS) as usize]);
                        if self.mq.decode(&mut self.states, cx) == 1 {
                            self.become_significant(c, i, plane);
                        }
                    }
                    c += st;
                    i += w;
                }
            }
        }
    }
}

/// Same result as `t1::decode_block_half` for styles without bypass and causal contexts.
pub(super) fn decode_block_half(
    segments: &[&[u8]],
    w: usize,
    h: usize,
    orientation: Orientation,
    style: u8,
    numbps: u32,
    passes: u32,
) -> Vec<i32> {
    if w == 0 || h == 0 {
        return vec![0; w * h];
    }
    let stride = w + 2;
    let mut d = Fast {
        w,
        h,
        stride,
        flags: take_flags(stride * (h + 2)),
        values: vec![0; w * h],
        tables: tables(orientation),
        states: ContextStates::new(),
        mq: Decoder::new(segments.first().copied().unwrap_or(&[])),
    };
    let mut plane = numbps.min(31);
    let mut kind = 2;
    let mut segment = 0;
    for pass in 0..passes {
        if pass == 0 || kind == 0 {
            if plane == 0 {
                break;
            }
            plane -= 1;
        }
        match kind {
            0 => d.significance_pass(plane),
            1 => d.refinement_pass(plane),
            _ => d.cleanup_pass(plane),
        }
        if kind == 2 && style & STYLE_SEGMENTATION != 0 {
            for _ in 0..4 {
                d.mq.decode(&mut d.states, UNIFORM_CONTEXT);
            }
        }
        if style & STYLE_RESET != 0 {
            d.states = ContextStates::new();
        }
        let (next, _) = segment_of(pass + 1, style);
        if next != segment {
            segment = next;
            d.mq = Decoder::new(segments.get(segment).copied().unwrap_or(&[]));
        }
        kind = (kind + 1) % 3;
    }
    let mut values = core::mem::take(&mut d.values);
    for (row, flags) in values.chunks_exact_mut(w).zip(d.flags.chunks_exact(stride).skip(1)) {
        for (v, &f) in row.iter_mut().zip(&flags[1..]) {
            if f & NEG != 0 {
                *v = v.wrapping_neg();
            }
        }
    }
    FLAGS_POOL.with(|p| *p.borrow_mut() = core::mem::take(&mut d.flags));
    values
}

struct FastEncoder<'a> {
    w: usize,
    h: usize,
    stride: usize,
    flags: Vec<u32>,
    coefficients: &'a [i32],
    tables: &'static Tables,
    states: ContextStates,
    mq: Encoder,
}

impl FastEncoder<'_> {
    #[inline(always)]
    fn bit(&self, i: usize, plane: u32) -> u8 {
        ((self.coefficients[i].unsigned_abs() >> plane) & 1) as u8
    }

    #[inline(always)]
    fn become_significant(&mut self, c: usize, i: usize) {
        let f = self.flags[c];
        let (cx, xor) = self.tables.sign[((f & 0xF) | ((f >> 4) & 0xF0)) as usize];
        let negative = u32::from(self.coefficients[i] < 0);
        self.mq
            .encode(&mut self.states, usize::from(cx), (negative as u8) ^ xor);
        let st = self.stride;
        let neg = negative << SIGNS_SHIFT;
        let fl = &mut self.flags;
        let up = &mut fl[c - st - 1..c - st + 2];
        up[0] |= SE;
        up[1] |= S | (neg << 1);
        up[2] |= SW;
        let mid = &mut fl[c - 1..c + 2];
        mid[0] |= E | (neg << 3);
        mid[1] |= SIG | (negative << 15);
        mid[2] |= W | (neg << 2);
        let down = &mut fl[c + st - 1..c + st + 2];
        down[0] |= NE;
        down[1] |= N | neg;
        down[2] |= NW;
    }

    fn significance_pass(&mut self, plane: u32) {
        let (w, h, st) = (self.w, self.h, self.stride);
        for y0 in (0..h).step_by(4) {
            let rows = (h - y0).min(4);
            for x in 0..w {
                let mut c = (y0 + 1) * st + x + 1;
                let mut i = y0 * w + x;
                if rows == 4
                    && (self.flags[c] | self.flags[c + st] | self.flags[c + 2 * st] | self.flags[c + 3 * st])
                        & NEIGHBOURS
                        == 0
                {
                    continue;
                }
                for _ in 0..rows {
                    let f = self.flags[c];
                    if f & SIG == 0 && f & NEIGHBOURS != 0 {
                        let cx = usize::from(self.tables.zero[(f & NEIGHBOURS) as usize]);
                        self.flags[c] = f | VISITED;
                        let bit = self.bit(i, plane);
                        self.mq.encode(&mut self.states, cx, bit);
                        if bit == 1 {
                            self.become_significant(c, i);
                        }
                    }
                    c += st;
                    i += w;
                }
            }
        }
    }

    fn refinement_pass(&mut self, plane: u32) {
        let (w, h, st) = (self.w, self.h, self.stride);
        for y0 in (0..h).step_by(4) {
            let rows = (h - y0).min(4);
            for x in 0..w {
                let mut c = (y0 + 1) * st + x + 1;
                let mut i = y0 * w + x;
                if rows == 4
                    && (self.flags[c] | self.flags[c + st] | self.flags[c + 2 * st] | self.flags[c + 3 * st]) & SIG == 0
                {
                    continue;
                }
                for _ in 0..rows {
                    let f = self.flags[c];
                    if f & (SIG | VISITED) == SIG {
                        let cx = if f & REFINED != 0 {
                            16
                        } else if f & NEIGHBOURS != 0 {
                            15
                        } else {
                            14
                        };
                        let bit = self.bit(i, plane);
                        self.mq.encode(&mut self.states, cx, bit);
                        self.flags[c] = f | REFINED;
                    }
                    c += st;
                    i += w;
                }
            }
        }
    }

    fn cleanup_pass(&mut self, plane: u32) {
        let (w, h, st) = (self.w, self.h, self.stride);
        for y0 in (0..h).step_by(4) {
            let rows = (h - y0).min(4);
            for x in 0..w {
                let c0 = (y0 + 1) * st + x + 1;
                let i0 = y0 * w + x;
                let mut start = 0;
                if rows == 4 {
                    let any = self.flags[c0] | self.flags[c0 + st] | self.flags[c0 + 2 * st] | self.flags[c0 + 3 * st];
                    if any & (NEIGHBOURS | SIG | VISITED) == 0 {
                        let bits = [
                            self.bit(i0, plane),
                            self.bit(i0 + w, plane),
                            self.bit(i0 + 2 * w, plane),
                            self.bit(i0 + 3 * w, plane),
                        ];
                        let first = bits.iter().position(|&b| b == 1);
                        self.mq.encode(&mut self.states, RUN_CONTEXT, u8::from(first.is_some()));
                        let Some(at) = first else { continue };
                        self.mq.encode(&mut self.states, UNIFORM_CONTEXT, (at >> 1) as u8 & 1);
                        self.mq.encode(&mut self.states, UNIFORM_CONTEXT, at as u8 & 1);
                        self.become_significant(c0 + at * st, i0 + at * w);
                        start = at + 1;
                    }
                }
                let mut c = c0 + start * st;
                let mut i = i0 + start * w;
                for _ in start..rows {
                    let f = self.flags[c];
                    if f & (SIG | VISITED) != 0 {
                        self.flags[c] = f & !VISITED;
                    } else {
                        let cx = usize::from(self.tables.zero[(f & NEIGHBOURS) as usize]);
                        let bit = self.bit(i, plane);
                        self.mq.encode(&mut self.states, cx, bit);
                        if bit == 1 {
                            self.become_significant(c, i);
                        }
                    }
                    c += st;
                    i += w;
                }
            }
        }
    }
}

/// Same result as `t1::encode_block` for the default style (no bypass, reset, termination or causal contexts).
pub(super) fn encode_block(coefficients: &[i32], w: usize, h: usize, orientation: Orientation) -> (Vec<u8>, u32, u32) {
    let largest = coefficients.iter().map(|c| c.unsigned_abs()).max().unwrap_or(0);
    let numbps = 32 - largest.leading_zeros();
    if numbps == 0 {
        return (Vec::new(), 0, 0);
    }
    let passes = 3 * numbps - 2;
    let stride = w + 2;
    let mut e = FastEncoder {
        w,
        h,
        stride,
        flags: take_flags(stride * (h + 2)),
        coefficients,
        tables: tables(orientation),
        states: ContextStates::new(),
        mq: Encoder::new(),
    };
    let mut plane = numbps;
    let mut kind = 2;
    for pass in 0..passes {
        if pass == 0 || kind == 0 {
            plane -= 1;
        }
        match kind {
            0 => e.significance_pass(plane),
            1 => e.refinement_pass(plane),
            _ => e.cleanup_pass(plane),
        }
        kind = (kind + 1) % 3;
    }
    FLAGS_POOL.with(|p| *p.borrow_mut() = core::mem::take(&mut e.flags));
    (e.mq.finish(), numbps, passes)
}
