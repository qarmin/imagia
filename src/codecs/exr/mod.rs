//! `OpenEXR` (scanline or tiled, version 2): compression none, RLE, ZIPS, ZIP, PIZ, PXR24, B44, B44A, DWAA and DWAB;
//! channels R, G, B, A or Y, A (HALF or FLOAT; other channels are skipped). Values are decoded to 16-bit as stored:
//! clamped to 0..1 and scaled, without gamma or tone mapping. Of tiled files only the full-resolution level is read.
//! Multi-part files read their first flat part; deep scanline files are flattened by compositing the samples of each pixel
//! front to back (`deep.rs`). Deep tiles and DWAA/DWAB are refused. The encoder writes FLOAT channels with ZIP compression.

use crate::prelude::*;

pub(crate) mod attributes;
mod b44;
mod deep;
mod dwa;
mod dwa_enc;
mod parts;
mod piz;

use super::DecodeOptions;
use crate::{ColorType, Error, ExrCompression, FloatImage, Image, Result};

const CODEC: &str = "exr";
/// Depth of the integer picture [`decode`] gives.
const INTEGER_BITS: u8 = 16;
const TILED_FLAG: i32 = 0x200;
const MULTIPART_FLAG: i32 = 0x1000;

fn corrupt(m: &str) -> Error {
    Error::corrupt(CODEC, m)
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .at
            .checked_add(n)
            .ok_or_else(|| corrupt("truncated header").with_kind(crate::ErrorKind::Truncated))?;
        let s = self
            .b
            .get(self.at..end)
            .ok_or_else(|| corrupt("truncated header").with_kind(crate::ErrorKind::Truncated))?;
        self.at = end;
        Ok(s)
    }

    fn i32(&mut self) -> Result<i32> {
        let b = self.take(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn cstring(&mut self) -> Result<&'a [u8]> {
        let rest = self
            .b
            .get(self.at..)
            .ok_or_else(|| corrupt("truncated header").with_kind(crate::ErrorKind::Truncated))?;
        let end = rest
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| corrupt("unterminated string").with_kind(crate::ErrorKind::Truncated))?;
        self.at += end + 1;
        Ok(&rest[..end])
    }
}

pub(crate) fn is_exr(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x76, 0x2F, 0x31, 0x01])
}

struct Channel {
    name: Vec<u8>,
    kind: i32,
    linear: bool,
}

impl Channel {
    fn is_half(&self) -> bool {
        self.kind == 1
    }

    fn size(&self) -> usize {
        if self.is_half() { 2 } else { 4 }
    }
}

fn f32_to_half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xFF) as i32 - 127 + 15;
    let frac = bits & 0x7F_FFFF;
    if exp >= 31 {
        sign | 0x7C00
    } else if exp <= 0 {
        if exp < -10 {
            return sign;
        }
        let m = frac | 0x80_0000;
        let shift = (14 - exp) as u32;
        sign | ((m + (1 << (shift - 1))) >> shift) as u16
    } else {
        sign | (((exp as u32) << 10) + ((frac + 0x1000) >> 13)) as u16
    }
}

fn half_to_f32(h: u16) -> f32 {
    let sign = u32::from(h & 0x8000) << 16;
    let (exp, frac) = (u32::from((h >> 10) & 31), u32::from(h & 0x3FF));
    match exp {
        0 => f32::from_bits(sign | (frac as f32 * f32::from_bits(0x3380_0000)).to_bits()),
        31 if frac == 0 => f32::from_bits(sign | 0x7F80_0000),
        31 => f32::NAN,
        _ => f32::from_bits(sign | ((exp + 112) << 23) | (frac << 13)),
    }
}

fn undo_predictor(data: &mut [u8]) {
    for i in 1..data.len() {
        data[i] = (i32::from(data[i - 1]) + i32::from(data[i]) - 128) as u8;
    }
}

fn reorder_and_predict(raw: &[u8]) -> Vec<u8> {
    let half_len = raw.len().div_ceil(2);
    let mut split = vec![0u8; raw.len()];
    for (i, &b) in raw.iter().enumerate() {
        split[if i % 2 == 0 { i / 2 } else { half_len + i / 2 }] = b;
    }
    for i in (1..split.len()).rev() {
        split[i] = split[i].wrapping_sub(split[i - 1]).wrapping_add(128);
    }
    split
}

fn interleave(data: &[u8]) -> Vec<u8> {
    let half = data.len().div_ceil(2);
    let (first, second) = data.split_at(half);
    let mut out = Vec::with_capacity(data.len());
    for i in 0..half {
        out.push(first[i]);
        if let Some(&b) = second.get(i) {
            out.push(b);
        }
    }
    out
}

fn rle_decode(data: &[u8], expected: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(expected);
    let mut at = 0;
    while at < data.len() && out.len() < expected {
        let count = i32::from(data[at] as i8);
        at += 1;
        if count < 0 {
            let n = (-count) as usize;
            out.extend_from_slice(
                data.get(at..at + n)
                    .ok_or_else(|| corrupt("truncated RLE data").with_kind(crate::ErrorKind::Truncated))?,
            );
            at += n;
        } else {
            let value = *data
                .get(at)
                .ok_or_else(|| corrupt("truncated RLE data").with_kind(crate::ErrorKind::Truncated))?;
            at += 1;
            out.resize(out.len() + count as usize + 1, value);
        }
        if out.len() > expected {
            return Err(corrupt("RLE data too long"));
        }
    }
    Ok(out)
}

fn pxr24_decode(packed: &[u8], channels: &[Channel], w: usize, h: usize, expected: usize) -> Result<Vec<u8>> {
    let raw = crate::codecs::inflate_zlib_with_limit(packed, expected)
        .map_err(|e| corrupt("bad zlib data").with_kind(crate::codecs::zlib_error_kind(e.status)))?;
    let mut out = Vec::with_capacity(expected);
    let mut at = 0;
    for _ in 0..h {
        for channel in channels {
            let planes = match channel.kind {
                1 => 2,
                2 => 3,
                _ => 4,
            };
            let line = raw
                .get(at..at + planes * w)
                .ok_or_else(|| corrupt("short PXR24 block").with_kind(crate::ErrorKind::Truncated))?;
            at += planes * w;
            let mut pixel = 0u32;
            for x in 0..w {
                let mut diff = 0u32;
                for plane in 0..planes {
                    diff = (diff << 8) | u32::from(line[plane * w + x]);
                }
                diff <<= 8 * (4 - planes);
                pixel = pixel.wrapping_add(if channel.is_half() { diff >> 16 } else { diff });
                if channel.is_half() {
                    out.extend_from_slice(&(pixel as u16).to_le_bytes());
                } else {
                    out.extend_from_slice(&pixel.to_le_bytes());
                }
            }
        }
    }
    Ok(out)
}

fn unpack_block(
    compression: u8,
    packed: &[u8],
    channels: &[Channel],
    w: usize,
    h: usize,
    expected: usize,
) -> Result<Vec<u8>> {
    if packed.len() == expected && compression != 0 {
        return Ok(packed.to_vec());
    }
    let zip = |packed: &[u8]| -> Result<Vec<u8>> {
        let mut raw = crate::codecs::inflate_zlib_with_limit(packed, expected)
            .map_err(|e| corrupt("bad zlib data").with_kind(crate::codecs::zlib_error_kind(e.status)))?;
        undo_predictor(&mut raw);
        Ok(interleave(&raw))
    };
    let data = match compression {
        0 => packed.to_vec(),
        1 => {
            let mut raw = rle_decode(packed, expected)?;
            undo_predictor(&mut raw);
            interleave(&raw)
        }
        2 | 3 => zip(packed)?,
        4 => {
            let sizes: Vec<usize> = channels.iter().map(|c| c.size() / 2).collect();
            piz::decode(packed, &sizes, w, h)?
        }
        5 => pxr24_decode(packed, channels, w, h, expected)?,
        8 | 9 => dwa::decode(packed, channels, w, h)?,
        _ => b44::decode(packed, channels, w, h)?,
    };
    if data.len() < expected {
        return Err(corrupt("short block").with_kind(crate::ErrorKind::Truncated));
    }
    Ok(data)
}

struct BlockJob<'a> {
    bx: usize,
    by: usize,
    bw: usize,
    bh: usize,
    packed: &'a [u8],
}

struct Header {
    channels: Vec<Channel>,
    compression: u8,
    window: (i32, i32, i32, i32),
    tiles: Option<(usize, usize)>,
    /// Level mode and rounding byte of the tile description.
    level_mode: u8,
    /// Deep parts carry no flat pixels; the other fields are empty for them.
    deep: bool,
    chunk_count: Option<usize>,
}

/// One header; `multipart` files name the kind of every part (`type`), single-part files use the version flags (`tiled`).
fn parse_header(r: &mut Reader, tiled: bool, multipart: bool) -> Result<Header> {
    let (mut channels, mut compression, mut window, mut tiles, mut level_mode) = (Vec::new(), None, None, None, 0u8);
    let (mut kind_of_part, mut chunk_count) = (Vec::new(), None);
    loop {
        let name = r.cstring()?;
        if name.is_empty() {
            break;
        }
        let kind = r.cstring()?;
        let size = usize::try_from(r.i32()?).map_err(|_| corrupt("bad attribute size"))?;
        let value = r.take(size)?;
        match (name, kind) {
            (b"channels", b"chlist") => {
                let mut c = Reader { b: value, at: 0 };
                loop {
                    let name = c.cstring()?;
                    if name.is_empty() {
                        break;
                    }
                    let pixel_type = c.i32()?;
                    let linear = c.take(4)?[0] != 0;
                    let (x_sampling, y_sampling) = (c.i32()?, c.i32()?);
                    if x_sampling != 1 || y_sampling != 1 {
                        return Err(Error::unsupported(CODEC, "subsampled channels"));
                    }
                    if !(0..=2).contains(&pixel_type) {
                        return Err(corrupt("unknown channel type"));
                    }
                    channels.push(Channel {
                        name: name.to_vec(),
                        kind: pixel_type,
                        linear,
                    });
                }
            }
            (b"type", b"string") => kind_of_part = value.to_vec(),
            (b"chunkCount", b"int") if value.len() == 4 => {
                chunk_count = usize::try_from(i32::from_le_bytes([value[0], value[1], value[2], value[3]])).ok();
            }
            (b"compression", b"compression") => compression = value.first().copied(),
            (b"dataWindow", b"box2i") if value.len() == 16 => {
                let v =
                    |i: usize| i32::from_le_bytes([value[4 * i], value[4 * i + 1], value[4 * i + 2], value[4 * i + 3]]);
                window = Some((v(0), v(1), v(2), v(3)));
            }
            (b"tiles", b"tiledesc") if value.len() >= 9 => {
                let v =
                    |i: usize| u32::from_le_bytes([value[4 * i], value[4 * i + 1], value[4 * i + 2], value[4 * i + 3]]);
                tiles = Some((v(0) as usize, v(1) as usize));
                level_mode = value[8];
            }
            _ => {}
        }
    }
    let deep = kind_of_part.starts_with(b"deep");
    // Deep single-part files do not set the tiled flag (bit 9); their `type` says so.
    let tiled = if multipart {
        kind_of_part == b"tiledimage" || kind_of_part == b"deeptile"
    } else {
        tiled || kind_of_part == b"deeptile"
    };
    let compression = compression.ok_or_else(|| corrupt("no compression attribute"))?;
    if deep && compression > 3 {
        return Err(Error::unsupported(
            CODEC,
            "deep compression other than none, RLE, ZIPS and ZIP",
        ));
    }
    if compression > 9 {
        return Err(Error::unsupported(CODEC, "unknown compression method"));
    }
    if tiled && tiles.is_none_or(|(x, y)| x == 0 || y == 0) {
        return Err(corrupt("tiled file without a tile description"));
    }
    Ok(Header {
        channels,
        compression,
        window: window.ok_or_else(|| corrupt("no data window"))?,
        tiles: if tiled { tiles } else { None },
        level_mode,
        deep,
        chunk_count,
    })
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    decode_float(bytes, options)?.to_image(INTEGER_BITS)
}

/// Size and layout from the headers alone, the same as [`decode`] gives.
pub(crate) fn info(bytes: &[u8]) -> Result<crate::Info> {
    let (header, ..) = parse_file(bytes)?;
    let (width, height) = header.size()?;
    let (_, color) = layout_of(&header.channels)?;
    Ok(crate::Info {
        format: crate::Format::Exr,
        width: width as u32,
        height: height as u32,
        bits: INTEGER_BITS,
        channels: color.channels(),
    })
}

/// Indices of the channels that make the image (R, G, B and A, or Y and A) and its colour type.
fn layout_of(channels: &[Channel]) -> Result<(Vec<usize>, ColorType)> {
    let find = |wanted: &[u8]| channels.iter().position(|c| c.name == wanted);
    if let (Some(rr), Some(g), Some(b)) = (find(b"R"), find(b"G"), find(b"B")) {
        Ok(match find(b"A") {
            Some(a) => (vec![rr, g, b, a], ColorType::Rgba),
            None => (vec![rr, g, b], ColorType::Rgb),
        })
    } else if let Some(y) = find(b"Y") {
        Ok(match find(b"A") {
            Some(a) => (vec![y, a], ColorType::GrayAlpha),
            None => (vec![y], ColorType::Gray),
        })
    } else {
        Err(Error::unsupported(CODEC, "no R, G, B or Y channels"))
    }
}

impl Header {
    fn size(&self) -> Result<(usize, usize)> {
        let (x0, y0, x1, y1) = self.window;
        let (width, height) = (i64::from(x1) - i64::from(x0) + 1, i64::from(y1) - i64::from(y0) + 1);
        if width <= 0 || height <= 0 || width > i64::from(u32::MAX) || height > i64::from(u32::MAX) {
            return Err(corrupt("bad data window"));
        }
        Ok((width as usize, height as usize))
    }
}

/// The header of the part that is decoded (the first flat one), the offset of its chunk table and whether the file has
/// several parts.
fn parse_file(bytes: &[u8]) -> Result<(Header, usize, bool)> {
    if !is_exr(bytes) {
        return Err(corrupt("bad magic").with_kind(crate::ErrorKind::BadHeader));
    }
    let mut r = Reader { b: bytes, at: 4 };
    let version = r.i32()?;
    if version & 0xFF != 2 {
        return Err(corrupt("unknown version"));
    }
    let multipart = version & MULTIPART_FLAG != 0;
    let header = if multipart {
        let parts = parts::headers(&mut r)?;
        let index = parts.iter().position(|p| !p.deep).unwrap_or(0);
        let mut skipped = 0usize;
        for part in &parts[..index.min(parts.len())] {
            let count = part.chunk_count.ok_or_else(|| {
                corrupt("multi-part header without chunkCount").with_kind(crate::ErrorKind::BadHeader)
            })?;
            skipped = skipped.checked_add(count).ok_or_else(|| corrupt("bad chunk count"))?;
        }
        let chosen = parts.into_iter().nth(index);
        r.at =
            r.at.checked_add(skipped.checked_mul(8).ok_or_else(|| corrupt("bad chunk count"))?)
                .ok_or_else(|| corrupt("bad chunk count"))?;
        chosen.ok_or_else(|| corrupt("no parts"))?
    } else {
        parse_header(&mut r, version & TILED_FLAG != 0, false)?
    };
    Ok((header, r.at, multipart))
}

pub(crate) fn decode_float(bytes: &[u8], options: &DecodeOptions) -> Result<FloatImage> {
    let (header, table_at, multipart) = parse_file(bytes)?;
    let (width, height) = header.size()?;
    if options.strict && multipart {
        parts::check(bytes)?;
    }
    let mut r = Reader { b: bytes, at: table_at };
    let deep = header.deep;
    let Header {
        channels,
        compression,
        window: (_, y0, ..),
        tiles,
        level_mode,
        ..
    } = header;
    let (layout, color) = layout_of(&channels)?;
    options.limits.check(width as u32, height as u32, color.channels(), 2)?;
    if deep {
        return deep::decode(
            bytes,
            r.at,
            multipart,
            &deep::Part {
                channels: &channels,
                compression,
                tiled: tiles.is_some(),
                tile: tiles.unwrap_or((width, 1)),
                width,
                height,
                y0,
                layout: &layout,
                color,
            },
            options,
        );
    }
    let samples_per_pixel = color.channels();
    let mut out = vec![0f32; width * height * samples_per_pixel];
    let (tile_w, tile_h) = tiles.unwrap_or((width, 1));
    let lines_per_block =
        lines_per_block(compression).ok_or_else(|| Error::unsupported(CODEC, "unknown compression method"))?;
    let (blocks_x, blocks_y) = match tiles {
        Some(_) => (width.div_ceil(tile_w), height.div_ceil(tile_h)),
        None => (1, height.div_ceil(lines_per_block)),
    };
    let blocks = blocks_x
        .checked_mul(blocks_y)
        .ok_or_else(|| corrupt("bad block count"))?;
    let table_len = blocks.checked_mul(8).ok_or_else(|| corrupt("bad block count"))?;
    let partial = options.partial;
    let all_levels = match tiles {
        Some((tw, th)) => {
            all_level_blocks(width, height, tw, th, level_mode).ok_or_else(|| corrupt("bad block count"))?
        }
        None => blocks,
    };
    let table_end = r.at.saturating_add(all_levels.saturating_mul(8));
    let table = if partial {
        bytes.get(r.at..table_end.min(bytes.len())).unwrap_or(&[])
    } else {
        r.take(table_len)?
    };
    let parse_chunk = |at: usize| -> Result<(BlockJob<'_>, bool)> {
        let mut c = Reader { b: bytes, at };
        if multipart {
            c.i32()?;
        }
        let (bx, by, bw, bh);
        let mut level_zero = true;
        if tiles.is_some() {
            let (tx, ty, lx, ly) = (c.i32()?, c.i32()?, c.i32()?, c.i32()?);
            level_zero = lx == 0 && ly == 0;
            if tx < 0 || ty < 0 || tx as usize >= blocks_x || ty as usize >= blocks_y {
                return Err(corrupt("bad tile coordinates"));
            }
            (bx, by) = (tx as usize * tile_w, ty as usize * tile_h);
            (bw, bh) = (tile_w.min(width - bx), tile_h.min(height - by));
        } else {
            let y = i64::from(c.i32()?) - i64::from(y0);
            if y < 0 || y as usize >= height {
                return Err(corrupt("scanline outside the data window"));
            }
            (bx, by) = (0, y as usize);
            (bw, bh) = (width, lines_per_block.min(height - by));
        }
        let size = usize::try_from(c.i32()?).map_err(|_| corrupt("bad chunk size"))?;
        let packed = c.take(size)?;
        Ok((BlockJob { bx, by, bw, bh, packed }, level_zero))
    };
    let mut descriptors = Vec::with_capacity(blocks.min(1 << 20));
    let mut table_intact = table.len() == table_len;
    let mut data_end = table_end;
    for entry in table.as_chunks::<8>().0 {
        let at = u64::from_le_bytes(*entry);
        let job = match usize::try_from(at) {
            Ok(at) if at != 0 => parse_chunk(at),
            _ => Err(corrupt("offset table")),
        };
        if let Ok((job, _)) = &job {
            data_end = data_end.max(job.packed.as_ptr() as usize - bytes.as_ptr() as usize + job.packed.len());
        }
        match job {
            Ok((job, true)) => descriptors.push(job),
            Ok(_) | Err(_) if partial => table_intact = false,
            Ok(_) => return Err(corrupt("bad tile coordinates")),
            Err(error) => return Err(error),
        }
    }
    if options.strict {
        // the chunks of the smaller levels follow the ones of the full picture
        let smaller = bytes.get(r.at..table_end).unwrap_or(&[]);
        for entry in smaller.as_chunks::<8>().0 {
            let at = usize::try_from(u64::from_le_bytes(*entry)).map_err(|_| corrupt("offset table"))?;
            let (job, _) = parse_chunk(at)?;
            data_end = data_end.max(job.packed.as_ptr() as usize - bytes.as_ptr() as usize + job.packed.len());
        }
    }
    if options.strict && !multipart && data_end < bytes.len() {
        return Err(corrupt("data after the last chunk"));
    }
    if partial && !table_intact && !multipart {
        descriptors.clear();
        let mut at = table_end;
        while descriptors.len() < blocks {
            let Ok((job, level_zero)) = parse_chunk(at) else { break };
            at = job.packed.as_ptr() as usize - bytes.as_ptr() as usize + job.packed.len();
            if level_zero {
                descriptors.push(job);
            }
        }
    }
    let threads = crate::threading::resolve(options.threads);
    let threads = if width * height * samples_per_pixel * 4 >= crate::threading::MIN_PARALLEL_BYTES {
        threads
    } else {
        1
    };
    let batch = threads.clamp(1, 16) * 4;
    let mut covered = vec![0usize; if partial { height } else { 0 }];
    for jobs in descriptors.chunks(batch) {
        let unpacked = crate::threading::map_parallel(jobs, threads, |job| {
            let line_bytes: usize = channels.iter().map(|ch| job.bw * ch.size()).sum();
            unpack_block(compression, job.packed, &channels, job.bw, job.bh, line_bytes * job.bh)
        });
        for (job, data) in jobs.iter().zip(unpacked) {
            let data = match data {
                Ok(data) => data,
                Err(_) if partial => continue,
                Err(error) => return Err(error),
            };
            let (bx, by, bw, bh) = (job.bx, job.by, job.bw, job.bh);
            if partial {
                covered[by..by + bh].iter_mut().for_each(|c| *c += bw);
            }
            let line_bytes: usize = channels.iter().map(|ch| bw * ch.size()).sum();
            for line in 0..bh {
                let offset = line * line_bytes;
                let mut planes: Vec<Vec<f32>> = vec![Vec::new(); channels.len()];
                for &used in &layout {
                    let before: usize = channels[..used].iter().map(|ch| bw * ch.size()).sum();
                    let raw = &data[offset + before..offset + before + bw * channels[used].size()];
                    planes[used] = if channels[used].is_half() {
                        raw.as_chunks::<2>()
                            .0
                            .iter()
                            .map(|b| half_to_f32(u16::from_le_bytes(*b)))
                            .collect()
                    } else if channels[used].kind == 2 {
                        raw.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
                    } else {
                        raw.as_chunks::<4>()
                            .0
                            .iter()
                            .map(|b| u32::from_le_bytes(*b) as f32 / u32::MAX as f32)
                            .collect()
                    };
                }
                let row = (by + line) * width + bx;
                for x in 0..bw {
                    for (slot, &source) in layout.iter().enumerate() {
                        out[(row + x) * samples_per_pixel + slot] = planes[source][x];
                    }
                }
            }
        }
    }
    if partial {
        crate::report::record_rows(covered.iter().take_while(|&&c| c >= width).count(), height);
    }
    FloatImage::new(width as u32, height as u32, color, out)
}

/// Rows of a scanline chunk.
fn lines_per_block(compression: u8) -> Option<usize> {
    Some(match compression {
        0..=2 => 1,
        3 | 5 => 16,
        4 | 6..=8 => 32,
        9 => 256,
        _ => return None,
    })
}

/// Tile count over every level of a mipmapped or ripmapped file, which the offset table lists after level 0.
fn all_level_blocks(width: usize, height: usize, tile_w: usize, tile_h: usize, mode: u8) -> Option<usize> {
    let round_up = mode & 0x10 != 0;
    let levels = |size: usize| -> Vec<usize> {
        let mut sizes = vec![size];
        let mut cur = size;
        while cur > 1 {
            cur = if round_up { cur.div_ceil(2) } else { cur / 2 }.max(1);
            sizes.push(cur);
        }
        sizes
    };
    let (xs, ys) = (levels(width), levels(height));
    let count = |w: usize, h: usize| w.div_ceil(tile_w).checked_mul(h.div_ceil(tile_h));
    match mode & 3 {
        0 => count(width, height),
        1 => (0..xs.len().max(ys.len())).try_fold(0usize, |sum, l| {
            sum.checked_add(count(xs[l.min(xs.len() - 1)], ys[l.min(ys.len() - 1)])?)
        }),
        2 => xs.iter().try_fold(0usize, |sum, &w| {
            ys.iter().try_fold(sum, |sum, &h| sum.checked_add(count(w, h)?))
        }),
        _ => None,
    }
}

fn put_attribute(out: &mut Vec<u8>, name: &str, kind: &str, value: &[u8]) {
    out.extend_from_slice(name.as_bytes());
    out.push(0);
    out.extend_from_slice(kind.as_bytes());
    out.push(0);
    out.extend_from_slice(&(value.len() as i32).to_le_bytes());
    out.extend_from_slice(value);
}

/// FLOAT channels, ZIP compression: 16-bit samples survive exactly (`v / max` is read back as `v`).
pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    encode_float(&FloatImage::from_image(image), false)
}

pub(crate) fn encode_float(image: &FloatImage, half: bool) -> Result<Vec<u8>> {
    encode_float_with(image, half, ExrCompression::Zip, 1)
}

fn rle_encode(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 64 + 1);
    let mut at = 0;
    while at < data.len() {
        let mut run = 1;
        while at + run < data.len() && run < 127 && data[at + run] == data[at] {
            run += 1;
        }
        if run >= 3 {
            out.push((run - 1) as u8);
            out.push(data[at]);
            at += run;
            continue;
        }
        let start = at;
        while at < data.len() && at - start < 127 {
            if at + 2 < data.len() && data[at] == data[at + 1] && data[at] == data[at + 2] {
                break;
            }
            at += 1;
        }
        out.push((start as i32 - at as i32) as i8 as u8);
        out.extend_from_slice(&data[start..at]);
    }
    out
}

fn float_to_24(bits: u32) -> u32 {
    let magnitude = bits & 0x7fff_ffff;
    let rounded = if magnitude >= 0x7f80_0000 {
        let mut kept = magnitude >> 8;
        if magnitude & 0x007f_ffff != 0 && kept.trailing_zeros() >= 15 {
            kept |= 1;
        }
        kept
    } else {
        (magnitude + 0x80) >> 8
    };
    rounded | (bits >> 31) << 23
}

/// `lines` scanlines of channel-interleaved samples (little-endian) to the PXR24 layout.
fn pxr24_encode(raw: &[u8], half: bool, channels: usize, width: usize, lines: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len());
    let size = if half { 2 } else { 4 };
    for line in 0..lines {
        for channel in 0..channels {
            let start = (line * channels + channel) * width * size;
            let row = &raw[start..start + width * size];
            let values: Vec<u32> = if half {
                row.as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| u32::from(u16::from_le_bytes([b[0], b[1]])))
                    .collect()
            } else {
                row.as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| float_to_24(u32::from_le_bytes([b[0], b[1], b[2], b[3]])))
                    .collect()
            };
            let mut diffs = Vec::with_capacity(width);
            let mut previous = 0u32;
            for &v in &values {
                diffs.push(v.wrapping_sub(previous));
                previous = v;
            }
            let planes = if half { 2 } else { 3 };
            for plane in 0..planes {
                let shift = 8 * (planes - 1 - plane);
                out.extend(diffs.iter().map(|d| (d >> shift) as u8));
            }
        }
    }
    out
}

pub(crate) fn encode_float_with(
    image: &FloatImage,
    half: bool,
    compression: ExrCompression,
    threads: usize,
) -> Result<Vec<u8>> {
    encode_float_tiled(image, half, compression, None, threads)
}

/// Scanline blocks, or square tiles of `tile` pixels (one level) when set.
pub(crate) fn encode_float_tiled(
    image: &FloatImage,
    half: bool,
    compression: ExrCompression,
    tile: Option<usize>,
    threads: usize,
) -> Result<Vec<u8>> {
    if tile.is_some_and(|t| t == 0 || t > 1 << 16) {
        return Err(Error::unsupported(CODEC, "tile size outside 1 to 65536"));
    }
    let (width, height) = (image.width() as usize, image.height() as usize);
    if width > i32::MAX as usize || height > i32::MAX as usize {
        return Err(Error::unsupported(CODEC, "sides above 2^31-1"));
    }
    let names: &[&str] = match image.color() {
        ColorType::Gray => &["Y"],
        ColorType::GrayAlpha => &["A", "Y"],
        ColorType::Rgb => &["B", "G", "R"],
        ColorType::Rgba | ColorType::Cmyk => &["A", "B", "G", "R"],
    };
    let source_slot: Vec<usize> = match image.color() {
        ColorType::Gray => vec![0],
        ColorType::GrayAlpha => vec![1, 0],
        ColorType::Rgb => vec![2, 1, 0],
        ColorType::Rgba | ColorType::Cmyk => vec![3, 2, 1, 0],
    };
    let channels = image.channels();
    let samples = image.data();
    let sample_size = if half { 2 } else { 4 };
    let mut out = vec![0x76, 0x2F, 0x31, 0x01, 2, if tile.is_some() { 2 } else { 0 }, 0, 0];
    let mut list = Vec::new();
    for name in names {
        list.extend_from_slice(name.as_bytes());
        list.push(0);
        list.extend_from_slice(&(if half { 1i32 } else { 2 }).to_le_bytes());
        list.extend_from_slice(&[0; 4]);
        list.extend_from_slice(&1i32.to_le_bytes());
        list.extend_from_slice(&1i32.to_le_bytes());
    }
    list.push(0);
    put_attribute(&mut out, "channels", "chlist", &list);
    let code = match compression {
        ExrCompression::None => 0u8,
        ExrCompression::Rle => 1,
        ExrCompression::Zips => 2,
        ExrCompression::Zip => 3,
        ExrCompression::Piz => 4,
        ExrCompression::Pxr24 => 5,
        ExrCompression::B44 => 6,
        ExrCompression::B44A => 7,
        ExrCompression::Dwaa | ExrCompression::DwaaWith { .. } => 8,
        ExrCompression::Dwab | ExrCompression::DwabWith { .. } => 9,
    };
    let lines_per_block = match compression {
        ExrCompression::None | ExrCompression::Zips | ExrCompression::Rle => 1,
        ExrCompression::Zip | ExrCompression::Pxr24 => 16,
        ExrCompression::Piz
        | ExrCompression::B44
        | ExrCompression::B44A
        | ExrCompression::Dwaa
        | ExrCompression::DwaaWith { .. } => 32,
        ExrCompression::Dwab | ExrCompression::DwabWith { .. } => 256,
    };
    put_attribute(&mut out, "compression", "compression", &[code]);
    let window: Vec<u8> = [0i32, 0, width as i32 - 1, height as i32 - 1]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    put_attribute(&mut out, "dataWindow", "box2i", &window);
    put_attribute(&mut out, "displayWindow", "box2i", &window);
    put_attribute(&mut out, "lineOrder", "lineOrder", &[0]);
    if let Some(t) = tile {
        let mut desc = Vec::with_capacity(9);
        desc.extend_from_slice(&(t as u32).to_le_bytes());
        desc.extend_from_slice(&(t as u32).to_le_bytes());
        desc.push(0);
        put_attribute(&mut out, "tiles", "tiledesc", &desc);
    }
    put_attribute(&mut out, "pixelAspectRatio", "float", &1f32.to_le_bytes());
    put_attribute(&mut out, "screenWindowCenter", "v2f", &[0; 8]);
    put_attribute(&mut out, "screenWindowWidth", "float", &1f32.to_le_bytes());
    out.push(0);
    let regions: Vec<(usize, usize, usize, usize)> = match tile {
        Some(t) => (0..height.div_ceil(t))
            .flat_map(|ty| {
                (0..width.div_ceil(t))
                    .map(move |tx| (tx * t, ((tx + 1) * t).min(width), ty * t, ((ty + 1) * t).min(height)))
            })
            .collect(),
        None => (0..height.div_ceil(lines_per_block))
            .map(|block| {
                (
                    0,
                    width,
                    block * lines_per_block,
                    (block * lines_per_block + lines_per_block).min(height),
                )
            })
            .collect(),
    };
    let blocks = regions.len();
    let block_threads = if width * height * channels * sample_size >= crate::threading::MIN_PARALLEL_BYTES {
        threads
    } else {
        1
    };
    let chunks: Vec<Vec<u8>> = crate::threading::map_parallel(&regions, block_threads, |&(x0, x1, y0, y1)| {
        let block_width = x1 - x0;
        let mut raw = Vec::with_capacity((y1 - y0) * block_width * names.len() * sample_size);
        for y in y0..y1 {
            for &slot in &source_slot {
                for x in x0..x1 {
                    let v = samples[(y * width + x) * channels + slot];
                    if half {
                        raw.extend_from_slice(&f32_to_half(v).to_le_bytes());
                    } else {
                        raw.extend_from_slice(&v.to_le_bytes());
                    }
                }
            }
        }
        let rows = y1 - y0;
        let packed = match compression {
            ExrCompression::None => raw,
            ExrCompression::B44 | ExrCompression::B44A => {
                let flat_blocks = compression == ExrCompression::B44A;
                let packed = b44::encode(&raw, half, flat_blocks, names.len(), block_width, rows);
                if packed.len() < raw.len() { packed } else { raw }
            }
            ExrCompression::Piz => {
                let packed = piz::encode(&raw, &vec![if half { 1 } else { 2 }; names.len()], block_width, rows);
                if packed.len() < raw.len() { packed } else { raw }
            }
            ExrCompression::Dwaa
            | ExrCompression::Dwab
            | ExrCompression::DwaaWith { .. }
            | ExrCompression::DwabWith { .. } => {
                let level = compression.dwa_level().unwrap_or_default();
                let packed = dwa_enc::encode(&raw, half, names, block_width, rows, level);
                if packed.len() < raw.len() { packed } else { raw }
            }
            ExrCompression::Pxr24 => {
                let planes = pxr24_encode(&raw, half, names.len(), block_width, rows);
                let packed = miniz_oxide::deflate::compress_to_vec_zlib(&planes, 6);
                if packed.len() < raw.len() { packed } else { raw }
            }
            _ => {
                let split = reorder_and_predict(&raw);
                let packed = if compression == ExrCompression::Rle {
                    rle_encode(&split)
                } else {
                    miniz_oxide::deflate::compress_to_vec_zlib(&split, 6)
                };
                if packed.len() < raw.len() { packed } else { raw }
            }
        };
        let mut chunk = Vec::with_capacity(packed.len() + 20);
        match tile {
            Some(t) => {
                for v in [(x0 / t) as i32, (y0 / t) as i32, 0, 0] {
                    chunk.extend_from_slice(&v.to_le_bytes());
                }
            }
            None => chunk.extend_from_slice(&(y0 as i32).to_le_bytes()),
        }
        chunk.extend_from_slice(&(packed.len() as i32).to_le_bytes());
        chunk.extend_from_slice(&packed);
        chunk
    });
    let mut offset = (out.len() + blocks * 8) as u64;
    for chunk in &chunks {
        out.extend_from_slice(&offset.to_le_bytes());
        offset += chunk.len() as u64;
    }
    for chunk in &chunks {
        out.extend_from_slice(chunk);
    }
    Ok(out)
}

#[cfg(test)]
mod half_tests {
    #[test]
    fn half_to_f32_matches_the_arithmetic_definition() {
        for h in 0..=u16::MAX {
            let sign = if h & 0x8000 != 0 { -1.0f32 } else { 1.0 };
            let (exp, frac) = ((h >> 10) & 31, f32::from(h & 0x3FF));
            let expected = match exp {
                0 => sign * frac * (-24f32).exp2(),
                31 if frac == 0.0 => sign * f32::INFINITY,
                31 => f32::NAN,
                _ => sign * (1.0 + frac / 1024.0) * f32::from(exp as i8 - 15).exp2(),
            };
            let got = super::half_to_f32(h);
            assert!(
                got.to_bits() == expected.to_bits() || (got.is_nan() && expected.is_nan()),
                "{h:#06x}: {got} vs {expected}"
            );
        }
    }
}
