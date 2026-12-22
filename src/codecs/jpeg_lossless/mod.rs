// Derived from libjpeg-turbo (IJG License and Modified BSD License; copyright of the Independent JPEG Group authors and
// the libjpeg-turbo Project). Texts: LICENSE_THIRD_PARTY (libjpeg-turbo-LICENSE.md) and LICENSE_THIRD_PARTY (libjpeg-IJG-README.txt), details in
// LICENSE_THIRD_PARTY. This port was changed (Rust, no libjpeg API, SIMD kernels) and is not endorsed by the original authors.

//! Lossless JPEG (T.81 process 14), predictors 1-7, 2-16 bits, gray and RGB. The encoder is a port of
//! libjpeg-turbo's `jclossls.c`, `jclhuff.c` and `jchuff.c` `jpeg_gen_optimal_table`: its entropy-coded
//! data is byte-identical to libjpeg-turbo's (checked by imagia-bench). RGB shares one Huffman table, as
//! libjpeg-turbo does for `JCS_RGB`. The decoder takes every stream libjpeg-turbo does, plus arithmetic coding (SOF11)
//! and subsampled components (`general`, repeated to the frame size) and hierarchical files (`hierarchical`).
use crate::prelude::*;

mod dec;
mod general;
mod hierarchical;

#[cfg(feature = "raw")]
pub(crate) use dec::decode as decode_frame;
#[cfg(feature = "raw")]
pub(crate) use dec::decode_interleaved;

use super::{DecodeOptions, jpeg_family_info};
use crate::{ColorType, Error, Format, Image, Result};

const CODEC: &str = "jpeg-lossless";
const CATEGORIES: usize = 17;

/// One frame of a hierarchical file: precision and the components at their own sizes (differential frames hold their
/// differences modulo 2^16).
#[cfg(feature = "jpeg")]
pub(crate) fn hierarchical_frame(stream: &[u8]) -> Result<(u8, Vec<(u8, super::jpeg_hierarchy::Plane)>)> {
    let c = dec::decode_components(stream, true, false)?;
    let comps = c
        .comps
        .iter()
        .zip(&c.planes)
        .map(|(comp, samples)| {
            let (width, height) = c.size_of(comp);
            let samples = samples.iter().map(|&v| i32::from(v)).collect();
            (comp.id, super::jpeg_hierarchy::Plane { width, height, samples })
        })
        .collect();
    Ok((c.precision, comps))
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let info = jpeg_family_info(Format::JpegLossless, bytes)?;
    let color = match info.channels {
        1 => ColorType::Gray,
        3 => ColorType::Rgb,
        n => return Err(Error::unsupported(CODEC, format!("{n} components"))),
    };
    options.limits.check(
        info.width,
        info.height,
        info.channels,
        if info.bits <= 8 { 1 } else { 2 },
    )?;
    let frame = dec::decode_with(bytes, options.partial)?;
    Image::from_planes(frame.width, frame.height, frame.precision, color, &frame.planes)
}

pub(crate) fn encode(image: &Image, predictor: u8) -> Result<Vec<u8>> {
    if !(1..=7).contains(&predictor) {
        return Err(Error::InvalidArgument(format!("predictor {predictor}, 1..=7")));
    }
    if image.bits() < 2 {
        return Err(Error::unsupported(CODEC, "precision below 2 bits"));
    }
    let ids: &[u8] = match image.color() {
        ColorType::Gray => &[1],
        ColorType::Rgb => b"RGB",
        other => return Err(Error::unsupported(CODEC, format!("{other:?}"))),
    };
    let width = u16::try_from(image.width()).map_err(|_| Error::unsupported(CODEC, "width above 65535"))?;
    let height = u16::try_from(image.height()).map_err(|_| Error::unsupported(CODEC, "height above 65535"))?;
    let differences = differences(image, predictor);
    let mut frequencies = [0_i64; CATEGORIES];
    for &d in &differences {
        frequencies[usize::from(category(d))] += 1;
    }
    let table = Table::optimal(&frequencies)?;

    let mut out = Vec::with_capacity(image.native_len() / 2);
    out.extend_from_slice(&[0xFF, 0xD8]);
    let mut sof = vec![image.bits()];
    sof.extend_from_slice(&height.to_be_bytes());
    sof.extend_from_slice(&width.to_be_bytes());
    sof.push(ids.len() as u8);
    for &id in ids {
        sof.extend_from_slice(&[id, 0x11, 0]);
    }
    segment(&mut out, 0xC3, &sof);
    let mut dht = vec![0x00];
    dht.extend_from_slice(&table.bits);
    dht.extend_from_slice(&table.values);
    segment(&mut out, 0xC4, &dht);
    let mut sos = vec![ids.len() as u8];
    for &id in ids {
        sos.extend_from_slice(&[id, 0x00]);
    }
    sos.extend_from_slice(&[predictor, 0, 0]);
    segment(&mut out, 0xDA, &sos);

    let mut writer = BitWriter {
        out,
        buffer: 0,
        count: 0,
    };
    for &d in &differences {
        let (_, extra) = split(d);
        let nbits = category(d);
        let (code, length) = table.codes[usize::from(nbits)];
        writer.write(u32::from(code), length);
        if nbits != 0 && nbits != 16 {
            writer.write(u32::from(extra & magnitude_mask(nbits)), nbits);
        }
    }
    let mut out = writer.finish();
    out.extend_from_slice(&[0xFF, 0xD9]);
    Ok(out)
}

fn magnitude_mask(nbits: u8) -> u16 {
    ((1_u32 << nbits) - 1) as u16
}

/// `jclhuff.c`: magnitude mod 2^16 and the extra bits (one's complement for negatives).
fn split(d: u16) -> (u16, u16) {
    if d & 0x8000 != 0 {
        let magnitude = d.wrapping_neg() & 0x7FFF;
        if magnitude == 0 {
            (0x8000, !0x8000)
        } else {
            (magnitude, !magnitude)
        }
    } else {
        (d & 0x7FFF, d & 0x7FFF)
    }
}

fn category(d: u16) -> u8 {
    let (magnitude, _) = split(d);
    (16 - magnitude.leading_zeros()) as u8
}

/// Prediction differences mod 2^16 in scan order (pixel-interleaved for RGB), `jclossls.c`.
fn differences(image: &Image, predictor: u8) -> Vec<u16> {
    let (width, comps) = (image.width() as usize, image.channels());
    let row_len = width * comps;
    let initial = 1_i32 << (image.bits() - 1);
    let s = &image.samples_u16();
    let mut out = vec![0_u16; s.len()];
    for (y, (row, diff)) in s.chunks_exact(row_len).zip(out.chunks_exact_mut(row_len)).enumerate() {
        let above = (y > 0).then(|| &s[(y - 1) * row_len..y * row_len]);
        for c in 0..comps {
            for x in 0..width {
                let i = x * comps + c;
                let sample = i32::from(row[i]);
                let ra = || i32::from(row[i - comps]);
                let rb = || i32::from(above.unwrap_or(row)[i]);
                let rc = || i32::from(above.unwrap_or(row)[i - comps]);
                let prediction = match (above.is_some(), x) {
                    (false, 0) => initial,
                    (false, _) => ra(),
                    (true, 0) => rb(),
                    (true, _) => match predictor {
                        1 => ra(),
                        2 => rb(),
                        3 => rc(),
                        4 => ra() + rb() - rc(),
                        5 => ra() + ((rb() - rc()) >> 1),
                        6 => rb() + ((ra() - rc()) >> 1),
                        _ => (ra() + rb()) >> 1,
                    },
                };
                diff[i] = (sample - prediction) as u16;
            }
        }
    }
    out
}

fn segment(out: &mut Vec<u8>, marker: u8, payload: &[u8]) {
    out.extend_from_slice(&[0xFF, marker]);
    out.extend_from_slice(&u16::try_from(payload.len() + 2).unwrap_or(u16::MAX).to_be_bytes());
    out.extend_from_slice(payload);
}

struct Table {
    bits: [u8; 16],
    values: Vec<u8>,
    codes: [(u16, u8); CATEGORIES],
}

impl Table {
    /// `jchuff.c` `jpeg_gen_optimal_table`, symbol 256 there is `CATEGORIES` here.
    fn optimal(counts: &[i64; CATEGORIES]) -> Result<Self> {
        let bail = |what: &str| Error::unsupported(CODEC, format!("Huffman table: {what}"));
        let (bits, values) = super::jpeg_huffman::optimal_table(counts)?;
        let mut table = Self {
            bits,
            values,
            codes: [(0, 0); CATEGORIES],
        };
        let mut code = 0_u32;
        let mut next = table.values.iter();
        for length in 1..=16_u8 {
            for _ in 0..table.bits[usize::from(length) - 1] {
                let Some(&symbol) = next.next() else {
                    return Err(bail("mismatch"));
                };
                table.codes[usize::from(symbol)] = (u16::try_from(code).map_err(|_| bail("code overflow"))?, length);
                code += 1;
            }
            code <<= 1;
        }
        Ok(table)
    }
}

struct BitWriter {
    out: Vec<u8>,
    buffer: u64,
    count: u8,
}

impl BitWriter {
    fn write(&mut self, value: u32, length: u8) {
        if length == 0 {
            return;
        }
        self.buffer = (self.buffer << length) | u64::from(value & ((1_u32 << length) - 1));
        self.count += length;
        while self.count >= 8 {
            self.count -= 8;
            let byte = (self.buffer >> self.count) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0x00);
            }
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.count > 0 {
            let padding = 8 - self.count;
            self.write((1 << padding) - 1, padding);
        }
        self.out
    }
}
