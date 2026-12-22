//! Deep scanline and tiled (level 0) `OpenEXR` parts (compression none, RLE, ZIPS, ZIP), flattened to one colour per pixel: the samples of a
//! pixel are composited front to back ("over", colour premultiplied by alpha, ordered by the `Z` channel when there is
//! one), without alpha the front sample is taken.

use super::{Channel, ColorType, Reader, corrupt, half_to_f32, unpack_block};
use crate::{Error, FloatImage, Result, codecs::DecodeOptions, prelude::*};

pub(super) struct Part<'a> {
    pub channels: &'a [Channel],
    pub compression: u8,
    pub tiled: bool,
    /// Tile size (level 0) of tiled parts, unused otherwise.
    pub tile: (usize, usize),
    pub width: usize,
    pub height: usize,
    pub y0: i32,
    pub layout: &'a [usize],
    pub color: ColorType,
}

fn i64_size(c: &mut Reader) -> Result<usize> {
    let lo = c.take(8)?;
    let value = i64::from_le_bytes(
        lo.try_into()
            .map_err(|_| corrupt("truncated deep chunk").with_kind(crate::ErrorKind::Truncated))?,
    );
    usize::try_from(value).map_err(|_| corrupt("bad deep chunk size"))
}

fn sample(raw: &[u8], channel: &Channel, index: usize) -> f32 {
    let at = index * channel.size();
    match channel.kind {
        1 => half_to_f32(u16::from_le_bytes([raw[at], raw[at + 1]])),
        2 => f32::from_le_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]]),
        _ => u32::from_le_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]]) as f32 / u32::MAX as f32,
    }
}

/// Per-pixel sample counts of a `w` x `h` chunk from its offset table. Scanline chunks store one cumulative row; tile
/// chunks are read as cumulative over the whole tile, or restarting every row when only that matches the data size.
fn sample_counts(
    table: &[u8],
    w: usize,
    h: usize,
    tiled: bool,
    unpacked: usize,
    sample_bytes: usize,
) -> Result<Vec<u32>> {
    let values: Vec<u32> = table
        .as_chunks::<4>()
        .0
        .iter()
        .take(w * h)
        .map(|b| u32::from_le_bytes(*b))
        .collect();
    if values.len() < w * h {
        return Err(corrupt("short deep sample count table").with_kind(crate::ErrorKind::Truncated));
    }
    let row_counts = || -> Option<(Vec<u32>, usize)> {
        let mut counts = Vec::with_capacity(w * h);
        let mut total = 0usize;
        for row in values.chunks(w) {
            let mut last = 0u32;
            for &v in row {
                counts.push(v.checked_sub(last)?);
                last = v;
            }
            total = total.checked_add(last as usize)?;
        }
        Some((counts, total))
    };
    let tile_counts = || -> Option<(Vec<u32>, usize)> {
        let mut counts = Vec::with_capacity(w * h);
        let mut last = 0u32;
        for &v in &values {
            counts.push(v.checked_sub(last)?);
            last = v;
        }
        Some((counts, last as usize))
    };
    let fits = |total: usize| total.checked_mul(sample_bytes) == Some(unpacked);
    let candidates = if tiled {
        [tile_counts(), row_counts()]
    } else {
        [row_counts(), None]
    };
    candidates
        .into_iter()
        .flatten()
        .find(|(_, total)| fits(*total))
        .map(|(counts, _)| counts)
        .ok_or_else(|| corrupt("deep sample data size does not match the counts"))
}

pub(super) fn decode(
    bytes: &[u8],
    table_at: usize,
    multipart: bool,
    part: &Part,
    options: &DecodeOptions,
) -> Result<FloatImage> {
    let Part {
        channels,
        compression,
        tiled,
        tile: (tile_w, tile_h),
        width,
        height,
        y0,
        layout,
        color,
    } = *part;
    let ch = color.channels();
    let has_alpha = color.has_alpha();
    let z_channel = channels.iter().position(|c| c.name == b"Z");
    let mut out = vec![0f32; width * height * ch];
    let (blocks_x, blocks_y) = if tiled {
        (width.div_ceil(tile_w), height.div_ceil(tile_h))
    } else {
        (1, height)
    };
    let blocks = blocks_x
        .checked_mul(blocks_y)
        .ok_or_else(|| corrupt("bad block count"))?;
    let mut table = Reader { b: bytes, at: table_at };
    let offsets = table.take(blocks.checked_mul(8).ok_or_else(|| corrupt("bad block count"))?)?;
    let sample_bytes: usize = channels.iter().map(Channel::size).sum();
    for block in 0..blocks {
        let at = u64::from_le_bytes(
            offsets[8 * block..8 * block + 8]
                .try_into()
                .map_err(|_| corrupt("offset table"))?,
        ) as usize;
        let mut c = Reader { b: bytes, at };
        if multipart {
            c.i32()?;
        }
        let (bx, by, bw, bh);
        if tiled {
            let (tx, ty, lx, ly) = (c.i32()?, c.i32()?, c.i32()?, c.i32()?);
            if lx != 0 || ly != 0 || tx < 0 || ty < 0 || tx as usize >= blocks_x || ty as usize >= blocks_y {
                return Err(corrupt("bad deep tile coordinates"));
            }
            (bx, by) = (tx as usize * tile_w, ty as usize * tile_h);
            (bw, bh) = (tile_w.min(width - bx), tile_h.min(height - by));
        } else {
            let y = i64::from(c.i32()?) - i64::from(y0);
            if y < 0 || y as usize >= height {
                return Err(corrupt("scanline outside the data window"));
            }
            (bx, by, bw, bh) = (0, y as usize, width, 1);
        }
        let packed_counts = i64_size(&mut c)?;
        let packed_samples = i64_size(&mut c)?;
        let unpacked_samples = i64_size(&mut c)?;
        let counts_raw = c.take(packed_counts)?;
        let samples_raw = c.take(packed_samples)?;
        if unpacked_samples as u64 > options.limits.max_bytes {
            return Err(Error::LimitExceeded {
                what: "deep sample bytes",
                value: unpacked_samples as u64,
                limit: options.limits.max_bytes,
            });
        }
        let table_raw = unpack_block(compression, counts_raw, &[], 0, 0, bw * bh * 4)?;
        let counts = sample_counts(&table_raw, bw, bh, tiled, unpacked_samples, sample_bytes)?;
        let samples = unpack_block(compression, samples_raw, &[], 0, 0, unpacked_samples)?;
        // The samples are stored row by row, within a row channel by channel (a scanline chunk is one row).
        let (mut row_start, mut row_total) = (vec![0usize; bh + 1], vec![0usize; bh]);
        for (row, total) in row_total.iter_mut().enumerate() {
            *total = counts[row * bw..(row + 1) * bw].iter().map(|&n| n as usize).sum();
            row_start[row + 1] = row_start[row] + *total;
        }
        let mut prefix = vec![0usize; channels.len()];
        for k in 1..channels.len() {
            prefix[k] = prefix[k - 1] + channels[k - 1].size();
        }
        let value = |k: usize, row: usize, index: usize| {
            let first = row_start[row];
            let row_bytes = row_total[row];
            let at = first * sample_bytes + row_bytes * prefix[k];
            sample(&samples[at..], &channels[k], index - first)
        };
        let mut start = 0usize;
        for (i, &count) in counts.iter().enumerate() {
            let end = start + count as usize;
            let (first, last) = (start, end);
            start = end;
            if first == last {
                continue;
            }
            let (x, y) = (bx + i % bw, by + i / bw);
            let row = i / bw;
            let mut order: Vec<usize> = (first..last).collect();
            if let Some(z) = z_channel {
                order.sort_by(|&a, &b| value(z, row, a).total_cmp(&value(z, row, b)));
            }
            let pixel = &mut out[(y * width + x) * ch..][..ch];
            if has_alpha {
                let colour_count = ch - 1;
                let mut transmittance = 1.0f32;
                for &i in &order {
                    for (slot, &source) in layout[..colour_count].iter().enumerate() {
                        pixel[slot] += transmittance * value(source, row, i);
                    }
                    transmittance *= 1.0 - value(layout[colour_count], row, i);
                }
                pixel[colour_count] = 1.0 - transmittance;
            } else {
                for (slot, &source) in layout.iter().enumerate() {
                    pixel[slot] = value(source, row, order[0]);
                }
            }
        }
    }
    FloatImage::new(width as u32, height as u32, color, out)
}
