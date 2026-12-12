// Derived from libjpeg-turbo (IJG License and Modified BSD License; copyright of the Independent JPEG Group authors and
// the libjpeg-turbo Project). Texts: LICENSE_THIRD_PARTY (libjpeg-turbo-LICENSE.md) and LICENSE_THIRD_PARTY (libjpeg-IJG-README.txt), details in
// LICENSE_THIRD_PARTY. This port was changed (Rust, no libjpeg API) and is not endorsed by the original authors.

//! Sequential arithmetic entropy decoding (ITU-T T.81 annex D and F, libjpeg-turbo `jdarith.c` and `jaricom.c`).

use super::enc::NATURAL_ORDER;
use crate::codecs::jpeg_arith::Engine;
use crate::{Error, Result};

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
    engine: Engine<'a>,
    dc_stats: [[u8; 64]; 4],
    ac_stats: [[u8; 256]; 4],
    last_dc: [i32; 4],
    dc_context: [usize; 4],
    fixed_bin: u8,
    cond: Conditioning,
    /// Differential frames of hierarchical files code the DC coefficient without prediction.
    differential: bool,
}

impl<'a> Decoder<'a> {
    pub fn new(data: &'a [u8], pos: usize, cond: Conditioning, differential: bool) -> Self {
        Self {
            engine: Engine::new(data, pos),
            dc_stats: [[0; 64]; 4],
            ac_stats: [[0; 256]; 4],
            last_dc: [0; 4],
            dc_context: [0; 4],
            fixed_bin: 113,
            cond,
            differential,
        }
    }

    pub fn position(&self) -> usize {
        self.engine.position()
    }

    pub fn restart(&mut self) -> Result<()> {
        self.engine.restart().ok_or_else(|| corrupt("missing restart marker"))?;
        self.dc_stats = [[0; 64]; 4];
        self.ac_stats = [[0; 256]; 4];
        self.last_dc = [0; 4];
        self.dc_context = [0; 4];
        Ok(())
    }

    fn decode_bit(&mut self, s: Stat) -> u8 {
        let stat = match s {
            Stat::Dc(t, i) => &mut self.dc_stats[t][i],
            Stat::Ac(t, i) => &mut self.ac_stats[t][i],
            Stat::Fixed => &mut self.fixed_bin,
        };
        self.engine.decode(stat)
    }

    pub fn dc_first(&mut self, block: &mut [i32], member: usize, table: usize, al: u32) -> Result<()> {
        if self.differential {
            self.last_dc[member] = 0;
        }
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
