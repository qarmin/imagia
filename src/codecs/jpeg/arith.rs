// Derived from libjpeg-turbo (IJG License and Modified BSD License; copyright of the Independent JPEG Group authors and
// the libjpeg-turbo Project). Texts: licenses/libjpeg-turbo-LICENSE.md and licenses/libjpeg-IJG-README.txt, details in
// THIRD_PARTY.md. This port was changed (Rust, no libjpeg API) and is not endorsed by the original authors.

//! Sequential arithmetic entropy decoding (ITU-T T.81 annex D and F, libjpeg-turbo `jdarith.c` and `jaricom.c`).

use super::enc::NATURAL_ORDER;
use crate::{Error, Result};

pub(super) const TABLE: [(u16, u8, u8, u8); 114] = [
    (0x5a1d, 1, 1, 1),
    (0x2586, 14, 2, 0),
    (0x1114, 16, 3, 0),
    (0x080b, 18, 4, 0),
    (0x03d8, 20, 5, 0),
    (0x01da, 23, 6, 0),
    (0x00e5, 25, 7, 0),
    (0x006f, 28, 8, 0),
    (0x0036, 30, 9, 0),
    (0x001a, 33, 10, 0),
    (0x000d, 35, 11, 0),
    (0x0006, 9, 12, 0),
    (0x0003, 10, 13, 0),
    (0x0001, 12, 13, 0),
    (0x5a7f, 15, 15, 1),
    (0x3f25, 36, 16, 0),
    (0x2cf2, 38, 17, 0),
    (0x207c, 39, 18, 0),
    (0x17b9, 40, 19, 0),
    (0x1182, 42, 20, 0),
    (0x0cef, 43, 21, 0),
    (0x09a1, 45, 22, 0),
    (0x072f, 46, 23, 0),
    (0x055c, 48, 24, 0),
    (0x0406, 49, 25, 0),
    (0x0303, 51, 26, 0),
    (0x0240, 52, 27, 0),
    (0x01b1, 54, 28, 0),
    (0x0144, 56, 29, 0),
    (0x00f5, 57, 30, 0),
    (0x00b7, 59, 31, 0),
    (0x008a, 60, 32, 0),
    (0x0068, 62, 33, 0),
    (0x004e, 63, 34, 0),
    (0x003b, 32, 35, 0),
    (0x002c, 33, 9, 0),
    (0x5ae1, 37, 37, 1),
    (0x484c, 64, 38, 0),
    (0x3a0d, 65, 39, 0),
    (0x2ef1, 67, 40, 0),
    (0x261f, 68, 41, 0),
    (0x1f33, 69, 42, 0),
    (0x19a8, 70, 43, 0),
    (0x1518, 72, 44, 0),
    (0x1177, 73, 45, 0),
    (0x0e74, 74, 46, 0),
    (0x0bfb, 75, 47, 0),
    (0x09f8, 77, 48, 0),
    (0x0861, 78, 49, 0),
    (0x0706, 79, 50, 0),
    (0x05cd, 48, 51, 0),
    (0x04de, 50, 52, 0),
    (0x040f, 50, 53, 0),
    (0x0363, 51, 54, 0),
    (0x02d4, 52, 55, 0),
    (0x025c, 53, 56, 0),
    (0x01f8, 54, 57, 0),
    (0x01a4, 55, 58, 0),
    (0x0160, 56, 59, 0),
    (0x0125, 57, 60, 0),
    (0x00f6, 58, 61, 0),
    (0x00cb, 59, 62, 0),
    (0x00ab, 61, 63, 0),
    (0x008f, 61, 32, 0),
    (0x5b12, 65, 65, 1),
    (0x4d04, 80, 66, 0),
    (0x412c, 81, 67, 0),
    (0x37d8, 82, 68, 0),
    (0x2fe8, 83, 69, 0),
    (0x293c, 84, 70, 0),
    (0x2379, 86, 71, 0),
    (0x1edf, 87, 72, 0),
    (0x1aa9, 87, 73, 0),
    (0x174e, 72, 74, 0),
    (0x1424, 72, 75, 0),
    (0x119c, 74, 76, 0),
    (0x0f6b, 74, 77, 0),
    (0x0d51, 75, 78, 0),
    (0x0bb6, 77, 79, 0),
    (0x0a40, 77, 48, 0),
    (0x5832, 80, 81, 1),
    (0x4d1c, 88, 82, 0),
    (0x438e, 89, 83, 0),
    (0x3bdd, 90, 84, 0),
    (0x34ee, 91, 85, 0),
    (0x2eae, 92, 86, 0),
    (0x299a, 93, 87, 0),
    (0x2516, 86, 71, 0),
    (0x5570, 88, 89, 1),
    (0x4ca9, 95, 90, 0),
    (0x44d9, 96, 91, 0),
    (0x3e22, 97, 92, 0),
    (0x3824, 99, 93, 0),
    (0x32b4, 99, 94, 0),
    (0x2e17, 93, 86, 0),
    (0x56a8, 95, 96, 1),
    (0x4f46, 101, 97, 0),
    (0x47e5, 102, 98, 0),
    (0x41cf, 103, 99, 0),
    (0x3c3d, 104, 100, 0),
    (0x375e, 99, 93, 0),
    (0x5231, 105, 102, 0),
    (0x4c0f, 106, 103, 0),
    (0x4639, 107, 104, 0),
    (0x415e, 103, 99, 0),
    (0x5627, 105, 106, 1),
    (0x50e7, 108, 107, 0),
    (0x4b85, 109, 103, 0),
    (0x5597, 110, 109, 0),
    (0x504f, 111, 107, 0),
    (0x5a10, 110, 111, 1),
    (0x5522, 112, 109, 0),
    (0x59eb, 112, 111, 1),
    (0x5a1d, 113, 113, 0),
];

fn corrupt(m: &str) -> Error {
    Error::corrupt("jpeg", m)
}

#[derive(Clone, Copy)]
pub(super) struct Conditioning {
    pub dc_l: [u8; 16],
    pub dc_u: [u8; 16],
    pub ac_k: [u8; 16],
}

impl Default for Conditioning {
    fn default() -> Self {
        Self {
            dc_l: [0; 16],
            dc_u: [1; 16],
            ac_k: [5; 16],
        }
    }
}

pub(super) struct Decoder<'a> {
    data: &'a [u8],
    pos: usize,
    c: i64,
    a: i64,
    ct: i32,
    at_marker: bool,
    dc_stats: [[u8; 64]; 4],
    ac_stats: [[u8; 256]; 4],
    last_dc: [i32; 4],
    dc_context: [usize; 4],
    fixed_bin: u8,
    cond: Conditioning,
}

impl<'a> Decoder<'a> {
    pub fn new(data: &'a [u8], pos: usize, cond: Conditioning) -> Self {
        Self {
            data,
            pos,
            c: 0,
            a: 0,
            ct: -16,
            at_marker: false,
            dc_stats: [[0; 64]; 4],
            ac_stats: [[0; 256]; 4],
            last_dc: [0; 4],
            dc_context: [0; 4],
            fixed_bin: 113,
            cond,
        }
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn restart(&mut self) -> Result<()> {
        let mut p = self.pos;
        loop {
            let (Some(&b0), Some(&b1)) = (self.data.get(p), self.data.get(p + 1)) else {
                return Err(corrupt("missing restart marker"));
            };
            if b0 == 0xFF && (0xD0..=0xD7).contains(&b1) {
                break;
            }
            if b0 == 0xFF && b1 != 0 && b1 != 0xFF {
                return Err(corrupt("missing restart marker"));
            }
            p += 1;
        }
        self.pos = p + 2;
        self.at_marker = false;
        self.dc_stats = [[0; 64]; 4];
        self.ac_stats = [[0; 256]; 4];
        self.last_dc = [0; 4];
        self.dc_context = [0; 4];
        self.c = 0;
        self.a = 0;
        self.ct = -16;
        Ok(())
    }

    fn next_byte(&mut self) -> i64 {
        if self.at_marker {
            return 0;
        }
        let Some(&b) = self.data.get(self.pos) else {
            self.at_marker = true;
            return 0;
        };
        if b != 0xFF {
            self.pos += 1;
            return i64::from(b);
        }
        let mut q = self.pos + 1;
        while self.data.get(q) == Some(&0xFF) {
            q += 1;
        }
        if self.data.get(q) == Some(&0) {
            self.pos = q + 1;
            return 0xFF;
        }
        self.pos = q - 1;
        self.at_marker = true;
        0
    }

    fn decode_bit(&mut self, stats: Stat) -> u8 {
        while self.a < 0x8000 {
            self.ct -= 1;
            if self.ct < 0 {
                let byte = self.next_byte();
                self.c = (self.c << 8) | byte;
                self.ct += 8;
                if self.ct < 0 {
                    self.ct += 1;
                    if self.ct == 0 {
                        self.a = 0x8000;
                    }
                }
            }
            self.a <<= 1;
        }
        let sv = *self.stat(stats);
        let (qe, nl, nm, sw) = TABLE[usize::from(sv & 0x7F)];
        let (qe, nl, nm) = (i64::from(qe), nl | (sw << 7), nm);
        let mut sv_out = sv;
        let new;
        let temp = (self.a - qe) << self.ct;
        self.a -= qe;
        if self.c >= temp {
            self.c -= temp;
            if self.a < qe {
                self.a = qe;
                new = (sv & 0x80) ^ nm;
            } else {
                self.a = qe;
                new = (sv & 0x80) ^ nl;
                sv_out ^= 0x80;
            }
        } else if self.a < 0x8000 {
            if self.a < qe {
                new = (sv & 0x80) ^ nl;
                sv_out ^= 0x80;
            } else {
                new = (sv & 0x80) ^ nm;
            }
        } else {
            return sv_out >> 7;
        }
        *self.stat(stats) = new;
        sv_out >> 7
    }

    fn stat(&mut self, s: Stat) -> &mut u8 {
        match s {
            Stat::Dc(t, i) => &mut self.dc_stats[t][i],
            Stat::Ac(t, i) => &mut self.ac_stats[t][i],
            Stat::Fixed => &mut self.fixed_bin,
        }
    }

    pub fn dc_first(&mut self, block: &mut [i32], member: usize, table: usize, al: u32) -> Result<()> {
        let st = self.dc_context[member];
        if self.decode_bit(Stat::Dc(table, st)) == 0 {
            self.dc_context[member] = 0;
        } else {
            let sign = usize::from(self.decode_bit(Stat::Dc(table, st + 1)));
            let mut bin = st + 2 + sign;
            let mut m: i32 = i32::from(self.decode_bit(Stat::Dc(table, bin)));
            if m != 0 {
                bin = 20;
                while self.decode_bit(Stat::Dc(table, bin)) != 0 {
                    m <<= 1;
                    if m == 0x8000 {
                        return Err(corrupt("arithmetic DC magnitude overflow"));
                    }
                    bin += 1;
                }
            }
            let l = i32::from(self.cond.dc_l[table]);
            let u = i32::from(self.cond.dc_u[table]);
            self.dc_context[member] = if m < (1 << l) >> 1 {
                0
            } else if m > (1 << u) >> 1 {
                12 + sign * 4
            } else {
                4 + sign * 4
            };
            let mut v = m;
            bin += 14;
            loop {
                m >>= 1;
                if m == 0 {
                    break;
                }
                if self.decode_bit(Stat::Dc(table, bin)) != 0 {
                    v |= m;
                }
            }
            v += 1;
            if sign != 0 {
                v = -v;
            }
            self.last_dc[member] = (self.last_dc[member] + v) & 0xFFFF;
        }
        block[0] = i32::from((self.last_dc[member] << al) as u16 as i16);
        Ok(())
    }

    pub fn dc_refine(&mut self, block: &mut [i32], al: u32) {
        if self.decode_bit(Stat::Fixed) != 0 {
            block[0] |= 1 << al;
        }
    }

    pub fn ac_first(&mut self, block: &mut [i32], table: usize, ss: usize, se: usize, al: u32) -> Result<()> {
        let kx = usize::from(self.cond.ac_k[table]);
        let mut k = ss;
        while k <= se {
            let mut st = 3 * (k - 1);
            if self.decode_bit(Stat::Ac(table, st)) != 0 {
                break;
            }
            while self.decode_bit(Stat::Ac(table, st + 1)) == 0 {
                st += 3;
                k += 1;
                if k > se {
                    return Err(corrupt("arithmetic spectral overflow"));
                }
            }
            let sign = self.decode_bit(Stat::Fixed);
            st += 2;
            let mut m: i32 = i32::from(self.decode_bit(Stat::Ac(table, st)));
            if m != 0 && self.decode_bit(Stat::Ac(table, st)) != 0 {
                m <<= 1;
                st = if k <= kx { 189 } else { 217 };
                while self.decode_bit(Stat::Ac(table, st)) != 0 {
                    m <<= 1;
                    if m == 0x8000 {
                        return Err(corrupt("arithmetic AC magnitude overflow"));
                    }
                    st += 1;
                }
            }
            let mut v = m;
            st += 14;
            loop {
                m >>= 1;
                if m == 0 {
                    break;
                }
                if self.decode_bit(Stat::Ac(table, st)) != 0 {
                    v |= m;
                }
            }
            v += 1;
            if sign != 0 {
                v = -v;
            }
            block[NATURAL_ORDER[k]] = i32::from((v << al) as i16);
            k += 1;
        }
        Ok(())
    }

    pub fn ac_refine(&mut self, block: &mut [i32], table: usize, ss: usize, se: usize, al: u32) -> Result<()> {
        let (p1, m1) = (1i32 << al, -1i32 << al);
        let kex = (1..=se).rev().find(|&k| block[NATURAL_ORDER[k]] != 0).unwrap_or(0);
        let mut k = ss;
        while k <= se {
            let mut st = 3 * (k - 1);
            if k > kex && self.decode_bit(Stat::Ac(table, st)) != 0 {
                break;
            }
            loop {
                let at = NATURAL_ORDER[k];
                if block[at] != 0 {
                    if self.decode_bit(Stat::Ac(table, st + 2)) != 0 {
                        block[at] += if block[at] < 0 { m1 } else { p1 };
                    }
                    break;
                }
                if self.decode_bit(Stat::Ac(table, st + 1)) != 0 {
                    block[at] = if self.decode_bit(Stat::Fixed) != 0 { m1 } else { p1 };
                    break;
                }
                st += 3;
                k += 1;
                if k > se {
                    return Err(corrupt("arithmetic spectral overflow"));
                }
            }
            k += 1;
        }
        Ok(())
    }

    pub fn block(&mut self, block: &mut [i32], member: usize, dc_table: usize, ac_table: usize) -> Result<()> {
        self.dc_first(block, member, dc_table, 0)?;
        self.ac_first(block, ac_table, 1, 63, 0)
    }
}

#[derive(Clone, Copy)]
enum Stat {
    Dc(usize, usize),
    Ac(usize, usize),
    Fixed,
}
