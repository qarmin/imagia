//! Windows and OS/2 bitmaps: 1, 2, 4, 8 (palette, RLE4/RLE8), 16, 24 (also the RLE24 of OS/2) and 32 bits (plain or
//! `BI_BITFIELDS`), top-down and bottom-up. Gray palettes decode to gray, other palettes to RGB. Embedded JPEG/PNG is refused. Encodes 24-bit RGB,
//! 32-bit RGBA (V4 header), 8-bit gray and 1-bit gray.

use super::DecodeOptions;
use crate::{ColorType, Decode, Error, Format, Image, Result, prelude::*};

const CODEC: &str = "bmp";
const FILE_HEADER: usize = 14;
/// OS/2 2.x header; a writer may cut it after any field, down to the size and depth.
const OS2_HEADER: usize = 64;
const OS2_SHORT_HEADER: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Compression {
    None,
    Rle8,
    Rle4,
    Rle24,
    Bitfields,
    AlphaBitfields,
}

impl Compression {
    fn new(header: usize, code: u32, bpp: u32) -> Result<Self> {
        let os2 = matches!(header, OS2_HEADER | OS2_SHORT_HEADER);
        match (code, bpp) {
            (0, _) => Ok(Self::None),
            (1, 8) => Ok(Self::Rle8),
            (2, 4) => Ok(Self::Rle4),
            (3, 1) if os2 => Err(Error::unsupported(CODEC, "Huffman 1D compression of OS/2")),
            (3, _) => Ok(Self::Bitfields),
            (4, 24) if os2 => Ok(Self::Rle24),
            (6, _) if !os2 => Ok(Self::AlphaBitfields),
            _ => Err(Error::unsupported(CODEC, format!("compression {code}"))),
        }
    }

    fn has_masks(self) -> bool {
        matches!(self, Self::Bitfields | Self::AlphaBitfields)
    }
}

fn le16(b: &[u8], at: usize) -> Result<u32> {
    crate::slices::part(b, at, 2)
        .map(|s| u32::from(u16::from_le_bytes([s[0], s[1]])))
        .ok_or_else(|| Error::corrupt(CODEC, "truncated header").with_kind(crate::ErrorKind::Truncated))
}

fn le32(b: &[u8], at: usize) -> Result<u32> {
    crate::slices::part(b, at, 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| Error::corrupt(CODEC, "truncated header").with_kind(crate::ErrorKind::Truncated))
}

#[derive(Clone, Copy)]
struct Mask {
    mask: u32,
    shift: u32,
    bits: u32,
}

impl Mask {
    fn new(mask: u32) -> Self {
        if mask == 0 {
            return Self {
                mask,
                shift: 0,
                bits: 0,
            };
        }
        let shift = mask.trailing_zeros();
        Self {
            mask,
            shift,
            bits: (mask >> shift).trailing_ones(),
        }
    }

    fn extract(self, value: u32) -> u8 {
        if self.bits == 0 {
            return 0;
        }
        let v = (value & self.mask) >> self.shift;
        match self.bits {
            1..=7 => {
                let max = (1 << self.bits) - 1;
                // non-contiguous masks leave bits above the run
                (((v & max) * 255 + max / 2) / max) as u8
            }
            b => (v >> (b - 8)) as u8,
        }
    }
}

struct Info {
    width: usize,
    height: usize,
    top_down: bool,
    bpp: u32,
    compression: Compression,
    masks: [Mask; 4],
    palette: Vec<[u8; 3]>,
    alpha_optional: bool,
    data: usize,
}

fn read_info(bytes: &[u8]) -> Result<Info> {
    if bytes.len() < FILE_HEADER + 12 || &bytes[..2] != b"BM" {
        return Err(Error::corrupt(CODEC, "missing header").with_kind(crate::ErrorKind::BadHeader));
    }
    let data = le32(bytes, 10)? as usize;
    let header = le32(bytes, 14)? as usize;
    let (width, height, bpp, compression, used, entry) = match header {
        12 => (
            i64::from(le16(bytes, 18)?),
            i64::from(le16(bytes, 20)?),
            le16(bytes, 24)?,
            0,
            0,
            3,
        ),
        OS2_SHORT_HEADER => (
            i64::from(le32(bytes, 18)? as i32),
            i64::from(le32(bytes, 22)? as i32),
            le16(bytes, 28)?,
            0,
            0,
            4,
        ),
        40 | 52 | 56 | OS2_HEADER | 108 | 124 => (
            i64::from(le32(bytes, 18)? as i32),
            i64::from(le32(bytes, 22)? as i32),
            le16(bytes, 28)?,
            le32(bytes, 30)?,
            le32(bytes, 46)? as usize,
            4,
        ),
        other => return Err(Error::unsupported(CODEC, format!("DIB header of {other} bytes"))),
    };
    if width <= 0 || height == 0 {
        return Err(Error::corrupt(CODEC, format!("size {width}x{height}")));
    }
    if !matches!(bpp, 1 | 2 | 4 | 8 | 16 | 24 | 32) {
        return Err(Error::unsupported(CODEC, format!("{bpp} bits per pixel")));
    }
    let compression = Compression::new(header, compression, bpp)?;
    let mut masks = match bpp {
        16 => [0x7C00, 0x03E0, 0x001F, 0],
        _ => [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0],
    };
    // plain 32-bit has no alpha mask; like most decoders, the fourth byte counts unless it is all zero
    let alpha_optional = bpp == 32 && compression == Compression::None;
    if alpha_optional {
        masks[3] = 0xFF00_0000;
    }
    if compression.has_masks() {
        masks = [le32(bytes, 54)?, le32(bytes, 58)?, le32(bytes, 62)?, 0];
        // 24-bit pixels have no room for alpha, whatever the header claims
        if bpp != 24 && (header >= 56 || compression == Compression::AlphaBitfields) {
            masks[3] = le32(bytes, 66)?;
        }
    }
    let mut palette = Vec::new();
    if bpp <= 8 {
        let start = FILE_HEADER + header + if header == 40 && compression.has_masks() { 12 } else { 0 };
        let wanted = if used > 0 { used } else { 1 << bpp }.min(1 << bpp);
        let available = data.saturating_sub(start) / entry;
        for k in 0..wanted.min(available) {
            let at = start + k * entry;
            let e = bytes
                .get(at..at + 3)
                .ok_or_else(|| Error::corrupt(CODEC, "truncated palette").with_kind(crate::ErrorKind::Truncated))?;
            palette.push([e[2], e[1], e[0]]);
        }
    }
    Ok(Info {
        width: width as usize,
        height: height.unsigned_abs() as usize,
        top_down: height < 0,
        bpp,
        compression,
        masks: masks.map(Mask::new),
        palette,
        alpha_optional,
        data,
    })
}

impl Info {
    fn gray(&self) -> bool {
        self.palette.iter().all(|c| c[0] == c[1] && c[1] == c[2])
    }

    fn one_bit(&self) -> bool {
        self.gray() && self.bpp == 1 && self.palette.iter().all(|c| c[0] == 0 || c[0] == 255)
    }
}

/// Size and layout from the headers alone, the same as [`decode`] gives; `None` for bare DIBs, embedded JPEG/PNG and
/// a plain 32-bit file cut before its last pixel (whether it has alpha depends on every pixel).
pub(crate) fn info(bytes: &[u8]) -> Option<crate::Info> {
    let info = read_info(bytes).ok()?;
    let (bits, channels) = if info.bpp <= 8 {
        (if info.one_bit() { 1 } else { 8 }, if info.gray() { 1 } else { 3 })
    } else if info.masks[3].bits == 0 {
        (8, 3)
    } else if info.alpha_optional {
        let len = info.width.checked_mul(info.height)?.checked_mul(4)?;
        let pixels = bytes.get(info.data..)?.get(..len)?;
        (
            8,
            if pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0) {
                4
            } else {
                3
            },
        )
    } else {
        (8, 4)
    };
    Some(crate::Info {
        format: Format::Bmp,
        width: u32::try_from(info.width).ok()?,
        height: u32::try_from(info.height).ok()?,
        bits,
        channels,
    })
}

/// Bytes of one pixel in RLE data: a palette index, or blue, green and red.
fn rle_unit(info: &Info) -> usize {
    if info.compression == Compression::Rle24 { 3 } else { 1 }
}

/// The unpacked pixels in file order, `rle_unit` bytes each.
fn rle_pixels(info: &Info, data: &[u8], partial: bool) -> Result<Vec<u8>> {
    let mut out = vec![0u8; info.width * info.height * rle_unit(info)];
    let mut row = 0;
    let result = rle_fill(info, data, &mut out, &mut row);
    if partial && !matches!(result, Ok(true)) {
        if info.top_down {
            crate::report::record_rows(row.min(info.height), info.height);
        } else {
            crate::report::record_rows_from_bottom(row.min(info.height), info.height);
        }
    }
    match result {
        Err(_) if partial => Ok(out),
        result => result.map(|_| out),
    }
}

/// Returns whether the end-of-bitmap marker (or the last row) was reached; `row` is the row the stream had reached.
fn rle_fill(info: &Info, data: &[u8], out: &mut [u8], row: &mut usize) -> Result<bool> {
    let (w, h) = (info.width, info.height);
    let (mut x, mut y, mut pos) = (0usize, 0usize, 0usize);
    let four = info.compression == Compression::Rle4;
    let unit = rle_unit(info);
    // The place of `count` pixels from (x, y) on, cut at the right edge.
    let place = |x: usize, y: usize, count: usize| {
        let (from, to) = if y < h { (x.min(w), (x + count).min(w)) } else { (0, 0) };
        let row = y.min(h) * w;
        (row + from) * unit..(row + to) * unit
    };
    let nibble = |byte: u8, k: usize| if k.is_multiple_of(2) { byte >> 4 } else { byte & 15 };
    let truncated = || Error::corrupt(CODEC, "truncated RLE data").with_kind(crate::ErrorKind::Truncated);
    while pos < data.len() {
        *row = y;
        let (count, value) = (
            *data.get(pos).ok_or_else(truncated)?,
            *data.get(pos + 1).ok_or_else(truncated)?,
        );
        if count > 0 {
            let pixel = data.get(pos + 1..pos + 1 + unit).ok_or_else(truncated)?;
            pos += 1 + unit;
            let target = &mut out[place(x, y, usize::from(count))];
            if four {
                for (k, slot) in target.iter_mut().enumerate() {
                    *slot = nibble(value, k);
                }
            } else if unit == 1 {
                target.fill(value);
            } else {
                for slot in target.chunks_exact_mut(unit) {
                    slot.copy_from_slice(pixel);
                }
            }
            x += usize::from(count);
            continue;
        }
        pos += 2;
        match value {
            0 => {
                x = 0;
                y += 1;
            }
            1 => return Ok(true),
            2 => {
                x += usize::from(*data.get(pos).ok_or_else(truncated)?);
                y += usize::from(*data.get(pos + 1).ok_or_else(truncated)?);
                pos += 2;
            }
            n => {
                let n = usize::from(n);
                let bytes = if four { n.div_ceil(2) } else { n * unit };
                let run = data.get(pos..pos + bytes).ok_or_else(truncated)?;
                let target = &mut out[place(x, y, n)];
                if four {
                    for (k, slot) in target.iter_mut().enumerate() {
                        *slot = nibble(run[k / 2], k);
                    }
                } else {
                    target.copy_from_slice(&run[..target.len()]);
                }
                x += n;
                pos += bytes + (bytes & 1);
            }
        }
        if y >= h {
            return Ok(true);
        }
    }
    Ok(false)
}

fn decode_embedded(bytes: &[u8], options: &DecodeOptions) -> Option<Result<Image>> {
    let format = match le32(bytes, 30).ok()? {
        4 => Format::Jpeg,
        5 => Format::Png,
        _ => return None,
    };
    if !matches!(le32(bytes, 14).ok()?, 40 | 52 | 56 | 108 | 124) {
        return None;
    }
    let start = (le32(bytes, 10).ok()? as usize).min(bytes.len());
    let size = le32(bytes, 34).ok()? as usize;
    let end = if size == 0 {
        bytes.len()
    } else {
        start.saturating_add(size).min(bytes.len())
    };
    Some(
        Decode::new(&bytes[start..end])
            .limits(options.limits)
            .partial(options.partial)
            .strict(options.strict)
            .format(format)
            .run(),
    )
}

/// A bare DIB (as `.dib` files and the clipboard hold it): an info header of a known size, one plane and a valid depth.
pub(crate) fn is_dib(bytes: &[u8]) -> bool {
    let header = bytes.get(..4).map(|h| u32::from_le_bytes([h[0], h[1], h[2], h[3]]));
    match header {
        Some(12) => bytes.len() > 12 && bytes[8] == 1 && bytes[9] == 0 && matches!(bytes[10], 1 | 4 | 8 | 24),
        Some(40 | 52 | 56 | 64 | 108 | 124) => {
            bytes.len() >= 40
                && bytes[12..14] == [1, 0]
                && matches!(bytes[14], 1 | 2 | 4 | 8 | 16 | 24 | 32)
                && bytes[15] == 0
                && le32(bytes, 4).is_ok_and(|w| (1..100_000).contains(&(w as i32)))
                && le32(bytes, 8).is_ok_and(|h| (h as i32).unsigned_abs() > 0 && (h as i32).unsigned_abs() < 100_000)
        }
        _ => false,
    }
}

/// The same bitmap with a file header in front, so a bare DIB goes through the ordinary reader.
fn dib_with_file_header(dib: &[u8]) -> Result<Vec<u8>> {
    let header = le32(dib, 0)? as usize;
    let (bpp, compression, used, entry) = if header == 12 {
        (le16(dib, 10)?, 0, 0, 3)
    } else {
        (le16(dib, 14)?, le32(dib, 16)?, le32(dib, 32)? as usize, 4)
    };
    let palette = if bpp <= 8 {
        (if used > 0 { used } else { 1 << bpp }).min(1 << bpp) * entry
    } else {
        0
    };
    let masks = if header == 40 {
        match compression {
            3 => 12,
            6 => 16,
            _ => 0,
        }
    } else {
        0
    };
    let offset = FILE_HEADER + header + masks + palette;
    let mut out = Vec::with_capacity(dib.len() + FILE_HEADER);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((dib.len() + FILE_HEADER) as u32).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(offset as u32).to_le_bytes());
    out.extend_from_slice(dib);
    Ok(out)
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if !bytes.starts_with(b"BM") && is_dib(bytes) {
        return decode(&dib_with_file_header(bytes)?, options);
    }
    if let Some(embedded) = decode_embedded(bytes, options) {
        return embedded;
    }
    let info = read_info(bytes)?;
    let (w, h) = (info.width, info.height);
    options.limits.check(w as u32, h as u32, 4, 1)?;
    let data = bytes.get(info.data.min(bytes.len())..).unwrap_or_default();
    let row_of = |y: usize| if info.top_down { y } else { h - 1 - y };
    if info.bpp <= 8 {
        decode_indexed(&info, data, row_of, options.partial)
    } else {
        decode_direct(&info, data, row_of, options.partial)
    }
}

/// With `partial`, a truncated pixel array is padded with zero rows as long as at least one row is present; the extent counts the rows read from the top, or from the bottom of a bottom-up file.
fn pixel_rows(
    data: &[u8],
    stride: usize,
    h: usize,
    top_down: bool,
    partial: bool,
) -> Result<alloc::borrow::Cow<'_, [u8]>> {
    let need = stride * h;
    if let Some(rows) = data.get(..need) {
        return Ok(rows.into());
    }
    if partial && data.len() >= stride {
        if top_down {
            crate::report::record_rows(data.len() / stride, h);
        } else {
            crate::report::record_rows_from_bottom(data.len() / stride, h);
        }
        let mut padded = data.to_vec();
        padded.resize(need, 0);
        return Ok(padded.into());
    }
    Err(Error::corrupt(CODEC, "truncated pixel data").with_kind(crate::ErrorKind::Truncated))
}

fn decode_indexed(info: &Info, data: &[u8], row_of: impl Fn(usize) -> usize, partial: bool) -> Result<Image> {
    let (w, h, bpp) = (info.width, info.height, info.bpp as usize);

    let stride = (w * bpp).div_ceil(32) * 4;
    let indices = if matches!(info.compression, Compression::Rle8 | Compression::Rle4) {
        rle_pixels(info, data, partial)?
    } else {
        let rows = pixel_rows(data, stride, h, info.top_down, partial)?;
        let mut v = Vec::with_capacity(w * h);
        for row in rows.chunks_exact(stride) {
            if bpp == 8 {
                v.extend_from_slice(&row[..w]);
                continue;
            }
            v.extend((0..w).map(|x| match bpp {
                4 => (row[x / 2] >> (4 * (1 - x % 2))) & 15,
                2 => (row[x / 4] >> (2 * (3 - x % 4))) & 3,
                _ => (row[x / 8] >> (7 - x % 8)) & 1,
            }));
        }
        v
    };
    let table: [[u8; 3]; 256] = core::array::from_fn(|i| info.palette.get(i).copied().unwrap_or([0; 3]));
    let (gray, one_bit) = (info.gray(), info.one_bit());
    let channels = if gray { 1 } else { 3 };
    let mut out = vec![0u8; w * h * channels];
    for r in 0..h {
        let src = &indices[r * w..][..w];
        let dst = &mut out[row_of(r) * w * channels..][..w * channels];
        for (x, &i) in src.iter().enumerate() {
            let c = table[usize::from(i)];
            if gray {
                dst[x] = if one_bit { u8::from(c[0] == 255) } else { c[0] };
            } else {
                dst[x * 3..x * 3 + 3].copy_from_slice(&c);
            }
        }
    }
    if gray {
        Image::new(
            w as u32,
            h as u32,
            if one_bit { 1 } else { 8 },
            ColorType::Gray,
            crate::Pixels::U8(out),
        )
    } else {
        Image::from_u8(w as u32, h as u32, ColorType::Rgb, out)
    }
}

fn decode_direct(info: &Info, data: &[u8], row_of: impl Fn(usize) -> usize, partial: bool) -> Result<Image> {
    let (w, h) = (info.width, info.height);
    let bytes_per_pixel = info.bpp as usize / 8;
    let (stride, rows) = if info.compression == Compression::Rle24 {
        (w * 3, rle_pixels(info, data, partial)?.into())
    } else {
        let stride = (w * info.bpp as usize).div_ceil(32) * 4;
        (stride, pixel_rows(data, stride, h, info.top_down, partial)?)
    };
    let with_alpha_mask = info.masks[3].bits > 0;
    let channels = if with_alpha_mask { 4 } else { 3 };
    let mut out = vec![0u8; w * h * channels];
    for (y, row) in rows.chunks_exact(stride).enumerate() {
        let dst = &mut out[row_of(y) * w * channels..][..w * channels];
        if info.bpp == 24 {
            for (d, p) in dst.as_chunks_mut::<3>().0.iter_mut().zip(row.as_chunks::<3>().0) {
                *d = [p[2], p[1], p[0]];
            }
            continue;
        }
        for (d, p) in dst.chunks_exact_mut(channels).zip(row.chunks_exact(bytes_per_pixel)) {
            let v = if info.bpp == 16 {
                u32::from(u16::from_le_bytes([p[0], p[1]]))
            } else {
                u32::from_le_bytes([p[0], p[1], p[2], p[3]])
            };
            let rgba = info.masks.map(|m| m.extract(v));
            d.copy_from_slice(&rgba[..channels]);
        }
    }
    if !with_alpha_mask {
        return Image::from_u8(w as u32, h as u32, ColorType::Rgb, out);
    }
    if info.alpha_optional && out.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        let mut rgb = Vec::with_capacity(w * h * 3);
        for p in out.as_chunks::<4>().0 {
            rgb.extend_from_slice(&p[..3]);
        }
        return Image::from_u8(w as u32, h as u32, ColorType::Rgb, rgb);
    }
    Image::from_u8(w as u32, h as u32, ColorType::Rgba, out)
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn rle8_row(row: &[u8], out: &mut Vec<u8>) {
    let mut i = 0;
    while i < row.len() {
        let mut run = 1;
        while i + run < row.len() && run < 255 && row[i + run] == row[i] {
            run += 1;
        }
        if run >= 2 {
            out.extend_from_slice(&[run as u8, row[i]]);
            i += run;
            continue;
        }
        let start = i;
        i += 1;
        while i < row.len() && i - start < 255 && !(i + 2 < row.len() && row[i] == row[i + 1] && row[i] == row[i + 2]) {
            i += 1;
        }
        let literal = &row[start..i];
        if literal.len() < 3 {
            for &v in literal {
                out.extend_from_slice(&[1, v]);
            }
        } else {
            out.extend_from_slice(&[0, literal.len() as u8]);
            out.extend_from_slice(literal);
            if literal.len() % 2 == 1 {
                out.push(0);
            }
        }
    }
    out.extend_from_slice(&[0, 0]);
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    encode_with(image, false)
}

pub(crate) fn encode_rle8(image: &Image) -> Result<Vec<u8>> {
    encode_with(image, true)
}

fn encode_with(image: &Image, rle: bool) -> Result<Vec<u8>> {
    let crate::Pixels::U8(samples) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "more than 8 bits per sample"));
    };
    let (w, h) = (image.width() as usize, image.height() as usize);
    let (bpp, palette): (u32, Vec<[u8; 4]>) = match (image.color(), image.bits()) {
        (ColorType::Gray, 1) => (1, vec![[0, 0, 0, 0], [255, 255, 255, 0]]),
        (ColorType::Gray, 8) => (8, (0..=255).map(|v| [v, v, v, 0]).collect()),
        (ColorType::Rgb, 8) => (24, Vec::new()),
        (ColorType::Rgba, 8) => (32, Vec::new()),
        (color, bits) => return Err(Error::unsupported(CODEC, format!("{color:?} with {bits} bits"))),
    };
    if rle && bpp != 8 {
        return Err(Error::unsupported(CODEC, "RLE8 needs 8-bit gray"));
    }
    let stride = (w * bpp as usize).div_ceil(32) * 4;
    let rows_rle: Vec<u8> = if rle {
        let mut data = Vec::new();
        for row in samples.chunks_exact(w).rev() {
            rle8_row(row, &mut data);
        }
        data.extend_from_slice(&[0, 1]);
        data
    } else {
        Vec::new()
    };
    let data_size = if rle { rows_rle.len() } else { stride * h };
    let v4 = bpp == 32;
    let header = if v4 { 108 } else { 40 };
    let data_offset = FILE_HEADER + header + palette.len() * 4;
    let file_size = data_offset + data_size;
    let (Ok(file_size), Ok(width), Ok(height)) = (u32::try_from(file_size), i32::try_from(w), i32::try_from(h)) else {
        return Err(Error::unsupported(CODEC, "image too large for a BMP"));
    };
    let mut out = Vec::with_capacity(file_size as usize);
    out.extend_from_slice(b"BM");
    put_u32(&mut out, file_size);
    put_u32(&mut out, 0);
    put_u32(&mut out, data_offset as u32);
    put_u32(&mut out, header as u32);
    put_u32(&mut out, width as u32);
    put_u32(&mut out, height as u32);
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(bpp as u16).to_le_bytes());
    put_u32(&mut out, if v4 { 3 } else { u32::from(rle) });
    put_u32(&mut out, data_size as u32);
    put_u32(&mut out, 2835);
    put_u32(&mut out, 2835);
    put_u32(&mut out, palette.len() as u32);
    put_u32(&mut out, 0);
    if v4 {
        for mask in [0x00FF_0000u32, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000] {
            put_u32(&mut out, mask);
        }
        put_u32(&mut out, 0x7352_4742);
        out.resize(FILE_HEADER + header, 0);
    }
    for entry in &palette {
        out.extend_from_slice(&[entry[2], entry[1], entry[0], 0]);
    }
    if rle {
        out.extend_from_slice(&rows_rle);
        return Ok(out);
    }
    let channels = image.channels();
    for row in samples.chunks_exact(w * channels).rev() {
        let start = out.len();
        match bpp {
            1 => {
                for byte in row.chunks(8) {
                    out.push(byte.iter().enumerate().fold(0u8, |acc, (i, &v)| acc | (v << (7 - i))));
                }
            }
            8 => out.extend_from_slice(row),
            24 => out.extend(row.as_chunks::<3>().0.iter().flat_map(|p| [p[2], p[1], p[0]])),
            _ => out.extend(row.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]])),
        }
        out.resize(start + stride, 0);
    }
    Ok(out)
}

/// 1, 4 or 8 bits per pixel with a colour table, chosen by the number of colours (gray and RGB images only).
pub(crate) fn encode_palette(image: &Image) -> Result<Vec<u8>> {
    if image.bits() != 8 || image.color().has_alpha() {
        return Err(Error::unsupported(CODEC, "palette BMP needs 8-bit gray or RGB"));
    }
    let (w, h) = (image.width() as usize, image.height() as usize);
    let (indices, palette) =
        super::palette::exact(image, 256).ok_or_else(|| Error::unsupported(CODEC, "more than 256 colours"))?;
    let bpp: usize = match palette.len() {
        0..=2 => 1,
        3..=16 => 4,
        _ => 8,
    };
    let stride = (w * bpp).div_ceil(32) * 4;
    let data_offset = FILE_HEADER + 40 + palette.len() * 4;
    let file_size = data_offset + stride * h;
    let (Ok(file_size), Ok(width), Ok(height)) = (u32::try_from(file_size), i32::try_from(w), i32::try_from(h)) else {
        return Err(Error::unsupported(CODEC, "image too large for a BMP"));
    };
    let mut out = Vec::with_capacity(file_size as usize);
    out.extend_from_slice(b"BM");
    put_u32(&mut out, file_size);
    put_u32(&mut out, 0);
    put_u32(&mut out, data_offset as u32);
    put_u32(&mut out, 40);
    put_u32(&mut out, width as u32);
    put_u32(&mut out, height as u32);
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(bpp as u16).to_le_bytes());
    put_u32(&mut out, 0);
    put_u32(&mut out, (stride * h) as u32);
    put_u32(&mut out, 2835);
    put_u32(&mut out, 2835);
    put_u32(&mut out, palette.len() as u32);
    put_u32(&mut out, 0);
    for c in &palette {
        out.extend_from_slice(&[c[2], c[1], c[0], 0]);
    }
    let per_byte = 8 / bpp;
    for row in indices.chunks_exact(w).rev() {
        let start = out.len();
        for group in row.chunks(per_byte) {
            out.push(
                group
                    .iter()
                    .enumerate()
                    .fold(0u8, |acc, (i, &v)| acc | v << (8 - bpp * (i + 1))),
            );
        }
        out.resize(start + stride, 0);
    }
    Ok(out)
}
