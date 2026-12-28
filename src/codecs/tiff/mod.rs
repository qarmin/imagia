//! TIFF and `BigTIFF`, own code: 1 to 16-bit gray, palette, gray+alpha, RGB, RGBA, planar, CMYK and `CIELab` (converted to
//! sRGB); strips and tiles; none, LZW, `PackBits`, Deflate, LZMA (xz), Zstandard, WebP, JPEG 2000, JPEG XL, JPEG and CCITT G3/G4 compression with the horizontal and
//! floating point predictors; `SGILog` (`LogL`, 32-bit `LogLuv`) as float. 32-bit integer samples are reduced to their top 16
//! bits, floating point samples are clamped to 0..1 and scaled to 16 bits. Only the first image is read. Encodes with
//! Deflate.

use crate::prelude::*;

mod ccitt;
mod colour;
mod encode;
mod ifd;
mod info;
mod lzw;
mod salvage;
mod sgilog;

use colour::{cmyk_to_rgb, lab_to_srgb, unit_to_u16};

const TAG_ORIENTATION: u16 = 274;
const TAG_ICC_PROFILE: u16 = 34675;
pub(crate) use encode::{encode, encode_big, encode_float, encode_pages, encode_tiled};
use ifd::Ifd;
pub(crate) use info::info;

use super::DecodeOptions;
use crate::{ColorType, Error, FloatImage, Image, Pixels, Result};

const CODEC: &str = "tiff";

fn corrupt(m: impl core::fmt::Display) -> Error {
    Error::corrupt(CODEC, m)
}

struct Geometry {
    width: usize,
    height: usize,
    /// Samples per pixel in the file.
    spp: usize,
    /// Samples per pixel inside one chunk: `spp`, or 1 when every channel has its own planes.
    per_chunk: usize,
    bits: usize,
    format: u64,
    little: bool,
}

impl Geometry {
    fn row_bytes(&self, width: usize) -> usize {
        (width * self.per_chunk * self.bits).div_ceil(8)
    }
}

struct Chunks<'a> {
    offsets: Vec<u64>,
    counts: Option<Vec<u64>>,
    /// Chunk size in pixels: tiles, or the full width by rows per strip.
    size: (usize, usize),
    tiled: bool,
    ifd: &'a Ifd<'a>,
}

struct Codec {
    compression: u64,
    /// Horizontal and vertical chroma subsampling of uncompressed-family YCbCr data, (1, 1) otherwise.
    subsampling: (usize, usize),
    /// Chroma subsampling of planar YCbCr: planes 1 and 2 are stored at reduced size and expanded while reading.
    planar_subsampling: Option<(usize, usize)>,
    predictor: u64,
    reverse_bits: bool,
    t4_options: u64,
    #[cfg_attr(not(feature = "jpeg"), allow(dead_code))]
    /// RGB photometric with JPEG data: the components are stored as RGB, libjpeg must not convert them.
    jpeg_rgb: bool,
    #[cfg_attr(
        not(any(feature = "jpeg", feature = "webp", feature = "jpeg2000", feature = "jxl")),
        allow(dead_code)
    )]
    options: DecodeOptions,
}

impl Codec {
    fn ccitt_mode(&self) -> ccitt::Mode {
        match self.compression {
            2 => ccitt::Mode::ModifiedHuffman,
            4 => ccitt::Mode::Group4,
            _ if self.t4_options & 1 != 0 => ccitt::Mode::Group3TwoD,
            _ => ccitt::Mode::Group3OneD,
        }
    }

    /// Bytes of a decompressed strip or tile and of the rows that are stored together in it, with their number.
    fn layout(&self, g: &Geometry, width: usize, rows: usize) -> ChunkLayout {
        let (sub_h, sub_v) = self.subsampling;
        let subsampled =
            (sub_h, sub_v) != (1, 1) && !matches!(self.compression, 2..=4 | JPEG) && !embedded(self.compression);
        let (unit_bytes, unit_rows) = if subsampled {
            (width.div_ceil(sub_h) * (sub_h * sub_v + 2) * (g.bits / 8), sub_v)
        } else {
            (g.row_bytes(width), 1)
        };
        ChunkLayout {
            subsampled,
            unit_bytes,
            unit_rows,
            bytes: unit_bytes * rows.div_ceil(unit_rows),
        }
    }
}

struct ChunkLayout {
    subsampled: bool,
    unit_bytes: usize,
    unit_rows: usize,
    bytes: usize,
}

fn undo_predictor_8<const N: usize>(data: &mut [u8], row_bytes: usize, width: usize) {
    for row in data.chunks_exact_mut(row_bytes) {
        let len = row.len().min(width * N);
        let mut prev = [0u8; N];
        for pixel in row[..len].as_chunks_mut::<N>().0 {
            for (p, acc) in pixel.iter_mut().zip(&mut prev) {
                *acc = acc.wrapping_add(*p);
                *p = *acc;
            }
        }
    }
}

fn undo_predictor(data: &mut [u8], g: &Geometry, row_bytes: usize, width: usize, predictor: u64) -> Result<()> {
    let spc = g.per_chunk;
    match (predictor, g.bits) {
        (1, _) => {}
        (2, 8) if (1..=4).contains(&spc) => match spc {
            1 => undo_predictor_8::<1>(data, row_bytes, width),
            2 => undo_predictor_8::<2>(data, row_bytes, width),
            3 => undo_predictor_8::<3>(data, row_bytes, width),
            _ => undo_predictor_8::<4>(data, row_bytes, width),
        },
        (2, 8) => {
            for row in data.chunks_exact_mut(row_bytes) {
                for i in spc..(width * spc).min(row.len()) {
                    row[i] = row[i].wrapping_add(row[i - spc]);
                }
            }
        }
        (2, 16) if spc <= 8 => {
            for row in data.chunks_exact_mut(row_bytes) {
                let mut prev = [0u16; 8];
                for pixel in row.chunks_exact_mut(2 * spc).take(width) {
                    for (sample, acc) in pixel.as_chunks_mut::<2>().0.iter_mut().zip(&mut prev) {
                        let pair = [sample[0], sample[1]];
                        let value = if g.little {
                            u16::from_le_bytes(pair)
                        } else {
                            u16::from_be_bytes(pair)
                        };
                        *acc = acc.wrapping_add(value);
                        sample.copy_from_slice(&if g.little { acc.to_le_bytes() } else { acc.to_be_bytes() });
                    }
                }
            }
        }
        (2, 16 | 32 | 64) => {
            let size = g.bits / 8;
            for row in data.chunks_exact_mut(row_bytes) {
                let mut prev = vec![0u64; spc];
                for (n, sample) in row.chunks_exact_mut(size).take(width * spc).enumerate() {
                    let mut buf = [0u8; 8];
                    buf[..size].copy_from_slice(sample);
                    let v = if g.little {
                        u64::from_le_bytes(buf)
                    } else {
                        u64::from_be_bytes(buf) >> (64 - 8 * size)
                    };
                    let sum = v.wrapping_add(prev[n % spc]);
                    prev[n % spc] = sum;
                    let bytes = if g.little {
                        sum.to_le_bytes()
                    } else {
                        (sum << (64 - 8 * size)).to_be_bytes()
                    };
                    sample.copy_from_slice(&bytes[..size]);
                }
            }
        }
        (3, 16 | 32 | 64) => {
            let size = g.bits / 8;
            let n = width * spc;
            for row in data.chunks_exact_mut(row_bytes) {
                let row = &mut row[..n * size];
                for i in spc..row.len() {
                    row[i] = row[i].wrapping_add(row[i - spc]);
                }
                let planes = row.to_vec();
                for j in 0..n {
                    for k in 0..size {
                        let dst = if g.little { size - 1 - k } else { k };
                        row[j * size + dst] = planes[k * n + j];
                    }
                }
            }
        }
        _ => {
            return Err(Error::unsupported(
                CODEC,
                format!("predictor {predictor} with {}-bit samples", g.bits),
            ));
        }
    }
    Ok(())
}

fn packbits(data: &[u8], expected: usize) -> Result<Vec<u8>> {
    match packbits_partial(data, expected) {
        (out, true) => Ok(out),
        (_, false) => Err(corrupt("truncated PackBits data").with_kind(crate::ErrorKind::Truncated)),
    }
}

/// The unpacked bytes and whether the last run was complete.
fn packbits_partial(data: &[u8], expected: usize) -> (Vec<u8>, bool) {
    let mut out = Vec::with_capacity(expected);
    let mut at = 0;
    let mut complete = true;
    while at < data.len() && out.len() < expected {
        let n = data[at] as i8;
        at += 1;
        match n {
            0..=127 => {
                let n = n as usize + 1;
                let literals = &data[at..(at + n).min(data.len())];
                complete = literals.len() == n;
                out.extend_from_slice(literals);
                at += n;
            }
            -127..=-1 => {
                if let Some(&b) = data.get(at) {
                    out.resize(out.len() + (1 - i16::from(n)) as usize, b);
                } else {
                    complete = false;
                }
                at += 1;
            }
            -128 => {}
        }
    }
    out.truncate(expected);
    (out, complete)
}

#[cfg(feature = "jpeg")]
fn jpeg_chunk(codec: &Codec, ifd: &Ifd, data: &[u8], g: &Geometry, width: usize, rows: usize) -> Result<Vec<u8>> {
    let mut joined = Vec::new();
    match ifd.bytes(347) {
        Some(tables) if tables.len() > 4 => {
            joined.extend_from_slice(tables.strip_suffix(&[0xFF, 0xD9]).unwrap_or(tables));
            joined.extend_from_slice(data.strip_prefix(&[0xFF, 0xD8]).unwrap_or(data));
        }
        _ => joined.extend_from_slice(data),
    }
    if codec.jpeg_rgb && joined.starts_with(&[0xFF, 0xD8]) {
        const ADOBE_RGB: [u8; 16] = [0xFF, 0xEE, 0, 14, b'A', b'd', b'o', b'b', b'e', 0, 100, 0, 0, 0, 0, 0];
        joined.splice(2..2, ADOBE_RGB);
    }
    let options = DecodeOptions {
        scale: crate::Scale::Full,
        ..codec.options
    };
    if g.per_chunk == 4 {
        // CMYK or RGBA: the components are the samples, whatever an Adobe marker says about them
        let (w, h, samples) = super::jpeg::decode_stored_inks(&joined, &options.limits, options.partial)?;
        return if (w, h) == (width, rows) {
            Ok(samples)
        } else {
            Err(corrupt("JPEG chunk does not match the tile or strip size"))
        };
    }
    let (image, _) = super::jpeg::decode(&joined, &options)?;
    if (image.width() as usize, image.height() as usize) != (width, rows) || image.channels() != g.per_chunk {
        return Err(corrupt("JPEG chunk does not match the tile or strip size"));
    }
    image
        .as_u8()
        .map(<[u8]>::to_vec)
        .ok_or_else(|| Error::unsupported(CODEC, "12-bit JPEG"))
}

/// Compressions whose strips and tiles are whole files of another format: WebP (libtiff), JPEG 2000 (34712), JPEG XL
/// (50002 of GDAL/imagecodecs, 52546 of DNG 1.7).
const WEBP: u64 = 50001;
const UNCOMPRESSED: u64 = 1;
/// Room for headers and tables of a compressed strip whose size is not stored.
const MISSING_COUNT_SLACK: usize = 4096;
const LZW: u64 = 5;
const JPEG: u64 = 7;
const DEFLATE: u64 = 8;
const DEFLATE_OLD: u64 = 32946;
const LZMA: u64 = 34925;
const ZSTD: u64 = 50000;
const JPEG2000: u64 = 34712;
const JPEG_XL: u64 = 50002;
const JPEG_XL_DNG: u64 = 52546;

const fn embedded(compression: u64) -> bool {
    matches!(compression, WEBP | JPEG2000 | JPEG_XL | JPEG_XL_DNG)
}

/// The decoded strip or tile as TIFF sample bytes (file byte order); alpha is added or dropped to match the samples
/// per pixel of the file.
#[cfg_attr(not(any(feature = "webp", feature = "jpeg2000", feature = "jxl")), allow(dead_code))]
fn embedded_chunk(image: &Image, g: &Geometry, width: usize, rows: usize) -> Result<Vec<u8>> {
    if (image.width() as usize, image.height() as usize) != (width, rows) {
        return Err(corrupt("embedded image does not match the tile or strip size"));
    }
    let channels = image.channels();
    let wide = match (image.pixels(), g.bits) {
        (Pixels::U8(_), 8) => false,
        (Pixels::U16(_), 16) => true,
        _ => return Err(corrupt("embedded image does not match the bits per sample")),
    };
    let samples: Vec<u16> = match image.pixels() {
        Pixels::U8(v) => v.iter().map(|&x| u16::from(x)).collect(),
        Pixels::U16(v) => v.clone(),
    };
    let opaque = if wide { u16::MAX } else { 255 };
    let pixels: Vec<u16> = match (channels, g.per_chunk) {
        (a, b) if a == b => samples,
        (4, 3) | (2, 1) => samples
            .chunks_exact(channels)
            .flat_map(|p| p[..channels - 1].to_vec())
            .collect(),
        (3, 4) | (1, 2) => samples
            .chunks_exact(channels)
            .flat_map(|p| p.iter().copied().chain([opaque]))
            .collect(),
        _ => return Err(corrupt("embedded image does not match the samples per pixel")),
    };
    Ok(if wide {
        pixels
            .iter()
            .flat_map(|&v| if g.little { v.to_le_bytes() } else { v.to_be_bytes() })
            .collect()
    } else {
        pixels.iter().map(|&v| v as u8).collect()
    })
}

/// Compressions that take the Predictor tag; libtiff ignores the tag with the others.
const fn has_predictor(compression: u64) -> bool {
    matches!(compression, LZW | DEFLATE | DEFLATE_OLD | LZMA | ZSTD)
}

fn decompress(codec: &Codec, ifd: &Ifd, g: &Geometry, data: &[u8], width: usize, rows: usize) -> Result<Vec<u8>> {
    let expected = codec.layout(g, width, rows).bytes;
    let reversed;
    let data = if codec.reverse_bits && codec.compression != JPEG {
        reversed = data.iter().map(|b| b.reverse_bits()).collect::<Vec<_>>();
        &reversed[..]
    } else {
        data
    };
    let raw = match codec.compression {
        1 => data.to_vec(),
        LZW => lzw::decode(data, expected)?,
        DEFLATE | DEFLATE_OLD => match crate::codecs::inflate_zlib_with_limit(data, expected) {
            Ok(v) => v,
            Err(e) if e.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput => e.output,
            Err(e) => return Err(corrupt("bad zlib data").with_kind(crate::codecs::zlib_error_kind(e.status))),
        },
        32773 => packbits(data, expected)?,
        LZMA => crate::codecs::lzma::decompress(data, expected).map_err(|f| f.into_error(CODEC))?,
        ZSTD => crate::codecs::zstd::decompress(data, expected).map_err(|f| f.into_error(CODEC))?,
        32809 if g.bits == 4 && g.per_chunk == 1 => thunderscan(data, width, rows),
        2..=4 => {
            if g.bits != 1 || g.per_chunk != 1 {
                return Err(corrupt("CCITT needs 1-bit samples"));
            }
            // libtiff stores black as 1 whatever the photometric says
            ccitt::decode(data, width, rows, codec.ccitt_mode(), codec.options.strict)?
        }
        #[cfg(feature = "jpeg")]
        JPEG => return jpeg_chunk(codec, ifd, data, g, width, rows),
        #[cfg(feature = "webp")]
        WEBP => return embedded_chunk(&super::webp::decode(data, &codec.options)?, g, width, rows),
        #[cfg(feature = "jpeg2000")]
        JPEG2000 => return embedded_chunk(&super::j2k::decode(data, &codec.options)?, g, width, rows),
        #[cfg(feature = "jxl")]
        JPEG_XL | JPEG_XL_DNG => return embedded_chunk(&super::jxl::decode(data, &codec.options)?, g, width, rows),
        other => return Err(Error::unsupported(CODEC, format!("compression {other}"))),
    };
    let _ = ifd;
    if raw.len() < expected {
        return Err(corrupt("short chunk").with_kind(crate::ErrorKind::Truncated));
    }
    finish_chunk(codec, g, raw, width, rows)
}

/// Decompressed data of at least the expected size to plain samples.
fn finish_chunk(codec: &Codec, g: &Geometry, mut raw: Vec<u8>, width: usize, rows: usize) -> Result<Vec<u8>> {
    let layout = codec.layout(g, width, rows);
    raw.truncate(layout.bytes);
    if layout.subsampled {
        return Ok(upsample_ycbcr(&raw, width, rows, codec.subsampling, g.bits / 8));
    }
    if has_predictor(codec.compression) {
        undo_predictor(&mut raw, g, layout.unit_bytes, width, codec.predictor)?;
    }
    Ok(raw)
}

/// `ThunderScan` 4-bit coding (compression 32809), row by row as libtiff decodes it: each byte is a run of the last
/// pixel, three 2-bit or two 3-bit deltas (one value of each set means "no pixel"), or a raw pixel.
fn thunderscan(data: &[u8], width: usize, rows: usize) -> Vec<u8> {
    const TWO_BIT: [i8; 4] = [0, 1, 0, -1];
    const THREE_BIT: [i8; 8] = [0, 1, 2, 3, 0, -3, -2, -1];
    let stride = width.div_ceil(2);
    let mut out = vec![0u8; stride * rows];
    let mut bytes = data.iter();
    for row in out.chunks_exact_mut(stride) {
        let mut pixels: Vec<u8> = Vec::with_capacity(width);
        let mut last = 0u8;
        while pixels.len() < width {
            let Some(&n) = bytes.next() else { break };
            let mut delta = |pixels: &mut Vec<u8>, d: i8| {
                last = (last as i8).wrapping_add(d) as u8 & 0x0F;
                pixels.push(last);
            };
            match n >> 6 {
                0 => pixels.extend(core::iter::repeat_n(last, usize::from(n & 0x3F))),
                1 => {
                    for shift in [4, 2, 0] {
                        let code = (n >> shift) & 3;
                        if code != 2 {
                            delta(&mut pixels, TWO_BIT[usize::from(code)]);
                        }
                    }
                }
                2 => {
                    for shift in [3, 0] {
                        let code = (n >> shift) & 7;
                        if code != 4 {
                            delta(&mut pixels, THREE_BIT[usize::from(code)]);
                        }
                    }
                }
                _ => {
                    last = n & 0x0F;
                    pixels.push(last);
                }
            }
        }
        pixels.truncate(width);
        for (i, &p) in pixels.iter().enumerate() {
            row[i / 2] |= if i % 2 == 0 { p << 4 } else { p };
        }
    }
    out
}

/// Units of `h * v` luma samples followed by one Cb and one Cr (TIFF 6.0 section 21) to interleaved full-resolution YCbCr.
fn upsample_ycbcr(units: &[u8], width: usize, rows: usize, (h, v): (usize, usize), bps: usize) -> Vec<u8> {
    let unit_len = (h * v + 2) * bps;
    let units_across = width.div_ceil(h);
    let mut out = vec![0u8; width * rows * 3 * bps];
    for y in 0..rows {
        for x in 0..width {
            let unit = &units[((y / v) * units_across + x / h) * unit_len..][..unit_len];
            let at = (y * width + x) * 3 * bps;
            let sample = |i: usize| &unit[i * bps..(i + 1) * bps];
            out[at..at + bps].copy_from_slice(sample((y % v) * h + x % h));
            out[at + bps..at + 2 * bps].copy_from_slice(sample(h * v));
            out[at + 2 * bps..at + 3 * bps].copy_from_slice(sample(h * v + 1));
        }
    }
    out
}

struct ChunkJob<'a> {
    plane: usize,
    x0: usize,
    y0: usize,
    width: usize,
    rows: usize,
    sub: (usize, usize),
    chunk_w: usize,
    chunk_rows: usize,
    data: &'a [u8],
    /// The file ends inside the data.
    cut: bool,
}

fn chunk_job<'a>(
    g: &Geometry,
    c: &Chunks,
    codec: &Codec,
    bytes: &'a [u8],
    per_plane: usize,
    across: usize,
    index: usize,
) -> Result<ChunkJob<'a>> {
    let (cw, ch) = c.size;
    let (plane, k) = (index / per_plane, index % per_plane);
    let (tx, ty) = (k % across, k / across);
    let (x0, y0) = (tx * cw, ty * ch);
    let width = if c.tiled { cw } else { g.width };
    let rows = if c.tiled { ch } else { ch.min(g.height - y0) };
    let sub = codec.planar_subsampling.filter(|_| plane > 0).unwrap_or((1, 1));
    let (chunk_w, chunk_rows) = (width.div_ceil(sub.0), rows.div_ceil(sub.1));
    let offset = *c
        .offsets
        .get(index)
        .ok_or_else(|| corrupt("missing strip or tile offset"))? as usize;
    let count = match &c.counts {
        Some(counts) => *counts.get(index).ok_or_else(|| corrupt("missing strip or tile size"))? as usize,
        None => 0,
    };
    let count = if count == 0 && offset != 0 && !codec.options.strict {
        // some writers leave the size out; compressed data ends itself, so an upper bound is enough
        let raw = g.row_bytes(chunk_w) * chunk_rows;
        let bound = if codec.compression == UNCOMPRESSED {
            raw
        } else {
            raw.saturating_mul(2).saturating_add(MISSING_COUNT_SLACK)
        };
        bound.min(bytes.len().saturating_sub(offset))
    } else {
        count
    };
    let whole = offset.checked_add(count).and_then(|end| bytes.get(offset..end));
    let rest = || bytes.get(offset..).filter(|d| codec.options.partial && !d.is_empty());
    let data = whole
        .or_else(rest)
        .ok_or_else(|| corrupt("strip or tile outside the file").with_kind(crate::ErrorKind::Truncated))?;
    Ok(ChunkJob {
        plane,
        x0,
        y0,
        width,
        rows,
        sub,
        chunk_w,
        chunk_rows,
        data,
        cut: whole.is_none(),
    })
}

/// Where decoded chunks go: byte planes, or (16-bit unsigned chunky images) the final samples directly.
enum Sink<'a> {
    Planes(&'a mut [Vec<u8>]),
    Words(&'a mut [u16]),
}

fn place_chunk_words(g: &Geometry, job: &ChunkJob, raw: &[u8], dst: &mut [u16]) {
    let samples_per_row = g.width * g.per_chunk;
    let chunk_row_bytes = g.row_bytes(job.chunk_w);
    let keep = job.width.min(g.width - job.x0) * g.per_chunk;
    for row in 0..job.rows {
        let y = job.y0 + row;
        if y >= g.height {
            break;
        }
        let src = &raw[row * chunk_row_bytes..][..keep * 2];
        #[allow(clippy::suspicious_operation_groupings)]
        let out = &mut dst[y * samples_per_row + job.x0 * g.per_chunk..][..keep];
        for (d, s) in out.iter_mut().zip(src.as_chunks::<2>().0) {
            *d = if g.little {
                u16::from_le_bytes(*s)
            } else {
                u16::from_be_bytes(*s)
            };
        }
    }
}

fn place_chunk(g: &Geometry, job: &ChunkJob, raw: &[u8], dst: &mut [u8]) {
    let stride = g.row_bytes(g.width);
    let (sh, sv) = job.sub;
    let chunk_row_bytes = g.row_bytes(job.chunk_w);
    let keep_width = job.width.min(g.width - job.x0);
    for row in 0..job.rows {
        let y = job.y0 + row;
        if y >= g.height {
            break;
        }
        let src = &raw[(row / sv) * chunk_row_bytes..][..chunk_row_bytes];
        if (sh, sv) == (1, 1) {
            let keep = g.row_bytes(keep_width);
            let at = y * stride + (job.x0 * g.per_chunk * g.bits) / 8;
            dst[at..at + keep].copy_from_slice(&src[..keep]);
        } else {
            let bps = g.bits / 8;
            for x in 0..keep_width {
                let at = y * stride + (job.x0 + x) * bps;
                dst[at..at + bps].copy_from_slice(&src[(x / sh) * bps..][..bps]);
            }
        }
    }
}

/// Chunks are decompressed in batches (on up to `Decode::threads` threads) and placed in file order.
fn read_chunks(g: &Geometry, c: &Chunks, codec: &Codec, bytes: &[u8], sink: &mut Sink) -> Result<()> {
    let across = if c.tiled { g.width.div_ceil(c.size.0) } else { 1 };
    let down = g.height.div_ceil(c.size.1);
    let per_plane = across * down;
    let total = match sink {
        Sink::Planes(planes) => planes.len(),
        Sink::Words(_) => 1,
    } * per_plane;
    let batch = crate::threading::resolve(codec.options.threads).clamp(1, 16);
    let partial = codec.options.partial;
    let mut failed = 0;
    let mut damaged = false;
    let mut first_failed = usize::MAX;
    let mut first = 0;
    while first < total {
        let last = (first + batch).min(total);
        let mut jobs = Vec::with_capacity(last - first);
        for index in first..last {
            match chunk_job(g, c, codec, bytes, per_plane, across, index) {
                Ok(job) => jobs.push(job),
                Err(_) if partial => {
                    failed += 1;
                    first_failed = first_failed.min(index % per_plane / across * c.size.1);
                }
                Err(e) => return Err(e),
            }
        }
        let decode = |job: &ChunkJob| salvage::chunk(codec, c.ifd, g, job);
        let big_enough = jobs.iter().map(|j| j.data.len()).sum::<usize>() >= 1 << 16;
        let raws: Vec<Result<salvage::Chunk>> =
            crate::threading::map_parallel(&jobs, if big_enough { batch } else { 1 }, decode);
        for (job, raw) in jobs.iter().zip(raws) {
            match raw {
                Ok(chunk) => {
                    if let Some(valid) = chunk.damaged_after {
                        damaged = true;
                        // Every row can be there although the size of the data is wrong.
                        if valid < job.rows {
                            first_failed = first_failed.min(job.y0 + valid);
                        }
                    }
                    match sink {
                        Sink::Planes(planes) => place_chunk(g, job, &chunk.raw, &mut planes[job.plane]),
                        Sink::Words(words) => place_chunk_words(g, job, &chunk.raw, words),
                    }
                }
                Err(_) if partial => {
                    failed += 1;
                    first_failed = first_failed.min(job.y0);
                }
                Err(e) => return Err(e),
            }
        }
        first = last;
    }
    if failed > 0 && failed == total {
        return Err(corrupt("no strip or tile could be decoded"));
    }
    if failed > 0 || damaged {
        let valid_rows = first_failed.min(g.height);
        crate::report::record_rows(valid_rows, g.height);
    }
    Ok(())
}

fn half_to_f64(h: u16) -> f64 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let (exp, frac) = ((h >> 10) & 31, f64::from(h & 0x3FF));
    match exp {
        0 => sign * frac * (-24f64).exp2(),
        31 => {
            if frac == 0.0 {
                sign * f64::INFINITY
            } else {
                f64::NAN
            }
        }
        _ => f64::from_bits(
            (u64::from(h & 0x8000) << 48) | ((u64::from(exp) + 1008) << 52) | (u64::from(h & 0x3FF) << 42),
        ),
    }
}

enum Buf {
    U8(Vec<u8>),
    U16(Vec<u16>),
}

fn raw_sample(g: &Geometry, planes: &[Vec<u8>], stride: usize, x: usize, y: usize, c: usize) -> u64 {
    let (bits, spp) = (g.bits, g.spp);
    let (plane, index) = if planes.len() == 1 { (0, x * spp + c) } else { (c, x) };
    let row = &planes[plane][y * stride..(y + 1) * stride];
    match bits {
        16 => {
            let b = [row[index * 2], row[index * 2 + 1]];
            u64::from(if g.little {
                u16::from_le_bytes(b)
            } else {
                u16::from_be_bytes(b)
            })
        }
        32 => {
            let b = [
                row[index * 4],
                row[index * 4 + 1],
                row[index * 4 + 2],
                row[index * 4 + 3],
            ];
            u64::from(if g.little {
                u32::from_le_bytes(b)
            } else {
                u32::from_be_bytes(b)
            })
        }
        24 => {
            let b = &row[index * 3..index * 3 + 3];
            let [x, y, z] = if g.little {
                [b[2], b[1], b[0]]
            } else {
                [b[0], b[1], b[2]]
            };
            u64::from(u32::from_be_bytes([0, x, y, z]))
        }
        64 => {
            let mut b = [0u8; 8];
            b.copy_from_slice(&row[index * 8..index * 8 + 8]);
            if g.little {
                u64::from_le_bytes(b)
            } else {
                u64::from_be_bytes(b)
            }
        }
        n => {
            let bit = index * n;
            let mut v = 0u32;
            for i in 0..3 {
                v = (v << 8) | u32::from(row.get(bit / 8 + i).copied().unwrap_or(0));
            }
            u64::from((v >> (24 - (bit & 7) - n)) & ((1 << n) - 1))
        }
    }
}

fn float_value(bits: usize, raw: u64) -> f64 {
    match bits {
        16 => half_to_f64(raw as u16),
        32 => f64::from(f32::from_bits(raw as u32)),
        _ => f64::from_bits(raw),
    }
}

/// Floating point samples as they are stored (gray, gray+alpha, RGB, RGBA); `WhiteIsZero` is inverted as 1 - v.
fn gather_float(g: &Geometry, planes: &[Vec<u8>], invert: bool) -> Vec<f32> {
    let (w, h, spp) = (g.width, g.height, g.spp);
    let stride = g.row_bytes(w);
    let color_channels = if spp == 2 || spp == 4 { spp - 1 } else { spp };
    let mut out = Vec::with_capacity(w * h * spp);
    for y in 0..h {
        for x in 0..w {
            for c in 0..spp {
                let v = float_value(g.bits, raw_sample(g, planes, stride, x, y, c)) as f32;
                out.push(if invert && c < color_channels { 1.0 - v } else { v });
            }
        }
    }
    out
}

/// Interleaved samples of every pixel; `bits` is the depth of the values (floats and 32-bit integers become 16).
fn convert_row<const N: usize>(
    row: &[u8],
    dst: &mut [u16],
    little: bool,
    from_le: impl Fn([u8; N]) -> u64,
    from_be: impl Fn([u8; N]) -> u64,
    convert: &impl Fn(u64) -> u16,
) {
    let src = row.as_chunks::<N>().0;
    if little {
        for (d, s) in dst.iter_mut().zip(src) {
            *d = convert(from_le(*s));
        }
    } else {
        for (d, s) in dst.iter_mut().zip(src) {
            *d = convert(from_be(*s));
        }
    }
}

/// Unsigned 1, 2 or 4-bit interleaved samples, most significant bits first, one byte each; a byte of the plane at a
/// time instead of `raw_sample` per sample (a 2400x3180 bilevel page: about 3 times faster).
fn unpack_chunky(g: &Geometry, plane: &[u8], stride: usize) -> Vec<u8> {
    let (bits, row_len) = (g.bits, g.width * g.spp);
    let (per_byte, mask) = (8 / bits, (1u8 << bits) - 1);
    let mut out = vec![0u8; row_len * g.height];
    if bits == 1 {
        let table: [[u8; 8]; 256] = core::array::from_fn(|byte| core::array::from_fn(|k| (byte >> (7 - k)) as u8 & 1));
        for (dst, row) in out.chunks_exact_mut(row_len).zip(plane.chunks(stride)) {
            let (whole, rest) = dst.as_chunks_mut::<8>();
            for (samples, &byte) in whole.iter_mut().zip(row) {
                *samples = table[usize::from(byte)];
            }
            if let Some(&byte) = row.get(whole.len()) {
                rest.copy_from_slice(&table[usize::from(byte)][..rest.len()]);
            }
        }
        return out;
    }
    for (dst, row) in out.chunks_exact_mut(row_len).zip(plane.chunks(stride)) {
        for (samples, &byte) in dst.chunks_mut(per_byte).zip(row) {
            for (k, sample) in samples.iter_mut().enumerate() {
                *sample = (byte >> (8 - bits * (k + 1))) & mask;
            }
        }
    }
    out
}

fn gather(g: &Geometry, planes: &[Vec<u8>]) -> Result<(Buf, u8)> {
    let (w, h, spp) = (g.width, g.height, g.spp);
    let stride = g.row_bytes(w);
    if g.bits == 8 && g.format != 3 {
        let signed = g.format == 2;
        let mut out = vec![0u8; w * h * spp];
        if planes.len() == 1 {
            for y in 0..h {
                out[y * w * spp..(y + 1) * w * spp].copy_from_slice(&planes[0][y * stride..y * stride + w * spp]);
            }
        } else {
            for (c, plane) in planes.iter().enumerate() {
                for y in 0..h {
                    for x in 0..w {
                        out[(y * w + x) * spp + c] = plane[y * stride + x];
                    }
                }
            }
        }
        if signed {
            for v in &mut out {
                *v ^= 0x80;
            }
        }
        return Ok((Buf::U8(out), 8));
    }
    if matches!(g.bits, 1 | 2 | 4) && g.format == 1 && planes.len() == 1 {
        return Ok((Buf::U8(unpack_chunky(g, &planes[0], stride)), g.bits as u8));
    }
    let (float, bits) = (g.format == 3, g.bits);
    if float && !matches!(bits, 16 | 32 | 64) {
        return Err(Error::unsupported(CODEC, format!("{bits}-bit floating point")));
    }
    if g.format > 3 || (g.format == 0) {
        return Err(Error::unsupported(CODEC, "sample format"));
    }
    if !float && bits > 16 && !matches!(bits, 24 | 32 | 64) {
        return Err(Error::unsupported(CODEC, format!("{bits}-bit samples")));
    }
    let out_bits = if float || bits > 16 { 16 } else { bits as u8 };
    let mut out = vec![0u16; w * h * spp];
    if bits == 16 && g.format == 1 && planes.len() == 1 {
        for (y, dst) in out.chunks_exact_mut(w * spp).enumerate() {
            let src = &planes[0][y * stride..y * stride + w * spp * 2];
            for (d, s) in dst.iter_mut().zip(src.as_chunks::<2>().0) {
                *d = if g.little {
                    u16::from_le_bytes(*s)
                } else {
                    u16::from_be_bytes(*s)
                };
            }
        }
        return Ok((Buf::U16(out), 16));
    }
    let convert = |raw: u64| -> u16 {
        if float {
            unit_to_u16(float_value(bits, raw))
        } else if g.format == 2 {
            ((raw ^ (1 << (bits - 1))) >> (bits.saturating_sub(16))) as u16
        } else {
            (raw >> bits.saturating_sub(16)) as u16
        }
    };
    if planes.len() == 1 && matches!(bits, 16 | 32 | 64) {
        for (y, dst) in out.chunks_exact_mut(w * spp).enumerate() {
            let row = &planes[0][y * stride..];
            match bits {
                16 => convert_row::<2>(
                    row,
                    dst,
                    g.little,
                    |b| u64::from(u16::from_le_bytes(b)),
                    |b| u64::from(u16::from_be_bytes(b)),
                    &convert,
                ),
                32 => convert_row::<4>(
                    row,
                    dst,
                    g.little,
                    |b| u64::from(u32::from_le_bytes(b)),
                    |b| u64::from(u32::from_be_bytes(b)),
                    &convert,
                ),
                _ => convert_row::<8>(row, dst, g.little, u64::from_le_bytes, u64::from_be_bytes, &convert),
            }
        }
    } else {
        for y in 0..h {
            for x in 0..w {
                for c in 0..spp {
                    out[(y * w + x) * spp + c] = convert(raw_sample(g, planes, stride, x, y, c));
                }
            }
        }
    }
    if out_bits <= 8 {
        return Ok((Buf::U8(out.into_iter().map(|v| v as u8).collect()), out_bits));
    }
    Ok((Buf::U16(out), out_bits))
}

fn expand_palette(buf: &Buf, map: &[u64], bits: u8, w: usize, h: usize) -> Result<Image> {
    let n = map.len() / 3;
    if n == 0 || bits > 16 {
        return Err(corrupt("bad colour map"));
    }
    // old writers store 8-bit entries, libtiff tells them by their size too
    let shift = if map.iter().all(|&v| v <= 0xFF) { 0 } else { 8 };
    let indices = match buf {
        Buf::U8(_) => 1usize << u8::BITS,
        Buf::U16(_) => 1 << u16::BITS,
    };
    // indices past the end of the map take its last colour
    let table: Vec<[u8; 3]> = (0..indices)
        .map(|i| i.min(n - 1))
        .map(|i| [map[i], map[n + i], map[2 * n + i]].map(|v| (v >> shift) as u8))
        .collect();
    let gray = (0..n).all(|i| map[i] == map[n + i] && map[i] == map[2 * n + i]);
    let (color, samples) = match (gray, buf) {
        (true, Buf::U8(v)) => (ColorType::Gray, look_up(v, |i| [table[i][0]])),
        (true, Buf::U16(v)) => (ColorType::Gray, look_up(v, |i| [table[i][0]])),
        (false, Buf::U8(v)) => (ColorType::Rgb, look_up(v, |i| table[i])),
        (false, Buf::U16(v)) => (ColorType::Rgb, look_up(v, |i| table[i])),
    };
    Image::from_u8(w as u32, h as u32, color, samples)
}

fn look_up<const N: usize, T: Copy + Into<usize>>(indices: &[T], color: impl Fn(usize) -> [u8; N]) -> Vec<u8> {
    let mut out = vec![0; indices.len() * N];
    for (slot, &index) in out.as_chunks_mut::<N>().0.iter_mut().zip(indices) {
        *slot = color(index.into());
    }
    out
}

fn finish(
    buf: Buf,
    bits: u8,
    spp: usize,
    photometric: u64,
    ifd: &Ifd,
    size: (usize, usize),
    to_srgb: Option<crate::RenderingIntent>,
) -> Result<Image> {
    let (w, h) = size;
    let (w32, h32) = (w as u32, h as u32);
    let base = match photometric {
        0 | 1 => 1,
        2 => 3,
        _ => 0,
    };
    if base > 0 && spp > base + 1 {
        let alpha = ifd
            .ints(338)
            .and_then(|e| e.first().copied())
            .is_some_and(|e| e == 1 || e == 2);
        let keep = base + usize::from(alpha);
        let reduced = match &buf {
            Buf::U8(v) => Buf::U8(strip_extra(v, spp, keep)),
            Buf::U16(v) => Buf::U16(strip_extra(v, spp, keep)),
        };
        return finish(reduced, bits, keep, photometric, ifd, size, to_srgb);
    }
    let color = match (photometric, spp) {
        (0 | 1, 1) => ColorType::Gray,
        (0 | 1, 2) => ColorType::GrayAlpha,
        (6, 3) => {
            let coding = colour::YcbcrCoding::from_ifd(ifd);
            return match buf {
                Buf::U8(v) if bits == 8 => Image::from_u8(
                    w32,
                    h32,
                    ColorType::Rgb,
                    colour::ycbcr_to_rgb(&v, 128.0, 255.0, &coding),
                ),
                Buf::U16(v) if bits == 16 => Image::from_u16(
                    w32,
                    h32,
                    16,
                    ColorType::Rgb,
                    colour::ycbcr_to_rgb(&v, 32768.0, 65535.0, &coding),
                ),
                _ => Err(Error::unsupported(CODEC, format!("{bits}-bit YCbCr"))),
            };
        }
        (2, 3) => ColorType::Rgb,
        (2, 4) => ColorType::Rgba,
        (3, 1) => {
            let map = ifd.ints(320).ok_or_else(|| corrupt("palette without a colour map"))?;
            return expand_palette(&buf, &map, bits, w, h);
        }
        (5, 4 | 5) => {
            let with_alpha = spp == 5 && ifd.ints(338).and_then(|e| e.first().copied()) == Some(2);
            let color = if with_alpha { ColorType::Rgba } else { ColorType::Rgb };
            if let Some(intent) = to_srgb
                && let Some(image) = cmyk_with_profile(&buf, bits, ifd, size, (spp, with_alpha), intent)
            {
                return Ok(image);
            }
            let max = (1u32 << bits) - 1;
            let pixels = match buf {
                Buf::U8(v) => {
                    let rgb = cmyk_to_rgb(&strip_extra(&v, spp, 4), max);
                    Pixels::U8(if with_alpha { append_alpha(&rgb, &v, spp) } else { rgb })
                }
                Buf::U16(v) => {
                    let rgb = cmyk_to_rgb(&strip_extra(&v, spp, 4), max);
                    Pixels::U16(if with_alpha { append_alpha(&rgb, &v, spp) } else { rgb })
                }
            };
            return Image::new(w32, h32, bits, color, pixels);
        }
        (8, 3) => {
            return match buf {
                Buf::U8(v) if bits == 8 => Image::from_u8(w32, h32, ColorType::Rgb, lab_to_srgb(&v)),
                Buf::U16(v) if bits == 16 => Image::from_u16(w32, h32, 16, ColorType::Rgb, lab_to_srgb(&v)),
                _ => Err(Error::unsupported(CODEC, format!("{bits}-bit CIELab"))),
            };
        }
        _ => {
            return Err(Error::unsupported(
                CODEC,
                format!("photometric {photometric} with {spp} samples"),
            ));
        }
    };
    let invert = photometric == 0;
    let max = (1u32 << bits) - 1;
    let color_channels = color.channels() - usize::from(color.has_alpha());
    let associated = color.has_alpha() && ifd.ints(338).and_then(|e| e.first().copied()) == Some(1);
    match buf {
        Buf::U8(mut v) => {
            if invert {
                for px in v.chunks_exact_mut(spp) {
                    for s in &mut px[..color_channels] {
                        *s = (max as u8) - *s;
                    }
                }
            }
            if associated {
                unassociate(&mut v, spp, max);
            }
            Image::new(w32, h32, bits, color, Pixels::U8(v))
        }
        Buf::U16(mut v) => {
            if invert {
                for px in v.chunks_exact_mut(spp) {
                    for s in &mut px[..color_channels] {
                        *s = (max as u16) - *s;
                    }
                }
            }
            if associated {
                unassociate(&mut v, spp, max);
            }
            Image::new(w32, h32, bits, color, Pixels::U16(v))
        }
    }
}

/// Divides the colour samples of premultiplied pixels (`ExtraSamples` 1) by their alpha; `max` is the sample maximum.
fn unassociate<T: Copy + Into<u32> + TryFrom<u32>>(samples: &mut [T], spp: usize, max: u32) {
    for px in samples.chunks_exact_mut(spp) {
        let alpha: u32 = px[spp - 1].into();
        if alpha == 0 || alpha >= max {
            continue;
        }
        for s in &mut px[..spp - 1] {
            let v: u32 = (*s).into();
            let straight =
                ((u64::from(v) * u64::from(max) + u64::from(alpha) / 2) / u64::from(alpha)).min(u64::from(max));
            if let Ok(t) = T::try_from(straight as u32) {
                *s = t;
            }
        }
    }
}

/// RGB triplets followed by the sample at index 4 of every `spp`-sample source pixel.
fn append_alpha<T: Copy>(rgb: &[T], source: &[T], spp: usize) -> Vec<T> {
    let mut out = Vec::with_capacity(rgb.len() / 3 * 4);
    for (px, src) in rgb.as_chunks::<3>().0.iter().zip(source.chunks_exact(spp)) {
        out.extend_from_slice(px);
        out.push(src[4]);
    }
    out
}

/// The CMYK samples (`spp` per pixel, the fifth one alpha if `with_alpha`) converted through the CMYK ICC profile of the directory (tag 34675), `None` without a usable one.
fn cmyk_with_profile(
    buf: &Buf,
    bits: u8,
    ifd: &Ifd,
    (w, h): (usize, usize),
    (spp, with_alpha): (usize, bool),
    intent: crate::RenderingIntent,
) -> Option<Image> {
    let icc = ifd.bytes(TAG_ICC_PROFILE)?;
    let samples: Vec<u16> = match buf {
        Buf::U8(v) => v.iter().map(|&s| u16::from(s)).collect(),
        Buf::U16(v) => v.clone(),
    };
    let (w, h) = (w as u32, h as u32);
    let inks = strip_extra(&samples, spp, 4);
    let image = crate::cmyk_to_srgb_with(w, h, bits, &inks, icc, intent).ok()?;
    if !with_alpha {
        return Some(image);
    }
    let rgba = append_alpha(&image.samples_u16(), &samples, spp);
    Image::from_samples(w, h, bits, ColorType::Rgba, rgba).ok()
}

fn strip_extra<T: Copy>(v: &[T], spp: usize, keep: usize) -> Vec<T> {
    if spp == keep {
        return v.to_vec();
    }
    v.chunks_exact(spp).flat_map(|p| p[..keep].iter().copied()).collect()
}

enum Decoded {
    Image(Image),
    Float(FloatImage),
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    match decode_inner(bytes, options, false)? {
        Decoded::Image(image) => Ok(image),
        Decoded::Float(f) => f.to_image(16),
    }
}

/// Floating point samples are returned unclamped; every other layout is the integer decode divided by its maximum.
pub(crate) fn decode_float(bytes: &[u8], options: &DecodeOptions) -> Result<FloatImage> {
    match decode_inner(bytes, options, true)? {
        Decoded::Image(image) => Ok(FloatImage::from_image(&image)),
        Decoded::Float(f) => Ok(f),
    }
}

/// Every directory of the file as an image, with a limit on the total size like the other animations.
pub(crate) fn decode_pages(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<Image>> {
    let mut images = Vec::new();
    let mut seen = crate::collections::HashSet::new();
    let partial = options.partial;
    let mut ifd = Ifd::parse_with(bytes, None, partial)?;
    seen.insert(ifd.at);
    let mut total = 0u64;
    loop {
        let decoded = match decode_ifd(&ifd, bytes, options, false) {
            Ok(decoded) => decoded,
            Err(_) if partial && !images.is_empty() => break,
            Err(e) => return Err(e),
        };
        let image = match decoded {
            Decoded::Image(image) => image,
            Decoded::Float(f) => f.to_image(16)?,
        };
        total += image.width() as u64
            * image.height() as u64
            * image.channels() as u64
            * (u64::from(image.bits()).div_ceil(8));
        if total > options.limits.max_bytes {
            return Err(Error::LimitExceeded {
                what: "TIFF page bytes",
                value: total,
                limit: options.limits.max_bytes,
            });
        }
        let orientation = ifd
            .int(TAG_ORIENTATION)
            .filter(|_| options.orient)
            .and_then(|value| crate::ops::Orientation::from_exif(u16::try_from(value).ok()?));
        let icc = ifd.bytes(TAG_ICC_PROFILE).filter(|_| options.to_srgb);
        images.push(crate::decode::finish(image, orientation, icc, options.intent));
        if ifd.next == 0 || !seen.insert(ifd.next) {
            break;
        }
        let linked = Ifd::parse_with(bytes, Some(ifd.next), partial)
            .ok()
            .filter(|next| !partial || (next.has(256) && next.has(257)));
        ifd = match linked.or_else(|| partial.then(|| ifd.scan_next(&seen)).flatten()) {
            Some(next) => next,
            None => break,
        };
        seen.insert(ifd.at);
    }
    Ok(images)
}

/// The JPEG file an old-style JPEG picture is stored as, `None` when it is cut into chunks instead.
fn old_jpeg_stream<'a>(ifd: &Ifd, bytes: &'a [u8]) -> Option<Result<&'a [u8]>> {
    let start = usize::try_from(ifd.int(513)?).ok()?;
    let end = match ifd.int(514).and_then(|v| usize::try_from(v).ok()) {
        Some(len) => start.checked_add(len).ok_or_else(|| corrupt("bad JPEG length")),
        None => Ok(bytes.len()),
    };
    Some(end.and_then(|end| {
        bytes
            .get(start..end.min(bytes.len()))
            .filter(|s| s.starts_with(&[0xFF, 0xD8]))
            .ok_or_else(|| Error::unsupported(CODEC, "old-style JPEG without an interchange stream"))
    }))
}

/// Old-style JPEG (compression 6): `JPEGInterchangeFormat` points at one complete JPEG stream of the whole image, or
/// the tables tags (519 to 521) and the strips or tiles hold the parts of a baseline stream per chunk.
fn old_style_jpeg(ifd: &Ifd, bytes: &[u8], options: &DecodeOptions, size: (usize, usize)) -> Result<Decoded> {
    let Some(stream) = old_jpeg_stream(ifd, bytes) else {
        return old_style_jpeg_chunks(ifd, bytes, options, size);
    };
    let stream = stream?;
    #[cfg(feature = "jpeg")]
    {
        let (image, _) = crate::codecs::jpeg::decode(
            stream,
            &DecodeOptions {
                scale: crate::Scale::Full,
                limits: options.limits,
                threads: options.threads,
                partial: false,
                ..Default::default()
            },
        )?;
        if (image.width() as usize, image.height() as usize) != size {
            return Err(corrupt("JPEG stream does not match the TIFF size"));
        }
        Ok(Decoded::Image(image))
    }
    #[cfg(not(feature = "jpeg"))]
    {
        let _ = (stream, options, size);
        Err(Error::unsupported(CODEC, "old-style JPEG needs the jpeg feature"))
    }
}

/// SOI, tables, SOF0 of a `width` x `height` chunk and SOS of an old-style JPEG file without an interchange stream;
/// component `i` uses quantization and Huffman table `i` of the TIFF tags.
#[cfg(feature = "jpeg")]
fn old_style_jpeg_header(ifd: &Ifd, bytes: &[u8], width: usize, height: usize) -> Result<Vec<u8>> {
    let bad = || corrupt("old-style JPEG tables");
    if ifd.int_or(512, 1) != 1 {
        return Err(Error::unsupported(CODEC, "old-style lossless JPEG"));
    }
    let components = usize::try_from(ifd.int_or(277, 1)).map_err(|_| bad())?;
    let offsets = |tag| {
        ifd.ints(tag)
            .filter(|v| v.len() == components)
            .ok_or_else(|| corrupt("old-style JPEG without tables"))
    };
    let (q, dc, ac) = (offsets(519)?, offsets(520)?, offsets(521)?);
    if !matches!(components, 1 | 3) {
        return Err(Error::unsupported(
            CODEC,
            "old-style JPEG with other than 1 or 3 components",
        ));
    }
    let mut out = vec![0xFF, 0xD8];
    let mut segment = |marker: u8, body: &[u8]| -> Result<()> {
        let len = u16::try_from(body.len() + 2).map_err(|_| bad())?;
        out.extend_from_slice(&[0xFF, marker]);
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(body);
        Ok(())
    };
    let at = |offset: u64, len: usize| {
        usize::try_from(offset)
            .ok()
            .and_then(|start| bytes.get(start..start.checked_add(len)?))
            .ok_or_else(bad)
    };
    let huffman = |offset: u64| -> Result<&[u8]> {
        let counts = at(offset, 16)?;
        at(offset, 16 + counts.iter().map(|&c| usize::from(c)).sum::<usize>())
    };
    for (id, &offset) in q.iter().enumerate() {
        segment(0xDB, &[&[id as u8][..], at(offset, 64)?].concat())?;
    }
    for (id, (&d, &a)) in dc.iter().zip(&ac).enumerate() {
        segment(0xC4, &[&[id as u8][..], huffman(d)?].concat())?;
        segment(0xC4, &[&[0x10 | id as u8][..], huffman(a)?].concat())?;
    }
    let restart = ifd.int_or(515, 0);
    if restart > 0 {
        segment(0xDD, &u16::try_from(restart).map_err(|_| bad())?.to_be_bytes())?;
    }
    let luma_sampling = if components == 3 && ifd.int_or(262, 6) == 6 {
        let sub = ifd.ints(530).unwrap_or_else(|| vec![2, 2]);
        match sub.as_slice() {
            [h @ (1 | 2 | 4), v @ (1 | 2 | 4)] => (*h as u8) << 4 | *v as u8,
            _ => return Err(corrupt("bad YCbCr subsampling")),
        }
    } else {
        0x11
    };
    let (w16, h16) = (
        u16::try_from(width).map_err(|_| bad())?,
        u16::try_from(height).map_err(|_| bad())?,
    );
    let mut sof = vec![8];
    sof.extend_from_slice(&h16.to_be_bytes());
    sof.extend_from_slice(&w16.to_be_bytes());
    sof.push(components as u8);
    let mut sos = vec![components as u8];
    for id in 0..components as u8 {
        sof.extend_from_slice(&[id + 1, if id == 0 { luma_sampling } else { 0x11 }, id]);
        sos.extend_from_slice(&[id + 1, id << 4 | id]);
    }
    sos.extend_from_slice(&[0, 63, 0]);
    segment(0xC0, &sof)?;
    segment(0xDA, &sos)?;
    Ok(out)
}

/// Old-style JPEG strips or tiles, each a baseline scan of its own behind the tables of the TIFF tags.
fn old_style_jpeg_chunks(
    ifd: &Ifd,
    bytes: &[u8],
    options: &DecodeOptions,
    (width, height): (usize, usize),
) -> Result<Decoded> {
    #[cfg(feature = "jpeg")]
    {
        let tiled = ifd.int(322).is_some();
        let (chunk_w, chunk_h) = if tiled {
            let tile = |tag| ifd.int(tag).and_then(|v| usize::try_from(v).ok()).filter(|&v| v > 0);
            (
                tile(322).ok_or_else(|| corrupt("bad tile width"))?,
                tile(323).ok_or_else(|| corrupt("bad tile length"))?,
            )
        } else {
            let rows = usize::try_from(ifd.int_or(278, height as u64))
                .unwrap_or(height)
                .clamp(1, height.max(1));
            (width, rows)
        };
        let (offsets, counts) = if tiled && ifd.ints(324).is_some() {
            (324, 325)
        } else {
            (273, 279)
        };
        let offsets = ifd.ints(offsets).ok_or_else(|| corrupt("no strip or tile offsets"))?;
        let counts = ifd
            .ints(counts)
            .ok_or_else(|| corrupt("no strip or tile byte counts"))?;
        let across = width.div_ceil(chunk_w);
        let channels = if ifd.int_or(277, 1) == 3 { 3 } else { 1 };
        let mut pixels = vec![0u8; width * height * channels];
        for (index, (&offset, &count)) in offsets.iter().zip(&counts).enumerate() {
            let (x0, y0) = ((index % across) * chunk_w, (index / across) * chunk_h);
            if y0 >= height {
                break;
            }
            let rows = if tiled { chunk_h } else { chunk_h.min(height - y0) };
            let data = usize::try_from(offset)
                .ok()
                .zip(usize::try_from(count).ok())
                .and_then(|(start, len)| bytes.get(start..start.checked_add(len)?))
                .ok_or_else(|| {
                    corrupt("old-style JPEG chunk outside the file").with_kind(crate::ErrorKind::Truncated)
                })?;
            let mut stream = old_style_jpeg_header(ifd, bytes, chunk_w, rows)?;
            stream.extend_from_slice(data);
            stream.extend_from_slice(&[0xFF, 0xD9]);
            let (image, _) = crate::codecs::jpeg::decode(
                &stream,
                &DecodeOptions {
                    scale: crate::Scale::Full,
                    limits: options.limits,
                    threads: 1,
                    partial: false,
                    ..Default::default()
                },
            )?;
            let samples = image
                .as_u8()
                .ok_or_else(|| corrupt("old-style JPEG chunk is not 8-bit"))?;
            if image.color().channels() != channels {
                return Err(corrupt("old-style JPEG chunk has other components"));
            }
            let copy_w = chunk_w.min(width - x0) * channels;
            for y in 0..rows.min(height - y0) {
                let src = y * chunk_w * channels;
                let dst = ((y0 + y) * width + x0) * channels;
                pixels[dst..dst + copy_w].copy_from_slice(&samples[src..src + copy_w]);
            }
        }
        let coding = colour::YcbcrCoding::from_ifd(ifd);
        if channels == 3
            && ifd.int_or(262, 6) == 6
            && coding.reference.is_some_and(|r| {
                r.iter()
                    .zip([0.0, 255.0, 128.0, 255.0, 128.0, 255.0])
                    .any(|(a, b)| (a - b).abs() > 1e-9)
            })
        {
            // libtiff rescales the decoded YCbCr by ReferenceBlackWhite; the JPEG decoder gave full-range RGB
            let ycc: Vec<u8> = pixels
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|&[r, g, b]| {
                    let (r, g, b) = (f64::from(r), f64::from(g), f64::from(b));
                    let y = 0.299 * r + 0.587 * g + 0.114 * b;
                    let cb = (b - y) / 1.772 + 128.0;
                    let cr = (r - y) / 1.402 + 128.0;
                    [y, cb, cr].map(|v| v.round().clamp(0.0, 255.0) as u8)
                })
                .collect();
            pixels = colour::ycbcr_to_rgb(&ycc, 128.0, 255.0, &coding);
        }
        let color = if channels == 3 { ColorType::Rgb } else { ColorType::Gray };
        Ok(Decoded::Image(Image::from_u8(
            width as u32,
            height as u32,
            color,
            pixels,
        )?))
    }
    #[cfg(not(feature = "jpeg"))]
    {
        let _ = (ifd, bytes, options, width, height);
        Err(Error::unsupported(CODEC, "old-style JPEG needs the jpeg feature"))
    }
}

fn decode_inner(bytes: &[u8], options: &DecodeOptions, want_float: bool) -> Result<Decoded> {
    decode_ifd(
        &Ifd::parse_with(bytes, None, options.partial)?,
        bytes,
        options,
        want_float,
    )
}

fn decode_ifd(ifd: &Ifd, bytes: &[u8], options: &DecodeOptions, want_float: bool) -> Result<Decoded> {
    let dim = |tag| {
        ifd.int(tag)
            .and_then(|v| u32::try_from(v).ok())
            .filter(|&v| v > 0)
            .map(|v| v as usize)
            .ok_or_else(|| corrupt("missing image size"))
    };
    let (width, height) = (dim(256)?, dim(257)?);
    let spp = usize::try_from(ifd.int_or(277, 1)).map_err(|_| corrupt("bad samples per pixel"))?;
    if spp == 0 || spp > 16 {
        return Err(Error::unsupported(CODEC, format!("{spp} samples per pixel")));
    }
    let bits_list = ifd.ints(258).unwrap_or_else(|| vec![1]);
    let bits = *bits_list.first().ok_or_else(|| corrupt("no bits per sample"))? as usize;
    if bits_list.iter().any(|&b| b as usize != bits) || bits == 0 || bits > 64 {
        return Err(Error::unsupported(CODEC, "samples of different sizes"));
    }
    let planar = ifd.int_or(284, 1) == 2;
    let compression = ifd.int_or(259, 1);
    let mut photometric = ifd.int_or(262, 1);
    let jpeg_rgb = compression == 7 && photometric == 2 && !planar;
    if compression == 7 && photometric == 6 && !planar {
        photometric = 2;
    }
    if compression == 6 {
        options.limits.check(width as u32, height as u32, 3, 1)?;
        return old_style_jpeg(ifd, bytes, options, (width, height));
    }
    if matches!(compression, 34676 | 34677) {
        options.limits.check(width as u32, height as u32, 3, 4)?;
        return sgilog::decode(ifd, bytes, (width, height), photometric).map(Decoded::Float);
    }
    let mut subsampling = (1, 1);
    let mut planar_subsampling = None;
    if photometric == 6 {
        let factors = ifd.ints(530).unwrap_or_else(|| vec![2, 2]);
        if factors != [1, 1] {
            let ok = |f: u64| matches!(f, 1 | 2 | 4);
            let planar_ok = !planar || !matches!(compression, 2..=4);
            if factors.len() != 2
                || !factors.iter().all(|&f| ok(f))
                || !matches!(bits, 8 | 16)
                || spp != 3
                || !planar_ok
            {
                return Err(Error::unsupported(CODEC, "this subsampled YCbCr layout without JPEG"));
            }
            if planar {
                planar_subsampling = Some((factors[0] as usize, factors[1] as usize));
            } else {
                subsampling = (factors[0] as usize, factors[1] as usize);
            }
        }
    }
    let geometry = Geometry {
        width,
        height,
        spp,
        per_chunk: if planar { 1 } else { spp },
        bits,
        format: ifd.int_or(339, 1),
        little: ifd.little,
    };
    let out_channels = if photometric == 5 { 3 } else { spp.min(4) };
    options
        .limits
        .check(width as u32, height as u32, out_channels, 2)
        .and_then(|()| options.limits.check(width as u32, height as u32, spp, bits.div_ceil(8)))?;
    let planes_count = if planar { spp } else { 1 };
    let tiled = ifd.has(322);
    let size = if tiled {
        let (tw, th) = (ifd.int_or(322, 0) as usize, ifd.int_or(323, 0) as usize);
        if tw == 0 || th == 0 || tw % 16 != 0 && !matches!(bits, 8 | 16 | 32 | 64) {
            return Err(corrupt("bad tile size"));
        }
        if (tw as u64)
            .saturating_mul(th as u64)
            .saturating_mul((spp * bits.div_ceil(8)) as u64)
            > options.limits.max_bytes
        {
            return Err(Error::LimitExceeded {
                what: "tile bytes",
                value: (tw as u64).saturating_mul(th as u64),
                limit: options.limits.max_bytes,
            });
        }
        (tw, th)
    } else {
        let rps = ifd.int_or(278, height as u64).min(height as u64) as usize;
        if rps == 0 {
            return Err(corrupt("zero rows per strip"));
        }
        (width, rps)
    };
    if let Some((sh, sv)) = planar_subsampling
        && (size.0 % sh != 0 || size.1 % sv != 0 && (tiled || size.1 < height))
    {
        return Err(
            corrupt("chunk size is not a multiple of the chroma subsampling").with_kind(crate::ErrorKind::BadHeader)
        );
    }
    // Early tiled writers (libtiff's own quad-tile.tif and cramps-tile.tif) kept the tile offsets in the strip tags
    let (offsets, counts) = if tiled && ifd.ints(324).is_some() {
        (324, 325)
    } else {
        (273, 279)
    };
    let chunks = Chunks {
        offsets: ifd.ints(offsets).ok_or_else(|| corrupt("no strip or tile offsets"))?,
        counts: ifd.ints(counts),
        size,
        tiled,
        ifd,
    };
    let codec = Codec {
        compression,
        subsampling,
        planar_subsampling,
        predictor: ifd.int_or(317, 1),
        reverse_bits: ifd.int_or(266, 1) == 2,
        t4_options: ifd.int_or(292, 0),
        jpeg_rgb,
        options: *options,
    };
    let stride = geometry.row_bytes(width);
    if planes_count == 1 && codec.planar_subsampling.is_none() && geometry.format == 1 && geometry.bits == 16 {
        let mut words = vec![0u16; width * height * spp];
        read_chunks(&geometry, &chunks, &codec, bytes, &mut Sink::Words(&mut words))?;
        return finish(
            Buf::U16(words),
            16,
            spp,
            photometric,
            ifd,
            (width, height),
            options.to_srgb.then_some(options.intent),
        )
        .map(Decoded::Image);
    }
    let mut planes = vec![vec![0u8; stride * height]; planes_count];
    read_chunks(&geometry, &chunks, &codec, bytes, &mut Sink::Planes(&mut planes))?;
    if planes_count == 1 && geometry.bits == 8 && geometry.format == 1 && stride == width * spp {
        let plane = planes.swap_remove(0);
        return finish(
            Buf::U8(plane),
            8,
            spp,
            photometric,
            ifd,
            (width, height),
            options.to_srgb.then_some(options.intent),
        )
        .map(Decoded::Image);
    }
    if want_float && geometry.format == 3 && (0..=2).contains(&photometric) {
        let color = match (photometric, spp) {
            (0 | 1, 1) => Some(ColorType::Gray),
            (0 | 1, 2) => Some(ColorType::GrayAlpha),
            (2, 3) => Some(ColorType::Rgb),
            (2, 4) => Some(ColorType::Rgba),
            _ => None,
        };
        if let (Some(color), true) = (color, matches!(bits, 16 | 32 | 64)) {
            let data = gather_float(&geometry, &planes, photometric == 0);
            return FloatImage::new(width as u32, height as u32, color, data).map(Decoded::Float);
        }
    }
    let (buf, out_bits) = gather(&geometry, &planes)?;
    drop(planes);
    finish(
        buf,
        out_bits,
        spp,
        photometric,
        ifd,
        (width, height),
        options.to_srgb.then_some(options.intent),
    )
    .map(Decoded::Image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpacked_samples_match_raw_sample() {
        for bits in [1, 2, 4] {
            for (width, spp) in [(13, 1), (5, 3), (8, 1)] {
                let g = Geometry {
                    width,
                    height: 3,
                    spp,
                    per_chunk: spp,
                    bits,
                    format: 1,
                    little: false,
                };
                let stride = g.row_bytes(width);
                let planes = vec![(0..stride * 3).map(|i| (i * 89 + 17) as u8).collect::<Vec<u8>>()];
                let expected: Vec<u8> = (0..3)
                    .flat_map(|y| (0..width * spp).map(move |i| (y, i / spp, i % spp)))
                    .map(|(y, x, c)| raw_sample(&g, &planes, stride, x, y, c) as u8)
                    .collect();
                assert_eq!(
                    unpack_chunky(&g, &planes[0], stride),
                    expected,
                    "{bits} bits {width}x{spp}"
                );
            }
        }
    }

    #[test]
    fn thunderscan_codes_decode_like_libtiff() {
        let data = [0xC5, 0x02, 0x40 | 1 << 4 | 3 << 2 | 2, 0x80 | 3 << 3 | 4, 0xCF, 0x03];
        assert_eq!(super::thunderscan(&data, 4, 2), [0x55, 0x56, 0x3F, 0xFF]);
    }
}
