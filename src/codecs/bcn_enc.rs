//! Block compression encoders for DDS: BC1 (opaque four-colour or punch-through three-colour blocks), BC3, BC4 and BC5.
//! Endpoints come from the bounding box of the block's colours, refined once by least squares.

use crate::{BlockFormat, ColorType, Error, Image, Pixels, Result};

const CODEC: &str = "dds";

fn to_565(c: [f32; 3]) -> u16 {
    let q = |v: f32, max: f32| (v.clamp(0.0, 255.0) * max / 255.0 + 0.5) as u16;
    (q(c[0], 31.0) << 11) | (q(c[1], 63.0) << 5) | q(c[2], 31.0)
}

fn from_565(v: u16) -> [f32; 3] {
    let (r, g, b) = ((v >> 11) & 31, (v >> 5) & 63, v & 31);
    [
        f32::from(((r << 3) | (r >> 2)) as u8),
        f32::from(((g << 2) | (g >> 4)) as u8),
        f32::from(((b << 3) | (b >> 2)) as u8),
    ]
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

fn palette(c0: u16, c1: u16, four: bool) -> [[f32; 3]; 4] {
    let (a, b) = (from_565(c0), from_565(c1));
    let mix = |wa: f32, wb: f32| -> [f32; 3] { std::array::from_fn(|i| ((wa * a[i] + wb * b[i]) / (wa + wb)).floor()) };
    if four {
        [a, b, mix(2.0, 1.0), mix(1.0, 2.0)]
    } else {
        [a, b, mix(1.0, 1.0), [0.0; 3]]
    }
}

fn indices(pixels: &[[f32; 3]], alpha: &[bool], palette: &[[f32; 3]; 4], four: bool) -> (u32, f32) {
    let (mut bits, mut error) = (0u32, 0.0);
    for (i, p) in pixels.iter().enumerate() {
        let index = if !four && !alpha[i] {
            3
        } else {
            let limit = if four { 4 } else { 3 };
            (0..limit)
                .min_by(|&x, &y| distance(*p, palette[x]).total_cmp(&distance(*p, palette[y])))
                .unwrap_or(0)
        };
        if !(index == 3 && !four) {
            error += distance(*p, palette[index]);
        }
        bits |= (index as u32) << (2 * i);
    }
    (bits, error)
}

fn bc1_block(rgba: &[[u8; 4]; 16]) -> [u8; 8] {
    let punch = rgba.iter().any(|p| p[3] < 128);
    let opaque: Vec<usize> = (0..16).filter(|&i| rgba[i][3] >= 128).collect();
    let pixels: Vec<[f32; 3]> = rgba
        .iter()
        .map(|p| [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])])
        .collect();
    let alpha: Vec<bool> = rgba.iter().map(|p| p[3] >= 128).collect();
    if opaque.is_empty() {
        return [0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF];
    }
    let (mut lo, mut hi) = ([255.0f32; 3], [0.0f32; 3]);
    for &i in &opaque {
        for c in 0..3 {
            lo[c] = lo[c].min(pixels[i][c]);
            hi[c] = hi[c].max(pixels[i][c]);
        }
    }
    let inset: [f32; 3] = std::array::from_fn(|c| (hi[c] - lo[c]) / 16.0);
    let mut ends = [
        std::array::from_fn(|c| (hi[c] - inset[c]).max(0.0)),
        std::array::from_fn(|c| (lo[c] + inset[c]).min(255.0)),
    ];
    let mut best = ([0u8; 8], f32::MAX);
    for round in 0..3 {
        let (mut c0, mut c1) = (to_565(ends[0]), to_565(ends[1]));
        let four = !punch;
        if four && c0 < c1 {
            std::mem::swap(&mut c0, &mut c1);
        }
        if !four && c0 > c1 {
            std::mem::swap(&mut c0, &mut c1);
        }
        if four && c0 == c1 && opaque.len() == 16 {
            // a flat block still needs c0 > c1 for the four-colour mode, indices stay 0
            if c0 < 0xFFFF {
                c0 += 1;
            } else {
                c1 -= 1;
            }
        }
        let pal = palette(c0, c1, four);
        let (bits, error) = indices(&pixels, &alpha, &pal, four);
        if error < best.1 {
            let mut block = [0u8; 8];
            block[..2].copy_from_slice(&c0.to_le_bytes());
            block[2..4].copy_from_slice(&c1.to_le_bytes());
            block[4..].copy_from_slice(&bits.to_le_bytes());
            best = (block, error);
        }
        if round == 2 {
            break;
        }
        // least squares endpoints for the chosen indices
        let weights: [f32; 4] = if four {
            [1.0, 0.0, 2.0 / 3.0, 1.0 / 3.0]
        } else {
            [1.0, 0.0, 0.5, 0.0]
        };
        let (mut aa, mut ab, mut bb) = (0.0f32, 0.0f32, 0.0f32);
        let (mut ax, mut bx) = ([0.0f32; 3], [0.0f32; 3]);
        for &i in &opaque {
            let w = weights[((bits >> (2 * i)) & 3) as usize];
            let v = 1.0 - w;
            aa += w * w;
            ab += w * v;
            bb += v * v;
            for c in 0..3 {
                ax[c] += w * pixels[i][c];
                bx[c] += v * pixels[i][c];
            }
        }
        let det = aa * bb - ab.powi(2);
        if det.abs() < 1e-6 {
            break;
        }
        ends = [
            std::array::from_fn(|c| ((bb * ax[c] - ab * bx[c]) / det).clamp(0.0, 255.0)),
            std::array::from_fn(|c| ((aa * bx[c] - ab * ax[c]) / det).clamp(0.0, 255.0)),
        ];
    }
    best.0
}

fn bc4_block(values: &[u8; 16]) -> [u8; 8] {
    let (lo, hi) = (*values.iter().min().unwrap_or(&0), *values.iter().max().unwrap_or(&0));
    let (a0, a1) = (u32::from(hi), u32::from(lo));
    let palette: [u32; 8] = std::array::from_fn(|i| match i {
        0 => a0,
        1 => a1,
        k => ((8 - k as u32) * a0 + (k as u32 - 1) * a1) / 7,
    });
    let mut bits = 0u64;
    for (i, &v) in values.iter().enumerate() {
        let index = (0..8).min_by_key(|&k| palette[k].abs_diff(u32::from(v))).unwrap_or(0);
        bits |= (index as u64) << (3 * i);
    }
    let mut block = [0u8; 8];
    block[0] = hi;
    block[1] = lo;
    block[2..].copy_from_slice(&bits.to_le_bytes()[..6]);
    block
}

pub(crate) fn encode(image: &Image, format: BlockFormat) -> Result<Vec<u8>> {
    let Pixels::U8(samples) = image.pixels() else {
        return Err(Error::unsupported(CODEC, "block compression takes 8-bit images"));
    };
    if image.bits() != 8 {
        return Err(Error::unsupported(CODEC, "block compression takes 8-bit images"));
    }
    let (w, h) = (image.width() as usize, image.height() as usize);
    let channels = image.channels();
    let pixel = |x: usize, y: usize| -> [u8; 4] {
        let at = (y.min(h - 1) * w + x.min(w - 1)) * channels;
        let s = &samples[at..at + channels];
        match image.color() {
            ColorType::Gray => [s[0], s[0], s[0], 255],
            ColorType::GrayAlpha => [s[0], s[0], s[0], s[1]],
            ColorType::Rgb => [s[0], s[1], s[2], 255],
            ColorType::Rgba => [s[0], s[1], s[2], s[3]],
        }
    };
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    let block_size = match format {
        BlockFormat::Bc1 | BlockFormat::Bc4 => 8,
        BlockFormat::Bc2 | BlockFormat::Bc3 | BlockFormat::Bc5 => 16,
    };
    let mut out = b"DDS ".to_vec();
    let mut put = |v: u32| out.extend_from_slice(&v.to_le_bytes());
    put(124);
    put(0x1 | 0x2 | 0x4 | 0x1000 | 0x8_0000);
    put(h as u32);
    put(w as u32);
    put((bw * bh * block_size) as u32);
    put(0);
    put(1);
    (0..11).for_each(|_| put(0));
    put(32);
    put(4);
    out.extend_from_slice(match format {
        BlockFormat::Bc1 => b"DXT1",
        BlockFormat::Bc2 => b"DXT3",
        BlockFormat::Bc3 => b"DXT5",
        BlockFormat::Bc4 => b"ATI1",
        BlockFormat::Bc5 => b"ATI2",
    });
    let mut put = |v: u32| out.extend_from_slice(&v.to_le_bytes());
    (0..5).for_each(|_| put(0));
    put(0x1000);
    (0..4).for_each(|_| put(0));
    for by in 0..bh {
        for bx in 0..bw {
            let block: [[u8; 4]; 16] = std::array::from_fn(|i| pixel(bx * 4 + i % 4, by * 4 + i / 4));
            let channel = |c: usize| -> [u8; 16] { std::array::from_fn(|i| block[i][c]) };
            match format {
                BlockFormat::Bc1 => out.extend_from_slice(&bc1_block(&block)),
                BlockFormat::Bc2 => {
                    for row in 0..4 {
                        let nibble = |x: usize| (u16::from(block[row * 4 + x][3]) * 15 + 127) / 255;
                        let bits = (0..4).fold(0u16, |acc, x| acc | nibble(x) << (4 * x));
                        out.extend_from_slice(&bits.to_le_bytes());
                    }
                    out.extend_from_slice(&bc1_block(&std::array::from_fn(|i| {
                        [block[i][0], block[i][1], block[i][2], 255]
                    })));
                }
                BlockFormat::Bc3 => {
                    out.extend_from_slice(&bc4_block(&channel(3)));
                    out.extend_from_slice(&bc1_block(&std::array::from_fn(|i| {
                        [block[i][0], block[i][1], block[i][2], 255]
                    })));
                }
                BlockFormat::Bc4 => out.extend_from_slice(&bc4_block(&channel(0))),
                BlockFormat::Bc5 => {
                    out.extend_from_slice(&bc4_block(&channel(0)));
                    out.extend_from_slice(&bc4_block(&channel(1)));
                }
            }
        }
    }
    Ok(out)
}
