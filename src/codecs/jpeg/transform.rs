//! Lossless JPEG transformations (`jpegtran` style): the quantised coefficients are decoded, their blocks moved and
//! their signs or positions changed in the DCT domain, and the result is entropy-coded again with optimal Huffman
//! tables. Huffman or arithmetic files, 8-bit gray, three or four (CMYK, YCCK) components, sequential or progressive (the output is baseline Huffman); the sides that a mirror moves must be multiples of the MCU
//! size (otherwise the partial blocks at the edge would end up inside the picture).

use super::dec::{CoefComp, Coefficients, read_coefficients};
use super::enc::NATURAL_ORDER;
use crate::codecs::jpeg_huffman::optimal_table;
use crate::ops::Orientation;
use crate::{Error, Limits, Result};

const CODEC: &str = "jpeg";

#[derive(Clone, Copy)]
struct Op {
    transpose: bool,
    flip_x: bool,
    flip_y: bool,
}

impl Op {
    fn of(orientation: Orientation) -> Self {
        let (transpose, flip_x, flip_y) = match orientation {
            Orientation::Normal => (false, false, false),
            Orientation::FlipHorizontal => (false, true, false),
            Orientation::Rotate180 => (false, true, true),
            Orientation::FlipVertical => (false, false, true),
            Orientation::Transpose => (true, false, false),
            Orientation::Rotate90 => (true, true, false),
            Orientation::Transverse => (true, true, true),
            Orientation::Rotate270 => (true, false, true),
        };
        Self {
            transpose,
            flip_x,
            flip_y,
        }
    }

    /// Which axes of the source picture are mirrored: (x, y).
    fn mirrored_source_axes(self) -> (bool, bool) {
        if self.transpose {
            (self.flip_y, self.flip_x)
        } else {
            (self.flip_x, self.flip_y)
        }
    }
}

fn transform_block(block: &[i16; 64], op: Op) -> [i16; 64] {
    let mut out = [0i16; 64];
    for v in 0..8 {
        for u in 0..8 {
            let mut c = if op.transpose {
                block[u * 8 + v]
            } else {
                block[v * 8 + u]
            };
            if (op.flip_x && u % 2 == 1) != (op.flip_y && v % 2 == 1) {
                c = c.wrapping_neg();
            }
            out[v * 8 + u] = c;
        }
    }
    out
}

struct Token {
    table: u8,
    symbol: u8,
    extra: u16,
    extra_len: u8,
}

fn category(v: i32) -> u8 {
    (32 - v.unsigned_abs().leading_zeros()) as u8
}

fn extra_bits(v: i32, size: u8) -> u16 {
    (if v < 0 { v - 1 } else { v }) as u16 & ((1u32 << size) - 1) as u16
}

/// Huffman tokens of one block: `dc_table` and `dc_table + 1` for DC and AC.
fn tokens(block: &[i16; 64], pred: &mut i32, dc_table: u8, out: &mut Vec<Token>) {
    let diff = i32::from(block[0]) - *pred;
    *pred = i32::from(block[0]);
    let size = category(diff);
    out.push(Token {
        table: dc_table,
        symbol: size,
        extra: extra_bits(diff, size),
        extra_len: size,
    });
    let mut run = 0u8;
    for &natural in &NATURAL_ORDER[1..] {
        let v = i32::from(block[natural & 63]);
        if v == 0 {
            run += 1;
            continue;
        }
        while run > 15 {
            out.push(Token {
                table: dc_table + 1,
                symbol: 0xF0,
                extra: 0,
                extra_len: 0,
            });
            run -= 16;
        }
        let size = category(v);
        out.push(Token {
            table: dc_table + 1,
            symbol: run << 4 | size,
            extra: extra_bits(v, size),
            extra_len: size,
        });
        run = 0;
    }
    if run > 0 {
        out.push(Token {
            table: dc_table + 1,
            symbol: 0,
            extra: 0,
            extra_len: 0,
        });
    }
}

struct Table {
    bits: [u8; 16],
    values: Vec<u8>,
    codes: [(u16, u8); 256],
}

fn build_table(counts: &[i64; 256]) -> Result<Table> {
    let (bits, values) = optimal_table(counts)?;
    let mut codes = [(0u16, 0u8); 256];
    let (mut code, mut k) = (0u32, 0usize);
    for len in 1..=16u8 {
        for _ in 0..bits[usize::from(len) - 1] {
            codes[usize::from(values[k])] = (code as u16, len);
            code += 1;
            k += 1;
        }
        code <<= 1;
    }
    Ok(Table { bits, values, codes })
}

struct BitWriter {
    out: Vec<u8>,
    acc: u32,
    count: u32,
}

impl BitWriter {
    fn put(&mut self, value: u32, len: u32) {
        if len == 0 {
            return;
        }
        self.acc = self.acc << len | (value & ((1 << len) - 1));
        self.count += len;
        while self.count >= 8 {
            let byte = (self.acc >> (self.count - 8)) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0);
            }
            self.count -= 8;
        }
        self.acc &= (1 << self.count) - 1;
    }

    fn finish(mut self) -> Vec<u8> {
        if self.count > 0 {
            let pad = 8 - self.count;
            self.put((1 << pad) - 1, pad);
        }
        self.out
    }
}

fn segment(out: &mut Vec<u8>, marker: u8, payload: &[u8]) {
    out.extend_from_slice(&[0xFF, marker]);
    out.extend_from_slice(&(payload.len() as u16 + 2).to_be_bytes());
    out.extend_from_slice(payload);
}

/// The APPn and COM segments in front of the first scan, in order.
fn kept_segments(bytes: &[u8]) -> Vec<(u8, Vec<u8>)> {
    let mut out = Vec::new();
    let mut at = 2;
    while let (Some(&0xFF), Some(&marker)) = (bytes.get(at), bytes.get(at + 1)) {
        at += 2;
        match marker {
            0xFF => at -= 1,
            0xDA | 0xD9 => break,
            0x01 | 0xD0..=0xD8 => {}
            _ => {
                let Some(len) = bytes
                    .get(at..at + 2)
                    .map(|b| usize::from(u16::from_be_bytes([b[0], b[1]])))
                else {
                    break;
                };
                let Some(body) = bytes.get(at + 2..at + len.max(2)) else {
                    break;
                };
                if matches!(marker, 0xE0..=0xEF | 0xFE) {
                    out.push((marker, body.to_vec()));
                }
                at += len.max(2);
            }
        }
    }
    out
}

/// Sets the Orientation tag of an `Exif\0\0` APPn body to 1 (top left).
fn reset_orientation(body: &mut [u8]) {
    if !body.starts_with(b"Exif\0\0") {
        return;
    }
    let tiff = &mut body[6..];
    let little = match tiff.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return,
    };
    let u16_at = |t: &[u8], at: usize| -> Option<u16> {
        let b = t.get(at..at + 2)?;
        Some(if little {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        })
    };
    let Some(ifd) = tiff
        .get(4..8)
        .map(|b| if little { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) } as usize)
    else {
        return;
    };
    let Some(count) = u16_at(tiff, ifd) else { return };
    for i in 0..usize::from(count) {
        let entry = ifd + 2 + 12 * i;
        if u16_at(tiff, entry) == Some(0x0112)
            && let Some(slot) = tiff.get_mut(entry + 8..entry + 10)
        {
            slot.copy_from_slice(&if little { 1u16.to_le_bytes() } else { 1u16.to_be_bytes() });
        }
    }
}

/// Writes the new picture size into the PixelXDimension and PixelYDimension tags of the Exif sub-IFD, where present.
fn update_dimensions(body: &mut [u8], width: usize, height: usize) {
    if !body.starts_with(b"Exif\0\0") {
        return;
    }
    let tiff = &mut body[6..];
    let little = match tiff.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return,
    };
    let u16_at = |t: &[u8], at: usize| -> Option<u16> {
        let b = t.get(at..at + 2)?;
        Some(if little {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        })
    };
    let u32_at = |t: &[u8], at: usize| -> Option<usize> {
        let b = t.get(at..at + 4)?;
        let v = if little {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        };
        Some(v as usize)
    };
    let Some(ifd0) = u32_at(tiff, 4) else { return };
    let Some(count) = u16_at(tiff, ifd0) else { return };
    let Some(sub) = (0..usize::from(count))
        .map(|i| ifd0 + 2 + 12 * i)
        .find(|&e| u16_at(tiff, e) == Some(0x8769))
        .and_then(|e| u32_at(tiff, e + 8))
    else {
        return;
    };
    let Some(count) = u16_at(tiff, sub) else { return };
    for i in 0..usize::from(count) {
        let entry = sub + 2 + 12 * i;
        let value = match u16_at(tiff, entry) {
            Some(0xA002) => width,
            Some(0xA003) => height,
            _ => continue,
        };
        let (Some(kind), Some(n)) = (u16_at(tiff, entry + 2), u32_at(tiff, entry + 4)) else {
            continue;
        };
        if n != 1 {
            continue;
        }
        match (kind, tiff.get_mut(entry + 8..entry + 12)) {
            (3, Some(slot)) => {
                let v = u16::try_from(value).unwrap_or(u16::MAX);
                slot[..2].copy_from_slice(&if little { v.to_le_bytes() } else { v.to_be_bytes() });
            }
            (4, Some(slot)) => {
                let v = u32::try_from(value).unwrap_or(u32::MAX);
                slot.copy_from_slice(&if little { v.to_le_bytes() } else { v.to_be_bytes() });
            }
            _ => {}
        }
    }
}

struct Moved {
    id: u8,
    h: usize,
    v: usize,
    quant: [u16; 64],
    blocks: Vec<[i16; 64]>,
    blocks_w: usize,
}

fn apply(coefficients: &Coefficients, op: Op) -> Result<(usize, usize, Vec<Moved>)> {
    let max_h = coefficients.comps.iter().map(|c| c.h).max().unwrap_or(1);
    let max_v = coefficients.comps.iter().map(|c| c.v).max().unwrap_or(1);
    let (mirror_x, mirror_y) = op.mirrored_source_axes();
    if (mirror_x && !coefficients.width.is_multiple_of(8 * max_h))
        || (mirror_y && !coefficients.height.is_multiple_of(8 * max_v))
    {
        return Err(Error::unsupported(
            CODEC,
            "the mirrored side is not a multiple of the MCU size (trimming is not implemented)",
        ));
    }
    let mut comps = Vec::new();
    for c in &coefficients.comps {
        let (nbw, nbh) = if op.transpose {
            (c.blocks_h, c.blocks_w)
        } else {
            (c.blocks_w, c.blocks_h)
        };
        let mut blocks = Vec::with_capacity(c.blocks.len());
        for ny in 0..nbh {
            for nx in 0..nbw {
                let sx = if op.flip_x { nbw - 1 - nx } else { nx };
                let sy = if op.flip_y { nbh - 1 - ny } else { ny };
                let source = if op.transpose {
                    sx * c.blocks_w + sy
                } else {
                    sy * c.blocks_w + sx
                };
                blocks.push(transform_block(&c.blocks[source], op));
            }
        }
        let quant = if op.transpose {
            let mut q = [0u16; 64];
            for v in 0..8 {
                for u in 0..8 {
                    q[v * 8 + u] = c.quant[u * 8 + v];
                }
            }
            q
        } else {
            c.quant
        };
        let (h, v) = if op.transpose { (c.v, c.h) } else { (c.h, c.v) };
        comps.push(Moved {
            id: c.id,
            h,
            v,
            quant,
            blocks,
            blocks_w: nbw,
        });
    }
    let (w, h) = if op.transpose {
        (coefficients.height, coefficients.width)
    } else {
        (coefficients.width, coefficients.height)
    };
    Ok((w, h, comps))
}

fn write(bytes: &[u8], coefficients: &Coefficients, op: Op, orientation_reset: bool) -> Result<Vec<u8>> {
    let (width, height, comps) = apply(coefficients, op)?;
    if width > usize::from(u16::MAX) || height > usize::from(u16::MAX) {
        return Err(Error::unsupported(CODEC, "sides above 65535"));
    }
    let gray = comps.len() == 1;
    let max_h = if gray {
        1
    } else {
        comps.iter().map(|c| c.h).max().unwrap_or(1)
    };
    let max_v = if gray {
        1
    } else {
        comps.iter().map(|c| c.v).max().unwrap_or(1)
    };
    let (mcus_x, mcus_y) = (width.div_ceil(8 * max_h), height.div_ceil(8 * max_v));
    let mut tokens_out: Vec<Token> = Vec::new();
    let mut preds = vec![0i32; comps.len()];
    for my in 0..mcus_y {
        for mx in 0..mcus_x {
            for (ci, c) in comps.iter().enumerate() {
                let (h, v) = if gray { (1, 1) } else { (c.h, c.v) };
                for yy in 0..v {
                    for xx in 0..h {
                        let at = (my * v + yy) * c.blocks_w + mx * h + xx;
                        let table = if ci == 0 { 0 } else { 2 };
                        tokens(&c.blocks[at], &mut preds[ci], table, &mut tokens_out);
                    }
                }
            }
        }
    }
    let mut counts = vec![[0i64; 256]; 4];
    for t in &tokens_out {
        counts[usize::from(t.table)][usize::from(t.symbol)] += 1;
    }
    let used_tables = if gray { 2 } else { 4 };
    let tables: Vec<Table> = counts[..used_tables].iter().map(build_table).collect::<Result<_>>()?;

    let mut out = vec![0xFF, 0xD8];
    for (marker, body) in kept_segments(bytes) {
        let mut body = body;
        if orientation_reset && marker == 0xE1 {
            reset_orientation(&mut body);
        }
        if marker == 0xE1 {
            update_dimensions(&mut body, width, height);
        }
        segment(&mut out, marker, &body);
    }
    let wide = comps.iter().any(|c| c.quant.iter().any(|&q| q > 255));
    let mut distinct: Vec<[u16; 64]> = Vec::new();
    let mut quant_slot = Vec::new();
    for c in &comps {
        let slot = distinct.iter().position(|q| *q == c.quant).unwrap_or_else(|| {
            distinct.push(c.quant);
            distinct.len() - 1
        });
        quant_slot.push(slot as u8);
    }
    if distinct.len() > 4 {
        return Err(Error::unsupported(CODEC, "more than four quantisation tables"));
    }
    for (tq, quant) in distinct.iter().enumerate() {
        let mut payload = vec![u8::from(wide) << 4 | tq as u8];
        for &natural in &NATURAL_ORDER {
            if wide {
                payload.extend_from_slice(&quant[natural].to_be_bytes());
            } else {
                payload.push(quant[natural] as u8);
            }
        }
        segment(&mut out, 0xDB, &payload);
    }
    let mut sof = vec![coefficients.precision];
    sof.extend_from_slice(&(height as u16).to_be_bytes());
    sof.extend_from_slice(&(width as u16).to_be_bytes());
    sof.push(comps.len() as u8);
    for (ci, c) in comps.iter().enumerate() {
        sof.extend_from_slice(&[c.id, (c.h as u8) << 4 | c.v as u8, quant_slot[ci]]);
    }
    segment(
        &mut out,
        if wide || coefficients.precision != 8 {
            0xC1
        } else {
            0xC0
        },
        &sof,
    );
    for (index, table) in tables.iter().enumerate() {
        let mut payload = vec![(index as u8 % 2) << 4 | (index as u8 / 2)];
        payload.extend_from_slice(&table.bits);
        payload.extend_from_slice(&table.values);
        segment(&mut out, 0xC4, &payload);
    }
    let mut sos = vec![comps.len() as u8];
    for (ci, c) in comps.iter().enumerate() {
        let slot = u8::from(ci > 0);
        sos.extend_from_slice(&[c.id, slot << 4 | slot]);
    }
    sos.extend_from_slice(&[0, 63, 0]);
    segment(&mut out, 0xDA, &sos);
    let mut writer = BitWriter {
        out: Vec::new(),
        acc: 0,
        count: 0,
    };
    for t in &tokens_out {
        let (code, len) = tables[usize::from(t.table)].codes[usize::from(t.symbol)];
        writer.put(u32::from(code), u32::from(len));
        writer.put(u32::from(t.extra), u32::from(t.extra_len));
    }
    out.extend_from_slice(&writer.finish());
    out.extend_from_slice(&[0xFF, 0xD9]);
    Ok(out)
}

/// Huffman streams through the fast reader, anything else the slow decoder reads (arithmetic coding).
fn coefficients_of(bytes: &[u8]) -> Result<Coefficients> {
    match read_coefficients(bytes, &Limits::default()) {
        Err(Error::Unsupported { .. }) => super::wide::coefficients(bytes, &Limits::default()),
        other => other,
    }
}

/// Applies `orientation` to the picture itself, without touching the EXIF orientation tag.
pub fn transform_jpeg(bytes: &[u8], orientation: Orientation) -> Result<Vec<u8>> {
    let coefficients = coefficients_of(bytes)?;
    write(bytes, &coefficients, Op::of(orientation), false)
}

/// Turns the picture upright according to its EXIF orientation and sets the tag to 1. Files without the tag are
/// returned unchanged.
pub fn auto_orient_jpeg(bytes: &[u8]) -> Result<Vec<u8>> {
    let orientation = crate::metadata(bytes)?.orientation.unwrap_or(Orientation::Normal);
    if orientation == Orientation::Normal {
        return Ok(bytes.to_vec());
    }
    let coefficients = coefficients_of(bytes)?;
    write(bytes, &coefficients, Op::of(orientation), true)
}

fn mcu_size(source: &Coefficients) -> (usize, usize) {
    if source.comps.len() == 1 {
        return (8, 8);
    }
    (
        8 * source.comps.iter().map(|c| c.h).max().unwrap_or(1),
        8 * source.comps.iter().map(|c| c.v).max().unwrap_or(1),
    )
}

fn crop_coefficients(source: &Coefficients, x: usize, y: usize, width: usize, height: usize) -> Result<Coefficients> {
    let gray = source.comps.len() == 1;
    let (mcu_w, mcu_h) = mcu_size(source);
    let inside = x.checked_add(width).is_some_and(|e| e <= source.width)
        && y.checked_add(height).is_some_and(|e| e <= source.height);
    if width == 0 || height == 0 || !inside || !x.is_multiple_of(mcu_w) || !y.is_multiple_of(mcu_h) {
        return Err(Error::InvalidArgument(format!(
            "crop {width}x{height} at {x},{y} must lie inside the picture and start on a multiple of {mcu_w}x{mcu_h}"
        )));
    }
    let (mcus_x, mcus_y) = (width.div_ceil(mcu_w), height.div_ceil(mcu_h));
    let comps = source
        .comps
        .iter()
        .map(|c| {
            let (h, v) = if gray { (1, 1) } else { (c.h, c.v) };
            let (first_x, first_y) = (x / mcu_w * h, y / mcu_h * v);
            let (blocks_w, blocks_h) = (mcus_x * h, mcus_y * v);
            let mut blocks = Vec::with_capacity(blocks_w * blocks_h);
            for by in 0..blocks_h {
                for bx in 0..blocks_w {
                    blocks.push(c.blocks[(first_y + by) * c.blocks_w + first_x + bx]);
                }
            }
            CoefComp {
                id: c.id,
                h: c.h,
                v: c.v,
                blocks_w,
                blocks_h,
                quant: c.quant,
                blocks,
            }
        })
        .collect();
    Ok(Coefficients {
        width,
        height,
        precision: source.precision,
        comps,
    })
}

/// Crops the picture in the DCT domain: `x` and `y` must be multiples of the MCU size, the size may end inside the
/// last MCU. The EXIF block is copied as it is (its stored dimensions are not updated).
pub fn crop_jpeg(bytes: &[u8], x: usize, y: usize, width: usize, height: usize) -> Result<Vec<u8>> {
    let source = coefficients_of(bytes)?;
    let cropped = crop_coefficients(&source, x, y, width, height)?;
    write(bytes, &cropped, Op::of(Orientation::Normal), false)
}

/// Like [`transform_jpeg`], but a side that a mirror would move and that is not a multiple of the MCU size loses its
/// partial MCU at the far edge first (`jpegtran -trim`), so every orientation works.
pub fn transform_jpeg_trimmed(bytes: &[u8], orientation: Orientation) -> Result<Vec<u8>> {
    let source = coefficients_of(bytes)?;
    let op = Op::of(orientation);
    let (mirror_x, mirror_y) = op.mirrored_source_axes();
    let (mcu_w, mcu_h) = mcu_size(&source);
    let width = if mirror_x {
        source.width / mcu_w * mcu_w
    } else {
        source.width
    };
    let height = if mirror_y {
        source.height / mcu_h * mcu_h
    } else {
        source.height
    };
    let trimmed = crop_coefficients(&source, 0, 0, width, height)?;
    write(bytes, &trimmed, op, false)
}
