//! Extended sequential Huffman or arithmetic JPEG with 9 to 12 bits per sample (SOF0/SOF1, DICOM transfer syntax 1.2.840.10008.1.2.4.51
//! and libjpeg-turbo's 12-bit mode). Written for clarity, not speed: bit by bit Huffman decoding and a separable
//! floating point IDCT. Component counts 1, 3 and 4 (CMYK and YCCK, converted to RGB) and any integer sampling ratios, restart intervals, several
//! scans. Chroma is upsampled like libjpeg's "fancy" filter for 2x1 and 2x2 and by replication otherwise.
//! Progressive and arithmetic streams are decoded too, and the DCT frames of hierarchical files (`hierarchical.rs`).

use super::{
    arith::{self, Conditioning},
    enc::NATURAL_ORDER,
};
use crate::{ColorType, Error, Image, Limits, Result, prelude::*};

const CODEC: &str = "jpeg";

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

fn unsupported(m: impl core::fmt::Display) -> Error {
    Error::unsupported(CODEC, m)
}

#[derive(Clone, Default)]
struct Table {
    mincode: [i32; 17],
    maxcode: [i32; 18],
    valptr: [usize; 17],
    values: Vec<u8>,
}

impl Table {
    fn new(counts: &[u8], values: &[u8]) -> Result<Self> {
        let mut t = Self {
            values: values.to_vec(),
            ..Self::default()
        };
        let (mut code, mut k) = (0i32, 0usize);
        for len in 1..=16 {
            t.valptr[len] = k;
            t.mincode[len] = code;
            code += i32::from(counts[len - 1]);
            k += usize::from(counts[len - 1]);
            if i32::from(counts[len - 1]) > 0 && code > 1 << len {
                return Err(corrupt("oversubscribed Huffman table"));
            }
            t.maxcode[len] = if counts[len - 1] > 0 { code - 1 } else { -1 };
            code <<= 1;
        }
        t.maxcode[17] = i32::MAX;
        if k > values.len() {
            return Err(corrupt("short Huffman table").with_kind(crate::ErrorKind::Truncated));
        }
        Ok(t)
    }
}

struct Component {
    id: u8,
    h: usize,
    v: usize,
    quant: usize,
    blocks_w: usize,
    blocks_h: usize,
    coefs: Vec<i32>,
}

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    acc: u32,
    count: u32,
}

impl Bits<'_> {
    fn bit(&mut self) -> Result<u32> {
        if self.count == 0 {
            let b = *self
                .data
                .get(self.pos)
                .ok_or_else(|| corrupt("truncated scan").with_kind(crate::ErrorKind::Truncated))?;
            self.pos += 1;
            if b == 0xFF {
                if self.data.get(self.pos) == Some(&0) {
                    self.pos += 1;
                } else {
                    // a marker inside the entropy data: feed zeros like libjpeg
                    self.pos -= 1;
                    self.acc = 0;
                    self.count = 8;
                    return Ok(self.bit_from_acc());
                }
            }
            self.acc = u32::from(b);
            self.count = 8;
        }
        Ok(self.bit_from_acc())
    }

    fn bit_from_acc(&mut self) -> u32 {
        self.count -= 1;
        (self.acc >> self.count) & 1
    }

    fn receive(&mut self, n: u32) -> Result<i32> {
        let mut v = 0i32;
        for _ in 0..n {
            v = (v << 1) | self.bit()? as i32;
        }
        Ok(v)
    }

    fn symbol(&mut self, t: &Table) -> Result<u8> {
        let mut code = 0i32;
        for len in 1..=16usize {
            code = (code << 1) | self.bit()? as i32;
            if t.maxcode[len] >= 0 && code <= t.maxcode[len] && code >= t.mincode[len] {
                let at = t.valptr[len] + (code - t.mincode[len]) as usize;
                return t.values.get(at).copied().ok_or_else(|| corrupt("bad Huffman code"));
            }
        }
        Err(corrupt("bad Huffman code"))
    }

    fn restart(&mut self) -> Result<()> {
        self.count = 0;
        let marker = self
            .data
            .get(self.pos..self.pos + 2)
            .ok_or_else(|| corrupt("truncated scan").with_kind(crate::ErrorKind::Truncated))?;
        if marker[0] != 0xFF || !(0xD0..=0xD7).contains(&marker[1]) {
            return Err(corrupt("missing restart marker"));
        }
        self.pos += 2;
        Ok(())
    }
}

fn extend(v: i32, s: u32) -> i32 {
    if s == 0 || v >= 1 << (s - 1) {
        v
    } else {
        v - (1 << s) + 1
    }
}

pub(super) struct Frame {
    precision: u32,
    /// A differential frame of a hierarchical file (SOF5, SOF6, SOF13, SOF14).
    differential: bool,
    width: usize,
    height: usize,
    comps: Vec<Component>,
    hmax: usize,
    vmax: usize,
}

fn be16(b: &[u8], at: usize) -> Result<usize> {
    b.get(at..at + 2)
        .map(|s| usize::from(u16::from_be_bytes([s[0], s[1]])))
        .ok_or_else(|| corrupt("truncated segment").with_kind(crate::ErrorKind::Truncated))
}

fn parse(data: &[u8], limits: &Limits) -> Result<(Frame, [[u16; 64]; 4], Option<u8>)> {
    parse_frame(data, limits, false)
}

/// `differential_ok` lets the differential frames of a hierarchical file through.
fn parse_frame(data: &[u8], limits: &Limits, differential_ok: bool) -> Result<(Frame, [[u16; 64]; 4], Option<u8>)> {
    if !data.starts_with(&[0xFF, 0xD8]) {
        return Err(corrupt("missing SOI").with_kind(crate::ErrorKind::BadHeader));
    }
    let mut quant = [[0u16; 64]; 4];
    let mut dc: [Option<Table>; 4] = Default::default();
    let mut ac: [Option<Table>; 4] = Default::default();
    let mut frame: Option<Frame> = None;
    let mut restart_interval = 0usize;
    let mut conditioning = Conditioning::default();
    let mut arithmetic = false;
    let mut progressive = false;
    let mut adobe_transform = None;
    let mut at = 2;
    let mut scans = 0;
    loop {
        while data.get(at) == Some(&0xFF) && data.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        let (Some(&0xFF), Some(&marker)) = (data.get(at), data.get(at + 1)) else {
            return Err(corrupt("expected a marker"));
        };
        at += 2;
        if marker == 0xD9 {
            break;
        }
        if marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
            continue;
        }
        let len = be16(data, at)?;
        let seg = data
            .get(at + 2..at + len)
            .ok_or_else(|| corrupt("truncated segment").with_kind(crate::ErrorKind::Truncated))?;
        at += len;
        match marker {
            0xDB => {
                let mut s = seg;
                while let Some((&pq_tq, rest)) = s.split_first() {
                    let (wide, id) = (pq_tq >> 4 != 0, usize::from(pq_tq & 15));
                    let n = if wide { 128 } else { 64 };
                    let body = rest
                        .get(..n)
                        .ok_or_else(|| corrupt("short DQT").with_kind(crate::ErrorKind::Truncated))?;
                    let table = quant.get_mut(id).ok_or_else(|| corrupt("bad DQT id"))?;
                    for k in 0..64 {
                        table[NATURAL_ORDER[k]] = if wide {
                            u16::from_be_bytes([body[2 * k], body[2 * k + 1]])
                        } else {
                            u16::from(body[k])
                        };
                    }
                    s = &rest[n..];
                }
            }
            0xC4 => {
                let mut s = seg;
                while s.len() >= 17 {
                    let (class, id) = (s[0] >> 4, usize::from(s[0] & 15));
                    let total: usize = s[1..17].iter().map(|&c| usize::from(c)).sum();
                    let values = s
                        .get(17..17 + total)
                        .ok_or_else(|| corrupt("short DHT").with_kind(crate::ErrorKind::Truncated))?;
                    let table = Table::new(&s[1..17], values)?;
                    let slot = if class == 0 { dc.get_mut(id) } else { ac.get_mut(id) };
                    *slot.ok_or_else(|| corrupt("bad DHT id"))? = Some(table);
                    s = &s[17 + total..];
                }
            }
            0xC0 | 0xC1 | 0xC2 | 0xC9 | 0xCA | 0xC5 | 0xC6 | 0xCD | 0xCE
                if differential_ok || !matches!(marker, 0xC5 | 0xC6 | 0xCD | 0xCE) =>
            {
                arithmetic = marker >= 0xC9;
                progressive = matches!(marker, 0xC2 | 0xCA | 0xC6 | 0xCE);
                let differential = matches!(marker, 0xC5 | 0xC6 | 0xCD | 0xCE);
                if frame.is_some() || seg.len() < 6 {
                    return Err(corrupt("bad SOF"));
                }
                let precision = u32::from(seg[0]);
                let (height, width, n) = (be16(seg, 1)?, be16(seg, 3)?, usize::from(seg[5]));
                if !(8..=12).contains(&precision)
                    || width == 0
                    || height == 0
                    || !matches!(n, 1 | 3 | 4)
                    || seg.len() < 6 + 3 * n
                {
                    return Err(unsupported(format!("{precision}-bit, {n} components")));
                }
                limits.check(width as u32, height as u32, n, 2)?;
                let comps: Vec<Component> = (0..n)
                    .map(|i| {
                        let c = &seg[6 + 3 * i..9 + 3 * i];
                        Component {
                            id: c[0],
                            h: usize::from(c[1] >> 4),
                            v: usize::from(c[1] & 15),
                            quant: usize::from(c[2] & 3),
                            blocks_w: 0,
                            blocks_h: 0,
                            coefs: Vec::new(),
                        }
                    })
                    .collect();
                if comps.iter().any(|c| !(1..=4).contains(&c.h) || !(1..=4).contains(&c.v)) {
                    return Err(corrupt("bad sampling factors"));
                }
                let (hmax, vmax) = (
                    comps.iter().map(|c| c.h).max().unwrap_or(1),
                    comps.iter().map(|c| c.v).max().unwrap_or(1),
                );
                if comps.iter().any(|c| hmax % c.h != 0 || vmax % c.v != 0) {
                    return Err(unsupported("fractional chroma sampling ratios"));
                }
                let mut frame_ = Frame {
                    precision,
                    differential,
                    width,
                    height,
                    comps,
                    hmax,
                    vmax,
                };
                let (mcux, mcuy) = (width.div_ceil(8 * hmax), height.div_ceil(8 * vmax));
                for c in &mut frame_.comps {
                    c.blocks_w = mcux * c.h;
                    c.blocks_h = mcuy * c.v;
                    c.coefs = vec![0; c.blocks_w * c.blocks_h * 64];
                }
                frame = Some(frame_);
            }
            0xC3 | 0xC5..=0xC7 | 0xCB | 0xCD..=0xCF => {
                return Err(unsupported(format!("SOF{}", marker - 0xC0)));
            }
            0xDE => return Err(unsupported("hierarchical frames (DHP)")),
            0xCC => {
                for pair in seg.as_chunks::<2>().0 {
                    let (index, value) = (usize::from(pair[0]), pair[1]);
                    if index >= 32 {
                        return Err(corrupt("bad DAC index"));
                    }
                    if index >= 16 {
                        conditioning.ac_k[index - 16] = value;
                    } else {
                        let (l, u) = (value & 15, value >> 4);
                        if l > u {
                            return Err(corrupt("bad DAC value"));
                        }
                        conditioning.dc_l[index] = l;
                        conditioning.dc_u[index] = u;
                    }
                }
            }
            0xDD => restart_interval = be16(seg, 0)?,
            0xEE if seg.starts_with(b"Adobe") && seg.len() >= 12 => adobe_transform = Some(seg[11]),
            0xDA => {
                let f = frame.as_mut().ok_or_else(|| corrupt("scan before frame"))?;
                at = decode_scan(
                    f,
                    seg,
                    data,
                    at,
                    &dc,
                    &ac,
                    restart_interval,
                    arithmetic.then_some(conditioning),
                    progressive,
                )?;
                scans += 1;
            }
            _ => {}
        }
    }
    let f = frame.ok_or_else(|| corrupt("no frame"))?;
    if scans == 0 {
        return Err(corrupt("no scan"));
    }
    Ok((f, quant, adobe_transform))
}

#[derive(Clone, Copy)]
struct Pass {
    ss: usize,
    se: usize,
    ah: u32,
    al: u32,
    progressive: bool,
}

impl Pass {
    fn dc(self) -> bool {
        self.progressive && self.ss == 0
    }
}

struct Huffman<'a> {
    bits: Bits<'a>,
    eob_run: u32,
}

impl Huffman<'_> {
    fn block(
        &mut self,
        pass: Pass,
        block: &mut [i32],
        pred: &mut i32,
        tables: (Option<&Table>, Option<&Table>),
    ) -> Result<()> {
        let missing = |what| corrupt(what);
        if !pass.progressive {
            let (dc_table, ac_table) = (
                tables.0.ok_or_else(|| missing("missing DC table"))?,
                tables.1.ok_or_else(|| missing("missing AC table"))?,
            );
            let s = u32::from(self.bits.symbol(dc_table)?);
            if s > 16 {
                return Err(corrupt("bad DC size"));
            }
            *pred += extend(self.bits.receive(s)?, s);
            block[0] = *pred;
            return self.ac_first(block, ac_table, 1, 63, 0);
        }
        if pass.dc() {
            if pass.ah == 0 {
                let dc_table = tables.0.ok_or_else(|| missing("missing DC table"))?;
                let s = u32::from(self.bits.symbol(dc_table)?);
                if s > 16 {
                    return Err(corrupt("bad DC size"));
                }
                *pred += extend(self.bits.receive(s)?, s);
                block[0] = *pred << pass.al;
            } else if self.bits.bit()? != 0 {
                block[0] |= 1 << pass.al;
            }
            return Ok(());
        }
        let ac_table = tables.1.ok_or_else(|| missing("missing AC table"))?;
        if pass.ah == 0 {
            self.ac_first(block, ac_table, pass.ss, pass.se, pass.al)
        } else {
            self.ac_refine(block, ac_table, pass)
        }
    }

    fn eob_run_length(&mut self, r: u32) -> Result<u32> {
        let extra = if r > 0 { self.bits.receive(r)? as u32 } else { 0 };
        Ok((1 << r) + extra)
    }

    fn ac_first(&mut self, block: &mut [i32], table: &Table, ss: usize, se: usize, al: u32) -> Result<()> {
        if self.eob_run > 0 {
            self.eob_run -= 1;
            return Ok(());
        }
        let mut k = ss;
        while k <= se {
            let rs = self.bits.symbol(table)?;
            let (run, size) = (usize::from(rs >> 4), u32::from(rs & 15));
            if size != 0 {
                k += run;
                if k > se {
                    return Err(corrupt("AC index past the block"));
                }
                block[NATURAL_ORDER[k]] = extend(self.bits.receive(size)?, size) << al;
            } else if run == 15 {
                k += 15;
            } else {
                self.eob_run = self.eob_run_length(run as u32)? - 1;
                break;
            }
            k += 1;
        }
        Ok(())
    }

    fn ac_refine(&mut self, block: &mut [i32], table: &Table, pass: Pass) -> Result<()> {
        let (p1, m1) = (1i32 << pass.al, -1i32 << pass.al);
        let mut k = pass.ss;
        if self.eob_run == 0 {
            while k <= pass.se {
                let rs = self.bits.symbol(table)?;
                let (mut run, size) = (i32::from(rs >> 4), rs & 15);
                let mut value = 0;
                if size != 0 {
                    if size != 1 {
                        return Err(corrupt("bad refinement size"));
                    }
                    value = if self.bits.bit()? != 0 { p1 } else { m1 };
                } else if run != 15 {
                    self.eob_run = self.eob_run_length(run as u32)?;
                    break;
                }
                while k <= pass.se {
                    let at = NATURAL_ORDER[k];
                    if block[at] != 0 {
                        self.refine_bit(&mut block[at], p1, m1)?;
                    } else {
                        run -= 1;
                        if run < 0 {
                            break;
                        }
                    }
                    k += 1;
                }
                if value != 0 {
                    block[*NATURAL_ORDER.get(k).ok_or_else(|| corrupt("AC index past the block"))?] = value;
                }
                k += 1;
            }
        }
        if self.eob_run > 0 {
            while k <= pass.se {
                let at = NATURAL_ORDER[k];
                if block[at] != 0 {
                    self.refine_bit(&mut block[at], p1, m1)?;
                }
                k += 1;
            }
            self.eob_run -= 1;
        }
        Ok(())
    }

    fn refine_bit(&mut self, coef: &mut i32, p1: i32, m1: i32) -> Result<()> {
        if self.bits.bit()? != 0 && *coef & p1 == 0 {
            *coef += if *coef >= 0 { p1 } else { m1 };
        }
        Ok(())
    }
}

fn decode_scan(
    f: &mut Frame,
    header: &[u8],
    data: &[u8],
    start: usize,
    dc: &[Option<Table>; 4],
    ac: &[Option<Table>; 4],
    restart_interval: usize,
    arithmetic: Option<Conditioning>,
    progressive: bool,
) -> Result<usize> {
    let n = usize::from(
        *header
            .first()
            .ok_or_else(|| corrupt("short SOS").with_kind(crate::ErrorKind::Truncated))?,
    );
    if n == 0 || n > f.comps.len() || header.len() < 4 + 2 * n {
        return Err(corrupt("bad SOS"));
    }
    let mut members = Vec::new();
    for i in 0..n {
        let (id, tables) = (header[1 + 2 * i], header[2 + 2 * i]);
        let index = f
            .comps
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| corrupt("unknown scan component"))?;
        members.push((index, usize::from(tables >> 4) & 3, usize::from(tables & 15) & 3));
    }
    // Sequential frames code the whole band whatever Ss, Se, Ah and Al say (libjpeg only warns; seen in DICOM files).
    let (ss, se, a) = if progressive {
        (header[1 + 2 * n], header[2 + 2 * n], header[3 + 2 * n])
    } else {
        (0, 63, 0)
    };
    let pass = Pass {
        ss: usize::from(ss),
        se: usize::from(se),
        ah: u32::from(a >> 4),
        al: u32::from(a & 15),
        progressive,
    };
    if progressive {
        let valid = pass.se <= 63
            && pass.ss <= pass.se
            && (pass.ss > 0 || pass.se == 0)
            && (pass.ss == 0 || n == 1)
            && pass.al <= 13
            && (pass.ah == 0 || pass.ah == pass.al + 1);
        if !valid {
            return Err(corrupt("bad progressive scan parameters"));
        }
    }
    let mut huffman = Huffman {
        bits: Bits {
            data,
            pos: start,
            acc: 0,
            count: 0,
        },
        eob_run: 0,
    };
    let mut arith = arithmetic.map(|cond| arith::Decoder::new(data, start, cond, f.differential));
    let mut pred = vec![0i32; members.len()];
    let (mcux, mcuy) = (f.width.div_ceil(8 * f.hmax), f.height.div_ceil(8 * f.vmax));
    let (units_x, units_y) = if n == 1 {
        let c = &f.comps[members[0].0];
        (
            (f.width * c.h).div_ceil(8 * f.hmax),
            (f.height * c.v).div_ceil(8 * f.vmax),
        )
    } else {
        (mcux, mcuy)
    };
    let mut done = 0usize;
    for uy in 0..units_y {
        for ux in 0..units_x {
            if restart_interval > 0 && done > 0 && done.is_multiple_of(restart_interval) {
                match arith.as_mut() {
                    Some(a) => a.restart()?,
                    None => huffman.bits.restart()?,
                }
                huffman.eob_run = 0;
                pred.fill(0);
            }
            done += 1;
            for (slot, &(ci, td, ta)) in members.iter().enumerate() {
                let (h, v) = if n == 1 { (1, 1) } else { (f.comps[ci].h, f.comps[ci].v) };
                let tables = (dc[td].as_ref(), ac[ta].as_ref());
                for by in 0..v {
                    for bx in 0..h {
                        if f.differential {
                            pred[slot] = 0;
                        }
                        let (x, y) = (ux * h + bx, uy * v + by);
                        let c = &mut f.comps[ci];
                        let block = &mut c.coefs[(y * c.blocks_w + x) * 64..][..64];
                        match arith.as_mut() {
                            None => huffman.block(pass, block, &mut pred[slot], tables)?,
                            Some(a) if !progressive => a.block(block, slot, td, ta)?,
                            Some(a) if pass.dc() && pass.ah == 0 => a.dc_first(block, slot, td, pass.al)?,
                            Some(a) if pass.dc() => a.dc_refine(block, pass.al),
                            Some(a) if pass.ah == 0 => a.ac_first(block, ta, pass.ss, pass.se, pass.al)?,
                            Some(a) => a.ac_refine(block, ta, pass.ss, pass.se, pass.al)?,
                        }
                    }
                }
            }
        }
    }
    let mut p = arith.as_ref().map_or(huffman.bits.pos, arith::Decoder::position);
    while p + 1 < data.len() && !(data[p] == 0xFF && data[p + 1] != 0 && !(0xD0..=0xD7).contains(&data[p + 1])) {
        p += 1;
    }
    Ok(p)
}

/// Rows are output positions, columns frequencies; only the first `n` of each are used for an `n` x `n` reduced block
/// (the 1/8 scaling of an orthonormal n-point IDCT cancels its sqrt(2/n), so the factor stays 0.5 for every `n`).
fn idct_table(n: usize) -> [[f64; 8]; 8] {
    let mut t = [[0.0; 8]; 8];
    for (x, row) in t.iter_mut().enumerate().take(n) {
        for (u, v) in row.iter_mut().enumerate().take(n) {
            let cu = if u == 0 { core::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
            *v = 0.5 * cu * ((2 * x + 1) as f64 * u as f64 * core::f64::consts::PI / (2 * n) as f64).cos();
        }
    }
    t
}

/// `f64::round` without the libm call; exact for the magnitudes an IDCT produces.
#[inline(always)]
fn round_half_away(x: f64) -> i32 {
    if x >= 0.0 {
        (x + 0.5) as i32
    } else {
        -((0.5 - x) as i32)
    }
}

/// Samples of one component with `n` x `n` pixels per block (8 is the full size, 4, 2 and 1 drop the high frequencies).
fn plane_samples(f: &Frame, c: &Component, quant: &[u16; 64], n: usize) -> Vec<i32> {
    #[cfg(target_arch = "x86_64")]
    if crate::cpu::cpu_has!("avx2") {
        // SAFETY: AVX2 was just detected.
        return unsafe { plane_samples_avx2(f, c, quant, n) };
    }
    plane_samples_body(f, c, quant, n)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn plane_samples_avx2(f: &Frame, c: &Component, quant: &[u16; 64], n: usize) -> Vec<i32> {
    plane_samples_body(f, c, quant, n)
}

#[inline(always)]
fn plane_samples_body(f: &Frame, c: &Component, quant: &[u16; 64], n: usize) -> Vec<i32> {
    let table = idct_table(n);
    let table_t: [[f64; 8]; 8] = core::array::from_fn(|v| core::array::from_fn(|x| table[x][v]));
    let (pw, ph) = (c.blocks_w * n, c.blocks_h * n);
    let mut out = vec![0i32; pw * ph];
    let (shift, max) = if f.differential {
        (0.0, i32::MAX)
    } else {
        (f64::from(1u32 << (f.precision - 1)), (1i32 << f.precision) - 1)
    };
    for by in 0..c.blocks_h {
        for bx in 0..c.blocks_w {
            let block = &c.coefs[(by * c.blocks_w + bx) * 64..][..64];
            let mut deq = [0f64; 64];
            let mut cols = [0usize; 8];
            for u in 0..n {
                for v in 0..n {
                    let k = u * 8 + v;
                    if block[k] != 0 {
                        deq[k] = f64::from(block[k]) * f64::from(quant[k]);
                        cols[u] = v + 1;
                    }
                }
            }
            let mut tmp = [0f64; 64];
            let mut rows = 0;
            for u in 0..n {
                if cols[u] == 0 {
                    continue;
                }
                rows = u + 1;
                if n == 8 {
                    let mut acc = [0f64; 8];
                    for v in 0..cols[u] {
                        let d = deq[u * 8 + v];
                        for x in 0..8 {
                            acc[x] += table_t[v][x] * d;
                        }
                    }
                    tmp[u * 8..u * 8 + 8].copy_from_slice(&acc);
                } else {
                    for x in 0..n {
                        tmp[u * 8 + x] = (0..cols[u]).map(|v| table[x][v] * deq[u * 8 + v]).sum();
                    }
                }
            }
            for y in 0..n {
                let mut acc = [0f64; 8];
                for u in 0..rows {
                    let t = table[y][u];
                    for x in 0..8 {
                        acc[x] += t * tmp[u * 8 + x];
                    }
                }
                for x in 0..n {
                    out[(by * n + y) * pw + bx * n + x] = round_half_away(acc[x] + shift).clamp(-max, max);
                }
            }
        }
    }
    out
}

/// libjpeg's triangle filters (`jdsample.c`): 2x1, 2x2 and 1x2 chroma, `w` x `h` input samples in rows of `pw`.
/// Rows beyond the image repeat the edge row, like libjpeg's context rows.
fn upsample_fancy(src: &[i32], pw: usize, w: usize, h: usize, rx: usize, ry: usize) -> Vec<i32> {
    let (ow, oh) = (w * rx, h * ry);
    let mut out = vec![0i32; ow * oh];
    for oy in 0..oh {
        let near = oy / ry;
        let far = if ry == 1 {
            near
        } else if oy % 2 == 0 {
            near.saturating_sub(1)
        } else {
            (near + 1).min(h - 1)
        };
        let row = &mut out[oy * ow..(oy + 1) * ow];
        let (n, f) = (&src[near * pw..near * pw + w], &src[far * pw..far * pw + w]);
        match (rx, ry) {
            (2, 1) => {
                for x in 0..w {
                    let left = if x == 0 { None } else { Some(n[x - 1]) };
                    let right = n.get(x + 1).copied();
                    row[2 * x] = left.map_or(n[x], |l| (3 * n[x] + l + 1) >> 2);
                    row[2 * x + 1] = right.map_or(n[x], |r| (3 * n[x] + r + 2) >> 2);
                }
            }
            (2, 2) => {
                let sum = |x: usize| 3 * n[x] + f[x];
                for x in 0..w {
                    let this = sum(x);
                    row[2 * x] = if x == 0 {
                        (this * 4 + 8) >> 4
                    } else {
                        (this * 3 + sum(x - 1) + 8) >> 4
                    };
                    row[2 * x + 1] = if x + 1 == w {
                        (this * 4 + 7) >> 4
                    } else {
                        (this * 3 + sum(x + 1) + 7) >> 4
                    };
                }
            }
            _ => {
                let bias = if oy % 2 == 0 { 1 } else { 2 };
                for x in 0..w {
                    row[x] = (3 * n[x] + f[x] + bias) >> 2;
                }
            }
        }
    }
    out
}

/// The quantised coefficients of an 8-bit gray, three or four-component stream (any entropy coding the decoder knows),
/// for the lossless transformations.
pub(super) fn coefficients(data: &[u8], limits: &Limits) -> Result<super::dec::Coefficients> {
    coefficients_of_components(data, limits, true).map(|(c, _)| c)
}

/// The coefficients and the Adobe colour transform byte, if the stream has one.
pub(super) fn coefficients_with_transform(
    data: &[u8],
    limits: &Limits,
) -> Result<(super::dec::Coefficients, Option<u8>)> {
    coefficients_of_components(data, limits, true)
}

fn coefficients_of_components(
    data: &[u8],
    limits: &Limits,
    four: bool,
) -> Result<(super::dec::Coefficients, Option<u8>)> {
    use super::dec::{CoefComp, Coefficients};
    let (f, quant, adobe_transform) = parse(data, limits)?;
    let gray_ok = f.comps.len() == 1 && f.comps[0].h == 1 && f.comps[0].v == 1;
    if f.precision != 8 && !(f.precision == 12 && (gray_ok || f.comps.len() == 3)) {
        return Err(unsupported(
            "coefficients of a stream with another precision than 8 or 12",
        ));
    }
    if !(gray_ok || f.comps.len() == 3 || (four && f.comps.len() == 4)) {
        return Err(unsupported(
            "coefficients of four-component (outside the transformations) or oddly sampled gray streams",
        ));
    }
    let comps = f
        .comps
        .iter()
        .map(|c| CoefComp {
            id: c.id,
            h: c.h,
            v: c.v,
            blocks_w: c.blocks_w,
            blocks_h: c.blocks_h,
            quant: quant[c.quant],
            blocks: c
                .coefs
                .as_chunks::<64>()
                .0
                .iter()
                .map(|b| core::array::from_fn(|i| b[i] as i16))
                .collect(),
        })
        .collect();
    Ok((
        Coefficients {
            width: f.width,
            height: f.height,
            precision: f.precision as u8,
            comps,
        },
        adobe_transform,
    ))
}

/// One frame of a hierarchical file: every component at its own size (`id`, sampling factors, plane), differential
/// frames as signed differences without the level shift.
pub(super) fn frame_components(
    data: &[u8],
    limits: &Limits,
) -> Result<(u32, Vec<(u8, usize, usize, crate::codecs::jpeg_hierarchy::Plane)>)> {
    let (f, quant, _) = parse_frame(data, limits, true)?;
    let comps = f
        .comps
        .iter()
        .map(|c| {
            let samples = plane_samples(&f, c, &quant[c.quant], 8);
            let pw = c.blocks_w * 8;
            let (cw, ch) = ((f.width * c.h).div_ceil(f.hmax), (f.height * c.v).div_ceil(f.vmax));
            let plane = crate::codecs::jpeg_hierarchy::Plane {
                width: cw,
                height: ch,
                samples: (0..ch).flat_map(|y| samples[y * pw..y * pw + cw].to_vec()).collect(),
            };
            (c.id, c.h, c.v, plane)
        })
        .collect();
    Ok((f.precision, comps))
}

/// The final components of a hierarchical file (each `width` x `height` of its sampling) to an image.
pub(super) fn hierarchical_image(
    (w, h): (usize, usize),
    precision: u32,
    comps: &[(u8, usize, usize, crate::codecs::jpeg_hierarchy::Plane)],
    adobe_transform: Option<u8>,
) -> Result<Image> {
    let hmax = comps.iter().map(|c| c.1).max().unwrap_or(1);
    let vmax = comps.iter().map(|c| c.2).max().unwrap_or(1);
    if comps.iter().any(|c| hmax % c.1 != 0 || vmax % c.2 != 0) || !matches!(comps.len(), 1 | 3 | 4) {
        return Err(unsupported("fractional sampling ratios or component count"));
    }
    let max = (1i32 << precision) - 1;
    let planes: Vec<Vec<i32>> = comps
        .iter()
        .map(|(_, ch, cv, p)| {
            let clamped: Vec<i32> = p.samples.iter().map(|&v| v.clamp(0, max)).collect();
            let size = (p.width, p.height);
            to_full_size(&clamped, size, size, (hmax / ch, vmax / cv), (w, h), comps.len() == 3)
        })
        .collect();
    let ids: Vec<u8> = comps.iter().map(|c| c.0).collect();
    planes_to_image((w, h), precision, &ids, adobe_transform, &planes)
}

/// `size` 1 to 8 decodes at size/8 of the full size with a reduced IDCT (`ceil(side * size / 8)` per side).
pub(crate) fn decode(data: &[u8], limits: &Limits, size: usize) -> Result<Image> {
    let (f, quant, adobe_transform) = parse(data, limits)?;
    assemble(&f, &quant, adobe_transform, size.clamp(1, 8))
}

/// Width, height and the ink amounts (0 none, 255 full) of a four-component 8-bit stream, interleaved C, M, Y, K.
pub(crate) fn decode_cmyk(data: &[u8], limits: &Limits) -> Result<(usize, usize, Vec<u8>)> {
    let (w, h, bits, wide) = decode_cmyk16(data, limits)?;
    if bits != 8 {
        return Err(unsupported("8-bit CMYK output of a stream with another precision"));
    }
    Ok((w, h, wide.into_iter().map(|v| v as u8).collect()))
}

/// Width, height, precision (8 or 12) and the ink amounts (0 none, `2^bits - 1` full) of a four-component stream.
/// Adobe streams store inverted values and YCCK is converted to CMYK first, the same steps `assemble` takes before it
/// converts to RGB.
pub(crate) fn decode_cmyk16(data: &[u8], limits: &Limits) -> Result<(usize, usize, u32, Vec<u16>)> {
    let (f, quant, adobe_transform) = parse(data, limits)?;
    if f.comps.len() != 4 {
        return Err(unsupported("CMYK output of streams without four components"));
    }
    let planes = full_planes(&f, &quant, 8);
    let (w, h) = (f.width, f.height);
    let max = (1i32 << f.precision) - 1;
    let half = f64::from(1u32 << (f.precision - 1));
    let inverted = adobe_transform.is_some();
    let ycck = adobe_transform == Some(2);
    let mut out = Vec::with_capacity(w * h * 4);
    for i in 0..w * h {
        let mut cmy = [planes[0][i], planes[1][i], planes[2][i]];
        if ycck {
            let (y, cb, cr) = (f64::from(cmy[0]), f64::from(cmy[1]) - half, f64::from(cmy[2]) - half);
            let rgb = [
                (y + 1.402 * cr).round() as i32,
                (y - 0.344_136 * cb - 0.714_136 * cr).round() as i32,
                (y + 1.772 * cb).round() as i32,
            ];
            cmy = rgb.map(|v| max - v.clamp(0, max));
        }
        for v in cmy.into_iter().chain([planes[3][i]]) {
            let v = v.clamp(0, max);
            out.push((if inverted { max - v } else { v }) as u16);
        }
    }
    Ok((w, h, f.precision, out))
}

/// Width, height and the unconverted component planes (Y, Cb, Cr or gray) upsampled to full size, 8-bit streams only.
#[cfg(all(feature = "jpeg", any(feature = "heif", feature = "avif")))]
pub(crate) fn decode_planes(data: &[u8], limits: &Limits) -> Result<(usize, usize, Vec<Vec<u8>>)> {
    let (w, h, planes) = decode_stored_planes(data, limits)?;
    if !matches!(planes.len(), 1 | 3) {
        return Err(unsupported("planes of CMYK streams"));
    }
    Ok((w, h, planes))
}

/// Width, height and every component plane upsampled to full size and left as stored (no colour conversion, Adobe
/// inversion kept), 8-bit streams only.
pub(crate) fn decode_stored_planes(data: &[u8], limits: &Limits) -> Result<(usize, usize, Vec<Vec<u8>>)> {
    let (f, quant, _) = parse(data, limits)?;
    if f.precision != 8 {
        return Err(unsupported("planes of non 8-bit streams"));
    }
    let planes = full_planes(&f, &quant, 8);
    let bytes = planes
        .into_iter()
        .map(|p| p.into_iter().map(|v| v.clamp(0, 255) as u8).collect())
        .collect();
    Ok((f.width, f.height, bytes))
}

fn full_planes(f: &Frame, quant: &[[u16; 64]; 4], n: usize) -> Vec<Vec<i32>> {
    let (w, h) = ((f.width * n).div_ceil(8), (f.height * n).div_ceil(8));
    let mut planes: Vec<Vec<i32>> = Vec::new();
    for c in &f.comps {
        let samples = plane_samples(f, c, &quant[c.quant], n);
        let (pw, ph) = (c.blocks_w * n, c.blocks_h * n);
        let cw = ((f.width * c.h * n).div_ceil(f.hmax * 8)).min(pw);
        let ch = ((f.height * c.v * n).div_ceil(f.vmax * 8)).min(ph);
        let ratio = (f.hmax / c.h, f.vmax / c.v);
        planes.push(to_full_size(
            &samples,
            (pw, ph),
            (cw, ch),
            ratio,
            (w, h),
            f.comps.len() == 3 && n > 1,
        ));
    }
    planes
}

/// A component plane (`stride` x `rows` samples of which `size` are real) upsampled by `ratio` and cut to `full`;
/// `fancy` uses the triangle filter for 2x1, 2x2 and 1x2, the rest repeats samples. Like libjpeg, the horizontal filters
/// need more than two samples in a row.
fn to_full_size(
    samples: &[i32],
    (pw, ph): (usize, usize),
    (cw, ch): (usize, usize),
    (rx, ry): (usize, usize),
    (w, h): (usize, usize),
    fancy: bool,
) -> Vec<i32> {
    match (rx, ry) {
        (1, 1) => {
            let mut out = Vec::with_capacity(w * h);
            for y in 0..h {
                out.extend_from_slice(&samples[y * pw..y * pw + w]);
            }
            out
        }
        (2, 1 | 2) | (1, 2) if fancy && (rx == 1 || cw > 2) => {
            let up = upsample_fancy(samples, pw, cw, ch, rx, ry);
            let uw = cw * rx;
            (0..h)
                .flat_map(|y| (0..w).map(move |x| (x.min(uw - 1), y)))
                .map(|(x, y)| up[y.min(ch * ry - 1) * uw + x])
                .collect()
        }
        _ => (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| samples[(y / ry).min(ph - 1) * pw + (x / rx).min(pw - 1)])
            .collect(),
    }
}

fn assemble(f: &Frame, quant: &[[u16; 64]; 4], adobe_transform: Option<u8>, n: usize) -> Result<Image> {
    let (w, h) = ((f.width * n).div_ceil(8), (f.height * n).div_ceil(8));
    let planes = full_planes(f, quant, n);
    let ids: Vec<u8> = f.comps.iter().map(|c| c.id).collect();
    planes_to_image((w, h), f.precision, &ids, adobe_transform, &planes)
}

/// Full-size component planes to an image: gray, YCbCr or RGB (by Adobe transform 0 or the component ids `RGB`) to
/// RGB, CMYK and YCCK to RGB.
pub(super) fn planes_to_image(
    (w, h): (usize, usize),
    precision: u32,
    ids: &[u8],
    adobe_transform: Option<u8>,
    planes: &[Vec<i32>],
) -> Result<Image> {
    let bits = precision as u8;
    let max = (1i32 << precision) - 1;
    let half = 1i32 << (precision - 1);
    let ycc_to_rgb = |y: i32, cb: i32, cr: i32| {
        let (cb, cr, y) = (f64::from(cb - half), f64::from(cr - half), f64::from(y));
        [
            round_half_away(y + 1.402 * cr),
            round_half_away(y - 0.344_136 * cb - 0.714_136 * cr),
            round_half_away(y + 1.772 * cb),
        ]
    };
    let out: Vec<u16> = match planes.len() {
        1 => planes[0].iter().map(|&v| v.clamp(0, max) as u16).collect(),
        3 => {
            let rgb_ids = ids == b"RGB";
            let direct = adobe_transform == Some(0) || rgb_ids;
            (0..w * h)
                .flat_map(|i| {
                    let (y, cb, cr) = (planes[0][i], planes[1][i], planes[2][i]);
                    if direct { [y, cb, cr] } else { ycc_to_rgb(y, cb, cr) }
                })
                .map(|v| v.clamp(0, max) as u16)
                .collect()
        }
        _ => {
            let inverted = adobe_transform.is_some();
            let ycck = adobe_transform == Some(2);
            let mut out = Vec::with_capacity(w * h * 3);
            for i in 0..w * h {
                let mut cmy = [planes[0][i], planes[1][i], planes[2][i]];
                if ycck {
                    cmy = ycc_to_rgb(cmy[0], cmy[1], cmy[2]).map(|v| max - v.clamp(0, max));
                }
                let k = planes[3][i];
                let k = if inverted { k } else { max - k }.clamp(0, max) as u32;
                for c in cmy {
                    let c = if inverted { c } else { max - c }.clamp(0, max) as u32;
                    out.push((c * k / max as u32) as u16);
                }
            }
            out
        }
    };
    let color = if planes.len() == 1 {
        ColorType::Gray
    } else {
        ColorType::Rgb
    };
    if bits <= 8 {
        Image::from_u8(w as u32, h as u32, color, out.iter().map(|&v| v as u8).collect())
    } else {
        Image::from_u16(w as u32, h as u32, bits, color, out)
    }
}
