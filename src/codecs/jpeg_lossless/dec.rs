// Derived from libjpeg-turbo (IJG License and Modified BSD License; copyright of the Independent JPEG Group authors and
// the libjpeg-turbo Project). Texts: licenses/libjpeg-turbo-LICENSE.md and licenses/libjpeg-IJG-README.txt, details in
// THIRD_PARTY.md. This port was changed (Rust, no libjpeg API, SIMD kernels) and is not endorsed by the original authors.

//! Lossless JPEG decoder (T.81 process 14, Huffman): libjpeg-turbo's `jdlhuff.c` + `jdlossls.c` in Rust.
//! Any predictor, point transform, 2-16 bits, any number of components with 1x1 sampling, interleaved or
//! one scan per component, restart intervals of whole rows. Anything else is `Unsupported`.

use crate::{Error, Result};

const CODEC: &str = "jpeg-lossless";

pub(crate) struct Frame {
    pub width: u32,
    pub height: u32,
    pub precision: u8,
    /// One plane per component, in frame order.
    pub planes: Vec<Vec<u16>>,
}

fn corrupt(m: impl std::fmt::Display) -> Error {
    Error::corrupt(CODEC, m)
}

fn unsupported(m: impl std::fmt::Display) -> Error {
    Error::unsupported(CODEC, m)
}

#[derive(Clone)]
struct Huffman {
    /// (symbol, code length) for every 9-bit prefix; length 0 = longer code, use the slow path.
    fast: Box<[(u8, u8); 1 << FAST_BITS]>,
    /// (difference, code + extra bit length) for every `DIFF_BITS` prefix holding a whole code and its extra
    /// bits; length 0 = not resolvable from the prefix.
    diff: Box<[(i16, u8); 1 << DIFF_BITS]>,
    maxcode: [i32; 18],
    valoffset: [i32; 17],
    values: Vec<u8>,
}

const FAST_BITS: u32 = 9;
const DIFF_BITS: u32 = 12;

fn extend(v: i32, s: u32) -> i32 {
    if v < 1 << (s - 1) { v - (1 << s) + 1 } else { v }
}

impl Huffman {
    fn new(bits: &[u8; 16], values: &[u8]) -> Result<Self> {
        let mut fast = Box::new([(0_u8, 0_u8); 1 << FAST_BITS]);
        let mut maxcode = [-1_i32; 18];
        let mut valoffset = [0_i32; 17];
        let mut code = 0_i32;
        let mut k = 0_usize;
        for len in 1..=16_usize {
            let count = usize::from(bits[len - 1]);
            valoffset[len] = k as i32 - code;
            for _ in 0..count {
                let symbol = *values
                    .get(k)
                    .ok_or_else(|| corrupt("Huffman table shorter than its counts"))?;
                if code >= 1 << len {
                    return Err(corrupt("Huffman code overflow"));
                }
                if len as u32 <= FAST_BITS {
                    let shift = FAST_BITS - len as u32;
                    let start = (code as usize) << shift;
                    for slot in &mut fast[start..start + (1 << shift)] {
                        *slot = (symbol, len as u8);
                    }
                }
                code += 1;
                k += 1;
            }
            if count > 0 {
                maxcode[len] = code - 1;
            }
            if code > 1 << len {
                return Err(corrupt("Huffman code overflow"));
            }
            code <<= 1;
        }
        maxcode[17] = i32::MAX;
        let mut diff = Box::new([(0_i16, 0_u8); 1 << DIFF_BITS]);
        let (mut code, mut k) = (0_u32, 0_usize);
        for len in 1..=16_u32 {
            for _ in 0..bits[len as usize - 1] {
                let s = u32::from(values[k]);
                let total = len + if s == 16 { 0 } else { s };
                if total <= DIFF_BITS && s <= 16 {
                    let free = DIFF_BITS - total;
                    for extra in 0..(1_u32 << if s == 16 { 0 } else { s }) {
                        let d = match s {
                            0 => 0,
                            16 => 32768,
                            _ => extend(extra as i32, s),
                        };
                        if d > i32::from(i16::MAX) {
                            continue;
                        }
                        let prefix = ((code << if s == 16 { 0 } else { s }) | extra) << free;
                        for slot in &mut diff[prefix as usize..(prefix + (1 << free)) as usize] {
                            *slot = (d as i16, total as u8);
                        }
                    }
                }
                code += 1;
                k += 1;
            }
            code <<= 1;
        }
        Ok(Self {
            fast,
            diff,
            maxcode,
            valoffset,
            values: values.to_vec(),
        })
    }
}

/// MSB-first reader over entropy-coded data: removes stuffed zeros, stops at a marker and then supplies zeros
/// (as libjpeg does, so a truncated stream decodes to something instead of failing mid-row).
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    acc: u64,
    count: u32,
    marker: Option<u8>,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8], at: usize) -> Self {
        Self {
            data,
            at,
            acc: 0,
            count: 0,
            marker: None,
        }
    }

    #[inline]
    fn fill(&mut self) {
        while self.count <= 56 {
            let mut byte = 0_u8;
            if self.marker.is_none() {
                match self.data.get(self.at) {
                    Some(&0xFF) => match self.data.get(self.at + 1) {
                        Some(&0x00) => {
                            byte = 0xFF;
                            self.at += 2;
                        }
                        Some(&m) => self.marker = Some(m),
                        None => self.marker = Some(0xD9),
                    },
                    Some(&b) => {
                        byte = b;
                        self.at += 1;
                    }
                    None => self.marker = Some(0xD9),
                }
            }
            self.acc |= u64::from(byte) << (56 - self.count);
            self.count += 8;
        }
    }

    #[inline]
    fn peek(&mut self, n: u32) -> u32 {
        if self.count < n {
            self.fill();
        }
        (self.acc >> (64 - n)) as u32
    }

    #[inline]
    fn consume(&mut self, n: u32) {
        self.acc <<= n;
        self.count -= n;
    }

    #[inline]
    fn receive(&mut self, n: u32) -> u32 {
        let v = self.peek(n);
        self.consume(n);
        v
    }

    #[inline]
    fn symbol(&mut self, h: &Huffman) -> Result<u8> {
        let (symbol, len) = h.fast[self.peek(FAST_BITS) as usize];
        if len > 0 {
            self.consume(u32::from(len));
            return Ok(symbol);
        }
        let mut code = self.peek(16) as i32;
        let mut len = 16_usize;
        // Codes longer than FAST_BITS: find the length whose maxcode covers the prefix.
        for l in FAST_BITS as usize + 1..=16 {
            if (code >> (16 - l)) <= h.maxcode[l] {
                len = l;
                break;
            }
        }
        code >>= 16 - len;
        if code > h.maxcode[len] {
            return Err(corrupt("invalid Huffman code"));
        }
        self.consume(len as u32);
        h.values
            .get((code + h.valoffset[len]) as usize)
            .copied()
            .ok_or_else(|| corrupt("Huffman symbol out of range"))
    }

    /// Difference of one sample (T.81 H.1.2.2): category, then that many extra bits.
    #[inline]
    fn difference(&mut self, h: &Huffman) -> Result<i32> {
        let (d, len) = h.diff[self.peek(DIFF_BITS) as usize];
        if len > 0 {
            self.consume(u32::from(len));
            return Ok(i32::from(d));
        }
        let s = u32::from(self.symbol(h)?);
        Ok(match s {
            0 => 0,
            16 => 32768,
            1..=15 => extend(self.receive(s) as i32, s),
            _ => return Err(corrupt("difference category above 16")),
        })
    }

    /// Skips to the restart marker that must follow; the bit buffer starts afresh after it.
    fn restart(&mut self, expected: u8) -> Result<()> {
        self.acc = 0;
        self.count = 0;
        let marker = match self.marker.take() {
            Some(m) => m,
            None => loop {
                match self.data.get(self.at..self.at + 2) {
                    Some([0xFF, m]) if *m != 0 && *m != 0xFF => break *m,
                    Some(_) => self.at += 1,
                    None => return Err(corrupt("missing restart marker")),
                }
            },
        };
        if marker != 0xD0 + expected {
            return Err(corrupt(format!("restart marker {marker:#04X}, expected RST{expected}")));
        }
        self.at += 2;
        Ok(())
    }

    /// Byte offset of the marker that ended the scan.
    fn end(&self) -> usize {
        let mut at = self.at;
        while at + 1 < self.data.len()
            && !(self.data[at] == 0xFF && self.data[at + 1] != 0 && self.data[at + 1] != 0xFF)
        {
            at += 1;
        }
        at
    }
}

/// First row of the image or of a restart interval: the initial predictor, then the left neighbour.
fn row_first(bits: &mut Bits<'_>, table: &Huffman, row: &mut [i32], initial: i32) -> Result<()> {
    let mut left = initial;
    for v in row.iter_mut() {
        left = (bits.difference(table)? + left) & 0xFFFF;
        *v = left;
    }
    Ok(())
}

/// Any later row: the sample above for the first column, `predict(Ra, Rb, Rc)` for the rest.
#[inline(always)]
fn row_pred(
    bits: &mut Bits<'_>,
    table: &Huffman,
    row: &mut [i32],
    up: &[i32],
    predict: impl Fn(i32, i32, i32) -> i32,
) -> Result<()> {
    let Some((first, rest)) = row.split_first_mut() else {
        return Ok(());
    };
    let mut left = (bits.difference(table)? + up[0]) & 0xFFFF;
    *first = left;
    for (x, v) in rest.iter_mut().enumerate() {
        let (rb, rc) = (up[x + 1], up[x]);
        left = (bits.difference(table)? + predict(left, rb, rc)) & 0xFFFF;
        *v = left;
    }
    Ok(())
}

struct Component {
    id: u8,
}

pub(crate) fn decode(data: &[u8]) -> Result<Frame> {
    if !data.starts_with(&[0xFF, 0xD8]) {
        return Err(corrupt("no SOI"));
    }
    let mut tables: [Option<Huffman>; 4] = [None, None, None, None];
    let mut components: Vec<Component> = Vec::new();
    let (mut width, mut height, mut precision) = (0_u32, 0_u32, 0_u8);
    let mut planes: Vec<Vec<u16>> = Vec::new();
    let mut restart_interval = 0_usize;
    let mut done: Vec<bool> = Vec::new();
    let mut at = 2;
    loop {
        while data.get(at) == Some(&0xFF) && data.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        let marker = match data.get(at..at + 2) {
            Some([0xFF, m]) => *m,
            _ => return Err(corrupt("expected a marker")),
        };
        if marker == 0xD9 {
            break;
        }
        let len = usize::from(u16::from_be_bytes([
            *data.get(at + 2).ok_or_else(|| corrupt("short"))?,
            *data.get(at + 3).ok_or_else(|| corrupt("short"))?,
        ]));
        let seg = data
            .get(at + 4..at + 2 + len)
            .ok_or_else(|| corrupt("segment past the end"))?;
        match marker {
            0xC3 => {
                if seg.len() < 6 {
                    return Err(corrupt("short SOF3"));
                }
                precision = seg[0];
                height = u32::from(u16::from_be_bytes([seg[1], seg[2]]));
                width = u32::from(u16::from_be_bytes([seg[3], seg[4]]));
                let n = usize::from(seg[5]);
                if !(2..=16).contains(&precision) || width == 0 || height == 0 || n == 0 || seg.len() < 6 + 3 * n {
                    return Err(corrupt("SOF3 values"));
                }
                for c in 0..n {
                    let (id, sampling) = (seg[6 + 3 * c], seg[7 + 3 * c]);
                    if sampling != 0x11 {
                        return Err(unsupported("subsampled component"));
                    }
                    components.push(Component { id });
                }
                planes = vec![vec![0_u16; width as usize * height as usize]; n];
                done = vec![false; n];
            }
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                return Err(unsupported(format!("SOF{}", marker - 0xC0)));
            }
            0xC4 => {
                let mut p = 0;
                while p < seg.len() {
                    let (class, slot) = (seg[p] >> 4, usize::from(seg[p] & 0x0F));
                    let bits: [u8; 16] = seg
                        .get(p + 1..p + 17)
                        .and_then(|b| b.try_into().ok())
                        .ok_or_else(|| corrupt("short DHT"))?;
                    let n: usize = bits.iter().map(|&b| usize::from(b)).sum();
                    let values = seg.get(p + 17..p + 17 + n).ok_or_else(|| corrupt("short DHT"))?;
                    if class == 0 && slot < 4 {
                        tables[slot] = Some(Huffman::new(&bits, values)?);
                    }
                    p += 17 + n;
                }
            }
            0xDD => {
                restart_interval = usize::from(u16::from_be_bytes([
                    *seg.first().unwrap_or(&0),
                    *seg.get(1).unwrap_or(&0),
                ]));
            }
            0xDA => {
                if planes.is_empty() {
                    return Err(corrupt("SOS before SOF3"));
                }
                let ns = usize::from(*seg.first().ok_or_else(|| corrupt("short SOS"))?);
                let tail = seg
                    .get(1 + 2 * ns..1 + 2 * ns + 3)
                    .ok_or_else(|| corrupt("short SOS"))?;
                let (predictor, point_transform) = (tail[0], tail[2] & 0x0F);
                if !(1..=7).contains(&predictor) || point_transform >= precision {
                    return Err(corrupt("SOS predictor or point transform"));
                }
                let mut scan = Vec::with_capacity(ns);
                // Leaf MOS files number the scan components one above the frame: then they are taken in scan order.
                let by_order =
                    ns == components.len() && (0..ns).any(|k| !components.iter().any(|c| c.id == seg[1 + 2 * k]));
                for k in 0..ns {
                    let (id, td) = (seg[1 + 2 * k], usize::from(seg[2 + 2 * k] >> 4));
                    let index = if by_order {
                        Some(k)
                    } else {
                        components.iter().position(|c| c.id == id)
                    }
                    .ok_or_else(|| corrupt("SOS names an unknown component"))?;
                    let table = tables
                        .get(td)
                        .and_then(Option::as_ref)
                        .ok_or_else(|| corrupt("SOS uses an undefined table"))?;
                    scan.push((index, table.clone()));
                }
                let end = decode_scan(
                    data,
                    at + 2 + len,
                    &scan,
                    &mut planes,
                    width,
                    height,
                    precision,
                    predictor,
                    point_transform,
                    restart_interval,
                )?;
                for (i, _) in &scan {
                    done[*i] = true;
                }
                at = end;
                continue;
            }
            _ => {}
        }
        at += 2 + len;
    }
    if planes.is_empty() || done.iter().any(|d| !d) {
        return Err(corrupt("components without a scan"));
    }
    Ok(Frame {
        width,
        height,
        precision,
        planes,
    })
}

#[expect(clippy::too_many_arguments)]
fn decode_scan(
    data: &[u8],
    start: usize,
    scan: &[(usize, Huffman)],
    planes: &mut [Vec<u16>],
    width: u32,
    height: u32,
    precision: u8,
    predictor: u8,
    pt: u8,
    restart_interval: usize,
) -> Result<usize> {
    let (w, h) = (width as usize, height as usize);
    let mcus_per_row = w;
    if restart_interval != 0 && !restart_interval.is_multiple_of(mcus_per_row) {
        return Err(unsupported("restart interval not a whole number of rows"));
    }
    let restart_rows = restart_interval / mcus_per_row.max(1);
    let initial = 1_i32 << (precision - pt - 1);
    let mut bits = Bits::new(data, start);
    let mut rows: Vec<Vec<i32>> = vec![vec![0; w]; scan.len()];
    let mut prev: Vec<Vec<i32>> = vec![vec![0; w]; scan.len()];
    let mut next_rst = 0_u8;
    let mut first_row = true;
    let max = i32::from(crate::max_value(precision));
    for y in 0..h {
        if restart_rows != 0 && y != 0 && y % restart_rows == 0 {
            bits.restart(next_rst)?;
            next_rst = (next_rst + 1) & 7;
            first_row = true;
        }
        if scan.len() == 1 {
            let table = &scan[0].1;
            let (row, up) = (&mut rows[0], &prev[0]);
            if first_row {
                row_first(&mut bits, table, row, initial)?;
            } else {
                match predictor {
                    1 => row_pred(&mut bits, table, row, up, |a, _, _| a)?,
                    2 => row_pred(&mut bits, table, row, up, |_, b, _| b)?,
                    3 => row_pred(&mut bits, table, row, up, |_, _, c| c)?,
                    4 => row_pred(&mut bits, table, row, up, |a, b, c| a + b - c)?,
                    5 => row_pred(&mut bits, table, row, up, |a, b, c| a + ((b - c) >> 1))?,
                    6 => row_pred(&mut bits, table, row, up, |a, b, c| b + ((a - c) >> 1))?,
                    _ => row_pred(&mut bits, table, row, up, |a, b, _| (a + b) >> 1)?,
                }
            }
        } else {
            for x in 0..w {
                for (k, (_, table)) in scan.iter().enumerate() {
                    let diff = bits.difference(table)?;
                    let row = &rows[k];
                    let up = &prev[k];
                    let p = if first_row {
                        if x == 0 { initial } else { row[x - 1] }
                    } else if x == 0 {
                        up[0]
                    } else {
                        let (ra, rb, rc) = (row[x - 1], up[x], up[x - 1]);
                        match predictor {
                            1 => ra,
                            2 => rb,
                            3 => rc,
                            4 => ra + rb - rc,
                            5 => ra + ((rb - rc) >> 1),
                            6 => rb + ((ra - rc) >> 1),
                            _ => (ra + rb) >> 1,
                        }
                    };
                    rows[k][x] = (diff + p) & 0xFFFF;
                }
            }
        }
        for (k, (index, _)) in scan.iter().enumerate() {
            let out = &mut planes[*index][y * w..(y + 1) * w];
            for (o, &v) in out.iter_mut().zip(&rows[k]) {
                let v = v << pt;
                if v > max {
                    return Err(corrupt("sample above the frame precision"));
                }
                *o = v as u16;
            }
        }
        std::mem::swap(&mut rows, &mut prev);
        first_row = false;
    }
    Ok(bits.end())
}

/// The samples of an interleaved scan with sampling factors, in stream order (see [`decode_interleaved`]).
pub(crate) struct Interleaved {
    pub precision: u8,
    /// Sampling factors (horizontal, vertical) of each component.
    pub factors: Vec<(usize, usize)>,
    pub mcu_cols: usize,
    #[cfg_attr(not(test), expect(dead_code))]
    pub mcu_rows: usize,
    pub samples: Vec<u16>,
}

/// Lossless JPEG with subsampled components in one interleaved scan, predictor 1, no restarts (Canon sRAW: Y with
/// 2x1 sampling, Cb and Cr 1x1). Returns the samples as the scan delivers them, MCU after MCU and, inside an MCU,
/// component after component with `h * v` samples each; the caller decides what they mean. A component's predictor is
/// its left neighbour in its own plane, the sample above for the first column and the initial value on the first row.
pub(crate) fn decode_interleaved(data: &[u8]) -> Result<Interleaved> {
    if !data.starts_with(&[0xFF, 0xD8]) {
        return Err(corrupt("no SOI"));
    }
    let mut tables: [Option<Huffman>; 4] = [None, None, None, None];
    let mut frame: Option<(u8, usize, usize, Vec<(usize, usize)>)> = None;
    let mut at = 2;
    loop {
        while data.get(at) == Some(&0xFF) && data.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        let marker = match data.get(at..at + 2) {
            Some([0xFF, m]) => *m,
            _ => return Err(corrupt("expected a marker")),
        };
        let len = usize::from(u16::from_be_bytes([
            *data.get(at + 2).ok_or_else(|| corrupt("short"))?,
            *data.get(at + 3).ok_or_else(|| corrupt("short"))?,
        ]));
        let seg = data
            .get(at + 4..at + 2 + len)
            .ok_or_else(|| corrupt("segment past the end"))?;
        match marker {
            0xC3 => {
                if seg.len() < 6 {
                    return Err(corrupt("short SOF3"));
                }
                let precision = seg[0];
                let height = usize::from(u16::from_be_bytes([seg[1], seg[2]]));
                let width = usize::from(u16::from_be_bytes([seg[3], seg[4]]));
                let n = usize::from(seg[5]);
                if !(2..=16).contains(&precision) || width == 0 || height == 0 || n == 0 || seg.len() < 6 + 3 * n {
                    return Err(corrupt("SOF3 values"));
                }
                let factors: Vec<(usize, usize)> = (0..n)
                    .map(|c| (usize::from(seg[7 + 3 * c] >> 4), usize::from(seg[7 + 3 * c] & 15)))
                    .collect();
                if factors
                    .iter()
                    .any(|&(h, v)| !(1..=4).contains(&h) || !(1..=4).contains(&v))
                {
                    return Err(corrupt("sampling factors"));
                }
                frame = Some((precision, width, height, factors));
            }
            0xC4 => {
                let mut p = 0;
                while p < seg.len() {
                    let (class, slot) = (seg[p] >> 4, usize::from(seg[p] & 0x0F));
                    let bits: [u8; 16] = seg
                        .get(p + 1..p + 17)
                        .and_then(|b| b.try_into().ok())
                        .ok_or_else(|| corrupt("short DHT"))?;
                    let n: usize = bits.iter().map(|&b| usize::from(b)).sum();
                    let values = seg.get(p + 17..p + 17 + n).ok_or_else(|| corrupt("short DHT"))?;
                    if class == 0 && slot < 4 {
                        tables[slot] = Some(Huffman::new(&bits, values)?);
                    }
                    p += 17 + n;
                }
            }
            0xDD if seg.get(..2) != Some(&[0, 0]) => {
                return Err(unsupported("restart intervals with sampling factors"));
            }
            0xDA => {
                let (precision, width, height, factors) = frame.ok_or_else(|| corrupt("SOS before SOF3"))?;
                let n = factors.len();
                let ns = usize::from(*seg.first().ok_or_else(|| corrupt("short SOS"))?);
                let tail = seg
                    .get(1 + 2 * ns..1 + 2 * ns + 3)
                    .ok_or_else(|| corrupt("short SOS"))?;
                if ns != n || tail[0] != 1 || tail[2] & 0x0F != 0 {
                    return Err(unsupported(
                        "scan other than all components, predictor 1, no point transform",
                    ));
                }
                let scan_tables: Vec<Huffman> = (0..n)
                    .map(|k| {
                        tables
                            .get(usize::from(seg[2 + 2 * k] >> 4))
                            .and_then(Option::as_ref)
                            .cloned()
                            .ok_or_else(|| corrupt("SOS uses an undefined table"))
                    })
                    .collect::<Result<_>>()?;
                return decode_interleaved_scan(data, at + 2 + len, &scan_tables, precision, width, height, factors);
            }
            _ => {}
        }
        at += 2 + len;
    }
}

fn decode_interleaved_scan(
    data: &[u8],
    start: usize,
    tables: &[Huffman],
    precision: u8,
    width: usize,
    height: usize,
    factors: Vec<(usize, usize)>,
) -> Result<Interleaved> {
    let h_max = factors.iter().map(|f| f.0).max().unwrap_or(1);
    let v_max = factors.iter().map(|f| f.1).max().unwrap_or(1);
    let (mcu_cols, mcu_rows) = (width.div_ceil(h_max), height.div_ceil(v_max));
    let per_mcu: usize = factors.iter().map(|f| f.0 * f.1).sum();
    let total = mcu_cols
        .checked_mul(mcu_rows)
        .and_then(|m| m.checked_mul(per_mcu))
        .ok_or_else(|| corrupt("frame size"))?;
    if total > data.len().saturating_mul(8) {
        return Err(corrupt("JPEG frame larger than its data"));
    }
    let initial = 1_i32 << (precision - 1);
    let max = i32::from(crate::max_value(precision));
    let mut planes: Vec<Vec<i32>> = factors
        .iter()
        .map(|&(h, v)| vec![0; mcu_cols * h * mcu_rows * v])
        .collect();
    let mut samples = Vec::with_capacity(total);
    let mut bits = Bits::new(data, start);
    for my in 0..mcu_rows {
        for mx in 0..mcu_cols {
            for (c, &(h, v)) in factors.iter().enumerate() {
                let stride = mcu_cols * h;
                for dy in 0..v {
                    for dx in 0..h {
                        let (x, y) = (mx * h + dx, my * v + dy);
                        let plane = &mut planes[c];
                        let predictor = match (x, y) {
                            (0, 0) => initial,
                            (0, _) => plane[(y - 1) * stride],
                            _ => plane[y * stride + x - 1],
                        };
                        let value = (bits.difference(&tables[c])? + predictor) & 0xFFFF;
                        if value > max {
                            return Err(corrupt("sample above the frame precision"));
                        }
                        plane[y * stride + x] = value;
                        samples.push(value as u16);
                    }
                }
            }
        }
    }
    Ok(Interleaved {
        precision,
        factors,
        mcu_cols,
        mcu_rows,
        samples,
    })
}

#[cfg(test)]
mod interleaved_tests {
    use super::*;

    fn bits_of(differences: &[i32]) -> Vec<u8> {
        let mut bits = Vec::new();
        for &d in differences {
            let s = 32 - d.unsigned_abs().leading_zeros();
            for i in (0..2).rev() {
                bits.push((s >> i) & 1 == 1);
            }
            let extra = if d < 0 { d + (1 << s) - 1 } else { d };
            for i in (0..s).rev() {
                bits.push((extra >> i) & 1 == 1);
            }
        }
        while bits.len() % 8 != 0 {
            bits.push(true);
        }
        bits.chunks(8)
            .map(|c| c.iter().fold(0_u8, |a, &b| a << 1 | u8::from(b)))
            .collect()
    }

    #[test]
    fn two_by_one_luma_with_chroma_comes_out_in_scan_order() {
        let mut jpeg = vec![
            0xFF, 0xD8, 0xFF, 0xC3, 0, 17, 8, 0, 1, 0, 4, 3, 1, 0x21, 0, 2, 0x11, 0, 3, 0x11, 0,
        ];
        jpeg.extend([
            0xFF, 0xC4, 0, 23, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3,
        ]);
        jpeg.extend([0xFF, 0xDA, 0, 12, 3, 1, 0, 2, 0, 3, 0, 1, 0, 0]);
        jpeg.extend(bits_of(&[1, 0, 0, 2, 2, 0, -1, 0]));
        jpeg.extend([0xFF, 0xD9]);
        let frame = decode_interleaved(&jpeg).unwrap();
        assert_eq!(frame.factors, [(2, 1), (1, 1), (1, 1)]);
        assert_eq!((frame.mcu_cols, frame.mcu_rows), (2, 1));
        assert_eq!(frame.samples, [129, 129, 128, 130, 131, 131, 127, 130]);
    }
}
