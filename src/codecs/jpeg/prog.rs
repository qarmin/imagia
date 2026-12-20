// Derived from libjpeg-turbo (IJG License and Modified BSD License; copyright of the Independent JPEG Group authors and
// the libjpeg-turbo Project). Texts: LICENSE_THIRD_PARTY (libjpeg-turbo-LICENSE.md) and LICENSE_THIRD_PARTY (libjpeg-IJG-README.txt), details in
// LICENSE_THIRD_PARTY. This port was changed (Rust, no libjpeg API) and is not endorsed by the original authors.

//! Progressive scans (T.81 G.1.2) written from the quantised blocks the optimising encoder stashes: the scan script of
//! libjpeg's `jpeg_simple_progression` with per-scan optimal Huffman tables.
use super::enc::Stored;
use crate::{Result, codecs::jpeg_huffman::optimal_table, prelude::*};

pub(super) struct Geo {
    pub h: usize,
    pub v: usize,
    pub width_in_blocks: usize,
    pub height_in_blocks: usize,
    pub table: u8,
}

enum Token {
    Symbol { table: u8, symbol: u8 },
    Bits { value: u32, len: u8 },
    Restart,
}

struct Scan {
    comps: Vec<usize>,
    ss: u8,
    se: u8,
    ah: u8,
    al: u8,
}

/// The encoder keeps negative AC values minus one for its Huffman coder and leaves the AC part of flat blocks stale;
/// the non-zero mask says which entries are real.
pub(super) fn coefficients(b: &Stored) -> [i16; 64] {
    let mut out = [0i16; 64];
    out[0] = b.zz[0];
    for k in 1..64 {
        if b.nonzero >> k & 1 != 0 {
            out[k] = b.zz[k] + i16::from(b.zz[k] < 0);
        }
    }
    out
}

fn bit_length(v: u32) -> u8 {
    (32 - v.leading_zeros()) as u8
}

struct Tokens {
    list: Vec<Token>,
    eobrun: u32,
    be: Vec<u8>,
    table: u8,
}

impl Tokens {
    fn symbol(&mut self, symbol: u8) {
        self.list.push(Token::Symbol {
            table: self.table,
            symbol,
        });
    }

    fn bits(&mut self, value: u32, len: u8) {
        if len > 0 {
            self.list.push(Token::Bits { value, len });
        }
    }

    fn flush_eobrun(&mut self) {
        if self.eobrun > 0 {
            let n = bit_length(self.eobrun) - 1;
            self.symbol(n << 4);
            self.bits(self.eobrun & ((1 << n) - 1), n);
            self.eobrun = 0;
            for b in core::mem::take(&mut self.be) {
                self.bits(u32::from(b), 1);
            }
        }
    }
}

fn range_mask(ss: usize, se: usize) -> u64 {
    (u64::MAX >> (63 - se)) & (u64::MAX << ss)
}

fn ac_first(t: &mut Tokens, zz: &[i16; 64], nonzero: u64, ss: usize, se: usize, al: u8) {
    let mut pos = ss;
    let mut mask = nonzero & range_mask(ss, se);
    while mask != 0 {
        let k = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        let coefficient = zz[k];
        let magnitude = u32::from(coefficient.unsigned_abs()) >> al;
        if magnitude == 0 {
            continue;
        }
        t.flush_eobrun();
        let mut run = k - pos;
        while run > 15 {
            t.symbol(0xF0);
            run -= 16;
        }
        let n = bit_length(magnitude);
        t.symbol((run as u8) << 4 | n);
        let bits = if coefficient < 0 { !magnitude } else { magnitude };
        t.bits(bits & ((1 << n) - 1), n);
        pos = k + 1;
    }
    if pos <= se {
        t.eobrun += 1;
        if t.eobrun == 0x7FFF {
            t.flush_eobrun();
        }
    }
}

fn ac_refine(t: &mut Tokens, zz: &[i16; 64], nonzero: u64, ss: usize, se: usize, al: u8) {
    let mask = nonzero & range_mask(ss, se);
    let mut eob = 0;
    let mut scan = mask;
    while scan != 0 {
        let k = scan.trailing_zeros() as usize;
        scan &= scan - 1;
        if u32::from(zz[k].unsigned_abs()) >> al == 1 {
            eob = k;
        }
    }
    let (mut run, mut pos, mut br) = (0usize, ss, Vec::new());
    let mut scan = mask;
    while scan != 0 {
        let k = scan.trailing_zeros() as usize;
        scan &= scan - 1;
        let magnitude = u32::from(zz[k].unsigned_abs()) >> al;
        if magnitude == 0 {
            continue;
        }
        run += k - pos;
        pos = k + 1;
        while run > 15 && k <= eob {
            t.flush_eobrun();
            t.symbol(0xF0);
            run -= 16;
            for b in core::mem::take(&mut br) {
                t.bits(u32::from(b), 1);
            }
        }
        if magnitude > 1 {
            br.push((magnitude & 1) as u8);
            continue;
        }
        t.flush_eobrun();
        t.symbol((run as u8) << 4 | 1);
        t.bits(u32::from(zz[k] >= 0), 1);
        for b in core::mem::take(&mut br) {
            t.bits(u32::from(b), 1);
        }
        run = 0;
    }
    run += (se + 1).saturating_sub(pos);
    if run > 0 || !br.is_empty() {
        t.eobrun += 1;
        t.be.extend_from_slice(&br);
        if t.eobrun == 0x7FFF || t.be.len() > 937 {
            t.flush_eobrun();
        }
    }
}

struct BitSink {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

fn has_ff(word: u32) -> bool {
    (!word).wrapping_sub(0x0101_0101) & word & 0x8080_8080 != 0
}

impl BitSink {
    fn put(&mut self, value: u32, len: u32) {
        self.acc = (self.acc << len) | u64::from(value & ((1u64 << len) - 1) as u32);
        self.n += len;
        if self.n >= 32 {
            self.n -= 32;
            let word = (self.acc >> self.n) as u32;
            if has_ff(word) {
                for byte in word.to_be_bytes() {
                    self.out.push(byte);
                    if byte == 0xFF {
                        self.out.push(0);
                    }
                }
            } else {
                self.out.extend_from_slice(&word.to_be_bytes());
            }
        }
    }

    fn flush_bytes(&mut self) {
        while self.n >= 8 {
            let byte = (self.acc >> (self.n - 8)) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0);
            }
            self.n -= 8;
        }
        self.acc &= (1u64 << self.n) - 1;
    }

    fn restart(&mut self, index: u8) {
        self.flush_bytes();
        if self.n > 0 {
            let pad = 8 - self.n;
            self.put((1 << pad) - 1, pad);
            self.flush_bytes();
        }
        self.out.extend_from_slice(&[0xFF, 0xD0 + index]);
    }

    fn finish(mut self) -> Vec<u8> {
        self.flush_bytes();
        if self.n > 0 {
            let pad = 8 - self.n;
            self.put((1 << pad) - 1, pad);
            self.flush_bytes();
        }
        self.out
    }
}

/// Table selectors of a scan component as libjpeg writes them: unused fields are zero.
fn selector(scan: &Scan, id: u8) -> u8 {
    match (scan.ss, scan.ah) {
        (0, 0) => id << 4,
        (0, _) => 0,
        _ => id,
    }
}

fn marker(out: &mut Vec<u8>, id: u8, payload: &[u8]) {
    out.extend_from_slice(&[0xFF, id]);
    out.extend_from_slice(&(payload.len() as u16 + 2).to_be_bytes());
    out.extend_from_slice(payload);
}

/// The scan scripts tried for `n` components: libjpeg's default and, when `search` is set, one without successive
/// approximation and one with a single bit of it; the smallest result is kept.
fn scripts(n: usize, search: bool) -> Vec<Vec<Scan>> {
    let all: Vec<usize> = (0..n).collect();
    let dc = |ah, al| Scan {
        comps: all.clone(),
        ss: 0,
        se: 0,
        ah,
        al,
    };
    let ac = |c: usize, ss, se, ah, al| Scan {
        comps: vec![c],
        ss,
        se,
        ah,
        al,
    };
    let colour = n == 3;
    let mut default = vec![dc(0, 1), ac(0, 1, 5, 0, 2)];
    if colour {
        default.extend([ac(2, 1, 63, 0, 1), ac(1, 1, 63, 0, 1)]);
    }
    default.extend([ac(0, 6, 63, 0, 2), ac(0, 1, 63, 2, 1), dc(1, 0)]);
    if colour {
        default.extend([ac(2, 1, 63, 1, 0), ac(1, 1, 63, 1, 0)]);
    }
    default.push(ac(0, 1, 63, 1, 0));

    let mut flat = vec![dc(0, 0), ac(0, 1, 5, 0, 0)];
    if colour {
        flat.extend([ac(1, 1, 63, 0, 0), ac(2, 1, 63, 0, 0)]);
    }
    flat.push(ac(0, 6, 63, 0, 0));

    let mut single = vec![dc(0, 1), ac(0, 1, 8, 0, 1)];
    if colour {
        single.extend([ac(1, 1, 63, 0, 1), ac(2, 1, 63, 0, 1)]);
    }
    single.push(ac(0, 9, 63, 0, 1));
    single.extend([ac(0, 1, 63, 1, 0), dc(1, 0)]);
    if colour {
        single.extend([ac(1, 1, 63, 1, 0), ac(2, 1, 63, 1, 0)]);
    }
    if search {
        vec![default, flat, single]
    } else {
        vec![default]
    }
}

pub(super) fn append_scans(
    out: &mut Vec<u8>,
    stash: &[Stored],
    comps: &[Geo],
    mcus: (usize, usize),
    single: bool,
    arithmetic: bool,
    restart: usize,
    cond: super::arith_enc::Cond,
    search: bool,
) -> Result<()> {
    let blocks: Vec<[i16; 64]> = stash.iter().map(coefficients).collect();
    let mut grids: Vec<Vec<usize>> = comps
        .iter()
        .map(|c| vec![0; c.width_in_blocks * c.height_in_blocks])
        .collect();
    let mut next = 0;
    if single {
        for slot in &mut grids[0] {
            *slot = next;
            next += 1;
        }
    } else {
        for my in 0..mcus.1 {
            for mx in 0..mcus.0 {
                for (ci, c) in comps.iter().enumerate() {
                    for yy in 0..c.v {
                        for xx in 0..c.h {
                            let (by, bx) = (my * c.v + yy, mx * c.h + xx);
                            if by < c.height_in_blocks && bx < c.width_in_blocks {
                                grids[ci][by * c.width_in_blocks + bx] = next;
                            }
                            next += 1;
                        }
                    }
                }
            }
        }
    }
    let run = |out: &mut Vec<u8>, script: &[Scan]| -> Result<()> {
        for scan in script {
            if arithmetic {
                let scan_blocks: Vec<(u8, u8, [i16; 64])> = if scan.ss == 0 {
                    stash
                        .iter()
                        .zip(&blocks)
                        .filter(|(b, _)| scan.comps.contains(&usize::from(b.comp)))
                        .map(|(b, block)| (b.comp, b.table, *block))
                        .collect()
                } else {
                    grids[scan.comps[0]]
                        .iter()
                        .map(|&i| (stash[i].comp, stash[i].table, blocks[i]))
                        .collect()
                };
                let mut dac = Vec::new();
                for table in 0..2u8 {
                    let used =
                        |f: &dyn Fn(&Scan) -> bool| f(scan) && scan.comps.iter().any(|&c| comps[c].table == table);
                    if used(&|s| s.ss == 0 && s.ah == 0) {
                        let c = cond.0[usize::from(table)];
                        dac.extend_from_slice(&[table, c.dc_u << 4 | c.dc_l]);
                    }
                    if used(&|s| s.se > 0) {
                        dac.extend_from_slice(&[0x10 | table, cond.0[usize::from(table)].ac_kx]);
                    }
                }
                if !dac.is_empty() {
                    marker(out, 0xCC, &dac);
                }
                let mut sos = vec![scan.comps.len() as u8];
                for &c in &scan.comps {
                    let id = comps[c].table;
                    sos.extend_from_slice(&[c as u8 + 1, selector(scan, id)]);
                }
                sos.extend_from_slice(&[scan.ss, scan.se, scan.ah << 4 | scan.al]);
                marker(out, 0xDA, &sos);
                let blocks_per_mcu = if scan.ss == 0 && !single {
                    comps.iter().map(|c| c.h * c.v).sum::<usize>()
                } else {
                    1
                };
                out.extend_from_slice(&super::arith_enc::encode_progressive_scan(
                    &scan_blocks,
                    usize::from(scan.ss),
                    usize::from(scan.se),
                    scan.ah,
                    scan.al,
                    super::arith_enc::Restarts {
                        interval: restart,
                        blocks_per_mcu,
                        cond,
                    },
                ));
                continue;
            }
            let mut t = Tokens {
                list: Vec::new(),
                eobrun: 0,
                be: Vec::new(),
                table: 0,
            };
            if scan.ss == 0 {
                let mut last = [0i32; 3];
                let blocks_per_mcu = if single {
                    1
                } else {
                    comps.iter().map(|c| c.h * c.v).sum::<usize>()
                };
                let mut seen = 0usize;
                for (b, block) in stash.iter().zip(&blocks) {
                    if !scan.comps.contains(&usize::from(b.comp)) {
                        continue;
                    }
                    if restart > 0
                        && seen > 0
                        && seen.is_multiple_of(blocks_per_mcu)
                        && (seen / blocks_per_mcu).is_multiple_of(restart)
                    {
                        t.list.push(Token::Restart);
                        last = [0; 3];
                    }
                    seen += 1;
                    let value = i32::from(block[0]) >> scan.al;
                    if scan.ah == 0 {
                        let diff = value - last[usize::from(b.comp)];
                        last[usize::from(b.comp)] = value;
                        let n = bit_length(diff.unsigned_abs());
                        t.table = b.table;
                        t.symbol(n);
                        t.bits((if diff < 0 { diff - 1 } else { diff }) as u32 & ((1 << n) - 1), n);
                    } else {
                        t.bits((value & 1) as u32, 1);
                    }
                }
            } else {
                let ci = scan.comps[0];
                t.table = comps[ci].table;
                for (n, &index) in grids[ci].iter().enumerate() {
                    if restart > 0 && n > 0 && n % restart == 0 {
                        t.flush_eobrun();
                        t.list.push(Token::Restart);
                    }
                    let zz = &blocks[index];
                    let nz = stash[index].nonzero;
                    if scan.ah == 0 {
                        ac_first(&mut t, zz, nz, usize::from(scan.ss), usize::from(scan.se), scan.al);
                    } else {
                        ac_refine(&mut t, zz, nz, usize::from(scan.ss), usize::from(scan.se), scan.al);
                    }
                }
                t.flush_eobrun();
            }

            let class = u8::from(scan.ss > 0);
            let mut counts = [[0i64; 256]; 2];
            for token in &t.list {
                if let Token::Symbol { table, symbol } = token {
                    counts[usize::from(*table)][usize::from(*symbol)] += 1;
                }
            }
            let mut codes = [[(0u32, 0u32); 256]; 2];
            for (table, count) in counts.iter().enumerate() {
                if count.iter().all(|&c| c == 0) {
                    continue;
                }
                let (bits, values) = optimal_table(count)?;
                let mut payload = vec![class << 4 | table as u8];
                payload.extend_from_slice(&bits);
                payload.extend_from_slice(&values);
                marker(out, 0xC4, &payload);
                let (mut code, mut k) = (0u32, 0usize);
                for len in 1..=16u32 {
                    for _ in 0..bits[len as usize - 1] {
                        codes[table][usize::from(values[k])] = (code, len);
                        code += 1;
                        k += 1;
                    }
                    code <<= 1;
                }
            }
            let mut sos = vec![scan.comps.len() as u8];
            for &c in &scan.comps {
                let id = comps[c].table;
                sos.extend_from_slice(&[c as u8 + 1, selector(scan, id)]);
            }
            sos.extend_from_slice(&[scan.ss, scan.se, scan.ah << 4 | scan.al]);
            marker(out, 0xDA, &sos);
            let mut sink = BitSink {
                out: Vec::new(),
                acc: 0,
                n: 0,
            };
            let mut restart_index = 0u8;
            for token in &t.list {
                match token {
                    Token::Symbol { table, symbol } => {
                        let (code, len) = codes[usize::from(*table)][usize::from(*symbol)];
                        sink.put(code, len);
                    }
                    Token::Bits { value, len } => sink.put(*value, u32::from(*len)),
                    Token::Restart => {
                        sink.restart(restart_index);
                        restart_index = (restart_index + 1) & 7;
                    }
                }
            }
            out.extend_from_slice(&sink.finish());
        }
        Ok(())
    };
    let mut best: Option<Vec<u8>> = None;
    for script in scripts(comps.len(), search) {
        let mut candidate = Vec::new();
        run(&mut candidate, &script)?;
        if best.as_ref().is_none_or(|b| candidate.len() < b.len()) {
            best = Some(candidate);
        }
    }
    out.extend_from_slice(&best.unwrap_or_default());
    Ok(())
}
