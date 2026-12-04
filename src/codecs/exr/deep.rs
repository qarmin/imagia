//! Deep scanline OpenEXR parts (compression none, RLE, ZIPS, ZIP), flattened to one colour per pixel: the samples of a
//! pixel are composited front to back ("over", colour premultiplied by alpha, ordered by the `Z` channel when there is
//! one), without alpha the front sample is taken.

use super::{Channel, ColorType, Reader, corrupt, half_to_f32, unpack_block};
use crate::codecs::DecodeOptions;
use crate::{Error, FloatImage, Result};

pub(super) struct Part<'a> {
    pub channels: &'a [Channel],
    pub compression: u8,
    pub tiled: bool,
    pub width: usize,
    pub height: usize,
    pub y0: i32,
    pub layout: &'a [usize],
    pub color: ColorType,
}

fn i64_size(c: &mut Reader) -> Result<usize> {
    let lo = c.take(8)?;
    let value = i64::from_le_bytes(lo.try_into().map_err(|_| corrupt("truncated deep chunk"))?);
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

pub(super) fn decode(
    bytes: &[u8],
    table_at: usize,
    multipart: bool,
    part: &Part,
    options: &DecodeOptions,
) -> Result<FloatImage> {
    if part.tiled {
        return Err(Error::unsupported("exr", "deep tiled files"));
    }
    let Part {
        channels,
        compression,
        width,
        height,
        y0,
        layout,
        color,
        ..
    } = *part;
    let ch = color.channels();
    let has_alpha = color.has_alpha();
    let z_channel = channels.iter().position(|c| c.name == b"Z");
    let mut out = vec![0f32; width * height * ch];
    let mut table = Reader { b: bytes, at: table_at };
    let offsets = table.take(height.checked_mul(8).ok_or_else(|| corrupt("bad block count"))?)?;
    let sample_bytes: usize = channels.iter().map(Channel::size).sum();
    for line in 0..height {
        let at = u64::from_le_bytes(
            offsets[8 * line..8 * line + 8]
                .try_into()
                .map_err(|_| corrupt("offset table"))?,
        ) as usize;
        let mut c = Reader { b: bytes, at };
        if multipart {
            c.i32()?;
        }
        let y = i64::from(c.i32()?) - i64::from(y0);
        if y < 0 || y as usize >= height {
            return Err(corrupt("scanline outside the data window"));
        }
        let y = y as usize;
        let packed_counts = i64_size(&mut c)?;
        let packed_samples = i64_size(&mut c)?;
        let unpacked_samples = i64_size(&mut c)?;
        let counts_raw = c.take(packed_counts)?;
        let samples_raw = c.take(packed_samples)?;
        let counts = unpack_block(compression, counts_raw, &[], 0, 0, width * 4)?;
        let mut cumulative = Vec::with_capacity(width);
        let mut last = 0u32;
        for b in counts.as_chunks::<4>().0.iter().take(width) {
            let v = u32::from_le_bytes(*b);
            if v < last {
                return Err(corrupt("deep sample counts are not cumulative"));
            }
            cumulative.push(v);
            last = v;
        }
        let total = last as usize;
        if total.checked_mul(sample_bytes) != Some(unpacked_samples) {
            return Err(corrupt("deep sample data size does not match the counts"));
        }
        if unpacked_samples as u64 > options.limits.max_bytes {
            return Err(Error::LimitExceeded {
                what: "deep sample bytes",
                value: unpacked_samples as u64,
                limit: options.limits.max_bytes,
            });
        }
        let samples = unpack_block(compression, samples_raw, &[], 0, 0, unpacked_samples)?;
        let mut base = vec![0usize; channels.len()];
        let mut running = 0;
        for (k, channel) in channels.iter().enumerate() {
            base[k] = running;
            running += total * channel.size();
        }
        let value = |k: usize, index: usize| sample(&samples[base[k]..], &channels[k], index);
        for x in 0..width {
            let start = if x == 0 { 0 } else { cumulative[x - 1] as usize };
            let end = cumulative[x] as usize;
            if end == start {
                continue;
            }
            let mut order: Vec<usize> = (start..end).collect();
            if let Some(z) = z_channel {
                order.sort_by(|&a, &b| value(z, a).total_cmp(&value(z, b)));
            }
            let pixel = &mut out[(y * width + x) * ch..][..ch];
            if has_alpha {
                let colour_count = ch - 1;
                let mut transmittance = 1.0f32;
                for &i in &order {
                    for (slot, &source) in layout[..colour_count].iter().enumerate() {
                        pixel[slot] += transmittance * value(source, i);
                    }
                    transmittance *= 1.0 - value(layout[colour_count], i);
                }
                pixel[colour_count] = 1.0 - transmittance;
            } else {
                for (slot, &source) in layout.iter().enumerate() {
                    pixel[slot] = value(source, order[0]);
                }
            }
        }
    }
    FloatImage::new(width as u32, height as u32, color, out)
}
