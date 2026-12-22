// Derived from libjpeg-turbo (IJG License and Modified BSD License; copyright of the Independent JPEG Group authors and
// the libjpeg-turbo Project). Texts: LICENSE_THIRD_PARTY (libjpeg-turbo-LICENSE.md) and LICENSE_THIRD_PARTY (libjpeg-IJG-README.txt), details in
// LICENSE_THIRD_PARTY. This port was changed (Rust, no libjpeg API) and is not endorsed by the original authors.

//! Sequential arithmetic entropy encoding (ITU-T T.81 annex D and F, libjpeg-turbo `jcarith.c`), default conditioning.
use super::{enc::Stored, prog::coefficients};
use crate::{codecs::jpeg_arith::TABLE, prelude::*};

struct Encoder {
    out: Vec<u8>,
    c: i64,
    a: i64,
    sc: u32,
    zc: u32,
    ct: i32,
    buffer: i32,
}

#[derive(Clone, Copy)]
enum Bin {
    Dc(usize, usize),
    Ac(usize, usize),
    Fixed,
}

struct Stats {
    dc: [[u8; 64]; 2],
    ac: [[u8; 256]; 2],
    fixed: u8,
}

impl Stats {
    fn get(&mut self, bin: Bin) -> &mut u8 {
        match bin {
            Bin::Dc(t, i) => &mut self.dc[t][i],
            Bin::Ac(t, i) => &mut self.ac[t][i],
            Bin::Fixed => &mut self.fixed,
        }
    }
}

impl Encoder {
    fn zeros(&mut self) {
        while self.zc > 0 {
            self.out.push(0);
            self.zc -= 1;
        }
    }

    fn overflow(&mut self) {
        if self.buffer >= 0 {
            self.zeros();
            self.out.push((self.buffer + 1) as u8);
            if self.buffer + 1 == 0xFF {
                self.out.push(0);
            }
        }
        self.zc += self.sc;
        self.sc = 0;
    }

    fn flush_stacked(&mut self) {
        if self.buffer == 0 {
            self.zc += 1;
        } else if self.buffer >= 0 {
            self.zeros();
            self.out.push(self.buffer as u8);
        }
        if self.sc > 0 {
            self.zeros();
            while self.sc > 0 {
                self.out.extend_from_slice(&[0xFF, 0]);
                self.sc -= 1;
            }
        }
    }

    fn encode(&mut self, stats: &mut Stats, bin: Bin, value: u8) {
        let state = *stats.get(bin);
        let (qe, nl, nm, sw) = TABLE[usize::from(state & 0x7F)];
        let (qe, nl) = (i64::from(qe), nl | (sw << 7));
        self.a -= qe;
        if value == state >> 7 {
            if self.a >= 0x8000 {
                return;
            }
            if self.a < qe {
                self.c += self.a;
                self.a = qe;
            }
            *stats.get(bin) = (state & 0x80) ^ nm;
        } else {
            if self.a >= qe {
                self.c += self.a;
                self.a = qe;
            }
            *stats.get(bin) = (state & 0x80) ^ nl;
        }
        loop {
            self.a <<= 1;
            self.c <<= 1;
            self.ct -= 1;
            if self.ct == 0 {
                let temp = self.c >> 19;
                match temp.cmp(&0xFF) {
                    core::cmp::Ordering::Greater => {
                        self.overflow();
                        self.buffer = (temp & 0xFF) as i32;
                    }
                    core::cmp::Ordering::Equal => self.sc += 1,
                    core::cmp::Ordering::Less => {
                        self.flush_stacked();
                        self.buffer = (temp & 0xFF) as i32;
                    }
                }
                self.c &= 0x7FFFF;
                self.ct += 8;
            }
            if self.a >= 0x8000 {
                break;
            }
        }
    }

    fn finish(mut self) -> Vec<u8> {
        let temp = (self.a - 1 + self.c) & 0xFFFF_0000;
        self.c = if temp < self.c { temp + 0x8000 } else { temp };
        self.c <<= self.ct;
        if self.c & 0xF800_0000 != 0 {
            self.overflow();
        } else {
            self.flush_stacked();
        }
        if self.c & 0x7FF_F800 != 0 {
            self.zeros();
            let byte = ((self.c >> 19) & 0xFF) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0);
            }
            if self.c & 0x7_F800 != 0 {
                let byte = ((self.c >> 11) & 0xFF) as u8;
                self.out.push(byte);
                if byte == 0xFF {
                    self.out.push(0);
                }
            }
        }
        self.out
    }
}

fn new_encoder() -> (Encoder, Stats) {
    (
        Encoder {
            out: Vec::new(),
            c: 0,
            a: 0x10000,
            sc: 0,
            zc: 0,
            ct: 11,
            buffer: -1,
        },
        Stats {
            dc: [[0; 64]; 2],
            ac: [[0; 256]; 2],
            fixed: 113,
        },
    )
}

/// DAC conditioning of one table: DC thresholds 2^l / 2^u and the AC band split kx (default 0, 1, 5).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct TableCond {
    pub dc_l: u8,
    pub dc_u: u8,
    pub ac_kx: u8,
}

impl TableCond {
    pub(super) const DEFAULT: Self = Self {
        dc_l: 0,
        dc_u: 1,
        ac_kx: 5,
    };
}

/// Conditioning of the luma (table 0) and chroma (table 1) DC and AC tables.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Cond(pub [TableCond; 2]);

impl Cond {
    pub(super) const DEFAULT: Self = Self([TableCond::DEFAULT; 2]);
}

struct Dc {
    last: [i32; 3],
    context: [usize; 3],
    cond: Cond,
}

/// Figure F.4 to F.9 with the conditioning of `dc.cond`; `m` is the (point transformed) DC value.
fn encode_dc(e: &mut Encoder, stats: &mut Stats, dc: &mut Dc, ci: usize, t: usize, m_value: i32) {
    let mut v = m_value - dc.last[ci];
    let mut st = dc.context[ci];
    if v == 0 {
        e.encode(stats, Bin::Dc(t, st), 0);
        dc.context[ci] = 0;
        return;
    }
    dc.last[ci] = m_value;
    e.encode(stats, Bin::Dc(t, st), 1);
    if v > 0 {
        e.encode(stats, Bin::Dc(t, st + 1), 0);
        st += 2;
        dc.context[ci] = 4;
    } else {
        v = -v;
        e.encode(stats, Bin::Dc(t, st + 1), 1);
        st += 3;
        dc.context[ci] = 8;
    }
    let mut m = 0;
    v -= 1;
    if v != 0 {
        e.encode(stats, Bin::Dc(t, st), 1);
        m = 1;
        let mut v2 = v;
        st = 20;
        loop {
            v2 >>= 1;
            if v2 == 0 {
                break;
            }
            e.encode(stats, Bin::Dc(t, st), 1);
            m <<= 1;
            st += 1;
        }
    }
    e.encode(stats, Bin::Dc(t, st), 0);
    let cond = dc.cond.0[t];
    if m < (1 << cond.dc_l) >> 1 {
        dc.context[ci] = 0;
    } else if m > (1 << cond.dc_u) >> 1 {
        dc.context[ci] += 8;
    }
    st += 14;
    loop {
        m >>= 1;
        if m == 0 {
            break;
        }
        e.encode(stats, Bin::Dc(t, st), u8::from(m & v != 0));
    }
}

/// Magnitude category and bits of an AC value `v` (already decremented), starting at statistics bin `st`.
fn encode_ac_magnitude(e: &mut Encoder, stats: &mut Stats, t: usize, k: usize, kx: usize, mut st: usize, mut v: i32) {
    let mut m = 0;
    v -= 1;
    if v != 0 {
        e.encode(stats, Bin::Ac(t, st), 1);
        m = 1;
        let mut v2 = v >> 1;
        if v2 != 0 {
            e.encode(stats, Bin::Ac(t, st), 1);
            m <<= 1;
            st = if k <= kx { 189 } else { 217 };
            loop {
                v2 >>= 1;
                if v2 == 0 {
                    break;
                }
                e.encode(stats, Bin::Ac(t, st), 1);
                m <<= 1;
                st += 1;
            }
        }
    }
    e.encode(stats, Bin::Ac(t, st), 0);
    st += 14;
    loop {
        m >>= 1;
        if m == 0 {
            break;
        }
        e.encode(stats, Bin::Ac(t, st), u8::from(m & v != 0));
    }
}

/// Coefficients `ss..=se` with the point transform `al` (division towards zero), the same code for the sequential
/// scan (`al` = 0, 1..=63) and for first progressive passes.
fn encode_ac_first(
    e: &mut Encoder,
    stats: &mut Stats,
    t: usize,
    kx: usize,
    block: &[i16; 64],
    ss: usize,
    se: usize,
    al: u8,
) {
    let shifted = |k: usize| i32::from(block[k].unsigned_abs()) >> al;
    let last = (1..=se).rev().find(|&k| shifted(k) != 0).unwrap_or(0);
    let mut k = ss;
    while k <= last {
        let mut st = 3 * (k - 1);
        e.encode(stats, Bin::Ac(t, st), 0);
        while shifted(k) == 0 {
            e.encode(stats, Bin::Ac(t, st + 1), 0);
            st += 3;
            k += 1;
        }
        e.encode(stats, Bin::Ac(t, st + 1), 1);
        e.encode(stats, Bin::Fixed, u8::from(block[k] < 0));
        encode_ac_magnitude(e, stats, t, k, kx, st + 2, shifted(k));
        k += 1;
    }
    if k <= se {
        e.encode(stats, Bin::Ac(t, 3 * (k - 1)), 1);
    }
}

fn encode_ac_refine(
    e: &mut Encoder,
    stats: &mut Stats,
    t: usize,
    block: &[i16; 64],
    ss: usize,
    se: usize,
    ah: u8,
    al: u8,
) {
    let at = |k: usize, shift: u8| i32::from(block[k].unsigned_abs()) >> shift;
    let last = (1..=se).rev().find(|&k| at(k, al) != 0).unwrap_or(0);
    let previous = (1..=last).rev().find(|&k| at(k, ah) != 0).unwrap_or(0);
    let mut k = ss;
    while k <= last {
        let mut st = 3 * (k - 1);
        if k > previous {
            e.encode(stats, Bin::Ac(t, st), 0);
        }
        loop {
            let v = at(k, al);
            if v != 0 {
                if v >> 1 != 0 {
                    e.encode(stats, Bin::Ac(t, st + 2), (v & 1) as u8);
                } else {
                    e.encode(stats, Bin::Ac(t, st + 1), 1);
                    e.encode(stats, Bin::Fixed, u8::from(block[k] < 0));
                }
                break;
            }
            e.encode(stats, Bin::Ac(t, st + 1), 0);
            st += 3;
            k += 1;
        }
        k += 1;
    }
    if k <= se {
        e.encode(stats, Bin::Ac(t, 3 * (k - 1)), 1);
    }
}

/// Restart bookkeeping of a scan: a marker every `interval` MCUs of `blocks_per_mcu` blocks (0 = none). After the
/// marker the coder and its statistics start afresh.
#[derive(Clone, Copy)]
pub(super) struct Restarts {
    pub interval: usize,
    pub blocks_per_mcu: usize,
    pub cond: Cond,
}

impl Restarts {
    /// Flushes the coder and starts a new one when block `n` begins an MCU that follows a full interval.
    fn apply(self, n: usize, e: &mut Encoder, stats: &mut Stats, dc: &mut Dc, done: &mut Vec<u8>, index: &mut u8) {
        if self.interval == 0
            || n == 0
            || !n.is_multiple_of(self.blocks_per_mcu)
            || !(n / self.blocks_per_mcu).is_multiple_of(self.interval)
        {
            return;
        }
        let (fresh, fresh_stats) = new_encoder();
        done.extend_from_slice(&core::mem::replace(e, fresh).finish());
        done.extend_from_slice(&[0xFF, 0xD0 + *index]);
        *index = (*index + 1) & 7;
        *stats = fresh_stats;
        dc.last = [0; 3];
        dc.context = [0; 3];
    }
}

/// One interleaved (or single-component) sequential scan over the stashed blocks in coding order.
pub(super) fn encode_scan(stash: &[Stored], restarts: Restarts) -> Vec<u8> {
    let (mut e, mut stats) = new_encoder();
    let mut dc = Dc {
        last: [0; 3],
        context: [0; 3],
        cond: restarts.cond,
    };
    let (mut done, mut index) = (Vec::new(), 0u8);
    for (n, b) in stash.iter().enumerate() {
        restarts.apply(n, &mut e, &mut stats, &mut dc, &mut done, &mut index);
        let block = coefficients(b);
        let (ci, t) = (usize::from(b.comp), usize::from(b.table));
        encode_dc(&mut e, &mut stats, &mut dc, ci, t, i32::from(block[0]));
        encode_ac_first(
            &mut e,
            &mut stats,
            t,
            usize::from(restarts.cond.0[t].ac_kx),
            &block,
            1,
            63,
            0,
        );
    }
    done.extend_from_slice(&e.finish());
    done
}

/// A DC scan (`ss` = 0) over every block of the listed components in coding order, or an AC scan over the blocks of
/// one component in raster order (`blocks` already in that order).
pub(super) fn encode_progressive_scan(
    blocks: &[(u8, u8, [i16; 64])],
    ss: usize,
    se: usize,
    ah: u8,
    al: u8,
    restarts: Restarts,
) -> Vec<u8> {
    let (mut e, mut stats) = new_encoder();
    let mut dc = Dc {
        last: [0; 3],
        context: [0; 3],
        cond: restarts.cond,
    };
    let (mut done, mut index) = (Vec::new(), 0u8);
    for (n, (comp, table, block)) in blocks.iter().enumerate() {
        restarts.apply(n, &mut e, &mut stats, &mut dc, &mut done, &mut index);
        let (ci, t) = (usize::from(*comp), usize::from(*table));
        if ss == 0 {
            if ah == 0 {
                encode_dc(&mut e, &mut stats, &mut dc, ci, t, i32::from(block[0]) >> al);
            } else {
                e.encode(&mut stats, Bin::Fixed, ((i32::from(block[0]) >> al) & 1) as u8);
            }
        } else if ah == 0 {
            encode_ac_first(
                &mut e,
                &mut stats,
                t,
                usize::from(restarts.cond.0[t].ac_kx),
                block,
                ss,
                se,
                al,
            );
        } else {
            encode_ac_refine(&mut e, &mut stats, t, block, ss, se, ah, al);
        }
    }
    done.extend_from_slice(&e.finish());
    done
}
