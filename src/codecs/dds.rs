//! `DirectDraw` Surface: the top mip level of 2D textures (the first face of cube maps). Uncompressed 8/16/24/32-bit
//! with channel masks, DXT1-5 (BC1-BC3), BC4 and BC5, unsigned and signed (-127..127 to 0..255; as gray and as RGB with a zero blue channel), and the same through
//! the DX10 header. BC6H (clamped to 0..1 as 16-bit RGB) and BC7. Encodes uncompressed gray, RGB and RGBA.

use super::{
    DecodeOptions,
    bcn::{bc1_block, bc4_block, bc4_block_signed},
};
use crate::{ColorType, Error, FloatImage, Image, Pixels, Result, prelude::*};

const CODEC: &str = "dds";
const HEADER: usize = 128;

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn bc4(signed: bool, block: &[u8]) -> [u8; 16] {
    if signed {
        bc4_block_signed(block)
    } else {
        bc4_block(block)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Bc1,
    Bc2,
    Bc3,
    /// DXT5 with red in the alpha block (Doom 3 normal maps).
    Rxgb,
    Bc4 {
        signed: bool,
    },
    Bc5 {
        signed: bool,
    },
    Bc6h {
        signed: bool,
    },
    Bc7,
    Masks {
        bits: u32,
        masks: [u32; 4],
        luminance: bool,
    },
    Rgba16,
}

fn kind_of(bytes: &[u8]) -> Result<(Kind, usize)> {
    let flags = le32(bytes, 80);
    let four_cc = &bytes[84..88];
    if flags & 4 == 0 {
        let bits = le32(bytes, 88);
        let masks = [le32(bytes, 92), le32(bytes, 96), le32(bytes, 100), le32(bytes, 104)];
        let luminance = flags & 0x2_0000 != 0;
        let alpha_only = flags & 2 != 0 && flags & 0x40 == 0 && !luminance;
        if !matches!(bits, 8 | 16 | 24 | 32) || (flags & 0x40 == 0 && !luminance && !alpha_only) {
            return Err(Error::unsupported(
                CODEC,
                format!("{bits}-bit pixel format with flags {flags:#x}"),
            ));
        }
        let masks = if alpha_only { [0, 0, 0, masks[3]] } else { masks };
        return Ok((Kind::Masks { bits, masks, luminance }, HEADER));
    }
    let kind = match four_cc {
        b"DXT1" => Kind::Bc1,
        b"DXT2" | b"DXT3" => Kind::Bc2,
        b"DXT4" | b"DXT5" => Kind::Bc3,
        b"RXGB" => Kind::Rxgb,
        b"ATI1" | b"BC4U" => Kind::Bc4 { signed: false },
        b"BC4S" => Kind::Bc4 { signed: true },
        b"ATI2" | b"BC5U" => Kind::Bc5 { signed: false },
        b"BC5S" => Kind::Bc5 { signed: true },
        b"DX10" => {
            if bytes.len() < HEADER + 20 {
                return Err(Error::corrupt(CODEC, "truncated DX10 header").with_kind(crate::ErrorKind::Truncated));
            }
            let format = le32(bytes, HEADER);
            let bgra = |bits, masks| Kind::Masks {
                bits,
                masks,
                luminance: false,
            };
            let kind = match format {
                70..=72 => Kind::Bc1,
                73..=75 => Kind::Bc2,
                76..=78 => Kind::Bc3,
                79 | 80 => Kind::Bc4 { signed: false },
                81 => Kind::Bc4 { signed: true },
                82 | 83 => Kind::Bc5 { signed: false },
                84 => Kind::Bc5 { signed: true },
                94 | 95 => Kind::Bc6h { signed: false },
                96 => Kind::Bc6h { signed: true },
                97..=99 => Kind::Bc7,
                28 | 29 => bgra(32, [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000]),
                87 | 90 | 91 => bgra(32, [0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000]),
                88 | 92 | 93 => bgra(32, [0xFF_0000, 0xFF00, 0xFF, 0]),
                24 | 25 => bgra(32, [0x3FF, 0xF_FC00, 0x3FF0_0000, 0xC000_0000]),
                85 => bgra(16, [0xF800, 0x07E0, 0x001F, 0]),
                61 => Kind::Masks {
                    bits: 8,
                    masks: [0xFF, 0, 0, 0],
                    luminance: true,
                },
                56 => Kind::Masks {
                    bits: 16,
                    masks: [0xFFFF, 0, 0, 0],
                    luminance: true,
                },
                11 => Kind::Rgba16,
                other => return Err(Error::unsupported(CODEC, format!("DXGI format {other}"))),
            };
            return Ok((kind, HEADER + 20));
        }
        other => {
            return Err(Error::unsupported(
                CODEC,
                format!("four-cc {:?}", String::from_utf8_lossy(other)),
            ));
        }
    };
    Ok((kind, HEADER))
}

/// Saturates, because `expected_len` asks before the size was checked against the limits.
fn level_len(kind: Kind, w: usize, h: usize) -> usize {
    let blocks = w.div_ceil(4).saturating_mul(h.div_ceil(4));
    match kind {
        Kind::Bc1 | Kind::Bc4 { .. } => blocks.saturating_mul(8),
        Kind::Bc2 | Kind::Bc3 | Kind::Rxgb | Kind::Bc5 { .. } | Kind::Bc6h { .. } | Kind::Bc7 => {
            blocks.saturating_mul(16)
        }
        Kind::Masks { bits, .. } => w.saturating_mul(h).saturating_mul(bits as usize / 8),
        Kind::Rgba16 => w.saturating_mul(h).saturating_mul(8),
    }
}

/// Colour type and depth of the decoded picture; `None` for BC1, whose blocks decide whether there is alpha.
fn layout_of(kind: Kind) -> Option<(ColorType, u8)> {
    Some(match kind {
        Kind::Bc1 => return None,
        Kind::Bc2 | Kind::Bc3 | Kind::Bc7 => (ColorType::Rgba, 8),
        Kind::Bc4 { .. } => (ColorType::Gray, 8),
        Kind::Bc5 { .. } | Kind::Rxgb => (ColorType::Rgb, 8),
        Kind::Bc6h { .. } => (ColorType::Rgb, 16),
        Kind::Rgba16 => (ColorType::Rgba, 16),
        Kind::Masks { masks, luminance, .. } => {
            let [red, green, blue, alpha] = masks.map(|mask| mask != 0);
            let only_alpha = alpha && !luminance && !red && !green && !blue;
            let gray = luminance || (red && !green && !blue);
            let color = match (gray, alpha) {
                _ if only_alpha => ColorType::Gray,
                (true, true) => ColorType::GrayAlpha,
                (true, false) => ColorType::Gray,
                (false, true) => ColorType::Rgba,
                (false, false) => ColorType::Rgb,
            };
            (color, if is_deep(masks, luminance) { 16 } else { 8 })
        }
    })
}

/// Luminance of more than 8 bits is decoded to 16.
fn is_deep(masks: [u32; 4], luminance: bool) -> bool {
    luminance && masks[0].count_ones() > 8
}

/// Size and layout from the header alone, the same as [`decode`] gives.
pub(crate) fn info(bytes: &[u8]) -> Option<crate::Info> {
    let (kind, width, height) = top_level(bytes).ok()?;
    let (color, bits) = layout_of(kind)?;
    Some(crate::Info {
        format: crate::Format::Dds,
        width,
        height,
        bits,
        channels: color.channels(),
    })
}

fn top_level(bytes: &[u8]) -> Result<(Kind, u32, u32)> {
    if bytes.len() < HEADER || !bytes.starts_with(b"DDS ") || le32(bytes, 4) != 124 {
        return Err(Error::corrupt(CODEC, "missing header").with_kind(crate::ErrorKind::BadHeader));
    }
    let (height, width) = (le32(bytes, 12), le32(bytes, 16));
    if width == 0 || height == 0 {
        return Err(Error::corrupt(CODEC, "empty image"));
    }
    Ok((kind_of(bytes)?.0, width, height))
}

fn valid_rows(kind: Kind, w: usize, h: usize, have: usize) -> usize {
    let block_rows = h.div_ceil(4);
    match kind {
        Kind::Masks { bits, .. } => (have * 8 / (w * bits as usize).max(1)).min(h),
        Kind::Rgba16 => (have / (w * 8)).min(h),
        _ => (have / (level_len(kind, w, h) / block_rows).max(1) * 4).min(h),
    }
}

/// Every image of the file in storage order: per array slice, per cube face, per mip level (volume textures: per mip level, per depth slice).
pub(crate) fn decode_pages(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<Image>> {
    if bytes.len() < HEADER || !bytes.starts_with(b"DDS ") || le32(bytes, 4) != 124 {
        return Err(Error::corrupt(CODEC, "missing header").with_kind(crate::ErrorKind::BadHeader));
    }
    let (h, w) = (le32(bytes, 12) as usize, le32(bytes, 16) as usize);
    if w == 0 || h == 0 {
        return Err(Error::corrupt(CODEC, "empty image"));
    }
    let caps2 = le32(bytes, 112);
    let (kind, start) = kind_of(bytes)?;
    let levels = if le32(bytes, 8) & 0x2_0000 != 0 {
        (le32(bytes, 28) as usize).clamp(1, 32)
    } else {
        1
    };
    let volume = caps2 & 0x20_0000 != 0;
    let depth = if volume { (le32(bytes, 24) as usize).max(1) } else { 1 };
    let faces = if caps2 & 0x200 != 0 {
        (caps2 & 0xFC00).count_ones().max(1) as usize
    } else {
        1
    };
    let slices = if start > HEADER {
        (le32(bytes, HEADER + 12) as usize).max(1)
    } else {
        1
    };
    let mut at = start;
    let mut images = Vec::new();
    // Returns false once a partial decode has run out of data.
    let mut take = |lw: usize, lh: usize, images: &mut Vec<Image>| -> Result<bool> {
        options.limits.check(lw as u32, lh as u32, 4, 2)?;
        let len = level_len(kind, lw, lh);
        let rest = bytes.get(at..).unwrap_or_default();
        if rest.len() < len {
            if !options.partial || (rest.is_empty() && !images.is_empty()) {
                return if options.partial {
                    Ok(false)
                } else {
                    Err(Error::corrupt(CODEC, "truncated data").with_kind(crate::ErrorKind::Truncated))
                };
            }
            let padded = [rest, &vec![0; len - rest.len()]].concat();
            images.push(decode_level(kind, &padded, lw, lh, options)?);
            return Ok(false);
        }
        images.push(decode_level(kind, &rest[..len], lw, lh, options)?);
        at += len;
        Ok(true)
    };
    'all: {
        if volume {
            for level in 0..levels {
                for _ in 0..(depth >> level).max(1) {
                    if !take((w >> level).max(1), (h >> level).max(1), &mut images)? {
                        break 'all;
                    }
                }
            }
        } else {
            for _ in 0..slices * faces {
                for level in 0..levels {
                    if !take((w >> level).max(1), (h >> level).max(1), &mut images)? {
                        break 'all;
                    }
                }
            }
        }
    }
    Ok(images)
}

/// Exact file size implied by the header (all mip levels of all faces and array slices); `None` for volume textures.
pub(crate) fn expected_len(bytes: &[u8]) -> Result<Option<usize>> {
    if bytes.len() < HEADER || !bytes.starts_with(b"DDS ") || le32(bytes, 4) != 124 {
        return Err(Error::corrupt(CODEC, "missing header").with_kind(crate::ErrorKind::BadHeader));
    }
    let caps2 = le32(bytes, 112);
    if caps2 & 0x20_0000 != 0 {
        return Ok(None);
    }
    let (kind, start) = kind_of(bytes)?;
    let (h, w) = (le32(bytes, 12) as usize, le32(bytes, 16) as usize);
    let levels = if le32(bytes, 8) & 0x2_0000 != 0 {
        le32(bytes, 28).max(1)
    } else {
        1
    };
    let faces = if caps2 & 0x200 != 0 {
        (caps2 & 0xFC00).count_ones().max(1) as usize
    } else {
        1
    };
    let slices = if start > HEADER {
        (le32(bytes, HEADER + 12) as usize).max(1)
    } else {
        1
    };
    let mut total = 0usize;
    for level in 0..levels.min(32) {
        let (lw, lh) = ((w >> level).max(1), (h >> level).max(1));
        total = total.saturating_add(level_len(kind, lw, lh));
    }
    let images = faces.saturating_mul(slices);
    Ok(Some(start.saturating_add(total.saturating_mul(images))))
}

/// BC6H keeps its full range (signed and above 1.0); every other layout is the integer decode divided by its maximum.
pub(crate) fn decode_float(bytes: &[u8], options: &DecodeOptions) -> Result<FloatImage> {
    if bytes.len() >= HEADER
        && bytes.starts_with(b"DDS ")
        && let Ok((Kind::Bc6h { signed }, start)) = kind_of(bytes)
    {
        let (h, w) = (le32(bytes, 12) as usize, le32(bytes, 16) as usize);
        if w == 0 || h == 0 {
            return Err(Error::corrupt(CODEC, "empty image"));
        }
        options.limits.check(w as u32, h as u32, 3, 4)?;
        let bw = w.div_ceil(4);
        let len = level_len(Kind::Bc6h { signed }, w, h);
        let rest = bytes.get(start..).unwrap_or_default();
        let padded;
        let blocks = match rest.get(..len) {
            Some(blocks) => blocks,
            None if options.partial => {
                padded = [rest, &vec![0; len - rest.len()]].concat();
                &padded
            }
            None => return Err(Error::corrupt(CODEC, "truncated data").with_kind(crate::ErrorKind::Truncated)),
        };
        let mut rgb = vec![0f32; w * h * 3];
        let row_threads = if w * h >= crate::threading::MIN_PARALLEL_BYTES / 8 {
            options.threads
        } else {
            1
        };
        crate::threading::for_each_chunk_mut(&mut rgb, 4 * w * 3, row_threads, |by, rows| {
            for bx in 0..bw {
                let block = &blocks[(by * bw + bx) * 16..][..16];
                let px = super::bcn::bc6h_block(block, signed);
                for (i, p) in px.iter().enumerate() {
                    let (x, y) = (bx * 4 + i % 4, i / 4);
                    if x < w && by * 4 + y < h {
                        for (o, &half) in rows[(y * w + x) * 3..][..3].iter_mut().zip(p) {
                            *o = super::bcn::half_to_f32(half);
                        }
                    }
                }
            }
        });
        return FloatImage::new(w as u32, h as u32, ColorType::Rgb, rgb);
    }
    decode(bytes, options).map(|image| FloatImage::from_image(&image))
}

pub(crate) fn decode(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    if bytes.len() < HEADER || !bytes.starts_with(b"DDS ") || le32(bytes, 4) != 124 {
        return Err(Error::corrupt(CODEC, "missing header").with_kind(crate::ErrorKind::BadHeader));
    }
    let (h, w) = (le32(bytes, 12) as usize, le32(bytes, 16) as usize);
    if w == 0 || h == 0 {
        return Err(Error::corrupt(CODEC, "empty image"));
    }
    options.limits.check(w as u32, h as u32, 4, 2)?;
    let (kind, start) = kind_of(bytes)?;
    let data = &bytes[start..];
    let len = level_len(kind, w, h);
    if data.len() < len {
        if !options.partial {
            return Err(Error::corrupt(CODEC, "truncated data").with_kind(crate::ErrorKind::Truncated));
        }
        crate::report::record_rows(valid_rows(kind, w, h, data.len()), h);
        let padded = [data, &vec![0; len - data.len()]].concat();
        return decode_level(kind, &padded, w, h, options);
    }
    decode_level(kind, data, w, h, options)
}

fn decode_level(kind: Kind, data: &[u8], w: usize, h: usize, options: &DecodeOptions) -> Result<Image> {
    let truncated = || Error::corrupt(CODEC, "truncated data").with_kind(crate::ErrorKind::Truncated);
    let (w32, h32) = (w as u32, h as u32);
    match kind {
        Kind::Bc1 | Kind::Bc2 | Kind::Bc3 | Kind::Rxgb | Kind::Bc4 { .. } | Kind::Bc5 { .. } | Kind::Bc7 => {
            let block_size = if matches!(kind, Kind::Bc1 | Kind::Bc4 { .. }) {
                8
            } else {
                16
            };
            let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
            let blocks = data.get(..bw * bh * block_size).ok_or_else(truncated)?;
            let mut rgba = vec![[0u8; 4]; w * h];
            let punch = core::sync::atomic::AtomicBool::new(false);
            let row_threads = if w * h >= crate::threading::MIN_PARALLEL_BYTES / 4 {
                options.threads
            } else {
                1
            };
            crate::threading::for_each_chunk_mut(&mut rgba, 4 * w, row_threads, |by, rows| {
                for bx in 0..bw {
                    let block = &blocks[(by * bw + bx) * block_size..][..block_size];
                    let px: [[u8; 4]; 16] = match kind {
                        Kind::Bc1 => {
                            let (px, p) = bc1_block(block, false);
                            if p {
                                punch.store(true, core::sync::atomic::Ordering::Relaxed);
                            }
                            px
                        }
                        Kind::Bc2 => {
                            let (mut px, _) = bc1_block(&block[8..], true);
                            for (i, p) in px.iter_mut().enumerate() {
                                p[3] = ((block[i / 2] >> (4 * (i % 2))) & 15) * 17;
                            }
                            px
                        }
                        Kind::Bc3 | Kind::Rxgb => {
                            let (mut px, _) = bc1_block(&block[8..], true);
                            let alpha = bc4_block(block);
                            px.iter_mut().zip(alpha).for_each(|(p, a)| p[3] = a);
                            if kind == Kind::Rxgb {
                                for p in &mut px {
                                    *p = [p[3], p[1], p[2], 255];
                                }
                            }
                            px
                        }
                        Kind::Bc4 { signed } => bc4(signed, block).map(|v| [v, v, v, 255]),
                        Kind::Bc7 => super::bcn::bc7_block(block),
                        _ => {
                            let signed = matches!(kind, Kind::Bc5 { signed: true });
                            let (r, g) = (bc4(signed, block), bc4(signed, &block[8..]));
                            core::array::from_fn(|i| [r[i], g[i], 0, 255])
                        }
                    };
                    for (i, p) in px.iter().enumerate() {
                        let (x, y) = (bx * 4 + i % 4, i / 4);
                        if x < w && by * 4 + y < h {
                            rows[y * w + x] = *p;
                        }
                    }
                }
            });
            let punch = punch.load(core::sync::atomic::Ordering::Relaxed);
            match kind {
                Kind::Bc4 { .. } => Image::from_u8(w32, h32, ColorType::Gray, rgba.iter().map(|p| p[0]).collect()),
                Kind::Bc5 { .. } => Image::from_u8(
                    w32,
                    h32,
                    ColorType::Rgb,
                    rgba.iter().flat_map(|p| [p[0], p[1], p[2]]).collect(),
                ),
                Kind::Bc1 | Kind::Rxgb if kind == Kind::Rxgb || !punch => Image::from_u8(
                    w32,
                    h32,
                    ColorType::Rgb,
                    rgba.iter().flat_map(|p| [p[0], p[1], p[2]]).collect(),
                ),
                _ => Image::from_u8(w32, h32, ColorType::Rgba, rgba.concat()),
            }
        }
        Kind::Bc6h { signed } => {
            let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
            let blocks = data.get(..bw * bh * 16).ok_or_else(truncated)?;
            let mut rgb = vec![0u16; w * h * 3];
            let row_threads = if w * h >= crate::threading::MIN_PARALLEL_BYTES / 8 {
                options.threads
            } else {
                1
            };
            crate::threading::for_each_chunk_mut(&mut rgb, 4 * w * 3, row_threads, |by, rows| {
                for bx in 0..bw {
                    let block = &blocks[(by * bw + bx) * 16..][..16];
                    let px = super::bcn::bc6h_block(block, signed);
                    for (i, p) in px.iter().enumerate() {
                        let (x, y) = (bx * 4 + i % 4, i / 4);
                        if x < w && by * 4 + y < h {
                            let out = &mut rows[(y * w + x) * 3..][..3];
                            out.iter_mut()
                                .zip(p)
                                .for_each(|(o, &half)| *o = super::bcn::half_to_unit_u16(half));
                        }
                    }
                }
            });
            Image::from_u16(w32, h32, 16, ColorType::Rgb, rgb)
        }
        Kind::Rgba16 => {
            let raw = data.get(..w * h * 8).ok_or_else(truncated)?;
            let out = raw.as_chunks::<2>().0.iter().map(|&b| u16::from_le_bytes(b)).collect();
            Image::from_u16(w32, h32, 16, ColorType::Rgba, out)
        }
        Kind::Masks { bits, masks, luminance } => {
            let bytes_per_pixel = bits as usize / 8;
            let raw = data.get(..w * h * bytes_per_pixel).ok_or_else(truncated)?;
            let value = |p: &[u8]| p.iter().rev().fold(0u32, |acc, &b| (acc << 8) | u32::from(b));
            let deep = is_deep(masks, luminance);
            let channel = |mask: u32, v: u32| -> u16 {
                if mask == 0 {
                    return 0;
                }
                let shift = mask.trailing_zeros();
                scale(
                    (v & mask) >> shift,
                    (mask >> shift).trailing_ones(),
                    if deep { 16 } else { 8 },
                )
            };
            let has = |m: u32| m != 0;
            let [mr, mg, mb, ma] = masks;
            if luminance || (has(mr) && !has(mg) && !has(mb)) {
                let color = if has(ma) { ColorType::GrayAlpha } else { ColorType::Gray };
                let mut out = Vec::with_capacity(w * h * 2);
                for p in raw.chunks_exact(bytes_per_pixel) {
                    let v = value(p);
                    out.push(channel(mr, v));
                    if has(ma) {
                        out.push(channel(ma, v));
                    }
                }
                return if deep {
                    Image::from_u16(w32, h32, 16, color, out)
                } else {
                    Image::from_u8(w32, h32, color, out.iter().map(|&v| v as u8).collect())
                };
            }
            if !has(mr) && !has(mg) && !has(mb) && has(ma) {
                let out = raw
                    .chunks_exact(bytes_per_pixel)
                    .map(|p| channel(ma, value(p)) as u8)
                    .collect();
                return Image::from_u8(w32, h32, ColorType::Gray, out);
            }
            let color = if has(ma) { ColorType::Rgba } else { ColorType::Rgb };
            let mut out = Vec::with_capacity(w * h * 4);
            for p in raw.chunks_exact(bytes_per_pixel) {
                let v = value(p);
                out.extend([channel(mr, v) as u8, channel(mg, v) as u8, channel(mb, v) as u8]);
                if has(ma) {
                    out.push(channel(ma, v) as u8);
                }
            }
            Image::from_u8(w32, h32, color, out)
        }
    }
}

/// Rescales a `from`-bit value to `to` bits.
fn scale(v: u32, from: u32, to: u32) -> u16 {
    if from == 0 {
        return 0;
    }
    let max_from = (1u64 << from) - 1;
    let max_to = (1u64 << to) - 1;
    ((u64::from(v) * max_to + max_from / 2) / max_from) as u16
}

pub(crate) fn encode(image: &Image) -> Result<Vec<u8>> {
    encode_levels(image, false)
}

/// A chain of 2x2 box-filtered levels down to 1x1 after the top level.
pub(crate) fn encode_mips(image: &Image) -> Result<Vec<u8>> {
    encode_levels(image, true)
}

fn box_down(samples: &[u8], w: usize, h: usize, channels: usize) -> (Vec<u8>, usize, usize) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = Vec::with_capacity(nw * nh * channels);
    for y in 0..nh {
        for x in 0..nw {
            for c in 0..channels {
                let mut sum = 0u32;
                for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                    let (sx, sy) = ((2 * x + dx).min(w - 1), (2 * y + dy).min(h - 1));
                    sum += u32::from(samples[(sy * w + sx) * channels + c]);
                }
                out.push(((sum + 2) / 4) as u8);
            }
        }
    }
    (out, nw, nh)
}

fn encode_levels(image: &Image, mips: bool) -> Result<Vec<u8>> {
    let Pixels::U8(samples) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "more than 8 bits per sample"));
    };
    if image.bits() != 8 {
        return Err(Error::unsupported(CODEC, format!("{}-bit samples", image.bits())));
    }
    let (w, h) = (image.width(), image.height());
    // flags, bit count, and the R, G, B, A masks
    let (pf_flags, bits, masks): (u32, u32, [u32; 4]) = match image.color() {
        ColorType::Gray => (0x2_0000, 8, [0xFF, 0, 0, 0]),
        ColorType::GrayAlpha => (0x2_0001, 16, [0xFF, 0, 0, 0xFF00]),
        ColorType::Rgb => (0x40, 24, [0xFF_0000, 0xFF00, 0xFF, 0]),
        ColorType::Rgba | ColorType::Cmyk => (0x41, 32, [0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000]),
    };
    let mut out = b"DDS ".to_vec();
    let mut put = |v: u32| out.extend_from_slice(&v.to_le_bytes());
    put(124);
    let levels = if mips { w.max(h).ilog2() + 1 } else { 1 };
    put(0x1 | 0x2 | 0x4 | 0x8 | 0x1000 | if mips { 0x2_0000 } else { 0 });
    put(h);
    put(w);
    put((w * bits).div_ceil(8));
    put(0);
    put(levels);
    (0..11).for_each(|_| put(0));
    put(32);
    put(pf_flags);
    put(0);
    put(bits);
    for m in masks {
        put(m);
    }
    put(if mips { 0x1000 | 0x8 | 0x40_0000 } else { 0x1000 });
    (0..4).for_each(|_| put(0));
    let channels = image.channels();
    let mut level = (samples.clone(), w as usize, h as usize);
    for _ in 0..levels {
        match image.color() {
            ColorType::Gray | ColorType::GrayAlpha => out.extend_from_slice(&level.0),
            ColorType::Rgb | ColorType::Rgba | ColorType::Cmyk => {
                for p in level.0.chunks_exact(channels) {
                    out.extend([p[2], p[1], p[0]]);
                    out.extend(p.get(3));
                }
            }
        }
        level = box_down(&level.0, level.1, level.2, channels);
    }
    Ok(out)
}
