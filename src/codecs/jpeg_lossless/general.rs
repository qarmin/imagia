//! Lossless scans the row decoder of `dec` does not take (T.81 annex H): components with sampling factors, MCU-
//! interleaved, and arithmetic coding with the two-dimensional statistical model of H.1.2.3. Written from the
//! standard; slower than the row decoder, sample by sample.

use super::dec::{Bits, Huffman, corrupt, unsupported};
use crate::{Result, codecs::jpeg_arith::Engine, prelude::*};

/// Statistics bins of one lossless conditioning table (H.1.2.3.2).
const BINS: usize = 158;

pub(super) enum Entropy {
    Huffman(Vec<Huffman>),
    /// Conditioning table of each scan component and the (L, U) bounds of the four tables (DAC, default 0 and 1).
    Arithmetic {
        tables: Vec<usize>,
        bounds: [(u8, u8); 4],
    },
}

/// A scan component: plane index, sampling factors in the MCU and the size of its sample grid.
pub(super) struct ScanComponent {
    pub plane: usize,
    pub h: usize,
    pub v: usize,
    pub width: usize,
    pub height: usize,
}

pub(super) struct ScanParams {
    pub precision: u8,
    pub predictor: u8,
    pub point_transform: u8,
    pub restart_interval: usize,
    /// MCUs across and down.
    pub mcus: (usize, usize),
    /// A differential frame of a hierarchical file: no prediction, the differences are the output (modulo 2^16).
    pub differential: bool,
}

/// Difference class of H.1.2.3.1: 0 zero, 1 small positive, 2 small negative, 3 large positive, 4 large negative.
fn class(d: i32, (l, u): (u8, u8)) -> usize {
    let a = d.unsigned_abs();
    let zero = if l == 0 { 0 } else { 1 << (l - 1) };
    if a <= zero {
        0
    } else if a <= 1 << u {
        if d > 0 { 1 } else { 2 }
    } else if d > 0 {
        3
    } else {
        4
    }
}

struct Arith<'a> {
    engine: Engine<'a>,
    stats: Box<[[u8; BINS]; 4]>,
}

impl Arith<'_> {
    /// One difference (Figures F.19 to F.24 with the bins of Table H.3).
    fn difference(&mut self, table: usize, da: usize, db: usize) -> Result<i32> {
        let stats = &mut self.stats[table];
        let s0 = 20 * da + 4 * db;
        if self.engine.decode(&mut stats[s0]) == 0 {
            return Ok(0);
        }
        let sign = usize::from(self.engine.decode(&mut stats[s0 + 1]));
        let mut st = s0 + 2 + sign;
        let mut m = i32::from(self.engine.decode(&mut stats[st]));
        if m != 0 {
            st = if db >= 3 { 129 } else { 100 };
            while self.engine.decode(&mut stats[st]) != 0 {
                m <<= 1;
                if m == 0x8000 {
                    return Err(corrupt("arithmetic difference magnitude overflow"));
                }
                st += 1;
            }
        }
        let mut v = m;
        st += 14;
        while m > 1 {
            m >>= 1;
            if self.engine.decode(&mut stats[st]) != 0 {
                v |= m;
            }
        }
        v += 1;
        Ok(if sign != 0 { -v } else { v })
    }
}

enum Coder<'a> {
    Huffman(Bits<'a>, &'a [Huffman]),
    Arithmetic(Arith<'a>, &'a [usize], [(u8, u8); 4]),
}

/// Decodes one scan into `planes` (each `width * height` of its component); returns the offset of the marker after it.
pub(super) fn decode_scan(
    data: &[u8],
    start: usize,
    comps: &[ScanComponent],
    entropy: &Entropy,
    planes: &mut [Vec<u16>],
    p: &ScanParams,
) -> Result<usize> {
    let (mcux, mcuy) = p.mcus;
    if p.restart_interval != 0 && !p.restart_interval.is_multiple_of(mcux) {
        return Err(unsupported("restart interval not a whole number of MCU rows"));
    }
    let restart_rows = p.restart_interval / mcux.max(1);
    let initial = 1_i32 << (p.precision - p.point_transform - 1);
    let max = i32::from(crate::max_value(p.precision));
    let mut coder = match entropy {
        Entropy::Huffman(tables) => Coder::Huffman(Bits::new(data, start), tables),
        Entropy::Arithmetic { tables, bounds } => Coder::Arithmetic(
            Arith {
                engine: Engine::new(data, start),
                stats: Box::new([[0; BINS]; 4]),
            },
            tables,
            *bounds,
        ),
    };
    let grid: Vec<(usize, usize)> = comps.iter().map(|c| (mcux * c.h, mcuy * c.v)).collect();
    let mut samples: Vec<Vec<i32>> = grid.iter().map(|&(w, h)| vec![0; w * h]).collect();
    let mut diffs: Vec<Vec<i32>> = match coder {
        Coder::Arithmetic(..) => grid.iter().map(|&(w, h)| vec![0; w * h]).collect(),
        Coder::Huffman(..) => vec![Vec::new(); comps.len()],
    };
    let mut first_mcu_row = 0;
    let mut next_rst = 0_u8;
    for my in 0..mcuy {
        if restart_rows != 0 && my != 0 && my % restart_rows == 0 {
            let found = match &mut coder {
                Coder::Huffman(bits, _) => {
                    bits.restart(next_rst)?;
                    next_rst
                }
                Coder::Arithmetic(arith, ..) => {
                    *arith.stats = [[0; BINS]; 4];
                    arith
                        .engine
                        .restart()
                        .ok_or_else(|| corrupt("missing restart marker"))?
                }
            };
            if found != next_rst {
                return Err(corrupt(format!("restart marker RST{found}, expected RST{next_rst}")));
            }
            next_rst = (next_rst + 1) & 7;
            first_mcu_row = my;
        }
        for mx in 0..mcux {
            for (k, comp) in comps.iter().enumerate() {
                let gw = grid[k].0;
                let line_start = first_mcu_row * comp.v;
                for sy in 0..comp.v {
                    let y = my * comp.v + sy;
                    for sx in 0..comp.h {
                        let x = mx * comp.h + sx;
                        let at = y * gw + x;
                        let diff = match &mut coder {
                            Coder::Huffman(bits, tables) => bits.difference(&tables[k])?,
                            Coder::Arithmetic(arith, tables, bounds) => {
                                let bounds = bounds[tables[k]];
                                let d = &diffs[k];
                                let da = if x == 0 { 0 } else { class(d[at - 1], bounds) };
                                let db = if y == line_start { 0 } else { class(d[at - gw], bounds) };
                                let diff = arith.difference(tables[k], da, db)?;
                                diffs[k][at] = diff;
                                diff
                            }
                        };
                        let s = &samples[k];
                        let pred = if p.differential {
                            0
                        } else if y == line_start {
                            if x == 0 { initial } else { s[at - 1] }
                        } else if x == 0 {
                            s[at - gw]
                        } else {
                            let (ra, rb, rc) = (s[at - 1], s[at - gw], s[at - gw - 1]);
                            match p.predictor {
                                1 => ra,
                                2 => rb,
                                3 => rc,
                                4 => ra + rb - rc,
                                5 => ra + ((rb - rc) >> 1),
                                6 => rb + ((ra - rc) >> 1),
                                _ => (ra + rb) >> 1,
                            }
                        };
                        samples[k][at] = (pred + diff) & 0xFFFF;
                    }
                }
            }
        }
    }
    for (k, comp) in comps.iter().enumerate() {
        let gw = grid[k].0;
        let plane = &mut planes[comp.plane];
        for y in 0..comp.height {
            for x in 0..comp.width {
                let v = samples[k][y * gw + x] << p.point_transform;
                if p.differential {
                    plane[y * comp.width + x] = v as u16;
                    continue;
                }
                if v > max {
                    return Err(corrupt("sample above the frame precision"));
                }
                plane[y * comp.width + x] = v as u16;
            }
        }
    }
    let end = match coder {
        Coder::Huffman(bits, _) => bits.end(),
        Coder::Arithmetic(arith, ..) => arith.engine.position(),
    };
    Ok(marker_from(data, end))
}

/// Offset of the first marker (not a stuffed byte, fill byte or `RSTn`) at or after `at`.
fn marker_from(data: &[u8], mut at: usize) -> usize {
    while at + 1 < data.len() && (data[at] != 0xFF || matches!(data[at + 1], 0x00 | 0xFF | 0xD0..=0xD7)) {
        at += 1;
    }
    at
}
