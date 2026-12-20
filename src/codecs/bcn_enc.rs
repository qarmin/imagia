//! Block compression encoders for DDS: BC1 (opaque four-colour or punch-through three-colour blocks), BC3, BC4, BC5 and BC7 (mode 6 and, for opaque blocks, modes 0 to 3).
//! Endpoints come from the bounding box of the block's colours, refined once by least squares.

use crate::{BlockFormat, ColorType, Error, Image, Pixels, Result, prelude::*};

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
    let mix =
        |wa: f32, wb: f32| -> [f32; 3] { core::array::from_fn(|i| ((wa * a[i] + wb * b[i]) / (wa + wb)).floor()) };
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
        if index != 3 || four {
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
    let inset: [f32; 3] = core::array::from_fn(|c| (hi[c] - lo[c]) / 16.0);
    let mut ends = [
        core::array::from_fn(|c| (hi[c] - inset[c]).max(0.0)),
        core::array::from_fn(|c| (lo[c] + inset[c]).min(255.0)),
    ];
    let mut best = ([0u8; 8], f32::MAX);
    for round in 0..3 {
        let (mut c0, mut c1) = (to_565(ends[0]), to_565(ends[1]));
        let four = !punch;
        if four && c0 < c1 {
            core::mem::swap(&mut c0, &mut c1);
        }
        if !four && c0 > c1 {
            core::mem::swap(&mut c0, &mut c1);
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
            core::array::from_fn(|c| ((bb * ax[c] - ab * bx[c]) / det).clamp(0.0, 255.0)),
            core::array::from_fn(|c| ((aa * bx[c] - ab * ax[c]) / det).clamp(0.0, 255.0)),
        ];
    }
    best.0
}

fn bc4_block(values: &[u8; 16]) -> [u8; 8] {
    let (lo, hi) = (*values.iter().min().unwrap_or(&0), *values.iter().max().unwrap_or(&0));
    let (a0, a1) = (u32::from(hi), u32::from(lo));
    let palette: [u32; 8] = core::array::from_fn(|i| match i {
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

const BC7_WEIGHTS: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

/// The 7-bit endpoint values and the shared p-bit that come closest to the 8-bit RGBA endpoint `v`.
fn bc7_quantise(v: [f32; 4]) -> ([u8; 4], u8) {
    let mut best = ([0u8; 4], 0u8, f32::MAX);
    for p in 0..2u8 {
        let e: [u8; 4] =
            core::array::from_fn(|c| ((v[c].clamp(0.0, 255.0) - f32::from(p)) / 2.0 + 0.5).clamp(0.0, 127.0) as u8);
        let error: f32 = (0..4).map(|c| (v[c] - f32::from(e[c] << 1 | p)).powi(2)).sum();
        if error < best.2 {
            best = (e, p, error);
        }
    }
    (best.0, best.1)
}

/// Endpoints on the principal axis of the block's colours.
fn bc7_principal_ends(rgba: &[[u8; 4]; 16]) -> [[f32; 4]; 2] {
    let mut mean = [0.0f32; 4];
    for p in rgba {
        for c in 0..4 {
            mean[c] += f32::from(p[c]) / 16.0;
        }
    }
    let mut covariance = [[0.0f32; 4]; 4];
    for p in rgba {
        let d: [f32; 4] = core::array::from_fn(|c| f32::from(p[c]) - mean[c]);
        for i in 0..4 {
            for j in 0..4 {
                covariance[i][j] += d[i] * d[j];
            }
        }
    }
    let mut axis = [1.0f32, 1.0, 1.0, 1.0];
    for _ in 0..8 {
        let next: [f32; 4] = core::array::from_fn(|i| (0..4).map(|j| covariance[i][j] * axis[j]).sum());
        let length = next.iter().map(|v| v * v).sum::<f32>().sqrt();
        if length < 1e-6 {
            break;
        }
        axis = next.map(|v| v / length);
    }
    let projection = |p: &[u8; 4]| -> f32 { (0..4).map(|c| (f32::from(p[c]) - mean[c]) * axis[c]).sum() };
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for p in rgba {
        let t = projection(p);
        lo = lo.min(t);
        hi = hi.max(t);
    }
    [
        core::array::from_fn(|c| (mean[c] + axis[c] * lo).clamp(0.0, 255.0)),
        core::array::from_fn(|c| (mean[c] + axis[c] * hi).clamp(0.0, 255.0)),
    ]
}

fn bc7_mode6_block(rgba: &[[u8; 4]; 16]) -> (u64, [u8; 16]) {
    let (mut lo, mut hi) = ([255.0f32; 4], [0.0f32; 4]);
    for p in rgba {
        for c in 0..4 {
            lo[c] = lo[c].min(f32::from(p[c]));
            hi[c] = hi[c].max(f32::from(p[c]));
        }
    }
    let mut best: (u64, Bc7Ends) = (u64::MAX, [([0; 4], 0); 2]);
    for mut ends in [[lo, hi], bc7_principal_ends(rgba)] {
        let candidate = bc7_refine(rgba, &mut ends);
        if candidate.0 < best.0 {
            best = candidate;
        }
    }
    let (_, index) = bc7_assign(rgba, &best.1);
    (best.0, bc7_pack(best.1, index).to_le_bytes())
}

fn bc7_block(rgba: &[[u8; 4]; 16]) -> [u8; 16] {
    let (error, block) = bc7_mode6_block(rgba);
    if error == 0 {
        return block;
    }
    let mut best = (error, block);
    for candidate in [super::bcn_enc_subsets::block(rgba), super::bcn_enc_alpha::block(rgba)]
        .into_iter()
        .flatten()
    {
        if candidate.0 < best.0 {
            best = candidate;
        }
    }
    best.1
}

type Bc7Ends = [([u8; 4], u8); 2];

fn bc7_value(q: ([u8; 4], u8), c: usize) -> u32 {
    u32::from(q.0[c] << 1 | q.1)
}

/// Best index per pixel for the given endpoints, the total squared error and the indices.
fn bc7_assign(rgba: &[[u8; 4]; 16], quant: &Bc7Ends) -> (u64, [usize; 16]) {
    let mut palette = [[0u32; 4]; 16];
    for (k, entry) in palette.iter_mut().enumerate() {
        let w = BC7_WEIGHTS[k];
        for (c, v) in entry.iter_mut().enumerate() {
            *v = (bc7_value(quant[0], c) * (64 - w) + bc7_value(quant[1], c) * w + 32) >> 6;
        }
    }
    let mut index = [0usize; 16];
    let mut error = 0u64;
    for (i, p) in rgba.iter().enumerate() {
        let (k, e) = palette
            .iter()
            .enumerate()
            .map(|(k, entry)| {
                let e: u64 = (0..4)
                    .map(|c| u64::from(entry[c].abs_diff(u32::from(p[c])).pow(2)))
                    .sum();
                (k, e)
            })
            .min_by_key(|&(_, e)| e)
            .unwrap_or((0, 0));
        index[i] = k;
        error += e;
    }
    (error, index)
}

fn bc7_pack(mut quant: Bc7Ends, mut index: [usize; 16]) -> u128 {
    if index[0] >= 8 {
        quant.swap(0, 1);
        for k in &mut index {
            *k = 15 - *k;
        }
    }
    let mut bits = 0u128;
    let mut at = 0u32;
    let mut put = |value: u32, n: u32| {
        bits |= u128::from(value) << at;
        at += n;
    };
    put(1 << 6, 7);
    for c in 0..4 {
        put(u32::from(quant[0].0[c]), 7);
        put(u32::from(quant[1].0[c]), 7);
    }
    put(u32::from(quant[0].1), 1);
    put(u32::from(quant[1].1), 1);
    for (i, &k) in index.iter().enumerate() {
        put(k as u32, if i == 0 { 3 } else { 4 });
    }
    bits
}

/// Alternates between assigning indices and least-squares endpoints, then nudges the quantised endpoints by one step
/// while that lowers the error; returns the best endpoints with their error.
fn bc7_refine(rgba: &[[u8; 4]; 16], ends: &mut [[f32; 4]; 2]) -> (u64, Bc7Ends) {
    let mut best: (u64, Bc7Ends) = (u64::MAX, [([0; 4], 0); 2]);
    for round in 0..6 {
        let quant = [bc7_quantise(ends[0]), bc7_quantise(ends[1])];
        let (error, index) = bc7_assign(rgba, &quant);
        if error < best.0 {
            best = (error, quant);
        }
        if round == 5 || error == 0 {
            break;
        }
        let (mut aa, mut ab, mut bb) = (0.0f32, 0.0f32, 0.0f32);
        let (mut ax, mut bx) = ([0.0f32; 4], [0.0f32; 4]);
        for (i, p) in rgba.iter().enumerate() {
            let t = BC7_WEIGHTS[index[i]] as f32 / 64.0;
            let (w, v) = (1.0 - t, t);
            aa += w * w;
            ab += w * v;
            bb += v * v;
            for c in 0..4 {
                ax[c] += w * f32::from(p[c]);
                bx[c] += v * f32::from(p[c]);
            }
        }
        #[allow(clippy::suspicious_operation_groupings)]
        let det = aa * bb - ab * ab;
        if det.abs() < 1e-6 {
            break;
        }
        *ends = [
            core::array::from_fn(|c| ((bb * ax[c] - ab * bx[c]) / det).clamp(0.0, 255.0)),
            core::array::from_fn(|c| ((aa * bx[c] - ab * ax[c]) / det).clamp(0.0, 255.0)),
        ];
    }
    let mut improved = true;
    while improved && best.0 > 0 {
        improved = false;
        for end in 0..2 {
            for c in 0..5 {
                for delta in [-1i32, 1] {
                    let mut trial = best.1;
                    if c == 4 {
                        trial[end].1 ^= 1;
                        if delta == 1 {
                            continue;
                        }
                    } else {
                        let v = i32::from(trial[end].0[c]) + delta;
                        if !(0..128).contains(&v) {
                            continue;
                        }
                        trial[end].0[c] = v as u8;
                    }
                    let (error, _) = bc7_assign(rgba, &trial);
                    if error < best.0 {
                        best = (error, trial);
                        improved = true;
                    }
                }
            }
        }
    }
    best
}

pub(crate) const fn block_bytes(format: BlockFormat) -> usize {
    match format {
        BlockFormat::Bc1 | BlockFormat::Bc4 => 8,
        BlockFormat::Bc2 | BlockFormat::Bc3 | BlockFormat::Bc5 | BlockFormat::Bc7 => 16,
    }
}

pub(crate) fn encode(image: &Image, format: BlockFormat, threads: usize) -> Result<Vec<u8>> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    let block_size = block_bytes(format);
    let blocks = encode_blocks(image, format, threads)?;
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
        BlockFormat::Bc7 => b"DX10",
    });
    let mut put = |v: u32| out.extend_from_slice(&v.to_le_bytes());
    (0..5).for_each(|_| put(0));
    put(0x1000);
    (0..4).for_each(|_| put(0));
    if format == BlockFormat::Bc7 {
        // DXT10 header: DXGI_FORMAT_BC7_UNORM, 2D texture, no flags, one array element, alpha mode unknown
        [98, 3, 0, 1, 0].into_iter().for_each(&mut put);
    }
    out.extend_from_slice(&blocks);
    Ok(out)
}

/// The compressed 4x4 blocks in row-major order, without any container.
pub(crate) fn encode_blocks(image: &Image, format: BlockFormat, threads: usize) -> Result<Vec<u8>> {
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
            ColorType::Rgba | ColorType::Cmyk => [s[0], s[1], s[2], s[3]],
        }
    };
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    let block_size = block_bytes(format);
    let block_rows: Vec<usize> = (0..bh).collect();
    let row_threads = if w * h >= crate::threading::MIN_PARALLEL_BYTES / 4 {
        threads
    } else {
        1
    };
    let encoded = crate::threading::map_parallel(&block_rows, row_threads, |&by| {
        let mut out = Vec::with_capacity(bw * block_size);
        for bx in 0..bw {
            let block: [[u8; 4]; 16] = core::array::from_fn(|i| pixel(bx * 4 + i % 4, by * 4 + i / 4));
            let channel = |c: usize| -> [u8; 16] { core::array::from_fn(|i| block[i][c]) };
            match format {
                BlockFormat::Bc1 => out.extend_from_slice(&bc1_block(&block)),
                BlockFormat::Bc2 => {
                    for row in 0..4 {
                        let nibble = |x: usize| (u16::from(block[row * 4 + x][3]) * 15 + 127) / 255;
                        let bits = (0..4).fold(0u16, |acc, x| acc | nibble(x) << (4 * x));
                        out.extend_from_slice(&bits.to_le_bytes());
                    }
                    out.extend_from_slice(&bc1_block(&core::array::from_fn(|i| {
                        [block[i][0], block[i][1], block[i][2], 255]
                    })));
                }
                BlockFormat::Bc3 => {
                    out.extend_from_slice(&bc4_block(&channel(3)));
                    out.extend_from_slice(&bc1_block(&core::array::from_fn(|i| {
                        [block[i][0], block[i][1], block[i][2], 255]
                    })));
                }
                BlockFormat::Bc7 => out.extend_from_slice(&bc7_block(&block)),
                BlockFormat::Bc4 => out.extend_from_slice(&bc4_block(&channel(0))),
                BlockFormat::Bc5 => {
                    out.extend_from_slice(&bc4_block(&channel(0)));
                    out.extend_from_slice(&bc4_block(&channel(1)));
                }
            }
        }
        out
    });
    Ok(encoded.concat())
}

/// The BC6H blocks in row-major order, without any container.
pub(crate) fn encode_bc6h_blocks(image: &crate::FloatImage, threads: usize, signed: bool) -> Vec<u8> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let channels = image.channels();
    let data = image.data();
    let pixel = |x: usize, y: usize| -> [f32; 3] {
        let s = &data[(y.min(h - 1) * w + x.min(w - 1)) * channels..][..channels];
        match image.color() {
            ColorType::Gray | ColorType::GrayAlpha => [s[0]; 3],
            _ => [s[0], s[1], s[2]],
        }
    };
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    let block_rows: Vec<usize> = (0..bh).collect();
    let row_threads = if w * h >= crate::threading::MIN_PARALLEL_BYTES / 16 {
        threads
    } else {
        1
    };
    let encoded = crate::threading::map_parallel(&block_rows, row_threads, |&by| {
        let mut row = Vec::with_capacity(bw * 16);
        for bx in 0..bw {
            let block: [[f32; 3]; 16] = core::array::from_fn(|i| pixel(bx * 4 + i % 4, by * 4 + i / 4));
            row.extend_from_slice(&super::bcn_enc_bc6h::block(&block, signed));
        }
        row
    });
    encoded.concat()
}

/// BC6H (all modes, unsigned or with `signed` `BC6H_SF16`) DDS file with a DX10 header from a linear float picture; alpha is dropped and
/// gray becomes RGB. Negative samples become 0 when unsigned, samples above 65504 are clamped.
pub(crate) fn encode_bc6h(image: &crate::FloatImage, threads: usize, signed: bool) -> Vec<u8> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    let mut out = b"DDS ".to_vec();
    let put = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
    put(&mut out, 124);
    put(&mut out, 0x1 | 0x2 | 0x4 | 0x1000 | 0x8_0000);
    put(&mut out, h as u32);
    put(&mut out, w as u32);
    put(&mut out, (bw * bh * 16) as u32);
    put(&mut out, 0);
    put(&mut out, 1);
    for _ in 0..11 {
        put(&mut out, 0);
    }
    put(&mut out, 32);
    put(&mut out, 4);
    out.extend_from_slice(b"DX10");
    for _ in 0..5 {
        put(&mut out, 0);
    }
    put(&mut out, 0x1000);
    for _ in 0..4 {
        put(&mut out, 0);
    }
    // DXT10 header: DXGI_FORMAT_BC6H_UF16 or _SF16, 2D texture, no flags, one array element, alpha mode unknown
    for v in [if signed { 96 } else { 95 }, 3, 0, 1, 0] {
        put(&mut out, v);
    }
    out.extend(encode_bc6h_blocks(image, threads, signed));
    out
}
