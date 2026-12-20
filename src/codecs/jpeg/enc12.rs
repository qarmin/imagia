//! 12-bit extended sequential JPEG (SOF1, precision 12): floating-point DCT, the standard quantisation tables times 16
//! (so `quality` means what it does for 8 bits), optimal Huffman tables from a counting pass. Samples of any depth are
//! scaled to 12 bits.

use super::enc::{CHROMA_QUANT, LUMA_QUANT, NATURAL_ORDER};
use crate::{ColorType, Error, Image, Result, Subsampling, codecs::jpeg_huffman::optimal_table, prelude::*};

const CODEC: &str = "jpeg";
const CENTER: f32 = 2048.0;

struct Bits {
    out: Vec<u8>,
    acc: u64,
    count: u32,
}

impl Bits {
    fn put(&mut self, code: u32, len: u32) {
        self.acc = (self.acc << len) | u64::from(code);
        self.count += len;
        while self.count >= 8 {
            let byte = (self.acc >> (self.count - 8)) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0);
            }
            self.count -= 8;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.count > 0 {
            let pad = 8 - self.count;
            self.put((1 << pad) - 1, pad);
        }
        self.out
    }
}

/// Code and length per symbol of a canonical Huffman table.
fn codes(bits: &[u8; 16], values: &[u8]) -> [(u32, u32); 256] {
    let mut table = [(0, 0); 256];
    let (mut code, mut k) = (0u32, 0usize);
    for len in 1..=16u32 {
        for _ in 0..bits[len as usize - 1] {
            table[usize::from(values[k])] = (code, len);
            code += 1;
            k += 1;
        }
        code <<= 1;
    }
    table
}

fn segment(out: &mut Vec<u8>, marker: u8, payload: &[u8]) {
    out.extend_from_slice(&[0xFF, marker]);
    out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(payload);
}

fn nbits(v: i32) -> u32 {
    32 - v.unsigned_abs().leading_zeros()
}

fn quant_table(base: &[u16; 64], quality: u8, factor: u32) -> [u32; 64] {
    let q = u32::from(quality.clamp(1, 100));
    let scale = if q < 50 { 5000 / q } else { 200 - q * 2 };
    base.map(|b| ((u32::from(b) * scale + 50) / 100).clamp(1, 255) * factor)
}

/// Quantised coefficients of one 8x8 block of a plane, in zigzag order.
fn block(
    plane: &[f32],
    stride: usize,
    (bx, by): (usize, usize),
    cos: &[[f32; 8]; 8],
    quant: &[u32; 64],
    center: f32,
) -> [i16; 64] {
    let mut tmp = [[0f32; 8]; 8];
    for y in 0..8 {
        for u in 0..8 {
            tmp[y][u] = (0..8)
                .map(|x| (plane[(by * 8 + y) * stride + bx * 8 + x] - center) * cos[u][x])
                .sum();
        }
    }
    let mut natural = [0i16; 64];
    for v in 0..8 {
        for u in 0..8 {
            let sum: f32 = (0..8).map(|y| tmp[y][u] * cos[v][y]).sum();
            natural[v * 8 + u] = (sum / quant[v * 8 + u] as f32).round() as i16;
        }
    }
    NATURAL_ORDER.map(|n| natural[n])
}

pub(super) struct Plane {
    pub h: usize,
    pub v: usize,
    pub stride: usize,
    pub rows: usize,
    pub data: Vec<f32>,
    pub table: usize,
}

pub(crate) fn encode(image: &Image, quality: u8, subsampling: Subsampling) -> Result<Vec<u8>> {
    let gray = match image.color() {
        ColorType::Gray => true,
        ColorType::Rgb | ColorType::Rgba => false,
        ColorType::GrayAlpha => return Err(Error::unsupported(CODEC, "gray with alpha; drop the alpha first")),
        ColorType::Cmyk => {
            return Err(Error::unsupported(
                CODEC,
                "CMYK in this JPEG mode; Encode::Jpeg and Encode::JpegYcck write it",
            ));
        }
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    let width = u16::try_from(w).map_err(|_| Error::unsupported(CODEC, "width above 65535"))?;
    let height = u16::try_from(h).map_err(|_| Error::unsupported(CODEC, "height above 65535"))?;
    let (ymh, ymv) = match (gray, subsampling) {
        (true, _) | (false, Subsampling::S444) => (1, 1),
        (false, Subsampling::S422) => (2, 1),
        (false, Subsampling::S420) => (2, 2),
    };
    let (mcu_w, mcu_h) = (8 * ymh, 8 * ymv);
    let (mcus_x, mcus_y) = (w.div_ceil(mcu_w), h.div_ceil(mcu_h));
    let (full_w, full_h) = (mcus_x * mcu_w, mcus_y * mcu_h);

    let max = f32::from(image.max_value()).max(1.0);
    let samples = image.samples_u16();
    let channels = image.channels();
    let comp_count = if gray { 1 } else { 3 };
    let mut full = vec![vec![0f32; full_w * full_h]; comp_count];
    for y in 0..full_h {
        for x in 0..full_w {
            let at = (y.min(h - 1) * w + x.min(w - 1)) * channels;
            let value = |c: usize| f32::from(samples[at + c]) * 4095.0 / max;
            let i = y * full_w + x;
            if gray {
                full[0][i] = value(0);
            } else {
                let (r, g, b) = (value(0), value(1), value(2));
                full[0][i] = 0.299 * r + 0.587 * g + 0.114 * b;
                full[1][i] = -0.168_736 * r - 0.331_264 * g + 0.5 * b + CENTER;
                full[2][i] = 0.5 * r - 0.418_688 * g - 0.081_312 * b + CENTER;
            }
        }
    }
    let mut planes = vec![Plane {
        h: ymh,
        v: ymv,
        stride: full_w,
        rows: full_h,
        data: core::mem::take(&mut full[0]),
        table: 0,
    }];
    for c in 1..comp_count {
        let (cw, ch) = (mcus_x * 8, mcus_y * 8);
        let mut data = vec![0f32; cw * ch];
        for y in 0..ch {
            for x in 0..cw {
                let mut sum = 0.0;
                for dy in 0..ymv {
                    for dx in 0..ymh {
                        sum += full[c][(y * ymv + dy) * full_w + x * ymh + dx];
                    }
                }
                data[y * cw + x] = sum / (ymh * ymv) as f32;
            }
        }
        planes.push(Plane {
            h: 1,
            v: 1,
            stride: cw,
            rows: ch,
            data,
            table: 1,
        });
    }

    write_stream(
        &planes,
        Geometry {
            width,
            height,
            mcus_x,
            mcus_y,
        },
        quality,
        Stream {
            precision: 12,
            app14: None,
        },
    )
}

pub(super) struct Geometry {
    pub width: u16,
    pub height: u16,
    pub mcus_x: usize,
    pub mcus_y: usize,
}

pub(super) struct Stream<'a> {
    pub precision: u8,
    /// Payload of an APP14 (Adobe) segment written before the frame header.
    pub app14: Option<&'a [u8]>,
}

/// Sequential Huffman stream with optimal tables of component planes already padded to whole MCUs; table 0 is the
/// luma quantisation table, any other id the chroma one.
pub(super) fn write_stream(
    planes: &[Plane],
    Geometry {
        width,
        height,
        mcus_x,
        mcus_y,
    }: Geometry,
    quality: u8,
    Stream { precision, app14 }: Stream,
) -> Result<Vec<u8>> {
    let comp_count = planes.len();
    let gray = planes.iter().all(|p| p.table == 0);
    let (factor, center, sof_marker) = if precision == 12 {
        (16, CENTER, 0xC1)
    } else {
        (1, 128.0, 0xC0)
    };
    let tables = [
        quant_table(&LUMA_QUANT, quality, factor),
        quant_table(&CHROMA_QUANT, quality, factor),
    ];
    let mut cos = [[0f32; 8]; 8];
    for (u, row) in cos.iter_mut().enumerate() {
        let scale = if u == 0 {
            (1.0f32 / 8.0).sqrt()
        } else {
            (2.0f32 / 8.0).sqrt()
        };
        for (x, v) in row.iter_mut().enumerate() {
            *v = scale * ((2 * x + 1) as f32 * u as f32 * core::f32::consts::PI / 16.0).cos();
        }
    }

    let mut blocks: Vec<(usize, [i16; 64])> = Vec::new();
    for my in 0..mcus_y {
        for mx in 0..mcus_x {
            for (ci, p) in planes.iter().enumerate() {
                debug_assert!(p.rows >= (my + 1) * p.v * 8);
                for yy in 0..p.v {
                    for xx in 0..p.h {
                        blocks.push((
                            ci,
                            block(
                                &p.data,
                                p.stride,
                                (mx * p.h + xx, my * p.v + yy),
                                &cos,
                                &tables[p.table],
                                center,
                            ),
                        ));
                    }
                }
            }
        }
    }

    let mut dc_counts = [[0i64; 256]; 2];
    let mut ac_counts = [[0i64; 256]; 2];
    let mut last = [0i32; 4];
    for (ci, zz) in &blocks {
        let t = planes[*ci].table;
        let dc = i32::from(zz[0]);
        dc_counts[t][nbits(dc - last[*ci]) as usize] += 1;
        last[*ci] = dc;
        let mut run = 0;
        for &v in &zz[1..] {
            if v == 0 {
                run += 1;
                continue;
            }
            while run > 15 {
                ac_counts[t][0xF0] += 1;
                run -= 16;
            }
            ac_counts[t][(run << 4) | nbits(i32::from(v)) as usize] += 1;
            run = 0;
        }
        if run > 0 {
            ac_counts[t][0] += 1;
        }
    }
    let used = if gray { 1 } else { 2 };
    let mut dc_tables = Vec::new();
    let mut ac_tables = Vec::new();
    for t in 0..used {
        dc_tables.push(optimal_table(&dc_counts[t])?);
        ac_tables.push(optimal_table(&ac_counts[t])?);
    }

    let mut out = vec![0xFF, 0xD8];
    if let Some(app14) = app14 {
        segment(&mut out, 0xEE, app14);
    }
    for (t, table) in tables.iter().enumerate().take(used) {
        let wide = precision == 12;
        let mut dqt = vec![(u8::from(wide) << 4) | t as u8];
        for &n in &NATURAL_ORDER {
            if wide {
                dqt.extend_from_slice(&(table[n] as u16).to_be_bytes());
            } else {
                dqt.push(table[n] as u8);
            }
        }
        segment(&mut out, 0xDB, &dqt);
    }
    let mut sof = vec![precision];
    sof.extend_from_slice(&height.to_be_bytes());
    sof.extend_from_slice(&width.to_be_bytes());
    sof.push(comp_count as u8);
    for (ci, p) in planes.iter().enumerate() {
        sof.extend_from_slice(&[ci as u8 + 1, ((p.h << 4) | p.v) as u8, p.table as u8]);
    }
    segment(&mut out, sof_marker, &sof);
    for t in 0..used {
        for (class, (bits, values)) in [(0u8, &dc_tables[t]), (1, &ac_tables[t])] {
            let mut dht = vec![(class << 4) | t as u8];
            dht.extend_from_slice(bits);
            dht.extend_from_slice(values);
            segment(&mut out, 0xC4, &dht);
        }
    }
    let mut sos = vec![comp_count as u8];
    for (ci, p) in planes.iter().enumerate() {
        sos.extend_from_slice(&[ci as u8 + 1, ((p.table as u8) << 4) | p.table as u8]);
    }
    sos.extend_from_slice(&[0, 63, 0]);
    segment(&mut out, 0xDA, &sos);

    let dc_codes: Vec<_> = dc_tables.iter().map(|(b, v)| codes(b, v)).collect();
    let ac_codes: Vec<_> = ac_tables.iter().map(|(b, v)| codes(b, v)).collect();
    let mut writer = Bits { out, acc: 0, count: 0 };
    let mut last = [0i32; 4];
    let extra = |v: i32, n: u32| (if v < 0 { v - 1 } else { v } as u32) & ((1u32 << n) - 1);
    for (ci, zz) in &blocks {
        let t = planes[*ci].table;
        let dc = i32::from(zz[0]);
        let diff = dc - last[*ci];
        last[*ci] = dc;
        let n = nbits(diff);
        let (code, len) = dc_codes[t][n as usize];
        writer.put(code, len);
        writer.put(extra(diff, n), n);
        let mut run = 0usize;
        for &v in &zz[1..] {
            if v == 0 {
                run += 1;
                continue;
            }
            while run > 15 {
                let (code, len) = ac_codes[t][0xF0];
                writer.put(code, len);
                run -= 16;
            }
            let n = nbits(i32::from(v));
            let (code, len) = ac_codes[t][(run << 4) | n as usize];
            writer.put(code, len);
            writer.put(extra(i32::from(v), n), n);
            run = 0;
        }
        if run > 0 {
            let (code, len) = ac_codes[t][0];
            writer.put(code, len);
        }
    }
    let mut out = writer.finish();
    out.extend_from_slice(&[0xFF, 0xD9]);
    Ok(out)
}
