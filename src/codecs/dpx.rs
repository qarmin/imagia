//! DPX (SMPTE 268M): RGB, RGBA and luma, 8, 10, 12 and 16 bits, both byte orders, uncompressed. 10 and 12-bit
//! samples use packing method A or B (3 samples per 32-bit word, or one per 16-bit word) or no padding at all (packing 0).
//! Encodes 8, 10 (method A) and 16-bit gray, RGB and RGBA.

use super::DecodeOptions;
use crate::{ColorType, Error, Image, Result, prelude::*};

const CODEC: &str = "dpx";
const HEADER: usize = 2048;
/// The packing field of samples that follow each other without padding bits.
const PACKED: usize = 0;
/// The header field that names the program which wrote the file.
const CREATOR: core::ops::Range<usize> = 160..260;
const IMAGE_MAGICK: &[u8] = b"https://imagemagick.org";

struct Order(bool);

impl Order {
    fn u16(&self, b: &[u8], at: usize) -> usize {
        let s = [b[at], b[at + 1]];
        usize::from(if self.0 {
            u16::from_be_bytes(s)
        } else {
            u16::from_le_bytes(s)
        })
    }

    fn u32(&self, b: &[u8], at: usize) -> usize {
        let s = [b[at], b[at + 1], b[at + 2], b[at + 3]];
        (if self.0 {
            u32::from_be_bytes(s)
        } else {
            u32::from_le_bytes(s)
        }) as usize
    }
}

/// The file size field (unset when 0 or all ones) does not exceed the file, unless the picture is complete: writers pad or round it down, and `ImageMagick` counts three samples per pixel whatever the file holds.
pub(crate) fn strict(bytes: &[u8]) -> Result<()> {
    let order = match bytes.get(..4) {
        Some(b"SDPX") => true,
        Some(b"XPDS") => false,
        _ => return Err(Error::corrupt(CODEC, "missing header").with_kind(crate::ErrorKind::BadHeader)),
    };
    let field = bytes
        .get(16..20)
        .and_then(|b| <[u8; 4]>::try_from(b).ok())
        .ok_or_else(|| Error::corrupt(CODEC, "missing header").with_kind(crate::ErrorKind::Truncated))?;
    let size = if order {
        u32::from_be_bytes(field)
    } else {
        u32::from_le_bytes(field)
    };
    if size != 0 && size != u32::MAX && size as usize > bytes.len() && !parse(bytes)?.is_complete(bytes) {
        return Err(Error::corrupt(CODEC, "file is shorter than the size field").with_kind(crate::ErrorKind::Truncated));
    }
    Ok(())
}

struct Header {
    order: Order,
    width: usize,
    height: usize,
    color: ColorType,
    depth: usize,
    packing: usize,
    /// Depth of the decoded samples.
    bits: u8,
    /// Without padding at the row ends.
    row_bytes: usize,
    offset: usize,
    data_offset: usize,
}

impl Header {
    fn data_start(&self, file_len: usize) -> usize {
        if self.data_offset > 0 && self.data_offset < file_len {
            self.data_offset
        } else {
            self.offset
        }
    }

    fn padded_row(&self) -> usize {
        self.row_bytes.div_ceil(4) * 4
    }

    /// Whether every row is there, with or without padding to 32-bit words.
    fn is_complete(&self, bytes: &[u8]) -> bool {
        let available = bytes.len().saturating_sub(self.data_start(bytes.len()));
        available == self.row_bytes.saturating_mul(self.height)
            || available >= self.padded_row().saturating_mul(self.height)
    }
}

/// Size and layout from the header alone, the same as [`decode`] gives.
pub(crate) fn info(bytes: &[u8]) -> Result<crate::Info> {
    let h = parse(bytes)?;
    Ok(crate::Info {
        format: crate::Format::Dpx,
        width: h.width as u32,
        height: h.height as u32,
        bits: h.bits,
        channels: h.color.channels(),
    })
}

fn parse(bytes: &[u8]) -> Result<Header> {
    if bytes.len() < 812 {
        return Err(Error::corrupt(CODEC, "missing header").with_kind(crate::ErrorKind::BadHeader));
    }
    let o = Order(match &bytes[..4] {
        b"SDPX" => true,
        b"XPDS" => false,
        _ => return Err(Error::corrupt(CODEC, "missing header").with_kind(crate::ErrorKind::BadHeader)),
    });
    let (offset, elements) = (o.u32(bytes, 4), o.u16(bytes, 770));
    let (w, h) = (o.u32(bytes, 772), o.u32(bytes, 776));
    let (descriptor, depth, packing, encoding) = (
        bytes[800],
        usize::from(bytes[803]),
        o.u16(bytes, 804),
        o.u16(bytes, 806),
    );
    let data_offset = o.u32(bytes, 808);
    let (color, channels) = match descriptor {
        50 => (ColorType::Rgb, 3),
        51 => (ColorType::Rgba, 4),
        6 => (ColorType::Gray, 1),
        other => return Err(Error::unsupported(CODEC, format!("descriptor {other}"))),
    };
    if elements == 0 || w == 0 || h == 0 {
        return Err(Error::corrupt(CODEC, "empty image"));
    }
    if encoding != 0 {
        return Err(Error::unsupported(CODEC, "run-length encoding"));
    }
    let samples_per_row = w
        .checked_mul(channels)
        .filter(|n| n.checked_mul(2).is_some())
        .ok_or_else(|| Error::corrupt(CODEC, "row length overflows"))?;
    let (row_bytes, bits) = match (depth, packing) {
        (8, _) => (samples_per_row, 8u8),
        (16, _) => (samples_per_row * 2, 16),
        (10, 1 | 2) => (samples_per_row.div_ceil(3) * 4, 10),
        (12, 1 | 2) => (samples_per_row * 2, 12),
        (10 | 12, PACKED) => (packed_words(samples_per_row, depth) * 4, depth as u8),
        _ => {
            return Err(Error::unsupported(
                CODEC,
                format!("{depth}-bit samples with packing {packing}"),
            ));
        }
    };
    Ok(Header {
        order: o,
        width: w,
        height: h,
        color,
        depth,
        packing,
        bits,
        row_bytes,
        offset,
        data_offset,
    })
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let header = parse(bytes)?;
    let (start, padded) = (header.data_start(bytes.len()), header.padded_row());
    let Header {
        order: o,
        width: w,
        height: h,
        color,
        depth,
        packing,
        bits,
        row_bytes,
        ..
    } = header;
    let channels = color.channels();
    options.limits.check(w as u32, h as u32, channels, 2)?;
    let samples_per_row = w * channels;
    // writers differ on padding rows to 32-bit words (ImageMagick does for 8-bit, not for 16-bit): take the padded layout when the file is long enough
    let declared_len = if options.partial { o.u32(bytes, 16) } else { 0 };
    // ImageMagick pads rows of 8-bit samples but declares the size without the padding
    let padded_by_writer = options.partial && depth == 8 && bytes[CREATOR].starts_with(IMAGE_MAGICK);
    let available = bytes.get(start..).unwrap_or_default();
    let row_stride = if available.len() != row_bytes.saturating_mul(h)
        && (padded_by_writer || available.len().max(declared_len.saturating_sub(start)) >= padded.saturating_mul(h))
    {
        padded
    } else {
        row_bytes
    };
    let rows_read = if options.partial {
        if available.is_empty() {
            return Err(Error::corrupt(CODEC, "truncated data").with_kind(crate::ErrorKind::Truncated));
        }
        (available.len() / row_stride).min(h)
    } else {
        h
    };
    let data = available
        .get(..row_stride * rows_read)
        .ok_or_else(|| Error::corrupt(CODEC, "truncated data").with_kind(crate::ErrorKind::Truncated))?;
    if rows_read < h {
        crate::report::record_rows(rows_read, h);
    }
    let mut out: Vec<u16> = Vec::with_capacity(samples_per_row * h);
    for row in data.chunks_exact(row_stride) {
        match (depth, packing) {
            (8, _) => out.extend(row[..samples_per_row].iter().map(|&v| u16::from(v))),
            (16, _) => out.extend((0..samples_per_row).map(|i| o.u16(row, i * 2) as u16)),
            (10 | 12, PACKED) => out.extend((0..samples_per_row).map(|i| packed_datum(&o, row, i, depth))),
            (10, p) => {
                let shift = if p == 1 { 2 } else { 0 };
                let words = (0..samples_per_row.div_ceil(3)).map(|i| o.u32(row, i * 4));
                out.extend(
                    words
                        .flat_map(|v| (0..3).map(move |k| ((v >> (shift + datum_shift(channels, k))) & 0x3FF) as u16))
                        .take(samples_per_row),
                );
            }
            (_, p) => out.extend((0..samples_per_row).map(|i| {
                let v = o.u16(row, i * 2);
                (if p == 1 { v >> 4 } else { v & 0xFFF }) as u16
            })),
        }
    }
    out.resize(samples_per_row * h, 0);
    Image::from_samples(w as u32, h as u32, bits, color, out)
}

/// 32-bit words of a row whose samples are stored without padding.
fn packed_words(samples: usize, depth: usize) -> usize {
    samples / 32 * depth + (samples % 32 * depth).div_ceil(32)
}

/// Sample `i` of a row without padding: the first one in the least significant bits of the first 32-bit word.
fn packed_datum(order: &Order, row: &[u8], i: usize, depth: usize) -> u16 {
    let bit = i * depth;
    let (word, shift) = (bit / 32, bit % 32);
    let mut v = order.u32(row, word * 4) as u64;
    if shift + depth > 32 {
        v |= (order.u32(row, word * 4 + 4) as u64) << 32;
    }
    (v >> shift) as u16 & ((1 << depth) - 1)
}

/// Bit offset (above the padding) of datum `k` in a 10-bit method A/B word: RGB(A) fills it from the top, one-element
/// (luma) images from the bottom, as `ImageMagick` and `FFmpeg` write and read them.
fn datum_shift(channels: usize, k: usize) -> usize {
    if channels == 1 { 10 * k } else { 20 - 10 * k }
}

fn put32(out: &mut [u8], at: usize, v: u32) {
    out[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let bits = image.bits();
    if !matches!(bits, 8 | 10 | 12 | 16) {
        return Err(Error::unsupported(CODEC, format!("{bits}-bit samples")));
    }
    let (w, h, channels) = (image.width() as usize, image.height() as usize, image.channels());
    let descriptor = match image.color() {
        ColorType::Gray => 6,
        ColorType::Rgb => 50,
        ColorType::Rgba => 51,
        ColorType::GrayAlpha => return Err(Error::unsupported(CODEC, "gray with alpha")),
        ColorType::Cmyk => return Err(Error::unsupported(CODEC, "CMYK samples")),
    };
    let samples = image.samples_u16();
    let mut out = vec![0u8; HEADER];
    out[..4].copy_from_slice(b"SDPX");
    put32(&mut out, 4, HEADER as u32);
    out[8..12].copy_from_slice(b"V2.0");
    put32(&mut out, 24, 1664);
    put32(&mut out, 28, 384);
    out[770..772].copy_from_slice(&1u16.to_be_bytes());
    put32(&mut out, 772, w as u32);
    put32(&mut out, 776, h as u32);
    out[800] = descriptor;
    out[801] = 2;
    out[802] = 2;
    out[803] = bits;
    out[804..806].copy_from_slice(&u16::from(matches!(bits, 10 | 12)).to_be_bytes());
    put32(&mut out, 808, HEADER as u32);
    for row in samples.chunks_exact(w * channels) {
        match bits {
            8 => {
                out.extend(row.iter().map(|&v| v as u8));
                out.resize(out.len().next_multiple_of(4), 0);
            }
            16 => out.extend(row.iter().flat_map(|v| v.to_be_bytes())),
            12 => out.extend(row.iter().flat_map(|v| (v << 4).to_be_bytes())),
            _ => {
                for triple in row.chunks(3) {
                    let word = triple
                        .iter()
                        .enumerate()
                        .fold(0u32, |a, (k, &v)| a | (u32::from(v) << (2 + datum_shift(channels, k))));
                    out.extend_from_slice(&word.to_be_bytes());
                }
            }
        }
    }
    let size = out.len() as u32;
    put32(&mut out, 16, size);
    Ok(out)
}
