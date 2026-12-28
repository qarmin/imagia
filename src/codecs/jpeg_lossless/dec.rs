// Derived from libjpeg-turbo (IJG License and Modified BSD License; copyright of the Independent JPEG Group authors and
// the libjpeg-turbo Project). Texts: LICENSE_THIRD_PARTY (libjpeg-turbo-LICENSE.md) and LICENSE_THIRD_PARTY (libjpeg-IJG-README.txt), details in
// LICENSE_THIRD_PARTY. This port was changed (Rust, no libjpeg API, SIMD kernels) and is not endorsed by the original authors.

//! Lossless JPEG decoder (T.81 process 14, Huffman): libjpeg-turbo's `jdlhuff.c` + `jdlossls.c` in Rust.
//! Any predictor, point transform, 2-16 bits, any number of components with 1x1 sampling, interleaved or
//! one scan per component, restart intervals of whole rows. Sampling factors and arithmetic coding go to `general`.
use super::general;
use crate::{Error, Result, prelude::*};

const CODEC: &str = "jpeg-lossless";

pub(crate) struct Frame {
    pub width: u32,
    pub height: u32,
    pub precision: u8,
    /// One plane per component, in frame order.
    pub planes: Vec<Vec<u16>>,
}

pub(super) fn corrupt(m: impl core::fmt::Display) -> Error {
    Error::corrupt(CODEC, m)
}

pub(super) fn unsupported(m: impl core::fmt::Display) -> Error {
    Error::unsupported(CODEC, m)
}

#[derive(Clone)]
pub(super) struct Huffman {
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
                let symbol = *values.get(k).ok_or_else(|| {
                    corrupt("Huffman table shorter than its counts").with_kind(crate::ErrorKind::Truncated)
                })?;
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
pub(super) struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    acc: u64,
    count: u32,
    marker: Option<u8>,
    /// Zero bits supplied after a marker or the end of the data; reading into them is a cut or damaged scan.
    padded: u32,
    /// Every byte is data (Hasselblad scans have no stuffing and no markers inside).
    unstuffed: bool,
}

impl<'a> Bits<'a> {
    pub(super) fn new(data: &'a [u8], at: usize) -> Self {
        Self {
            data,
            at,
            acc: 0,
            count: 0,
            marker: None,
            padded: 0,
            unstuffed: false,
        }
    }

    #[inline]
    fn fill(&mut self) {
        if self.marker.is_none()
            && let Some(chunk) = self.data.get(self.at..self.at + 8)
        {
            let v = u64::from_be_bytes(*chunk.first_chunk().expect("eight bytes"));
            let has_ff = (v ^ u64::MAX).wrapping_sub(0x0101_0101_0101_0101) & v & 0x8080_8080_8080_8080 != 0;
            if self.unstuffed || !has_ff {
                let bytes = (64 - self.count) >> 3;
                let kept = v & (u64::MAX << (64 - bytes * 8));
                self.acc |= kept >> self.count;
                self.count += bytes * 8;
                self.at += bytes as usize;
                return;
            }
        }
        while self.count <= 56 {
            let mut byte = 0_u8;
            if self.marker.is_none() {
                match self.data.get(self.at) {
                    Some(&0xFF) if !self.unstuffed => match self.data.get(self.at + 1) {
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
            if self.marker.is_some() {
                self.padded += 8;
            }
            self.acc |= u64::from(byte) << (56 - self.count);
            self.count += 8;
        }
    }

    pub(super) fn overrun(&self) -> bool {
        self.count < self.padded
    }

    /// After damage: drops the bit buffer and moves behind the next restart marker; its number, or `None` when the end of
    /// the image or the data comes first.
    fn skip_to_restart(&mut self) -> Option<u8> {
        self.acc = 0;
        self.count = 0;
        self.padded = 0;
        self.marker = None;
        while let Some(pair) = self.data.get(self.at..self.at + 2) {
            match pair {
                [0xFF, m @ 0xD0..=0xD7] => {
                    self.at += 2;
                    return Some(m - 0xD0);
                }
                [0xFF, 0xD9 | 0xDA] => return None,
                _ => self.at += 1,
            }
        }
        None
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
    #[inline(always)]
    pub(super) fn difference(&mut self, h: &Huffman) -> Result<i32> {
        let (d, len) = h.diff[self.peek(DIFF_BITS) as usize];
        if len > 0 {
            self.consume(u32::from(len));
            return Ok(i32::from(d));
        }
        self.difference_slow(h)
    }

    #[inline(never)]
    fn difference_slow(&mut self, h: &Huffman) -> Result<i32> {
        let s = u32::from(self.symbol(h)?);
        Ok(match s {
            0 => 0,
            16 => 32768,
            1..=15 => extend(self.receive(s) as i32, s),
            _ => return Err(corrupt("difference category above 16")),
        })
    }

    /// Skips to the restart marker that must follow; the bit buffer starts afresh after it.
    pub(super) fn restart(&mut self, expected: u8) -> Result<()> {
        self.acc = 0;
        self.count = 0;
        self.padded = 0;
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
    pub(super) fn end(&self) -> usize {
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

/// Any later row of an interleaved scan: all components of a pixel, then the next pixel.
#[inline(always)]
fn rows_pred(
    bits: &mut Bits<'_>,
    scan: &[(usize, Huffman)],
    rows: &mut [Vec<i32>],
    prev: &[Vec<i32>],
    predict: impl Fn(i32, i32, i32) -> i32 + Copy,
) -> Result<()> {
    let w = rows[0].len();
    for x in 0..w {
        for ((_, table), (row, up)) in scan.iter().zip(rows.iter_mut().zip(prev)) {
            let diff = bits.difference(table)?;
            let p = if x == 0 {
                up[0]
            } else {
                predict(row[x - 1], up[x], up[x - 1])
            };
            row[x] = (diff + p) & 0xFFFF;
        }
    }
    Ok(())
}

pub(crate) struct Component {
    pub id: u8,
    pub h: usize,
    pub v: usize,
}

/// The components of one frame at their own sizes; a differential frame (hierarchical SOF7 or SOF15) holds its
/// differences modulo 2^16.
pub(crate) struct Components {
    pub width: u32,
    pub height: u32,
    pub precision: u8,
    pub comps: Vec<Component>,
    pub planes: Vec<Vec<u16>>,
    pub max_factors: (usize, usize),
    /// Rows above the first one that a partial decode could not read.
    pub valid_rows: usize,
}

impl Components {
    pub fn size_of(&self, c: &Component) -> (usize, usize) {
        component_size(self.width, self.height, c, self.max_factors)
    }
}

#[cfg(feature = "raw")]
pub(crate) fn decode(data: &[u8]) -> Result<Frame> {
    decode_with(data, false)
}

/// With `partial` the rows a Huffman scan of full-size components delivered before a cut or damage are kept and a
/// damaged restart interval is skipped; the rest stays zero.
pub(crate) fn decode_with(data: &[u8], partial: bool) -> Result<Frame> {
    if super::super::jpeg_hierarchy::is_hierarchical(data) {
        return super::hierarchical::decode(data, partial);
    }
    let c = decode_components(data, false, partial)?;
    if partial {
        crate::report::record_rows(c.valid_rows, c.height as usize);
    }
    let planes = if c.max_factors == (1, 1) {
        c.planes
    } else {
        c.comps
            .iter()
            .zip(&c.planes)
            .map(|(comp, plane)| replicate(plane, c.width, c.height, comp, c.max_factors))
            .collect()
    };
    Ok(Frame {
        width: c.width,
        height: c.height,
        precision: c.precision,
        planes,
    })
}

/// Decodes one frame; `differential_ok` lets the frames of a hierarchical file through.
pub(crate) fn decode_components(data: &[u8], differential_ok: bool, partial: bool) -> Result<Components> {
    if !data.starts_with(&[0xFF, 0xD8]) {
        return Err(corrupt("no SOI"));
    }
    let mut tables: [Option<Huffman>; 4] = [None, None, None, None];
    let mut components: Vec<Component> = Vec::new();
    let (mut width, mut height, mut precision) = (0_u32, 0_u32, 0_u8);
    let mut planes: Vec<Vec<u16>> = Vec::new();
    let mut restart_interval = 0_usize;
    let mut done: Vec<bool> = Vec::new();
    let mut valid_rows = usize::MAX;
    let mut arithmetic = false;
    let mut bounds = [(0_u8, 1_u8); 4];
    let mut max_factors = (1, 1);
    let mut differential = false;
    let mut at = 2;
    loop {
        while data.get(at) == Some(&0xFF) && data.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        let marker = match data.get(at..at + 2) {
            Some([0xFF, m]) => *m,
            _ if partial && !planes.is_empty() => break,
            _ => return Err(corrupt("expected a marker")),
        };
        if marker == 0xD9 {
            break;
        }
        let len = usize::from(u16::from_be_bytes([
            *data
                .get(at + 2)
                .ok_or_else(|| corrupt("short").with_kind(crate::ErrorKind::Truncated))?,
            *data
                .get(at + 3)
                .ok_or_else(|| corrupt("short").with_kind(crate::ErrorKind::Truncated))?,
        ]));
        let Some(seg) = data.get(at + 4..at + 2 + len) else {
            if partial && !planes.is_empty() {
                break;
            }
            return Err(corrupt("segment past the end").with_kind(crate::ErrorKind::Truncated));
        };
        match marker {
            0xC3 | 0xCB | 0xC7 | 0xCF if differential_ok || matches!(marker, 0xC3 | 0xCB) => {
                if !planes.is_empty() {
                    return Err(corrupt("second frame"));
                }
                if seg.len() < 6 {
                    return Err(corrupt("short SOF3").with_kind(crate::ErrorKind::Truncated));
                }
                arithmetic = marker >= 0xC8;
                differential = matches!(marker, 0xC7 | 0xCF);
                precision = seg[0];
                height = u32::from(u16::from_be_bytes([seg[1], seg[2]]));
                width = u32::from(u16::from_be_bytes([seg[3], seg[4]]));
                let n = usize::from(seg[5]);
                if !(2..=16).contains(&precision) || width == 0 || height == 0 || n == 0 || seg.len() < 6 + 3 * n {
                    return Err(corrupt("SOF3 values"));
                }
                for c in 0..n {
                    let (id, sampling) = (seg[6 + 3 * c], seg[7 + 3 * c]);
                    let (h, v) = (usize::from(sampling >> 4), usize::from(sampling & 15));
                    if !(1..=4).contains(&h) || !(1..=4).contains(&v) {
                        return Err(corrupt("sampling factors outside 1..=4"));
                    }
                    components.push(Component { id, h, v });
                }
                let hmax = components.iter().map(|c| c.h).max().unwrap_or(1);
                let vmax = components.iter().map(|c| c.v).max().unwrap_or(1);
                max_factors = (hmax, vmax);
                planes = components
                    .iter()
                    .map(|c| {
                        let (cw, ch) = component_size(width, height, c, max_factors);
                        vec![0_u16; cw * ch]
                    })
                    .collect();
                done = vec![false; n];
            }
            0xDE => return Err(unsupported("hierarchical frames (DHP)")),
            0xCC => {
                for d in seg.as_chunks::<2>().0 {
                    let (class, slot) = (d[0] >> 4, usize::from(d[0] & 3));
                    if class == 0 {
                        let (l, u) = (d[1] & 15, d[1] >> 4);
                        if l > u {
                            return Err(corrupt("DAC lower bound above the upper one"));
                        }
                        bounds[slot] = (l, u);
                    }
                }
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
                        .ok_or_else(|| corrupt("short DHT").with_kind(crate::ErrorKind::Truncated))?;
                    let n: usize = bits.iter().map(|&b| usize::from(b)).sum();
                    let values = seg
                        .get(p + 17..p + 17 + n)
                        .ok_or_else(|| corrupt("short DHT").with_kind(crate::ErrorKind::Truncated))?;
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
                let ns = usize::from(
                    *seg.first()
                        .ok_or_else(|| corrupt("short SOS").with_kind(crate::ErrorKind::Truncated))?,
                );
                if ns == 0 || ns > components.len() {
                    return Err(corrupt("SOS component count"));
                }
                let tail = seg
                    .get(1 + 2 * ns..1 + 2 * ns + 3)
                    .ok_or_else(|| corrupt("short SOS").with_kind(crate::ErrorKind::Truncated))?;
                let (predictor, point_transform) = (tail[0], tail[2] & 0x0F);
                let predictors = if differential { 0..=0 } else { 1..=8 };
                if !predictors.contains(&predictor) || point_transform >= precision {
                    return Err(corrupt("SOS predictor or point transform"));
                }
                // Leaf MOS files number the scan components one above the frame: then they are taken in scan order.
                let by_order =
                    ns == components.len() && (0..ns).any(|k| !components.iter().any(|c| c.id == seg[1 + 2 * k]));
                let mut scan: Vec<(usize, usize)> = Vec::with_capacity(ns);
                for k in 0..ns {
                    let (id, td) = (seg[1 + 2 * k], usize::from(seg[2 + 2 * k] >> 4));
                    let index = if by_order {
                        Some(k)
                    } else {
                        components.iter().position(|c| c.id == id)
                    }
                    .ok_or_else(|| corrupt("SOS names an unknown component"))?;
                    if td > 3 {
                        return Err(corrupt("SOS table selector"));
                    }
                    if scan.iter().any(|&(i, _)| i == index) {
                        return Err(corrupt("SOS names a component twice"));
                    }
                    scan.push((index, td));
                }
                let huffman = |td: usize| tables[td].clone().ok_or_else(|| corrupt("SOS uses an undefined table"));
                let simple = !arithmetic && !differential && max_factors == (1, 1);
                let end = if simple {
                    let scan = scan
                        .iter()
                        .map(|&(index, td)| Ok((index, huffman(td)?)))
                        .collect::<Result<Vec<_>>>()?;
                    let decoded = decode_scan(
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
                        partial,
                    );
                    match decoded {
                        Ok((end, rows)) => {
                            valid_rows = valid_rows.min(rows);
                            end
                        }
                        Err(_) if partial => break,
                        Err(e) => return Err(e),
                    }
                } else {
                    let entropy = if arithmetic {
                        general::Entropy::Arithmetic {
                            tables: scan.iter().map(|&(_, td)| td).collect(),
                            bounds,
                        }
                    } else {
                        general::Entropy::Huffman(scan.iter().map(|&(_, td)| huffman(td)).collect::<Result<_>>()?)
                    };
                    let interleaved = scan.len() > 1;
                    let comps: Vec<general::ScanComponent> = scan
                        .iter()
                        .map(|&(index, _)| {
                            let c = &components[index];
                            let (cw, ch) = component_size(width, height, c, max_factors);
                            let (h, v) = if interleaved { (c.h, c.v) } else { (1, 1) };
                            general::ScanComponent {
                                plane: index,
                                h,
                                v,
                                width: cw,
                                height: ch,
                            }
                        })
                        .collect();
                    let mcus = if interleaved {
                        (
                            (width as usize).div_ceil(max_factors.0),
                            (height as usize).div_ceil(max_factors.1),
                        )
                    } else {
                        (comps[0].width, comps[0].height)
                    };
                    general::decode_scan(
                        data,
                        at + 2 + len,
                        &comps,
                        &entropy,
                        &mut planes,
                        &general::ScanParams {
                            precision,
                            predictor,
                            point_transform,
                            restart_interval,
                            mcus,
                            differential,
                        },
                    )?
                };
                for (i, _) in &scan {
                    done[*i] = true;
                }
                if predictor == 8 {
                    break;
                }
                at = end;
                continue;
            }
            _ => {}
        }
        at += 2 + len;
    }
    if planes.is_empty() || (!partial && done.iter().any(|d| !d)) {
        return Err(corrupt("components without a scan"));
    }
    if done.iter().any(|d| !d) {
        valid_rows = 0;
    }
    let valid_rows = valid_rows.min(height as usize);
    Ok(Components {
        width,
        height,
        precision,
        comps: components,
        planes,
        max_factors,
        valid_rows,
    })
}

/// Samples across and down of a component (T.81 A.1.1).
fn component_size(width: u32, height: u32, c: &Component, (hmax, vmax): (usize, usize)) -> (usize, usize) {
    (
        (width as usize * c.h).div_ceil(hmax),
        (height as usize * c.v).div_ceil(vmax),
    )
}

/// A subsampled component brought to the frame size by repeating samples (lossless samples stay exact).
pub(super) fn replicate(plane: &[u16], width: u32, height: u32, c: &Component, max: (usize, usize)) -> Vec<u16> {
    let (cw, _) = component_size(width, height, c, max);
    let (w, h) = (width as usize, height as usize);
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = &plane[y * c.v / max.1 * cw..];
        out.extend((0..w).map(|x| row[x * c.h / max.0]));
    }
    out
}

/// Gives the end of the scan and the number of rows above the first damaged one.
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
    partial: bool,
) -> Result<(usize, usize)> {
    let (w, h) = (width as usize, height as usize);
    let mcus_per_row = w;
    if restart_interval != 0 && !restart_interval.is_multiple_of(mcus_per_row) {
        return Err(unsupported("restart interval not a whole number of rows"));
    }
    let restart_rows = restart_interval / mcus_per_row.max(1);
    let initial = 1_i32 << (precision - pt - 1);
    let mut bits = Bits::new(data, start);
    if predictor == 8 {
        if scan.len() != 1 || restart_interval != 0 || pt != 0 || precision != 16 {
            return Err(unsupported("Hasselblad scan layout"));
        }
        decode_two_apart(&data[start..], &scan[0].1, &mut planes[scan[0].0], w, h)?;
        return Ok((data.len(), h));
    }
    let mut rows: Vec<Vec<i32>> = vec![vec![0; w]; scan.len()];
    let mut prev: Vec<Vec<i32>> = vec![vec![0; w]; scan.len()];
    let mut next_rst = 0_u8;
    let mut first_row = true;
    let max = i32::from(crate::max_value(precision));
    let mut y = 0;
    let mut resynced = false;
    let mut first_failed_row = None;
    while y < h {
        if restart_rows != 0 && y != 0 && y % restart_rows == 0 && !core::mem::take(&mut resynced) {
            if !partial {
                bits.restart(next_rst)?;
            } else if bits.restart(next_rst).is_err() {
                match bits.skip_to_restart() {
                    Some(n) => next_rst = n,
                    None => return Ok((bits.end(), first_failed_row.unwrap_or(y))),
                }
            }
            next_rst = (next_rst + 1) & 7;
            first_row = true;
        }
        let decoded = decode_row(&mut bits, scan, &mut rows, &prev, predictor, first_row, initial);
        let stored = decoded.and_then(|()| {
            if bits.overrun() && partial {
                Err(corrupt("scan ended early"))
            } else {
                store_row(scan, &rows, planes, y * w, pt, max)
            }
        });
        if let Err(e) = stored {
            if !partial {
                return Err(e);
            }
            let failed_row = *first_failed_row.get_or_insert(y);
            if restart_rows == 0 {
                return Ok((bits.end(), failed_row));
            }
            match bits.skip_to_restart() {
                Some(n) => next_rst = (n + 1) & 7,
                None => return Ok((bits.end(), failed_row)),
            }
            y = (y / restart_rows + 1) * restart_rows;
            first_row = true;
            resynced = true;
            continue;
        }
        core::mem::swap(&mut rows, &mut prev);
        first_row = false;
        y += 1;
    }
    Ok((bits.end(), first_failed_row.unwrap_or(h)))
}

fn store_row(
    scan: &[(usize, Huffman)],
    rows: &[Vec<i32>],
    planes: &mut [Vec<u16>],
    offset: usize,
    pt: u8,
    max: i32,
) -> Result<()> {
    for (k, (index, _)) in scan.iter().enumerate() {
        let out = &mut planes[*index][offset..offset + rows[k].len()];
        for (o, &v) in out.iter_mut().zip(&rows[k]) {
            let v = v << pt;
            if v > max {
                return Err(corrupt("sample above the frame precision"));
            }
            *o = v as u16;
        }
    }
    Ok(())
}

fn decode_row(
    bits: &mut Bits<'_>,
    scan: &[(usize, Huffman)],
    rows: &mut [Vec<i32>],
    prev: &[Vec<i32>],
    predictor: u8,
    first_row: bool,
    initial: i32,
) -> Result<()> {
    let w = rows[0].len();
    if scan.len() == 1 {
        let table = &scan[0].1;
        let (row, up) = (&mut rows[0], &prev[0]);
        if first_row {
            row_first(bits, table, row, initial)?;
        } else {
            match predictor {
                1 => row_pred(bits, table, row, up, |a, _, _| a)?,
                2 => row_pred(bits, table, row, up, |_, b, _| b)?,
                3 => row_pred(bits, table, row, up, |_, _, c| c)?,
                4 => row_pred(bits, table, row, up, |a, b, c| a + b - c)?,
                5 => row_pred(bits, table, row, up, |a, b, c| a + ((b - c) >> 1))?,
                6 => row_pred(bits, table, row, up, |a, b, c| b + ((a - c) >> 1))?,
                _ => row_pred(bits, table, row, up, |a, b, _| (a + b) >> 1)?,
            }
        }
    } else if first_row {
        for x in 0..w {
            for (k, (_, table)) in scan.iter().enumerate() {
                let diff = bits.difference(table)?;
                let p = if x == 0 { initial } else { rows[k][x - 1] };
                rows[k][x] = (diff + p) & 0xFFFF;
            }
        }
    } else {
        match predictor {
            1 => rows_pred(bits, scan, rows, prev, |a, _, _| a)?,
            2 => rows_pred(bits, scan, rows, prev, |_, b, _| b)?,
            3 => rows_pred(bits, scan, rows, prev, |_, _, c| c)?,
            4 => rows_pred(bits, scan, rows, prev, |a, b, c| a + b - c)?,
            5 => rows_pred(bits, scan, rows, prev, |a, b, c| a + ((b - c) >> 1))?,
            6 => rows_pred(bits, scan, rows, prev, |a, b, c| b + ((a - c) >> 1))?,
            _ => rows_pred(bits, scan, rows, prev, |a, b, _| (a + b) >> 1)?,
        }
    }
    Ok(())
}

/// Hasselblad 3FR and FFF scans (predictor 8, a value that T.81 does not define). The entropy-coded data has no byte
/// stuffing and is read as 32-bit little endian words, most significant bit first. Pixels come in pairs: the two Huffman
/// symbols (bit counts) of the pair, then the two difference fields. A difference is the JPEG form, 65535 meaning
/// -32768; the sample is the one two columns to the left plus the difference (modulo 65536), in the first two columns
/// of every row 32768 plus it.
fn decode_two_apart(data: &[u8], table: &Huffman, plane: &mut [u16], w: usize, h: usize) -> Result<()> {
    let words: Vec<u8> = data
        .chunks(4)
        .flat_map(|c| {
            let mut word = [0_u8; 4];
            word[..c.len()].copy_from_slice(c);
            word.reverse();
            word
        })
        .collect();
    let mut bits = Bits::new(&words, 0);
    bits.unstuffed = true;
    for y in 0..h {
        for x in (0..w).step_by(2) {
            let lengths = [u32::from(bits.symbol(table)?), u32::from(bits.symbol(table)?)];
            for (k, &length) in lengths.iter().enumerate().take(w - x) {
                let diff = if length == 0 {
                    0
                } else {
                    let v = bits.receive(length) as i32;
                    if v == 65535 {
                        -32768
                    } else if v >> (length - 1) == 0 {
                        v - ((1 << length) - 1)
                    } else {
                        v
                    }
                };
                let column = x + k;
                let base = if column >= 2 {
                    i32::from(plane[y * w + column - 2])
                } else {
                    32768
                };
                plane[y * w + column] = ((base + diff) & 0xFFFF) as u16;
            }
        }
    }
    Ok(())
}

#[cfg(any(feature = "raw", test))]
/// The samples of an interleaved scan with sampling factors, in stream order (see [`decode_interleaved`]).
pub(crate) struct Interleaved {
    #[cfg_attr(not(feature = "raw"), expect(dead_code))]
    pub precision: u8,
    /// Sampling factors (horizontal, vertical) of each component.
    pub factors: Vec<(usize, usize)>,
    pub mcu_cols: usize,
    #[cfg_attr(not(test), expect(dead_code))]
    pub mcu_rows: usize,
    pub samples: Vec<u16>,
}

#[cfg(any(feature = "raw", test))]
/// Lossless JPEG with subsampled components in one interleaved scan, predictor 1, no restarts (Canon sRAW: Y with
/// 2x1 sampling, Cb and Cr 1x1). Returns the samples as the scan delivers them, MCU after MCU and, inside an MCU,
/// component after component with `h * v` samples each; the caller decides what they mean. A component's predictor is
/// its previous sample in scan order; at the start of each MCU row it is the first sample of the row before (the
/// initial value on the first row). Found on Canon's 2x1 and 2x2 files, where it differs from the planar neighbours of
/// T.81 for 2x2 (and for the row start of 2x1 it is the sample above, as in T.81).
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
            *data
                .get(at + 2)
                .ok_or_else(|| corrupt("short").with_kind(crate::ErrorKind::Truncated))?,
            *data
                .get(at + 3)
                .ok_or_else(|| corrupt("short").with_kind(crate::ErrorKind::Truncated))?,
        ]));
        let seg = data
            .get(at + 4..at + 2 + len)
            .ok_or_else(|| corrupt("segment past the end").with_kind(crate::ErrorKind::Truncated))?;
        match marker {
            0xC3 => {
                if seg.len() < 6 {
                    return Err(corrupt("short SOF3").with_kind(crate::ErrorKind::Truncated));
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
                        .ok_or_else(|| corrupt("short DHT").with_kind(crate::ErrorKind::Truncated))?;
                    let n: usize = bits.iter().map(|&b| usize::from(b)).sum();
                    let values = seg
                        .get(p + 17..p + 17 + n)
                        .ok_or_else(|| corrupt("short DHT").with_kind(crate::ErrorKind::Truncated))?;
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
                let ns = usize::from(
                    *seg.first()
                        .ok_or_else(|| corrupt("short SOS").with_kind(crate::ErrorKind::Truncated))?,
                );
                let tail = seg
                    .get(1 + 2 * ns..1 + 2 * ns + 3)
                    .ok_or_else(|| corrupt("short SOS").with_kind(crate::ErrorKind::Truncated))?;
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

#[cfg(any(feature = "raw", test))]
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
    let mut samples = Vec::with_capacity(total);
    let mut bits = Bits::new(data, start);
    let mut previous = vec![initial; factors.len()];
    for _ in 0..mcu_rows {
        let mut first_of_row = vec![None; factors.len()];
        for _ in 0..mcu_cols {
            for (c, &(h, v)) in factors.iter().enumerate() {
                for _ in 0..h * v {
                    let value = (bits.difference(&tables[c])? + previous[c]) & 0xFFFF;
                    if value > max {
                        return Err(corrupt("sample above the frame precision"));
                    }
                    previous[c] = value;
                    first_of_row[c].get_or_insert(value);
                    samples.push(value as u16);
                }
            }
        }
        for (p, first) in previous.iter_mut().zip(first_of_row) {
            *p = first.unwrap_or(*p);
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

#[cfg(test)]
mod hasselblad_tests {
    use super::*;

    #[test]
    fn pairs_come_as_two_bit_counts_then_two_differences_in_swapped_words() {
        let mut counts = [0_u8; 16];
        counts[..3].copy_from_slice(&[1, 1, 1]);
        let table = Huffman::new(&counts, &[0, 16, 3]).unwrap();
        // codes 0 -> bit count 0, 10 -> 16, 110 -> 3: the pair (16, 0) with the field of sixteen ones (-32768), then
        // the pair (3, 0) with the field 111 (7)
        let bits = "1001111111111111111".to_owned() + "11001" + "11";
        let mut stream = [0_u8; 8];
        for (i, c) in bits.chars().enumerate() {
            if c == '1' {
                stream[i / 8] |= 0x80 >> (i % 8);
            }
        }
        let swapped: Vec<u8> = stream.chunks(4).flat_map(|w| w.iter().rev().copied()).collect();
        let mut plane = vec![0_u16; 4];
        decode_two_apart(&swapped, &table, &mut plane, 4, 1).unwrap();
        assert_eq!(plane, [0, 32768, 7, 32768]);
    }
}
