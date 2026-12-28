//! Khronos KTX 1.1 and KTX 2.0 textures; `Decode::run` gives the first mip level, array layer, cube face and depth slice, `Decode::frames` every image. KTX 1.1: a
//! 64-byte header in either byte order, key/value data, then per level a `u32` image size and the rows padded to 4
//! bytes. KTX 2.0: an 80-byte little-endian header, a level index (largest level first), levels supercompressed with
//! Zstandard or zlib or stored, rows packed. Uncompressed 8/16-bit unsigned, half and float samples (also
//! B10G11R11 and E5B9G9R9 in KTX 2.0) and BC1-BC7, ETC1, ETC2 and EAC blocks; rows stored bottom up
//! (`KTXorientation` with T up) are flipped. Float samples are clamped to 0..1 as 16-bit, `decode_float` keeps them.

use std::borrow::Cow;

use imagia::{BlockFormat, ColorType, CustomInfo, Error, FloatImage, Image, Pixels, Result};

use super::{
    astc,
    texture::{self, Block},
};
use crate::{
    Options,
    support::{corrupt, unsupported},
};

const CODEC: &str = "ktx";
const HEADER: usize = 64;
pub(crate) const MAGIC: [u8; 12] = [0xAB, b'K', b'T', b'X', b' ', b'1', b'1', 0xBB, 0x0D, 0x0A, 0x1A, 0x0A];
pub(crate) const MAGIC2: [u8; 12] = [0xAB, b'K', b'T', b'X', b' ', b'2', b'0', 0xBB, 0x0D, 0x0A, 0x1A, 0x0A];
const HEADER2: usize = 80;
const ENDIAN: u32 = 0x0403_0201;
const UNSIGNED_BYTE: u32 = 0x1401;
const UNSIGNED_SHORT: u32 = 0x1403;
const FLOAT: u32 = 0x1406;
const HALF_FLOAT: u32 = 0x140B;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sample {
    U8,
    U16,
    F16,
    F32,
    B10G11R11,
    E5B9G9R9,
}

impl Sample {
    const fn bytes(self) -> usize {
        match self {
            Self::U8 => 1,
            Self::U16 | Self::F16 => 2,
            Self::F32 | Self::B10G11R11 | Self::E5B9G9R9 => 4,
        }
    }

    const fn is_float(self) -> bool {
        !matches!(self, Self::U8 | Self::U16)
    }
}

/// Uncompressed pixels: `stored` values per pixel in the file (one for the packed formats), shown as `color`; two
/// stored channels become gray-alpha or RGB with a zero blue channel depending on `color`.
#[derive(Clone, Copy, Debug)]
struct Plain {
    sample: Sample,
    stored: usize,
    color: ColorType,
    bgr: bool,
}

#[derive(Clone, Copy, Debug)]
enum Payload {
    Plain(Plain),
    Blocks(Block),
    Astc(astc::Footprint),
}

struct Texture<'a> {
    payload: Payload,
    w: usize,
    h: usize,
    data: Cow<'a, [u8]>,
    stride: usize,
    little: bool,
    flip: bool,
    levels: usize,
    /// Images of this level (array elements, faces and depth slices) at `chunk` bytes per element and face, `full` per slice.
    images: usize,
    slices: usize,
    chunk: usize,
    full: usize,
}

impl Texture<'_> {
    /// Memory for every image of the level at `per_pixel` bytes.
    fn decoded_bytes(&self, per_pixel: u64) -> u64 {
        (self.w as u64 * self.h as u64)
            .saturating_mul(per_pixel)
            .saturating_mul(self.images as u64)
    }

    fn view(&self, index: usize) -> Texture<'_> {
        let at = (index / self.slices) * self.chunk + (index % self.slices) * self.full;
        Texture {
            payload: self.payload,
            w: self.w,
            h: self.h,
            data: Cow::Borrowed(&self.data[at..]),
            stride: self.stride,
            little: self.little,
            flip: self.flip,
            levels: self.levels,
            images: self.images,
            slices: self.slices,
            chunk: self.chunk,
            full: self.full,
        }
    }
}

const fn plain(sample: Sample, stored: usize, color: ColorType) -> Payload {
    Payload::Plain(Plain {
        sample,
        stored,
        color,
        bgr: false,
    })
}

const fn bgr(sample: Sample, stored: usize, color: ColorType) -> Payload {
    Payload::Plain(Plain {
        sample,
        stored,
        color,
        bgr: true,
    })
}

fn gl_compressed(internal: u32) -> Result<Payload> {
    let astc = |index: u32, profile| astc::footprint_of(index, profile).map(Payload::Astc);
    if let Some(payload) = match internal {
        0x93B0..=0x93BD => astc(internal - 0x93B0, astc::Profile::Ldr),
        0x93D0..=0x93DD => astc(internal - 0x93D0, astc::Profile::LdrSrgb),
        _ => None,
    } {
        return Ok(payload);
    }
    Ok(Payload::Blocks(match internal {
        0x83F0 | 0x8C4C => Block::Bc1 { alpha: false },
        0x83F1 | 0x8C4D => Block::Bc1 { alpha: true },
        0x83F2 | 0x8C4E => Block::Bc2,
        0x83F3 | 0x8C4F => Block::Bc3,
        0x8DBB => Block::Bc4 { signed: false },
        0x8DBC => Block::Bc4 { signed: true },
        0x8DBD => Block::Bc5 { signed: false },
        0x8DBE => Block::Bc5 { signed: true },
        0x8E8C | 0x8E8D => Block::Bc7,
        0x8E8E => Block::Bc6h { signed: true },
        0x8E8F => Block::Bc6h { signed: false },
        0x8D64 => Block::Etc1,
        0x9274 | 0x9275 => Block::Etc2,
        0x9276 | 0x9277 => Block::Etc2PunchThrough,
        0x9278 | 0x9279 => Block::Etc2Eac,
        0x9270 => Block::EacR11 { signed: false },
        0x9271 => Block::EacR11 { signed: true },
        0x9272 => Block::EacRg11 { signed: false },
        0x9273 => Block::EacRg11 { signed: true },
        other => {
            return Err(unsupported(CODEC, format!("compressed glInternalFormat {other:#x}")));
        }
    }))
}

fn gl_plain(gl_type: u32, gl_format: u32) -> Result<Payload> {
    let sample = match gl_type {
        UNSIGNED_BYTE => Sample::U8,
        UNSIGNED_SHORT => Sample::U16,
        HALF_FLOAT => Sample::F16,
        FLOAT => Sample::F32,
        other => return Err(unsupported(CODEC, format!("glType {other:#x}"))),
    };
    Ok(match gl_format {
        0x1903 | 0x1909 | 0x1906 => plain(sample, 1, ColorType::Gray),
        0x8227 | 0x190A => plain(sample, 2, ColorType::GrayAlpha),
        0x1907 => plain(sample, 3, ColorType::Rgb),
        0x1908 => plain(sample, 4, ColorType::Rgba),
        0x80E0 => bgr(sample, 3, ColorType::Rgb),
        0x80E1 => bgr(sample, 4, ColorType::Rgba),
        other => return Err(unsupported(CODEC, format!("glFormat {other:#x}"))),
    })
}

fn vk_format(format: u32) -> Result<Payload> {
    use ColorType::{Gray, Rgb, Rgba};
    use Sample::{F16, F32, U8, U16};
    let block = |b| Ok(Payload::Blocks(b));
    match format {
        9 | 15 => Ok(plain(U8, 1, Gray)),
        16 | 22 => Ok(plain(U8, 2, Rgb)),
        23 | 29 => Ok(plain(U8, 3, Rgb)),
        30 | 36 => Ok(bgr(U8, 3, Rgb)),
        37 | 43 => Ok(plain(U8, 4, Rgba)),
        44 | 50 => Ok(bgr(U8, 4, Rgba)),
        70 => Ok(plain(U16, 1, Gray)),
        76 => Ok(plain(F16, 1, Gray)),
        77 => Ok(plain(U16, 2, Rgb)),
        83 => Ok(plain(F16, 2, Rgb)),
        84 => Ok(plain(U16, 3, Rgb)),
        90 => Ok(plain(F16, 3, Rgb)),
        91 => Ok(plain(U16, 4, Rgba)),
        97 => Ok(plain(F16, 4, Rgba)),
        100 => Ok(plain(F32, 1, Gray)),
        103 => Ok(plain(F32, 2, Rgb)),
        106 => Ok(plain(F32, 3, Rgb)),
        109 => Ok(plain(F32, 4, Rgba)),
        122 => Ok(plain(Sample::B10G11R11, 1, Rgb)),
        123 => Ok(plain(Sample::E5B9G9R9, 1, Rgb)),
        131 | 132 => block(Block::Bc1 { alpha: false }),
        133 | 134 => block(Block::Bc1 { alpha: true }),
        135 | 136 => block(Block::Bc2),
        137 | 138 => block(Block::Bc3),
        139 => block(Block::Bc4 { signed: false }),
        140 => block(Block::Bc4 { signed: true }),
        141 => block(Block::Bc5 { signed: false }),
        142 => block(Block::Bc5 { signed: true }),
        143 => block(Block::Bc6h { signed: false }),
        144 => block(Block::Bc6h { signed: true }),
        145 | 146 => block(Block::Bc7),
        147 | 148 => block(Block::Etc2),
        149 | 150 => block(Block::Etc2PunchThrough),
        151 | 152 => block(Block::Etc2Eac),
        153 => block(Block::EacR11 { signed: false }),
        154 => block(Block::EacR11 { signed: true }),
        155 => block(Block::EacRg11 { signed: false }),
        156 => block(Block::EacRg11 { signed: true }),
        157..=184 => {
            let profile = if format.is_multiple_of(2) {
                astc::Profile::LdrSrgb
            } else {
                astc::Profile::Ldr
            };
            Ok(Payload::Astc(
                astc::footprint_of((format - 157) / 2, profile).expect("14 ASTC footprints"),
            ))
        }
        1_000_066_000..=1_000_066_013 => Ok(Payload::Astc(
            astc::footprint_of(format - 1_000_066_000, astc::Profile::Hdr).expect("14 ASTC footprints"),
        )),
        0 => Err(unsupported(CODEC, "Basis Universal (ETC1S and UASTC) payloads")),
        other => Err(unsupported(CODEC, format!("vkFormat {other}"))),
    }
}

fn truncated() -> Error {
    corrupt(CODEC, "truncated file")
}

fn u32_at(bytes: &[u8], at: usize, little: bool) -> Result<u32> {
    let raw: [u8; 4] = bytes
        .get(at..at.checked_add(4).ok_or_else(truncated)?)
        .ok_or_else(truncated)?
        .try_into()
        .map_err(|_| truncated())?;
    Ok(if little {
        u32::from_le_bytes(raw)
    } else {
        u32::from_be_bytes(raw)
    })
}

fn u64_at(bytes: &[u8], at: usize) -> Result<usize> {
    let low = u64::from(u32_at(bytes, at, true)?);
    let high = u64::from(u32_at(bytes, at + 4, true)?);
    usize::try_from((high << 32) | low).map_err(|_| corrupt(CODEC, "offset beyond the address space"))
}

/// True when the `KTXorientation` value of the key/value block says the rows run upward.
fn rows_up(kv: &[u8], little: bool, ktx2: bool) -> bool {
    let mut at = 0;
    while let Ok(size) = u32_at(kv, at, little) {
        let Some(entry) = kv.get(at + 4..(at + 4).saturating_add(size as usize)) else {
            return false;
        };
        if let Some(value) = entry.strip_prefix(b"KTXorientation\0") {
            let value = value.split(|&b| b == 0).next().unwrap_or_default();
            return if ktx2 {
                value.get(1) == Some(&b'u')
            } else {
                value.windows(3).any(|w| w == b"T=u")
            };
        }
        at = (at + 4 + size as usize).next_multiple_of(4);
    }
    false
}

fn dimensions(w: u32, h: u32, payload: Payload, options: &Options) -> Result<(usize, usize)> {
    if w == 0 {
        return Err(unsupported(CODEC, "textures without width"));
    }
    let h = h.max(1);
    let (channels, bytes) = match payload {
        Payload::Plain(p) if p.sample.is_float() => (p.color.channels(), 4),
        Payload::Plain(p) => (p.color.channels(), p.sample.bytes()),
        Payload::Blocks(b) => (b.color().channels(), usize::from(b.bits() / 8)),
        Payload::Astc(f) if f.profile == astc::Profile::Hdr => (4, 4),
        Payload::Astc(_) => (4, 1),
    };
    options.limits.check(w, h, channels, bytes)?;
    Ok((w as usize, h as usize))
}

fn image_bytes(payload: Payload, w: usize, h: usize, stride: usize) -> Option<usize> {
    match payload {
        Payload::Plain(p) => stride
            .checked_mul(h - 1)?
            .checked_add(w.checked_mul(p.stored * p.sample.bytes())?),
        Payload::Blocks(b) => b.data_size(w, h),
        Payload::Astc(f) => w
            .div_ceil(f.width as usize)
            .checked_mul(h.div_ceil(f.height as usize))?
            .checked_mul(16),
    }
}

/// Which image of the file to open: a mip level, and whether the data must hold every image of that level.
#[derive(Clone, Copy)]
struct Pick {
    level: usize,
    all: bool,
}

/// Rounded up to a multiple of 4 (the padding of KTX 1), saturating.
fn padded(size: usize) -> usize {
    size.checked_next_multiple_of(4).unwrap_or(usize::MAX - 3)
}

/// Images in one level: array elements (or layers) times faces times depth slices.
fn image_count(elements: usize, faces: usize, slices: usize) -> Result<usize> {
    elements
        .checked_mul(faces)
        .and_then(|n| n.checked_mul(slices))
        .ok_or_else(|| corrupt(CODEC, "image count overflow"))
}

/// Refuses a buffer that is sized by the header alone, before it is filled in or inflated.
fn check_buffer(len: usize, options: &Options) -> Result<()> {
    if len as u64 > options.limits.max_bytes {
        return Err(Error::LimitExceeded {
            what: "texture bytes",
            value: len as u64,
            limit: options.limits.max_bytes,
        });
    }
    Ok(())
}

fn level_dim(size: usize, level: usize) -> usize {
    size.checked_shr(level as u32).unwrap_or(0).max(1)
}

fn parse_ktx1<'a>(bytes: &'a [u8], options: &Options, pick: Pick) -> Result<Texture<'a>> {
    if bytes.len() < HEADER {
        return Err(truncated());
    }
    let little = match u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) {
        ENDIAN => true,
        0x0102_0304 => false,
        _ => return Err(corrupt(CODEC, "bad endianness field")),
    };
    let field = |index: usize| u32_at(bytes, 12 + 4 * index, little);
    let (gl_type, gl_format, internal) = (field(1)?, field(3)?, field(4)?);
    let payload = if gl_type == 0 && gl_format == 0 {
        gl_compressed(internal)?
    } else {
        gl_plain(gl_type, gl_format)?
    };
    let (w0, h0) = dimensions(field(6)?, field(7)?, payload, options)?;
    let (depth, elements, faces, levels) = (
        (field(8)? as usize).max(1),
        field(9)? as usize,
        (field(10)? as usize).max(1),
        (field(11)? as usize).max(1),
    );
    if pick.level >= levels {
        return Err(corrupt(CODEC, "mip level out of range"));
    }
    let key_value = field(12)? as usize;
    let kv = match bytes.get(HEADER..HEADER.saturating_add(key_value)) {
        Some(kv) => kv,
        None if options.partial => bytes.get(HEADER..).unwrap_or_default(),
        None => return Err(truncated()),
    };
    let level_layout = |level: usize| -> Result<(usize, usize, usize)> {
        let (w, h) = (level_dim(w0, level), level_dim(h0, level));
        let stride = match payload {
            Payload::Plain(p) => (w * p.stored * p.sample.bytes()).next_multiple_of(4),
            Payload::Blocks(_) | Payload::Astc(_) => 0,
        };
        let full = match payload {
            Payload::Plain(_) => stride.checked_mul(h),
            _ => image_bytes(payload, w, h, stride),
        };
        let full = full.ok_or_else(|| corrupt(CODEC, "image size overflow"))?;
        Ok((w, h, full))
    };
    let mut start = HEADER + key_value;
    for _ in 0..pick.level {
        let size = u32_at(bytes, start, little)? as usize;
        let span = if faces > 1 && elements == 0 {
            padded(size).saturating_mul(faces)
        } else {
            size
        };
        start = start.saturating_add(4).saturating_add(padded(span));
    }
    let (w, h, full) = level_layout(pick.level)?;
    let image_size = match u32_at(bytes, start, little) {
        Ok(size) => size as usize,
        Err(_) if options.partial => usize::MAX,
        Err(e) => return Err(e),
    };
    let stride = match payload {
        Payload::Plain(p) => (w * p.stored * p.sample.bytes()).next_multiple_of(4),
        Payload::Blocks(_) | Payload::Astc(_) => 0,
    };
    let needed = image_bytes(payload, w, h, stride).ok_or_else(|| corrupt(CODEC, "image size overflow"))?;
    if image_size < needed && !options.partial {
        return Err(corrupt(CODEC, "image size smaller than the pixel data"));
    }
    let slice_depth = level_dim(depth, pick.level);
    let chunk = padded(full.saturating_mul(slice_depth));
    let images = image_count(elements.max(1), faces, slice_depth)?;
    let len = if pick.all && faces > 1 && elements == 0 {
        padded(image_size).saturating_mul(faces)
    } else {
        image_size
    };
    let wanted = (elements.max(1) * faces - 1)
        .saturating_mul(chunk)
        .saturating_add(full.saturating_mul(slice_depth));
    let from = start.saturating_add(4);
    let data = match bytes.get(from..from.saturating_add(len)) {
        Some(data) => data,
        None if options.partial => bytes.get(from..).unwrap_or_default(),
        None => return Err(truncated()),
    };
    let target = if pick.all { wanted } else { needed };
    if data.len() < target {
        if !options.partial {
            return Err(truncated());
        }
        check_buffer(target, options)?;
    }
    Ok(Texture {
        payload,
        w,
        h,
        data: zero_padded(data, target, options.partial),
        stride,
        little,
        flip: rows_up(kv, little, false),
        levels,
        images,
        slices: slice_depth,
        chunk,
        full,
    })
}

/// With `partial`, pixel data cut short is completed with zeros up to `target` bytes.
fn zero_padded(data: &[u8], target: usize, partial: bool) -> Cow<'_, [u8]> {
    if partial && data.len() < target {
        let mut padded = data.to_vec();
        padded.resize(target, 0);
        Cow::Owned(padded)
    } else {
        Cow::Borrowed(data)
    }
}

fn parse_ktx2<'a>(bytes: &'a [u8], options: &Options, pick: Pick) -> Result<Texture<'a>> {
    if bytes.len() < HEADER2 + 24 {
        return Err(truncated());
    }
    let field = |index: usize| u32_at(bytes, 12 + 4 * index, true);
    let payload = vk_format(field(0)?)?;
    let (w0, h0) = dimensions(field(2)?, field(3)?, payload, options)?;
    let (depth, layers, faces, levels) = (
        (field(4)? as usize).max(1),
        (field(5)? as usize).max(1),
        (field(6)? as usize).max(1),
        (field(7)? as usize).max(1),
    );
    if pick.level >= levels {
        return Err(corrupt(CODEC, "mip level out of range"));
    }
    let (w, h) = (level_dim(w0, pick.level), level_dim(h0, pick.level));
    let scheme = field(8)?;
    let (kv_at, kv_len) = (field(11)? as usize, field(12)? as usize);
    let kv = bytes.get(kv_at..kv_at.saturating_add(kv_len)).unwrap_or_default();
    let entry = HEADER2 + 24 * pick.level;
    let (at, len, full_len) = (
        u64_at(bytes, entry)?,
        u64_at(bytes, entry + 8)?,
        u64_at(bytes, entry + 16)?,
    );
    let level = match bytes.get(at..at.saturating_add(len)) {
        Some(level) => level,
        None if options.partial => bytes.get(at..).unwrap_or_default(),
        None => return Err(truncated()),
    };
    let stride = match payload {
        Payload::Plain(p) => w * p.stored * p.sample.bytes(),
        Payload::Blocks(_) | Payload::Astc(_) => 0,
    };
    let needed = image_bytes(payload, w, h, stride).ok_or_else(|| corrupt(CODEC, "image size overflow"))?;
    let full = match payload {
        Payload::Plain(_) => stride.checked_mul(h),
        _ => Some(needed),
    }
    .ok_or_else(|| corrupt(CODEC, "image size overflow"))?;
    let slice_depth = level_dim(depth, pick.level);
    let images = image_count(layers, faces, slice_depth)?;
    let required = if pick.all {
        full.checked_mul(images)
            .ok_or_else(|| corrupt(CODEC, "image size overflow"))?
    } else {
        needed
    };
    // other schemes inflate, up to the length in the level index
    check_buffer(if scheme == 0 { required } else { required.max(full_len) }, options)?;
    let data = match scheme {
        0 => zero_padded(level, required, options.partial),
        2 if options.partial => Cow::Owned(imagia::zstd::decompress_partial(level, required)),
        3 if options.partial => Cow::Owned(
            miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(level, full_len.max(required))
                .unwrap_or_else(|e| e.output),
        ),
        2 => Cow::Owned(
            imagia::zstd::decompress(level, required.max(full_len.min(required)))
                .map_err(|e| corrupt(CODEC, format!("zstd: {e}")))?,
        ),
        3 => Cow::Owned(
            miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(level, full_len.max(required))
                .map_err(|e| corrupt(CODEC, format!("zlib: {:?}", e.status)))?,
        ),
        1 => return Err(unsupported(CODEC, "BasisLZ supercompression")),
        other => return Err(unsupported(CODEC, format!("supercompression scheme {other}"))),
    };
    let data = match zero_padded(&data, required, options.partial) {
        Cow::Owned(padded) => Cow::Owned(padded),
        Cow::Borrowed(_) => data,
    };
    if data.len() < required {
        return Err(truncated());
    }
    Ok(Texture {
        payload,
        w,
        h,
        data,
        stride,
        little: true,
        flip: rows_up(kv, true, true),
        levels,
        images,
        slices: slice_depth,
        chunk: full.saturating_mul(slice_depth),
        full,
    })
}

fn parse<'a>(bytes: &'a [u8], options: &Options, pick: Pick) -> Result<Texture<'a>> {
    if bytes.starts_with(&MAGIC) {
        parse_ktx1(bytes, options, pick)
    } else if bytes.starts_with(&MAGIC2) {
        parse_ktx2(bytes, options, pick)
    } else {
        Err(corrupt(CODEC, "bad magic"))
    }
}

const FIRST: Pick = Pick { level: 0, all: false };

fn unsigned_float(value: u32, mantissa_bits: u32) -> f32 {
    let (exp, mant) = ((value >> mantissa_bits) & 31, value & ((1 << mantissa_bits) - 1));
    let scale = (1u32 << mantissa_bits) as f32;
    match exp {
        0 => mant as f32 / scale * 2f32.powi(-14),
        31 if mant == 0 => f32::INFINITY,
        31 => f32::NAN,
        _ => (1.0 + mant as f32 / scale) * 2f32.powi(exp as i32 - 15),
    }
}

/// Integer samples (`U8`, `U16`) as stored, or float samples, in output channel order.
enum Samples {
    Int(Vec<u16>),
    Float(Vec<f32>),
}

fn plain_samples(texture: &Texture<'_>, p: Plain) -> Samples {
    let (w, h, little) = (texture.w, texture.h, texture.little);
    let channels = p.color.channels();
    let bytes = p.sample.bytes();
    let word = |c: &[u8]| -> u32 {
        let fold = |acc: u32, &b: &u8| (acc << 8) | u32::from(b);
        if little {
            c.iter().rev().fold(0, fold)
        } else {
            c.iter().fold(0, fold)
        }
    };
    let source = |i: usize| if p.bgr && i < 3 { 2 - i } else { i };
    let mut ints = Vec::new();
    let mut floats = Vec::new();
    for y in 0..h {
        let row = &texture.data[y * texture.stride..][..w * p.stored * bytes];
        for pixel in row.chunks_exact(p.stored * bytes) {
            let value = |i: usize| word(&pixel[i * bytes..][..bytes]);
            match p.sample {
                Sample::U8 | Sample::U16 => {
                    ints.extend((0..channels).map(|i| if i < p.stored { value(source(i)) as u16 } else { 0 }));
                }
                Sample::F16 | Sample::F32 => floats.extend((0..channels).map(|i| match i < p.stored {
                    false => 0.0,
                    true if p.sample == Sample::F16 => imagia::bcn::half_to_f32(value(source(i)) as u16),
                    true => f32::from_bits(value(source(i))),
                })),
                Sample::B10G11R11 => {
                    let v = value(0);
                    floats.extend([
                        unsigned_float(v & 0x7FF, 6),
                        unsigned_float((v >> 11) & 0x7FF, 6),
                        unsigned_float(v >> 22, 5),
                    ]);
                }
                Sample::E5B9G9R9 => {
                    let v = value(0);
                    let scale = 2f32.powi((v >> 27) as i32 - 24);
                    floats.extend([v & 0x1FF, (v >> 9) & 0x1FF, (v >> 18) & 0x1FF].map(|m| m as f32 * scale));
                }
            }
        }
    }
    if p.sample.is_float() {
        Samples::Float(floats)
    } else {
        Samples::Int(ints)
    }
}

fn flip_rows<T>(samples: &mut [T], row: usize) {
    let rows = samples.len() / row;
    for y in 0..rows / 2 {
        let (top, bottom) = samples.split_at_mut((rows - 1 - y) * row);
        top[y * row..(y + 1) * row].swap_with_slice(&mut bottom[..row]);
    }
}

fn flipped(image: Image) -> Result<Image> {
    let (w, h, bits, color) = (image.width(), image.height(), image.bits(), image.color());
    let row = w as usize * color.channels();
    let mut pixels = image.into_pixels();
    match &mut pixels {
        Pixels::U8(s) => flip_rows(s, row),
        Pixels::U16(s) => flip_rows(s, row),
    }
    Image::new(w, h, bits, color, pixels)
}

pub fn decode(bytes: &[u8], options: &Options) -> Result<Image> {
    decode_texture(&parse(bytes, options, FIRST)?, options)
}

/// Size and layout of the picture [`decode`] returns: the container is parsed (and a supercompressed level inflated), no block is decoded.
pub fn info(bytes: &[u8], options: &Options) -> Result<CustomInfo> {
    let texture = parse(bytes, options, FIRST)?;
    let (bits, channels) = match texture.payload {
        Payload::Blocks(block) => (block.bits(), block.color().channels()),
        Payload::Astc(footprint) => (if footprint.profile == astc::Profile::Hdr { 16 } else { 8 }, 4),
        Payload::Plain(p) => (if p.sample == Sample::U8 { 8 } else { 16 }, p.color.channels()),
    };
    Ok(CustomInfo {
        width: texture.w as u32,
        height: texture.h as u32,
        bits,
        channels,
    })
}

/// Every image of the file: per mip level (largest first) the array elements, then faces, then depth slices.
pub fn decode_pages(bytes: &[u8], options: &Options) -> Result<Vec<Image>> {
    let first = parse(bytes, options, Pick { level: 0, all: true })?;
    let mut images = Vec::new();
    let mut total = 0u64;
    for level in 0..first.levels {
        let texture = if level == 0 {
            None
        } else {
            Some(parse(bytes, options, Pick { level, all: true })?)
        };
        let texture = texture.as_ref().unwrap_or(&first);
        total = total.saturating_add(texture.decoded_bytes(4));
        if total > options.limits.max_bytes {
            return Err(Error::LimitExceeded {
                what: "texture bytes",
                value: total,
                limit: options.limits.max_bytes,
            });
        }
        for index in 0..texture.images {
            images.push(decode_texture(&texture.view(index), options)?);
        }
    }
    Ok(images)
}

fn decode_texture(texture: &Texture<'_>, options: &Options) -> Result<Image> {
    let (w32, h32) = (texture.w as u32, texture.h as u32);
    let image = match texture.payload {
        Payload::Blocks(block) => texture::decode(CODEC, block, &texture.data, texture.w, texture.h, options.threads)?,
        Payload::Astc(footprint) if footprint.profile == astc::Profile::Hdr => {
            astc::decode_blocks_float(CODEC, footprint, &texture.data, texture.w, texture.h, options.threads)?
                .to_image(16)?
        }
        Payload::Astc(footprint) => {
            astc::decode_blocks(CODEC, footprint, &texture.data, texture.w, texture.h, options.threads)?
        }
        Payload::Plain(p) => match plain_samples(texture, p) {
            Samples::Int(s) if p.sample == Sample::U8 => {
                Image::from_u8(w32, h32, p.color, s.into_iter().map(|v| v as u8).collect())?
            }
            Samples::Int(s) => Image::from_u16(w32, h32, 16, p.color, s)?,
            Samples::Float(f) => {
                let unit = f
                    .iter()
                    .map(|&v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16)
                    .collect();
                Image::from_u16(w32, h32, 16, p.color, unit)?
            }
        },
    };
    if texture.flip { flipped(image) } else { Ok(image) }
}

/// Half, float, packed float and BC6H textures keep their full range; the rest is the integer decode scaled to 0..1.
pub fn decode_float(bytes: &[u8], options: &Options) -> Result<FloatImage> {
    decode_texture_float(&parse(bytes, options, FIRST)?, options)
}

/// Like [`decode_pages`] with the range of [`decode_float`].
pub fn decode_pages_float(bytes: &[u8], options: &Options) -> Result<Vec<FloatImage>> {
    let first = parse(bytes, options, Pick { level: 0, all: true })?;
    let mut images = Vec::new();
    let mut total = 0u64;
    for level in 0..first.levels {
        let texture = if level == 0 {
            None
        } else {
            Some(parse(bytes, options, Pick { level, all: true })?)
        };
        let texture = texture.as_ref().unwrap_or(&first);
        total = total.saturating_add(texture.decoded_bytes(16));
        if total > options.limits.max_bytes {
            return Err(Error::LimitExceeded {
                what: "texture bytes",
                value: total,
                limit: options.limits.max_bytes,
            });
        }
        for index in 0..texture.images {
            images.push(decode_texture_float(&texture.view(index), options)?);
        }
    }
    Ok(images)
}

fn decode_texture_float(texture: &Texture<'_>, options: &Options) -> Result<FloatImage> {
    let (w, h) = (texture.w, texture.h);
    let (color, mut data) = match texture.payload {
        Payload::Blocks(Block::Bc6h { signed }) => (
            ColorType::Rgb,
            texture::decode_bc6h_float(CODEC, signed, &texture.data, w, h, options.threads)?.into_data(),
        ),
        Payload::Astc(footprint) if footprint.profile == astc::Profile::Hdr => (
            ColorType::Rgba,
            astc::decode_blocks_float(CODEC, footprint, &texture.data, w, h, options.threads)?.into_data(),
        ),
        Payload::Plain(p) => match plain_samples(texture, p) {
            Samples::Float(f) => (p.color, f),
            Samples::Int(_) => return decode_texture(texture, options).map(|image| FloatImage::from_image(&image)),
        },
        Payload::Blocks(_) | Payload::Astc(_) => {
            return decode_texture(texture, options).map(|image| FloatImage::from_image(&image));
        }
    };
    if texture.flip {
        flip_rows(&mut data, w * color.channels());
    }
    FloatImage::new(w as u32, h as u32, color, data)
}

pub fn encode(image: &Image) -> Result<Vec<u8>> {
    let wide = image.bits() == 16;
    if image.bits() != 8 && !wide {
        return Err(unsupported(CODEC, "only 8 and 16 bits"));
    }
    let (gl_format, internal) = match (image.color(), wide) {
        (ColorType::Gray, false) => (0x1903u32, 0x8229u32),
        (ColorType::GrayAlpha, false) => (0x8227, 0x822B),
        (ColorType::Rgb, false) => (0x1907, 0x8051),
        (ColorType::Rgba, false) => (0x1908, 0x8058),
        (ColorType::Gray, true) => (0x1903, 0x822A),
        (ColorType::GrayAlpha, true) => (0x8227, 0x822C),
        (ColorType::Rgb, true) => (0x1907, 0x8054),
        (ColorType::Rgba, true) => (0x1908, 0x805B),
        (ColorType::Cmyk, _) => return Err(unsupported(CODEC, "CMYK images")),
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    let sample_bytes = if wide { 2 } else { 1 };
    let row = w * image.channels() * sample_bytes;
    let stride = row.next_multiple_of(4);
    let image_size = u32::try_from(stride * h).map_err(|_| unsupported(CODEC, "image above 4 GiB"))?;
    let mut out = Vec::with_capacity(HEADER + 4 + stride * h);
    out.extend_from_slice(&MAGIC);
    let fields = [
        ENDIAN,
        if wide { UNSIGNED_SHORT } else { UNSIGNED_BYTE },
        sample_bytes as u32,
        gl_format,
        internal,
        gl_format,
        w as u32,
        h as u32,
        0,
        0,
        1,
        1,
        0,
    ];
    for value in fields {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&image_size.to_le_bytes());
    let pad = stride - row;
    match image.pixels() {
        Pixels::U8(samples) => {
            for line in samples.chunks_exact(row) {
                out.extend_from_slice(line);
                out.resize(out.len() + pad, 0);
            }
        }
        Pixels::U16(samples) => {
            for line in samples.chunks_exact(row / 2) {
                out.extend(line.iter().flat_map(|v| v.to_le_bytes()));
                out.resize(out.len() + pad, 0);
            }
        }
    }
    Ok(out)
}

const SUPERCOMPRESSION_ZSTD: u32 = 2;
const SUPERCOMPRESSION_ZLIB: u32 = 3;

/// Level compression of the KTX 2.0 writer: none, zlib or Zstandard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Supercompression {
    None,
    Zlib,
    Zstd,
}

impl Supercompression {
    pub fn zlib(zlib: bool) -> Self {
        if zlib { Self::Zlib } else { Self::None }
    }
}

#[derive(Clone, Copy)]
enum Ktx2Samples {
    Unorm,
    Float,
}

fn dfd(channels: usize, sample_bytes: usize, samples: Ktx2Samples) -> Vec<u8> {
    let size = 24 + 16 * channels;
    let words = |list: &[u32]| list.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let mut out = words(&[(size + 4) as u32, 0, 2 | (size as u32) << 16]);
    // colour model RGBSDA, BT.709 primaries, linear transfer, straight alpha
    out.extend(words(&[1 | 1 << 8 | 1 << 16, 0, (channels * sample_bytes) as u32, 0]));
    let (flags, lower, upper) = match samples {
        Ktx2Samples::Unorm => (0, 0, if sample_bytes == 1 { 255 } else { 65535 }),
        Ktx2Samples::Float => (0xC0, (-1.0f32).to_bits(), 1.0f32.to_bits()),
    };
    for c in 0..channels {
        let kind = if channels.is_multiple_of(2) && c == channels - 1 {
            15
        } else {
            c as u32
        };
        let bits = sample_bytes * 8;
        out.extend(words(&[
            (c * bits) as u32 | (bits as u32 - 1) << 16 | (kind | flags) << 24,
            0,
            lower,
            upper,
        ]));
    }
    out
}

/// KTX 2.0 with UNORM formats; gray-alpha has no `vkFormat` that reads back as gray-alpha, so it is written as RGBA.
pub fn encode2(image: &Image, zlib: Supercompression, mips: bool) -> Result<Vec<u8>> {
    if image.color() == ColorType::GrayAlpha {
        return encode2(&image.to_color(ColorType::Rgba), zlib, mips);
    }
    let wide = image.bits() == 16;
    if image.bits() != 8 && !wide {
        return Err(unsupported(CODEC, "only 8 and 16 bits"));
    }
    let format: u32 = match (image.color(), wide) {
        (ColorType::Gray, false) => 9,
        (ColorType::Rgb, false) => 23,
        (ColorType::Rgba | ColorType::GrayAlpha, false) => 37,
        (ColorType::Gray, true) => 70,
        (ColorType::Rgb, true) => 84,
        (ColorType::Rgba | ColorType::GrayAlpha, true) => 91,
        (ColorType::Cmyk, _) => return Err(unsupported(CODEC, "CMYK images")),
    };
    let sample_bytes = if wide { 2 } else { 1 };
    let dims = (image.width(), image.height(), image.channels());
    let levels: Vec<Vec<u8>> = match image.pixels() {
        Pixels::U8(samples) => mip_chain(samples, dims, mips, |s| rounded_mean(s) as u8),
        Pixels::U16(samples) => mip_chain(samples, dims, mips, |s| rounded_mean(s) as u16)
            .into_iter()
            .map(|level| level.iter().flat_map(|v| v.to_le_bytes()).collect())
            .collect(),
    };
    Ok(write2(
        format,
        sample_bytes,
        &dfd(dims.2, sample_bytes, Ktx2Samples::Unorm),
        (dims.0, dims.1, dims.2 * sample_bytes),
        &levels,
        zlib,
    ))
}

/// KTX 2.0 with BC1 to BC5 or BC7 blocks (UNORM, linear transfer function), one level or a box-filtered mip chain.
pub fn encode2_blocks(
    image: &Image,
    format: BlockFormat,
    srgb: bool,
    zlib: Supercompression,
    mips: bool,
    threads: usize,
) -> Result<Vec<u8>> {
    let dims = (image.width(), image.height(), image.channels());
    let Pixels::U8(samples) = image.pixels() else {
        return Err(unsupported(CODEC, "block compression needs 8-bit input"));
    };
    let mut levels = Vec::new();
    let (mut w, mut h) = (image.width(), image.height());
    for level in mip_chain(samples, dims, mips, |s| rounded_mean(s) as u8) {
        let level = Image::from_u8(w, h, image.color(), level)?;
        levels.push(imagia::bcn::encode_blocks(&level, format, threads)?);
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
    }
    let has_alpha = matches!(image.color(), ColorType::Rgba | ColorType::GrayAlpha);
    if srgb && matches!(format, BlockFormat::Bc4 | BlockFormat::Bc5) {
        return Err(unsupported(CODEC, "BC4 and BC5 have no sRGB vkFormat"));
    }
    let unorm = match format {
        BlockFormat::Bc1 if has_alpha => 133,
        BlockFormat::Bc1 => 131,
        BlockFormat::Bc2 => 135,
        BlockFormat::Bc3 => 137,
        BlockFormat::Bc4 => 139,
        BlockFormat::Bc5 => 141,
        BlockFormat::Bc7 => 145,
    };
    let vk_format = unorm + u32::from(srgb);
    let bytes = imagia::bcn::block_bytes(format);
    Ok(write2(
        vk_format,
        1,
        &block_dfd(format, has_alpha, srgb),
        (image.width(), image.height(), bytes),
        &levels,
        zlib,
    ))
}

fn transfer(srgb: bool) -> u32 {
    if srgb { 2 } else { 1 }
}

/// Khronos Data Format Descriptor of a BC format (colour models BC1A 128 to BC7 134): colour model, then one sample per 64-bit half, bit lengths minus one.
fn block_dfd(format: BlockFormat, has_alpha: bool, srgb: bool) -> Vec<u8> {
    let (model, bytes, samples): (u32, u32, &[(u32, u32, u32)]) = match format {
        BlockFormat::Bc1 if has_alpha => (128, 8, &[(0, 63, 1)]),
        BlockFormat::Bc1 => (128, 8, &[(0, 63, 0)]),
        BlockFormat::Bc2 => (129, 16, &[(0, 63, 15), (64, 63, 0)]),
        BlockFormat::Bc3 => (130, 16, &[(0, 63, 15), (64, 63, 0)]),
        BlockFormat::Bc4 => (131, 8, &[(0, 63, 0)]),
        BlockFormat::Bc5 => (132, 16, &[(0, 63, 0), (64, 63, 1)]),
        BlockFormat::Bc7 => (134, 16, &[(0, 127, 0)]),
    };
    let size = 24 + 16 * samples.len();
    let words = |list: &[u32]| list.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let mut out = words(&[(size + 4) as u32, 0, 2 | (size as u32) << 16]);
    out.extend(words(&[model | transfer(srgb) << 8 | 1 << 16, 3 | 3 << 8, bytes, 0]));
    for &(offset, length, channel) in samples {
        out.extend(words(&[offset | length << 16 | channel << 24, 0, 0, u32::MAX]));
    }
    out
}

/// KTX 2.0 with ETC1 colour blocks stored as `ETC2_R8G8B8_UNORM_BLOCK` (ETC1 is a subset of ETC2), or with `alpha` as
/// `ETC2_R8G8B8A8_UNORM_BLOCK` (EAC alpha block plus ETC1 colour block), one level or a box-filtered mip chain; without
/// `alpha` the alpha channel is dropped and gray becomes RGB.
pub fn encode2_etc1(image: &Image, alpha: bool, srgb: bool, zlib: Supercompression, mips: bool) -> Result<Vec<u8>> {
    let channels = if alpha { ColorType::Rgba } else { ColorType::Rgb };
    let rgb = image.to_color(channels);
    let Pixels::U8(samples) = rgb.pixels() else {
        return Err(unsupported(CODEC, "ETC1 needs 8-bit input"));
    };
    let dims = (rgb.width(), rgb.height(), rgb.channels());
    let (mut w, mut h) = (rgb.width() as usize, rgb.height() as usize);
    let mut levels = Vec::new();
    for level in mip_chain(samples, dims, mips, |s| rounded_mean(s) as u8) {
        levels.push(if alpha {
            super::etc::encode_etc2_rgba_blocks(&level, w, h)
        } else {
            super::etc::encode_etc1_blocks(&level, w, h, true)
        });
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
    }
    let words = |list: &[u32]| list.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let size = if alpha { 24 + 32 } else { 24 + 16 };
    let bytes: u32 = if alpha { 16 } else { 8 };
    let mut descriptor = words(&[(size + 4) as u32, 0, 2 | (size as u32) << 16]);
    // colour model ETC2; samples: ETC2_ALPHA (channel 15) when present, then ETC2_COLOR (channel 2), 64 bits each
    descriptor.extend(words(&[0xA1 | transfer(srgb) << 8 | 1 << 16, 3 | 3 << 8, bytes, 0]));
    if alpha {
        descriptor.extend(words(&[63 << 16 | 15 << 24, 0, 0, u32::MAX]));
        descriptor.extend(words(&[64 | 63 << 16 | 2 << 24, 0, 0, u32::MAX]));
    } else {
        descriptor.extend(words(&[63 << 16 | 2 << 24, 0, 0, u32::MAX]));
    }
    let vk_format = if alpha { 151 } else { 147 } + u32::from(srgb);
    Ok(write2(
        vk_format,
        1,
        &descriptor,
        (rgb.width(), rgb.height(), bytes as usize),
        &levels,
        zlib,
    ))
}

/// KTX 2.0 with ETC2 punch-through alpha blocks (`ETC2_R8G8B8A1_UNORM_BLOCK`; alpha below 128 is transparent), one level or a
/// box-filtered mip chain; gray becomes RGB.
pub fn encode2_etc2_a1(image: &Image, srgb: bool, zlib: Supercompression, mips: bool) -> Result<Vec<u8>> {
    let rgba = image.to_color(ColorType::Rgba);
    let Pixels::U8(samples) = rgba.pixels() else {
        return Err(unsupported(CODEC, "ETC2 needs 8-bit input"));
    };
    let dims = (rgba.width(), rgba.height(), rgba.channels());
    let (mut w, mut h) = (rgba.width() as usize, rgba.height() as usize);
    let mut levels = Vec::new();
    for level in mip_chain(samples, dims, mips, |s| rounded_mean(s) as u8) {
        levels.push(super::etc::encode_etc2_a1_blocks(&level, w, h));
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
    }
    let words = |list: &[u32]| list.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let size = 24 + 32;
    let mut descriptor = words(&[(size + 4) as u32, 0, 2 | (size as u32) << 16]);
    // colour model ETC2; samples: ETC2_COLOR (channel 2) and ETC2_ALPHA (channel 15, linear), 63 bits wide each
    descriptor.extend(words(&[0xA1 | transfer(srgb) << 8 | 1 << 16, 3 | 3 << 8, 8, 0]));
    descriptor.extend(words(&[63 << 16 | 2 << 24, 0, 0, u32::MAX]));
    descriptor.extend(words(&[63 << 16 | 15 << 24 | 1 << 28, 0, 0, u32::MAX]));
    Ok(write2(
        149 + u32::from(srgb),
        1,
        &descriptor,
        (rgba.width(), rgba.height(), 8),
        &levels,
        zlib,
    ))
}

/// KTX 2.0 with EAC blocks (`SNORM` when `signed`): `ETC2_EAC_R11_UNORM_BLOCK` from the first channel, or with `two_channels`
/// `ETC2_EAC_RG11_UNORM_BLOCK` from the first two (gray is expanded to RGB first); 8-bit samples are widened to 11 bits.
pub fn encode2_eac(
    image: &Image,
    two_channels: bool,
    signed: bool,
    zlib: Supercompression,
    mips: bool,
) -> Result<Vec<u8>> {
    let source = if two_channels {
        image.to_color(ColorType::Rgb)
    } else {
        image.clone()
    };
    let Pixels::U8(samples) = source.pixels() else {
        return Err(unsupported(CODEC, "EAC needs 8-bit input"));
    };
    let dims = (source.width(), source.height(), source.channels());
    let channels = if two_channels { 2 } else { 1 };
    let (mut w, mut h) = (source.width() as usize, source.height() as usize);
    let mut levels = Vec::new();
    for level in mip_chain(samples, dims, mips, |s| rounded_mean(s) as u8) {
        levels.push(super::etc::encode_eac_blocks(&level, (w, h), dims.2, channels, signed));
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
    }
    let words = |list: &[u32]| list.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let size = 24 + 16 * channels;
    let bytes = 8 * channels as u32;
    let mut descriptor = words(&[(size + 4) as u32, 0, 2 | (size as u32) << 16]);
    // colour model ETC2; one 64-bit sample per channel (EAC_R 13, EAC_G 14)
    descriptor.extend(words(&[0xA1 | 1 << 8 | 1 << 16, 3 | 3 << 8, bytes, 0]));
    for channel in 0..channels as u32 {
        descriptor.extend(words(&[
            (64 * channel) | (63 << 16) | (13 + channel) << 24 | u32::from(signed) << 30,
            0,
            if signed { (-1023i32) as u32 } else { 0 },
            if signed { 1023 } else { u32::MAX },
        ]));
    }
    Ok(write2(
        match (two_channels, signed) {
            (false, false) => 153,
            (false, true) => 154,
            (true, false) => 155,
            (true, true) => 156,
        },
        1,
        &descriptor,
        (source.width(), source.height(), bytes as usize),
        &levels,
        zlib,
    ))
}

/// KTX 2.0 with ASTC LDR blocks (`ASTC_*_UNORM_BLOCK`, colour model ASTC 162) from the ASTC encoder, one level or a box-filtered mip chain.
pub fn encode2_astc(
    image: &Image,
    (bw, bh): (u32, u32),
    srgb: bool,
    zlib: Supercompression,
    mips: bool,
    threads: usize,
) -> Result<Vec<u8>> {
    let index = astc::SIZES
        .iter()
        .position(|&size| size == (bw, bh))
        .ok_or_else(|| unsupported(CODEC, format!("ASTC block footprint {bw}x{bh}")))?;
    let Pixels::U8(samples) = image.pixels() else {
        return Err(unsupported(CODEC, "ASTC in KTX 2.0 needs 8-bit input"));
    };
    let dims = (image.width(), image.height(), image.channels());
    let mut levels = Vec::new();
    let (mut w, mut h) = (image.width(), image.height());
    for level in mip_chain(samples, dims, mips, |s| rounded_mean(s) as u8) {
        let level = Image::from_u8(w, h, image.color(), level)?;
        let file = astc::enc::encode(&level, bw, bh, threads)?;
        levels.push(file[16..].to_vec());
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
    }
    let words = |list: &[u32]| list.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let size = 24 + 16;
    let mut descriptor = words(&[(size + 4) as u32, 0, 2 | (size as u32) << 16]);
    // colour model ASTC, linear (1) or sRGB (2) transfer, 16 byte blocks, one 128-bit ASTC_DATA sample
    descriptor.extend(words(&[0xA2 | transfer(srgb) << 8 | 1 << 16, 3 | 1 << 8, 16, 0]));
    descriptor.extend(words(&[127 << 16, 0, 0, u32::MAX]));
    Ok(write2(
        157 + 2 * index as u32 + u32::from(srgb),
        1,
        &descriptor,
        (image.width(), image.height(), 16),
        &levels,
        zlib,
    ))
}

/// KTX 2.0 with BC6H blocks (`BC6H_UFLOAT_BLOCK` or `BC6H_SFLOAT_BLOCK`) from a float picture, one level or a box-filtered
/// mip chain; alpha is dropped and gray becomes RGB.
pub fn encode2_bc6h(
    image: &FloatImage,
    signed: bool,
    zlib: Supercompression,
    mips: bool,
    threads: usize,
) -> Result<Vec<u8>> {
    let channels = image.channels();
    let dims = (image.width(), image.height(), channels);
    let mut levels = Vec::new();
    let (mut w, mut h) = (image.width(), image.height());
    for level in mip_chain(image.data(), dims, mips, |s| s.iter().sum::<f32>() / s.len() as f32) {
        let level = FloatImage::new(w, h, image.color(), level)?;
        levels.push(imagia::bcn::encode_bc6h_blocks(&level, threads, signed));
        (w, h) = ((w / 2).max(1), (h / 2).max(1));
    }
    let size = 24 + 16;
    let words = |list: &[u32]| list.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let mut descriptor = words(&[(size + 4) as u32, 0, 2 | (size as u32) << 16]);
    // colour model BC6H, one 128-bit sample flagged float (and signed)
    descriptor.extend(words(&[0x85 | 1 << 8 | 1 << 16, 3 | 3 << 8, 16, 0]));
    let flags = 0x80 | if signed { 0x40 } else { 0 };
    let (lower, upper) = if signed { (-1.0f32, 1.0f32) } else { (0.0, 1.0) };
    descriptor.extend(words(&[127 << 16 | flags << 24, 0, lower.to_bits(), upper.to_bits()]));
    Ok(write2(
        if signed { 144 } else { 143 },
        1,
        &descriptor,
        (image.width(), image.height(), 16),
        &levels,
        zlib,
    ))
}

fn rounded_mean<T: Copy + Into<u32>>(samples: &[T]) -> u32 {
    let count = samples.len() as u32;
    (samples.iter().map(|&v| v.into()).sum::<u32>() + count / 2) / count
}

/// KTX 2.0 with half or 32-bit float samples (`R16_SFLOAT` .. `R32G32B32A32_SFLOAT`).
pub fn encode2_float(image: &FloatImage, half: bool, zlib: Supercompression, mips: bool) -> Result<Vec<u8>> {
    if image.color() == ColorType::GrayAlpha {
        let data = image
            .data()
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[g, a]| [g, g, g, a])
            .collect();
        let rgba = FloatImage::new(image.width(), image.height(), ColorType::Rgba, data)?;
        return encode2_float(&rgba, half, zlib, mips);
    }
    let base = match image.color() {
        ColorType::Gray => 0,
        ColorType::Rgb => 2,
        ColorType::Rgba | ColorType::GrayAlpha => 3,
        ColorType::Cmyk => return Err(unsupported(CODEC, "CMYK images")),
    };
    let (format, sample_bytes) = if half { (76 + 7 * base, 2) } else { (100 + 3 * base, 4) };
    let dims = (image.width(), image.height(), image.channels());
    let chain = mip_chain(image.data(), dims, mips, |s| s.iter().sum::<f32>() / s.len() as f32);
    let levels: Vec<Vec<u8>> = chain
        .into_iter()
        .map(|level| {
            if half {
                level.iter().flat_map(|&v| f32_to_half(v).to_le_bytes()).collect()
            } else {
                level.iter().flat_map(|v| v.to_le_bytes()).collect()
            }
        })
        .collect();
    Ok(write2(
        format,
        sample_bytes,
        &dfd(dims.2, sample_bytes, Ktx2Samples::Float),
        (dims.0, dims.1, dims.2 * sample_bytes),
        &levels,
        zlib,
    ))
}

/// Box-filtered levels from the full size down to 1x1 (only the first when `mips` is false); `mean` averages the 1 to 4
/// samples of one channel under a texel (an odd size ignores its last row or column, as floor-sized levels do).
fn mip_chain<T: Copy>(
    first: &[T],
    (width, height, channels): (u32, u32, usize),
    mips: bool,
    mean: impl Fn(&[T]) -> T,
) -> Vec<Vec<T>> {
    let mut levels = vec![first.to_vec()];
    let (mut w, mut h) = (width as usize, height as usize);
    while mips && (w > 1 || h > 1) {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let Some(src) = levels.last() else { break };
        let mut next = Vec::with_capacity(nw * nh * channels);
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..channels {
                    let mut taps = [src[0]; 4];
                    let mut n = 0;
                    for sy in (2 * y)..(2 * y + 2).min(h) {
                        for sx in (2 * x)..(2 * x + 2).min(w) {
                            taps[n] = src[(sy * w + sx) * channels + c];
                            n += 1;
                        }
                    }
                    next.push(mean(&taps[..n]));
                }
            }
        }
        levels.push(next);
        (w, h) = (nw, nh);
    }
    levels
}

fn f32_to_half(v: f32) -> u16 {
    let sign = if v.is_sign_negative() { 0x8000 } else { 0 };
    let a = v.abs();
    if a.is_nan() {
        return 0x7E00;
    }
    if a >= 65520.0 {
        return sign | 0x7C00;
    }
    if a < 6.103_515_6e-5 {
        return sign | (a * 16_777_216.0).round() as u16;
    }
    let bits = a.to_bits();
    let half = ((((bits >> 23) as i32 - 112) as u32) << 10) | ((bits & 0x7F_FFFF) >> 13);
    sign | (half + ((bits >> 12) & 1)) as u16
}

fn write2(
    format: u32,
    type_size: usize,
    descriptor: &[u8],
    (width, height, texel): (u32, u32, usize),
    raw_levels: &[Vec<u8>],
    supercompression: Supercompression,
) -> Vec<u8> {
    let stored: Vec<Vec<u8>> = raw_levels
        .iter()
        .map(|raw| match supercompression {
            Supercompression::None => raw.clone(),
            Supercompression::Zlib => miniz_oxide::deflate::compress_to_vec_zlib(raw, 6),
            Supercompression::Zstd => imagia::zstd::compress(raw),
        })
        .collect();
    let dfd_at = HEADER2 + 24 * raw_levels.len();
    let align = if supercompression == Supercompression::None {
        lcm(texel, 4)
    } else {
        1
    };
    let mut at = (dfd_at + descriptor.len()).next_multiple_of(align);
    let mut offsets = vec![0; stored.len()];
    for (offset, level) in offsets.iter_mut().zip(&stored).rev() {
        *offset = at;
        at = (at + level.len()).next_multiple_of(align);
    }
    let mut out = Vec::with_capacity(at);
    out.extend_from_slice(&MAGIC2);
    let scheme = match supercompression {
        Supercompression::None => 0,
        Supercompression::Zlib => SUPERCOMPRESSION_ZLIB,
        Supercompression::Zstd => SUPERCOMPRESSION_ZSTD,
    };
    let fields = [
        format,
        type_size as u32,
        width,
        height,
        0,
        0,
        1,
        raw_levels.len() as u32,
        scheme,
        dfd_at as u32,
        descriptor.len() as u32,
        0,
        0,
    ];
    for value in fields {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&[0; 16]);
    for ((offset, level), raw) in offsets.iter().zip(&stored).zip(raw_levels) {
        for value in [*offset as u64, level.len() as u64, raw.len() as u64] {
            out.extend_from_slice(&value.to_le_bytes());
        }
    }
    out.extend_from_slice(descriptor);
    for (offset, level) in offsets.iter().zip(&stored).rev() {
        out.resize(*offset, 0);
        out.extend_from_slice(level);
    }
    out
}

const fn lcm(a: usize, b: usize) -> usize {
    let (mut x, mut y) = (a, b);
    while y != 0 {
        (x, y) = (y, x % y);
    }
    a / x * b
}
