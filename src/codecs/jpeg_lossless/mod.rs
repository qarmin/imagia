// Derived from libjpeg-turbo (IJG License and Modified BSD License; copyright of the Independent JPEG Group authors and
// the libjpeg-turbo Project). Texts: licenses/libjpeg-turbo-LICENSE.md and licenses/libjpeg-IJG-README.txt, details in
// THIRD_PARTY.md. This port was changed (Rust, no libjpeg API, SIMD kernels) and is not endorsed by the original authors.

//! Lossless JPEG (T.81 process 14), predictors 1-7, 2-16 bits, gray and RGB. The encoder is a port of
//! libjpeg-turbo's `jclossls.c`, `jclhuff.c` and `jchuff.c` `jpeg_gen_optimal_table`: its entropy-coded
//! data is byte-identical to libjpeg-turbo's (checked by imgalifier-bench). RGB shares one Huffman table, as
//! libjpeg-turbo does for `JCS_RGB`. Decoding is jpeg-decoder's.

mod dec;

use std::io::Cursor;

use super::{DecodeOptions, jpeg_family_info};
use crate::{ColorType, Error, Format, Image, Result};

const CODEC: &str = "jpeg-lossless";
const CATEGORIES: usize = 17;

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
    match dec::decode(bytes) {
        Ok(frame) => {
            return Image::from_planes(frame.width, frame.height, frame.precision, color, &frame.planes);
        }
        Err(Error::Unsupported { .. }) => {}
        Err(e) => return Err(e),
    }
    decode_with_jpeg_decoder(bytes, info.width, info.height, info.bits, info.channels, color)
}

/// Streams the own decoder does not take (subsampled components, arithmetic coding, odd restart intervals).
pub(crate) fn decode_with_jpeg_decoder(
    bytes: &[u8],
    width: u32,
    height: u32,
    bits: u8,
    channels: usize,
    color: ColorType,
) -> Result<Image> {
    let info = crate::Info {
        format: Format::JpegLossless,
        width,
        height,
        bits,
        channels,
    };
    let mut decoder = jpeg_decoder::Decoder::new(Cursor::new(bytes));
    let pixels = decoder.decode().map_err(|e| Error::corrupt(CODEC, e))?;
    let n = info.width as usize * info.height as usize * info.channels;
    // jpeg-decoder returns two native-endian bytes per sample above 8 bits (and for some precisions below).
    let samples: Vec<u16> = if pixels.len() == n * 2 {
        pixels
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&p| u16::from_ne_bytes(p))
            .collect()
    } else if pixels.len() == n {
        pixels.into_iter().map(u16::from).collect()
    } else {
        return Err(Error::corrupt(CODEC, format!("{} bytes for {n} samples", pixels.len())));
    };
    Image::from_samples(info.width, info.height, info.bits, color, samples)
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
        const MAX_CLEN: usize = 32;
        const HUGE: i64 = 1_000_000_001;
        let mut freq: Vec<i64> = counts.to_vec();
        freq.push(1);
        let symbols = freq.len();
        let nz_index: Vec<usize> = (0..symbols).filter(|&i| freq[i] != 0).collect();
        let mut freq: Vec<i64> = nz_index.iter().map(|&i| freq[i]).collect();
        let n = nz_index.len();
        let mut codesize = vec![0_usize; n];
        let mut others: Vec<Option<usize>> = vec![None; n];
        loop {
            let (mut c1, mut c2) = (None::<usize>, None::<usize>);
            let (mut v, mut v2) = (1_000_000_000_i64, 1_000_000_000_i64);
            for (i, &f) in freq.iter().enumerate() {
                if f <= v2 {
                    if f <= v {
                        c2 = c1;
                        v2 = v;
                        v = f;
                        c1 = Some(i);
                    } else {
                        v2 = f;
                        c2 = Some(i);
                    }
                }
            }
            let (Some(mut c1), Some(mut c2)) = (c1, c2) else {
                break;
            };
            freq[c1] += freq[c2];
            freq[c2] = HUGE;
            codesize[c1] += 1;
            while let Some(next) = others[c1] {
                c1 = next;
                codesize[c1] += 1;
            }
            others[c1] = Some(c2);
            codesize[c2] += 1;
            while let Some(next) = others[c2] {
                c2 = next;
                codesize[c2] += 1;
            }
        }
        let mut bits = [0_u32; MAX_CLEN + 1];
        for &size in &codesize {
            if size > MAX_CLEN {
                return Err(bail("code length overflow"));
            }
            bits[size] += 1;
        }
        let mut bit_pos = [0_usize; MAX_CLEN + 1];
        let mut p = 0;
        for i in 1..=MAX_CLEN {
            bit_pos[i] = p;
            p += bits[i] as usize;
        }
        let mut i = MAX_CLEN;
        while i > 16 {
            while bits[i] > 0 {
                let mut j = i - 2;
                while bits[j] == 0 {
                    j -= 1;
                }
                bits[i] -= 2;
                bits[i - 1] += 1;
                bits[j + 1] += 2;
                bits[j] -= 1;
            }
            i -= 1;
        }
        while bits[i] == 0 {
            i -= 1;
        }
        bits[i] -= 1;
        let mut values = vec![0_u8; n];
        for (k, &size) in codesize.iter().enumerate() {
            values[bit_pos[size]] = u8::try_from(nz_index[k]).unwrap_or(u8::MAX);
            bit_pos[size] += 1;
        }
        let used: u32 = bits[1..=16].iter().sum();
        values.truncate(used as usize);
        let mut table = Self {
            bits: [0; 16],
            values,
            codes: [(0, 0); CATEGORIES],
        };
        for (slot, &count) in table.bits.iter_mut().zip(&bits[1..=16]) {
            *slot = u8::try_from(count).map_err(|_| bail("count overflow"))?;
        }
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
