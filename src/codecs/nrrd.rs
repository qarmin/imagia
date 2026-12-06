//! NRRD (nearly raw raster data): text header lines `field: value` ending with an empty line, then the samples.
//! Attached headers only (no `data file`). Every scalar type in raw, gzip, bzip2, ascii and hex encoding; the first
//! axis holds 1 to 4 channels when its kind is not spatial (or, without `kinds`, when a 3D or 4D image has at most 4
//! on it), the next two axes are width and height and of deeper volumes the first slice is read.

use super::DecodeOptions;
use crate::{ColorType, Error, FloatImage, Image, Pixels, Result};

const CODEC: &str = "nrrd";

#[derive(Clone, Copy, PartialEq)]
enum Encoding {
    Raw,
    Gzip,
    Bzip2,
    Ascii,
    Hex,
}

#[derive(Clone, Copy, PartialEq)]
enum SampleType {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    F32,
    F64,
}

impl SampleType {
    const fn size(self) -> usize {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::I32 | Self::U32 | Self::F32 => 4,
            Self::I64 | Self::U64 | Self::F64 => 8,
        }
    }

    const fn is_float(self) -> bool {
        matches!(self, Self::F32 | Self::F64)
    }

    const fn is_signed(self) -> bool {
        matches!(self, Self::I8 | Self::I16 | Self::I32 | Self::I64)
    }

    fn parse(value: &str) -> Result<Self> {
        Ok(match value {
            "signed char" | "int8" | "int8_t" => Self::I8,
            "uchar" | "unsigned char" | "uint8" | "uint8_t" => Self::U8,
            "short" | "short int" | "signed short" | "signed short int" | "int16" | "int16_t" => Self::I16,
            "ushort" | "unsigned short" | "unsigned short int" | "uint16" | "uint16_t" => Self::U16,
            "int" | "signed int" | "int32" | "int32_t" => Self::I32,
            "uint" | "unsigned int" | "uint32" | "uint32_t" => Self::U32,
            "longlong"
            | "long long"
            | "long long int"
            | "signed long long"
            | "signed long long int"
            | "int64"
            | "int64_t" => Self::I64,
            "ulonglong" | "unsigned long long" | "unsigned long long int" | "uint64" | "uint64_t" => Self::U64,
            "float" => Self::F32,
            "double" => Self::F64,
            _ => return Err(Error::unsupported(CODEC, format!("sample type {value}"))),
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum AxisKind {
    Spatial,
    Channels,
    Unknown,
}

impl AxisKind {
    fn parse(value: &str) -> Self {
        match value.to_ascii_lowercase().as_str() {
            "domain" | "space" | "time" => Self::Spatial,
            "none" | "???" => Self::Unknown,
            _ => Self::Channels,
        }
    }
}

struct Header {
    sample: SampleType,
    encoding: Encoding,
    little: bool,
    sizes: Vec<usize>,
    kinds: Vec<AxisKind>,
    line_skip: usize,
    byte_skip: i64,
    data_at: usize,
}

fn parse_header(bytes: &[u8]) -> Result<Header> {
    let corrupt = |why| Error::corrupt(CODEC, why);
    let end = bytes
        .windows(2)
        .position(|pair| pair == b"\n\n")
        .ok_or_else(|| corrupt("header not terminated by an empty line"))?;
    let text = std::str::from_utf8(&bytes[..end]).map_err(|_| corrupt("header is not text"))?;
    let mut lines = text.split('\n');
    let magic = lines.next().unwrap_or_default();
    if !magic.starts_with("NRRD000") || magic.len() != 8 {
        return Err(corrupt("bad magic"));
    }
    let (mut sample, mut encoding, mut little, mut dimension) = (None, None, None, None);
    let (mut sizes, mut kinds, mut line_skip, mut byte_skip) = (Vec::new(), Vec::new(), 0, 0);
    for line in lines {
        if line.starts_with('#') || line.contains(":=") {
            continue;
        }
        let Some((field, value)) = line.split_once(": ") else {
            continue;
        };
        let value = value.trim();
        match field {
            "type" => sample = Some(SampleType::parse(value)?),
            "dimension" => dimension = Some(value.parse::<usize>().map_err(|_| corrupt("bad dimension"))?),
            "sizes" => {
                sizes = value
                    .split_whitespace()
                    .map(|part| part.parse::<usize>().map_err(|_| corrupt("bad size")))
                    .collect::<Result<Vec<_>>>()?;
            }
            "kinds" => kinds = value.split_whitespace().map(AxisKind::parse).collect(),
            "encoding" => {
                encoding = Some(match value.to_ascii_lowercase().as_str() {
                    "raw" => Encoding::Raw,
                    "gzip" | "gz" => Encoding::Gzip,
                    "bzip2" | "bz2" => Encoding::Bzip2,
                    "ascii" | "txt" | "text" => Encoding::Ascii,
                    "hex" => Encoding::Hex,
                    _ => return Err(Error::unsupported(CODEC, format!("encoding {value}"))),
                });
            }
            "endian" => little = Some(value == "little"),
            "line skip" | "lineskip" => line_skip = value.parse().map_err(|_| corrupt("bad line skip"))?,
            "byte skip" | "byteskip" => byte_skip = value.parse().map_err(|_| corrupt("bad byte skip"))?,
            "data file" | "datafile" => return Err(Error::unsupported(CODEC, "detached data files")),
            _ => {}
        }
    }
    let sample = sample.ok_or_else(|| corrupt("missing type"))?;
    let encoding = encoding.ok_or_else(|| corrupt("missing encoding"))?;
    if dimension != Some(sizes.len()) || sizes.is_empty() {
        return Err(corrupt("dimension does not match sizes"));
    }
    if sizes.contains(&0) {
        return Err(corrupt("empty axis"));
    }
    if !kinds.is_empty() && kinds.len() != sizes.len() {
        return Err(corrupt("kinds do not match sizes"));
    }
    let little = match little {
        Some(value) => value,
        None if sample.size() > 1 && encoding != Encoding::Ascii => {
            return Err(corrupt("missing endian for multi-byte samples"));
        }
        None => true,
    };
    if byte_skip < -1 {
        return Err(corrupt("bad byte skip"));
    }
    if byte_skip == -1 && encoding != Encoding::Raw {
        return Err(Error::unsupported(
            CODEC,
            "byte skip -1 with a compressed or text encoding",
        ));
    }
    Ok(Header {
        sample,
        encoding,
        little,
        sizes,
        kinds,
        line_skip,
        byte_skip,
        data_at: end + 2,
    })
}

struct Layout {
    channels: usize,
    width: usize,
    height: usize,
    total: usize,
}

fn layout(header: &Header) -> Result<Layout> {
    let sizes = &header.sizes;
    let first = header.kinds.first().copied().unwrap_or(AxisKind::Unknown);
    let channel_axis = match first {
        AxisKind::Channels => true,
        AxisKind::Spatial => false,
        AxisKind::Unknown => sizes.len() >= 3 && sizes[0] <= 4,
    };
    let (channels, spatial) = if channel_axis {
        (sizes[0], &sizes[1..])
    } else {
        (1, &sizes[..])
    };
    if !(1..=4).contains(&channels) {
        return Err(Error::unsupported(CODEC, "first axis above 4 channels"));
    }
    let width = spatial.first().copied().unwrap_or(1);
    let height = spatial.get(1).copied().unwrap_or(1);
    let total = sizes
        .iter()
        .try_fold(1usize, |n, &size| n.checked_mul(size))
        .ok_or_else(|| Error::corrupt(CODEC, "size overflow"))?;
    Ok(Layout {
        channels,
        width,
        height,
        total,
    })
}

fn skip_lines(mut body: &[u8], lines: usize) -> Result<&[u8]> {
    for _ in 0..lines {
        let end = body
            .iter()
            .position(|&b| b == b'\n')
            .ok_or_else(|| Error::corrupt(CODEC, "line skip past the data"))?;
        body = &body[end + 1..];
    }
    Ok(body)
}

fn gunzip(bytes: &[u8], limit: usize) -> Result<Vec<u8>> {
    let corrupt = |why| Error::corrupt(CODEC, why);
    if bytes.len() < 18 || bytes[..3] != [0x1F, 0x8B, 8] {
        return Err(corrupt("bad gzip header"));
    }
    let flags = bytes[3];
    let mut at = 10;
    if flags & 4 != 0 {
        let len = bytes.get(at..at + 2).ok_or_else(|| corrupt("truncated gzip header"))?;
        at += 2 + usize::from(u16::from_le_bytes([len[0], len[1]]));
    }
    for flag in [8, 16] {
        if flags & flag != 0 {
            let rest = bytes.get(at..).ok_or_else(|| corrupt("truncated gzip header"))?;
            at += rest
                .iter()
                .position(|&b| b == 0)
                .ok_or_else(|| corrupt("truncated gzip header"))?
                + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    let stream = bytes.get(at..).ok_or_else(|| corrupt("truncated gzip header"))?;
    miniz_oxide::inflate::decompress_to_vec_with_limit(stream, limit).map_err(|_| corrupt("bad gzip data"))
}

/// pynrrd writes 64-bit integers in ascii files as floats like `1.0914770847477232e+19`.
fn integral(value: &str) -> Result<f64> {
    value
        .parse::<f64>()
        .ok()
        .filter(|f| f.is_finite() && f.fract() == 0.0)
        .ok_or_else(|| Error::corrupt(CODEC, "bad sample"))
}

fn parse_ascii(body: &[u8], count: usize, sample: SampleType) -> Result<Vec<u8>> {
    let bad = || Error::corrupt(CODEC, "bad sample");
    let text = std::str::from_utf8(body).map_err(|_| Error::corrupt(CODEC, "ascii data is not text"))?;
    let mut out = Vec::with_capacity(count * sample.size());
    let mut values = text
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|v| !v.is_empty());
    for _ in 0..count {
        let value = values
            .next()
            .ok_or_else(|| Error::corrupt(CODEC, "truncated pixel data"))?;
        let size = sample.size();
        match sample {
            SampleType::F32 => out.extend_from_slice(&value.parse::<f32>().map_err(|_| bad())?.to_le_bytes()),
            SampleType::F64 => out.extend_from_slice(&value.parse::<f64>().map_err(|_| bad())?.to_le_bytes()),
            _ if sample.is_signed() => {
                let v = value.parse::<i64>().or_else(|_| integral(value).map(|f| f as i64))?;
                let min = -(1i128 << (8 * size - 1));
                if i128::from(v) < min || i128::from(v) > -min - 1 {
                    return Err(bad());
                }
                out.extend_from_slice(&v.to_le_bytes()[..size]);
            }
            _ => {
                let v = value.parse::<u64>().or_else(|_| integral(value).map(|f| f as u64))?;
                if size < 8 && v >> (8 * size) != 0 {
                    return Err(bad());
                }
                out.extend_from_slice(&v.to_le_bytes()[..size]);
            }
        }
    }
    Ok(out)
}

fn parse_hex(body: &[u8], expected: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(expected);
    let mut high = None;
    for &c in body {
        if c.is_ascii_whitespace() {
            continue;
        }
        let digit = char::from(c)
            .to_digit(16)
            .ok_or_else(|| Error::corrupt(CODEC, "bad hex digit"))? as u8;
        match high.take() {
            None => high = Some(digit),
            Some(h) => {
                out.push(h << 4 | digit);
                if out.len() == expected {
                    return Ok(out);
                }
            }
        }
    }
    Err(Error::corrupt(CODEC, "truncated pixel data"))
}

/// Native-endian bytes of the samples in file order, `count` samples, or an error.
fn read_samples(bytes: &[u8], header: &Header, total: usize, count: usize) -> Result<(Vec<u8>, bool)> {
    let size = header.sample.size();
    let truncated = || Error::corrupt(CODEC, "truncated pixel data");
    let total_bytes = total
        .checked_mul(size)
        .ok_or_else(|| Error::corrupt(CODEC, "size overflow"))?;
    let wanted = count * size;
    let body = skip_lines(bytes.get(header.data_at..).unwrap_or_default(), header.line_skip)?;
    let skip = usize::try_from(header.byte_skip).unwrap_or(0);
    let take = |data: &[u8]| -> Result<Vec<u8>> { Ok(data.get(skip..skip + wanted).ok_or_else(truncated)?.to_vec()) };
    Ok(match header.encoding {
        Encoding::Raw if header.byte_skip == -1 => {
            let start = body.len().checked_sub(total_bytes).ok_or_else(truncated)?;
            (body[start..start + wanted].to_vec(), header.little)
        }
        Encoding::Raw => (take(body)?, header.little),
        Encoding::Gzip => (take(&gunzip(body, skip + total_bytes)?)?, header.little),
        Encoding::Bzip2 => {
            let data = super::bzip2::decompress(body, skip + total_bytes).map_err(|why| Error::corrupt(CODEC, why))?;
            (take(&data)?, header.little)
        }
        Encoding::Hex => (parse_hex(body, wanted)?, header.little),
        Encoding::Ascii => (parse_ascii(body, count, header.sample)?, true),
    })
}

fn color_of(channels: usize) -> ColorType {
    match channels {
        1 => ColorType::Gray,
        2 => ColorType::GrayAlpha,
        3 => ColorType::Rgb,
        _ => ColorType::Rgba,
    }
}

struct Samples {
    header: Header,
    layout: Layout,
    data: Vec<u8>,
    little: bool,
}

fn read(bytes: &[u8], options: &DecodeOptions) -> Result<Samples> {
    let header = parse_header(bytes)?;
    let layout = layout(&header)?;
    let too_big = |what| Error::unsupported(CODEC, format!("{what} above u32"));
    let w = u32::try_from(layout.width).map_err(|_| too_big("width"))?;
    let h = u32::try_from(layout.height).map_err(|_| too_big("height"))?;
    let size = header.sample.size();
    options.limits.check(w, h, layout.channels, size)?;
    let rows = u32::try_from(layout.total / (layout.width * layout.channels)).map_err(|_| too_big("volume"))?;
    options.limits.check(w, rows, layout.channels, size)?;
    let count = layout.channels * layout.width * layout.height;
    let (data, little) = read_samples(bytes, &header, layout.total, count)?;
    Ok(Samples {
        header,
        layout,
        data,
        little,
    })
}

fn word(chunk: &[u8], little: bool) -> u64 {
    let mut raw = [0u8; 8];
    if little {
        raw[..chunk.len()].copy_from_slice(chunk);
        u64::from_le_bytes(raw)
    } else {
        raw[8 - chunk.len()..].copy_from_slice(chunk);
        u64::from_be_bytes(raw)
    }
}

fn float_values(samples: &Samples) -> Vec<f32> {
    let size = samples.header.sample.size();
    samples
        .data
        .chunks_exact(size)
        .map(|chunk| {
            let bits = word(chunk, samples.little);
            if size == 4 {
                f32::from_bits(bits as u32)
            } else {
                f64::from_bits(bits) as f32
            }
        })
        .collect()
}

/// Float samples as stored; integer samples as the integer decode divided by its maximum.
pub(crate) fn decode_float(bytes: &[u8], options: &DecodeOptions) -> Result<FloatImage> {
    let samples = read(bytes, options)?;
    if !samples.header.sample.is_float() {
        return decode(bytes, options).map(|image| FloatImage::from_image(&image));
    }
    let Layout {
        channels,
        width,
        height,
        ..
    } = samples.layout;
    FloatImage::new(width as u32, height as u32, color_of(channels), float_values(&samples))
}

/// Unsigned samples of 8 and 16 bits as stored; signed ones shifted by half their range into unsigned; 32 and 64-bit
/// integers keep their 16 most significant bits; floats are clamped to 0..1 at 16 bits.
pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let samples = read(bytes, options)?;
    let Layout {
        channels,
        width,
        height,
        ..
    } = samples.layout;
    let (w, h, color) = (width as u32, height as u32, color_of(channels));
    let sample = samples.header.sample;
    if sample.is_float() {
        return FloatImage::new(w, h, color, float_values(&samples))?.to_image(16);
    }
    let size = sample.size();
    let flip = if sample.is_signed() { 1u64 << (8 * size - 1) } else { 0 };
    let unsigned = samples
        .data
        .chunks_exact(size)
        .map(|chunk| word(chunk, samples.little) ^ flip);
    if size == 1 {
        Image::new(w, h, 8, color, Pixels::U8(unsigned.map(|v| v as u8).collect()))
    } else {
        let shift = 8 * size as u32 - 16;
        Image::new(
            w,
            h,
            16,
            color,
            Pixels::U16(unsigned.map(|v| (v >> shift) as u16).collect()),
        )
    }
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    let wide = image.bits() == 16;
    if image.bits() != 8 && !wide {
        return Err(Error::unsupported(CODEC, "only 8 and 16 bits"));
    }
    let (w, h, channels) = (image.width(), image.height(), image.channels());
    let sizes = if channels == 1 {
        format!("{w} {h}")
    } else {
        format!("{channels} {w} {h}")
    };
    let (dimension, kinds) = match channels {
        1 => (2, "domain domain"),
        2 => (3, "2-vector domain domain"),
        3 => (3, "RGB-color domain domain"),
        _ => (3, "RGBA-color domain domain"),
    };
    let mut out = format!(
        "NRRD0004\ntype: {}\ndimension: {dimension}\nsizes: {sizes}\nkinds: {kinds}\nencoding: raw\nendian: little\n\n",
        if wide { "uint16" } else { "uint8" }
    )
    .into_bytes();
    match image.pixels() {
        Pixels::U8(samples) => out.extend_from_slice(samples),
        Pixels::U16(samples) => out.extend(samples.iter().flat_map(|v| v.to_le_bytes())),
    }
    Ok(out)
}
