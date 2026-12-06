//! Wavefront RLA (big-endian): a 740-byte header, a table with the offset of every scanline (bottom row first), then per
//! scanline one record for every colour, matte and auxiliary channel. Integer channels are run-length coded one byte
//! plane after another (most significant first), float channels are stored raw. Reads 8, 16 and 32-bit integer
//! channels of any bit count and float channels; auxiliary channels and mattes after the first are skipped.

use super::DecodeOptions;
use crate::format::{RLA_HEADER, RlaHeader, rla_header};
use crate::{ColorType, Error, FloatImage, Image, Pixels, Result};

const CODEC: &str = "rla";
const MAX_WIDTH: usize = 16000;

#[derive(Clone, Copy, PartialEq)]
enum Storage {
    Byte,
    Word,
    Dword,
    Float,
}

#[derive(Clone, Copy)]
struct Group {
    storage: Storage,
    bits: u32,
}

impl Group {
    /// Like OpenImageIO, byte storage with more than 8 bits is taken as the integer width those bits need.
    fn new(storage: usize, bits: usize) -> Result<Self> {
        let storage = match (storage, bits) {
            (0, 0..=8) => Storage::Byte,
            (0, 9..=16) | (1, _) => Storage::Word,
            (0, 17..=32) | (2, _) => Storage::Dword,
            (4, _) => Storage::Float,
            _ => {
                return Err(Error::unsupported(
                    CODEC,
                    format!("channel type {storage} with {bits} bits"),
                ));
            }
        };
        let size = 8 * storage.bytes() as u32;
        let bits = match bits as u32 {
            0 => size,
            b => b.min(size),
        };
        Ok(Self { storage, bits })
    }

    /// The value as a 16-bit sample: fewer bits widened by repeating them, more bits cut to the top 16, floats clamped.
    fn to_u16(self, raw: u32) -> u16 {
        match self.storage {
            Storage::Float => (f32::from_bits(raw).clamp(0.0, 1.0) * 65535.0 + 0.5) as u16,
            _ if self.bits >= 16 => (raw >> (self.bits - 16)) as u16,
            _ => {
                let value = raw & ((1 << self.bits) - 1);
                let mut out = 0;
                let mut shift = 16 - self.bits as i32;
                while shift > 0 {
                    out |= value << shift;
                    shift -= self.bits as i32;
                }
                (out | value >> -shift) as u16
            }
        }
    }

    fn to_f32(self, raw: u32) -> f32 {
        match self.storage {
            Storage::Float => f32::from_bits(raw),
            _ => (f64::from(raw) / ((1u64 << self.bits) - 1) as f64) as f32,
        }
    }
}

impl Storage {
    const fn bytes(self) -> usize {
        match self {
            Self::Byte => 1,
            Self::Word => 2,
            Self::Dword | Self::Float => 4,
        }
    }
}

fn word(bytes: &[u8], at: usize) -> Result<usize> {
    let b = bytes
        .get(at..at + 2)
        .ok_or_else(|| Error::corrupt(CODEC, "truncated"))?;
    Ok(usize::from(u16::from_be_bytes([b[0], b[1]])))
}

/// Decodes one byte plane of `count` samples into every `stride`-th byte of `out`; returns the bytes consumed.
fn decode_plane(src: &[u8], out: &mut [u8], count: usize, stride: usize) -> Result<usize> {
    let mut at = 0;
    let mut x = 0;
    while x < count {
        let code = usize::from(*src.get(at).ok_or_else(|| Error::corrupt(CODEC, "truncated run"))?);
        at += 1;
        let (run, literal) = if code < 128 {
            (code + 1, false)
        } else {
            (256 - code, true)
        };
        if x + run > count {
            return Err(Error::corrupt(CODEC, "run past the end of the row"));
        }
        for i in 0..run {
            let value = *src
                .get(if literal { at + i } else { at })
                .ok_or_else(|| Error::corrupt(CODEC, "truncated run"))?;
            out[(x + i) * stride] = value;
        }
        at += if literal { run } else { 1 };
        x += run;
    }
    Ok(at)
}

/// Raw channel values of one record: integers big-endian from their byte planes, floats as stored bits.
fn decode_record(record: &[u8], group: Group, width: usize, values: &mut [u32], bytes: &mut [u8]) -> Result<()> {
    let size = group.storage.bytes();
    if group.storage == Storage::Float {
        let raw = record
            .get(..width * 4)
            .ok_or_else(|| Error::corrupt(CODEC, "truncated float channel"))?;
        for (v, c) in values.iter_mut().zip(raw.as_chunks::<4>().0) {
            *v = u32::from_le_bytes(*c);
        }
        return Ok(());
    }
    let mut at = 0;
    for plane in 0..size {
        at += decode_plane(&record[at..], &mut bytes[plane..], width, size)?;
    }
    for (v, c) in values.iter_mut().zip(bytes.chunks_exact(size)) {
        *v = c.iter().fold(0, |acc, &b| acc << 8 | u32::from(b));
    }
    Ok(())
}

struct Decoded {
    width: usize,
    height: usize,
    color: ColorType,
    groups: Vec<Group>,
    /// Raw values per pixel and channel, top row first.
    values: Vec<u32>,
}

fn read(bytes: &[u8], options: &DecodeOptions, sample_bytes: usize) -> Result<Decoded> {
    let Some(RlaHeader {
        width,
        height,
        colors,
        mattes,
        bits,
        matte_bits,
        storage,
        matte_storage,
    }) = rla_header(bytes)
    else {
        return Err(Error::corrupt(CODEC, "not a Wavefront RLA header"));
    };
    let color = match (colors, mattes) {
        (1, 0) => ColorType::Gray,
        (1, _) => ColorType::GrayAlpha,
        (_, 0) => ColorType::Rgb,
        _ => ColorType::Rgba,
    };
    let channels = color.channels();
    options
        .limits
        .check(width as u32, height as u32, channels, sample_bytes)?;
    let colour_group = Group::new(storage, bits)?;
    let matte_group = if mattes > 0 {
        Group::new(matte_storage, matte_bits)?
    } else {
        colour_group
    };
    let groups: Vec<Group> = (0..channels)
        .map(|c| if c < colors { colour_group } else { matte_group })
        .collect();
    let mut values = vec![0u32; width * height * channels];
    let mut plane = vec![0u32; width];
    let mut scratch = vec![0u8; width * 4];
    for scanline in 0..height {
        let entry = RLA_HEADER + scanline * 4;
        let offset = usize::try_from(i32::from_be_bytes([
            bytes[entry],
            bytes[entry + 1],
            bytes[entry + 2],
            bytes[entry + 3],
        ]))
        .map_err(|_| Error::corrupt(CODEC, "negative scanline offset"))?;
        let row_at = (height - 1 - scanline) * width * channels;
        let mut at = offset;
        for (channel, &group) in groups.iter().enumerate() {
            let len = word(bytes, at)?;
            let record = bytes
                .get(at + 2..at + 2 + len)
                .ok_or_else(|| Error::corrupt(CODEC, "truncated channel"))?;
            at += 2 + len;
            let size = group.storage.bytes();
            decode_record(record, group, width, &mut plane, &mut scratch[..width * size])?;
            for (x, &v) in plane.iter().enumerate() {
                values[row_at + x * channels + channel] = v;
            }
        }
    }
    Ok(Decoded {
        width,
        height,
        color,
        groups,
        values,
    })
}

/// 8-bit images when every channel has at most 8 bits (fewer widened by repeating them), the bit count itself when
/// all channels share one of 9 to 16 bits, else 16 bits (see [`Group::to_u16`]).
pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let d = read(bytes, options, 2)?;
    let (w, h) = (d.width as u32, d.height as u32);
    let channels = d.groups.len();
    let integer = d.groups.iter().all(|g| g.storage != Storage::Float);
    if integer && d.groups.iter().all(|g| g.bits <= 8) {
        let samples = d
            .values
            .iter()
            .enumerate()
            .map(|(i, &v)| (d.groups[i % channels].to_u16(v) >> 8) as u8)
            .collect();
        return Image::new(w, h, 8, d.color, Pixels::U8(samples));
    }
    let shared = d.groups[0].bits;
    if integer && d.groups.iter().all(|g| g.bits == shared && g.bits <= 16) {
        let samples = d.values.iter().map(|&v| v as u16).collect();
        return Image::new(w, h, shared as u8, d.color, Pixels::U16(samples));
    }
    let samples = d
        .values
        .iter()
        .enumerate()
        .map(|(i, &v)| d.groups[i % channels].to_u16(v))
        .collect();
    Image::new(w, h, 16, d.color, Pixels::U16(samples))
}

/// Float channels as stored, integer channels divided by their largest value.
pub(crate) fn decode_float(bytes: &[u8], options: &DecodeOptions) -> Result<FloatImage> {
    let d = read(bytes, options, 4)?;
    let channels = d.groups.len();
    let samples = d
        .values
        .iter()
        .enumerate()
        .map(|(i, &v)| d.groups[i % channels].to_f32(v))
        .collect();
    FloatImage::new(d.width as u32, d.height as u32, d.color, samples)
}

fn encode_plane(out: &mut Vec<u8>, plane: &[u8]) {
    let mut i = 0;
    while i < plane.len() {
        let run = plane[i..].iter().take(128).take_while(|&&v| v == plane[i]).count();
        if run >= 2 {
            out.push((run - 1) as u8);
            out.push(plane[i]);
            i += run;
            continue;
        }
        let mut end = i + 1;
        while end < plane.len() && end - i < 128 && !(end + 1 < plane.len() && plane[end] == plane[end + 1]) {
            end += 1;
        }
        out.push((256 - (end - i)) as u8);
        out.extend_from_slice(&plane[i..end]);
        i = end;
    }
}

fn put(header: &mut [u8], at: usize, value: u16) {
    header[at..at + 2].copy_from_slice(&value.to_be_bytes());
}

/// Images of up to 8 bits as byte channels, deeper ones as word channels, with their bit count.
pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let samples: Vec<u16> = match image.pixels() {
        Pixels::U8(samples) => samples.iter().map(|&v| u16::from(v)).collect(),
        Pixels::U16(samples) => samples.clone(),
    };
    let wide = image.bits() > 8;
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w > MAX_WIDTH || h > 32767 {
        return Err(Error::unsupported(CODEC, "width above 16000 or height above 32767"));
    }
    let channels = image.channels();
    let (colors, mattes) = match image.color() {
        ColorType::Gray => (1, 0),
        ColorType::GrayAlpha => (1, 1),
        ColorType::Rgb => (3, 0),
        ColorType::Rgba => (3, 1),
    };
    let mut header = vec![0u8; RLA_HEADER];
    for at in [2, 10] {
        put(&mut header, at, (w - 1) as u16);
    }
    for at in [6, 14] {
        put(&mut header, at, (h - 1) as u16);
    }
    put(&mut header, 16, 1);
    put(&mut header, 20, colors as u16);
    put(&mut header, 22, mattes as u16);
    put(&mut header, 26, 0xFFFE);
    header[28..31].copy_from_slice(b"2.2");
    header[580..580 + colors].copy_from_slice(&b"rgb"[..colors.min(3)]);
    let bits = u16::from(image.bits());
    if wide {
        put(&mut header, 18, 1);
        put(&mut header, 660, 1);
    }
    put(&mut header, 658, bits);
    put(&mut header, 662, bits);

    let table = RLA_HEADER + h * 4;
    let mut offsets = Vec::with_capacity(h * 4);
    let mut body = Vec::new();
    let mut plane = vec![0u8; w];
    let mut packed = Vec::new();
    for row in samples.chunks_exact(w * channels).rev() {
        let offset = i32::try_from(table + body.len()).map_err(|_| Error::unsupported(CODEC, "file above 2 GiB"))?;
        offsets.extend_from_slice(&offset.to_be_bytes());
        for channel in 0..channels {
            packed.clear();
            for shift in if wide { [8, 0].as_slice() } else { [0].as_slice() } {
                for (x, v) in plane.iter_mut().enumerate() {
                    *v = (row[x * channels + channel] >> shift) as u8;
                }
                encode_plane(&mut packed, &plane);
            }
            body.extend_from_slice(&(packed.len() as u16).to_be_bytes());
            body.extend_from_slice(&packed);
        }
    }
    header.extend_from_slice(&offsets);
    header.extend_from_slice(&body);
    Ok(header)
}
