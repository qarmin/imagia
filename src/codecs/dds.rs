//! DirectDraw Surface: the top mip level of 2D textures (the first face of cube maps). Uncompressed 8/16/24/32-bit
//! with channel masks, DXT1-5 (BC1-BC3), BC4 and BC5 (as gray and as RGB with a zero blue channel), and the same through
//! the DX10 header. BC6H (clamped to 0..1 as 16-bit RGB) and BC7. Encodes uncompressed gray, RGB and RGBA.

use super::DecodeOptions;
use crate::{ColorType, Error, FloatImage, Image, Pixels, Result};

const CODEC: &str = "dds";
const HEADER: usize = 128;

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Bc1,
    Bc2,
    Bc3,
    Bc4,
    Bc5,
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

fn expand565(v: u16) -> [u8; 3] {
    let (r, g, b) = ((v >> 11) & 31, (v >> 5) & 63, v & 31);
    [
        ((r << 3) | (r >> 2)) as u8,
        ((g << 2) | (g >> 4)) as u8,
        ((b << 3) | (b >> 2)) as u8,
    ]
}

pub(crate) fn bc1_block(block: &[u8], force_opaque: bool) -> ([[u8; 4]; 16], bool) {
    let (c0, c1) = (
        u16::from_le_bytes([block[0], block[1]]),
        u16::from_le_bytes([block[2], block[3]]),
    );
    let (a, b) = (expand565(c0), expand565(c1));
    let mix = |wa: u32, wb: u32, div: u32| -> [u8; 3] {
        std::array::from_fn(|i| ((wa * u32::from(a[i]) + wb * u32::from(b[i])) / div) as u8)
    };
    let four = c0 > c1 || force_opaque;
    let palette = [
        [a[0], a[1], a[2], 255],
        [b[0], b[1], b[2], 255],
        if four {
            let m = mix(2, 1, 3);
            [m[0], m[1], m[2], 255]
        } else {
            let m = mix(1, 1, 2);
            [m[0], m[1], m[2], 255]
        },
        if four {
            let m = mix(1, 2, 3);
            [m[0], m[1], m[2], 255]
        } else {
            [0, 0, 0, 0]
        },
    ];
    let bits = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    let mut out = [[0; 4]; 16];
    let mut punch = false;
    for (i, px) in out.iter_mut().enumerate() {
        let index = (bits >> (2 * i)) & 3;
        *px = palette[index as usize];
        punch |= px[3] == 0;
    }
    (out, punch)
}

pub(crate) fn bc4_block(block: &[u8]) -> [u8; 16] {
    let (a0, a1) = (u32::from(block[0]), u32::from(block[1]));
    let palette: [u8; 8] = if a0 > a1 {
        std::array::from_fn(|i| match i {
            0 => a0 as u8,
            1 => a1 as u8,
            k => (((8 - k as u32) * a0 + (k as u32 - 1) * a1) / 7) as u8,
        })
    } else {
        std::array::from_fn(|i| match i {
            0 => a0 as u8,
            1 => a1 as u8,
            6 => 0,
            7 => 255,
            k => (((6 - k as u32) * a0 + (k as u32 - 1) * a1) / 5) as u8,
        })
    };
    let bits = block[2..8].iter().rev().fold(0u64, |acc, &b| (acc << 8) | u64::from(b));
    std::array::from_fn(|i| palette[((bits >> (3 * i)) & 7) as usize])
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
        b"ATI1" | b"BC4U" => Kind::Bc4,
        b"ATI2" | b"BC5U" => Kind::Bc5,
        b"DX10" => {
            if bytes.len() < HEADER + 20 {
                return Err(Error::corrupt(CODEC, "truncated DX10 header"));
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
                79 | 80 => Kind::Bc4,
                82 | 83 => Kind::Bc5,
                94 | 95 => Kind::Bc6h { signed: false },
                96 => Kind::Bc6h { signed: true },
                97..=99 => Kind::Bc7,
                28 | 29 => bgra(32, [0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000]),
                87 | 91 => bgra(32, [0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000]),
                88 => bgra(32, [0xFF_0000, 0xFF00, 0xFF, 0]),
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
        let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
        let blocks = bytes
            .get(start..)
            .and_then(|d| d.get(..bw * bh * 16))
            .ok_or_else(|| Error::corrupt(CODEC, "truncated data"))?;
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
        return Err(Error::corrupt(CODEC, "missing header"));
    }
    let (h, w) = (le32(bytes, 12) as usize, le32(bytes, 16) as usize);
    if w == 0 || h == 0 {
        return Err(Error::corrupt(CODEC, "empty image"));
    }
    options.limits.check(w as u32, h as u32, 4, 2)?;
    let (kind, start) = kind_of(bytes)?;
    let data = &bytes[start..];
    let truncated = || Error::corrupt(CODEC, "truncated data");
    let (w32, h32) = (w as u32, h as u32);
    match kind {
        Kind::Bc1 | Kind::Bc2 | Kind::Bc3 | Kind::Bc4 | Kind::Bc5 | Kind::Bc7 => {
            let block_size = if matches!(kind, Kind::Bc1 | Kind::Bc4) { 8 } else { 16 };
            let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
            let blocks = data.get(..bw * bh * block_size).ok_or_else(truncated)?;
            let mut rgba = vec![[0u8; 4]; w * h];
            let punch = std::sync::atomic::AtomicBool::new(false);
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
                                punch.store(true, std::sync::atomic::Ordering::Relaxed);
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
                        Kind::Bc3 => {
                            let (mut px, _) = bc1_block(&block[8..], true);
                            let alpha = bc4_block(block);
                            px.iter_mut().zip(alpha).for_each(|(p, a)| p[3] = a);
                            px
                        }
                        Kind::Bc4 => bc4_block(block).map(|v| [v, v, v, 255]),
                        Kind::Bc7 => super::bcn::bc7_block(block),
                        _ => {
                            let (r, g) = (bc4_block(block), bc4_block(&block[8..]));
                            std::array::from_fn(|i| [r[i], g[i], 0, 255])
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
            let punch = punch.load(std::sync::atomic::Ordering::Relaxed);
            match kind {
                Kind::Bc4 => Image::from_u8(w32, h32, ColorType::Gray, rgba.iter().map(|p| p[0]).collect()),
                Kind::Bc5 => Image::from_u8(
                    w32,
                    h32,
                    ColorType::Rgb,
                    rgba.iter().flat_map(|p| [p[0], p[1], p[2]]).collect(),
                ),
                Kind::Bc1 if !punch => Image::from_u8(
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
            let deep = bits == 16 && luminance;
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
        ColorType::Rgba => (0x41, 32, [0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000]),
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
            ColorType::Rgb | ColorType::Rgba => {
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
