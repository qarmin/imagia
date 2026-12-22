//! ASTC LDR encoder for the 2D footprints: void-extent blocks for flat colour, otherwise one partition and one weight
//! plane with RGB (colour endpoint mode 8) or RGBA (mode 12) direct endpoints; translucent blocks also try a second
//! weight plane for alpha, and blocks that one line fits badly also try 2 or 3 partitions (`part`). Per block a few
//! weight grid sizes and quantisation ranges are tried; endpoints come from the principal axis of the texels, are
//! refined by least squares against the quantised weights, and the candidate with the smallest error after the real
//! block decoder wins.

use std::sync::OnceLock;

use super::{
    Footprint, MAGIC, MIN_COLOUR_RANGE, Packing, Profile, RANGES, Range, Sample, Texel, Value, block_mode,
    decode_block, partition_of, quints, trits, unquantise_colour, unquantise_weight,
};
use crate::support::unsupported;
mod part;

use imagia::{ColorType, Image, Result};

const CODEC: &str = "astc";
const RGB_MODE: u32 = 8;
const RGBA_MODE: u32 = 12;
/// Colour component selector of the second weight plane: alpha.
const ALPHA_PLANE: u32 = 3;

type Rgba = [u8; 4];

struct Table {
    /// (unquantised value, index) sorted by value.
    sorted: Vec<(u32, u32)>,
}

impl Table {
    fn new(range: Range, unquantise: impl Fn(Value) -> u32) -> Self {
        let per = match range.packing {
            Packing::Bits => 1,
            Packing::Trit => 3,
            Packing::Quint => 5,
        };
        let mut sorted: Vec<(u32, u32)> = (0..per << range.bits)
            .map(|i| {
                let value = Value {
                    low: i & ((1 << range.bits) - 1),
                    high: i >> range.bits,
                };
                (unquantise(value), i)
            })
            .collect();
        sorted.sort_unstable();
        Self { sorted }
    }

    fn nearest(&self, target: f32) -> (u32, u32) {
        let at = self.sorted.partition_point(|&(v, _)| (v as f32) < target);
        let candidates = [at.saturating_sub(1), at.min(self.sorted.len() - 1)];
        let best = candidates
            .into_iter()
            .min_by(|&a, &b| {
                let d = |i: usize| (self.sorted[i].0 as f32 - target).abs();
                d(a).total_cmp(&d(b))
            })
            .unwrap_or(0);
        (self.sorted[best].1, self.sorted[best].0)
    }
}

struct Tables {
    colour: Vec<Table>,
    weight: Vec<Table>,
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| Tables {
        colour: RANGES
            .iter()
            .map(|&r| Table::new(r, |v| u32::from(unquantise_colour(v, r))))
            .collect(),
        weight: RANGES
            .iter()
            .map(|&r| Table::new(r, |v| unquantise_weight(v, r)))
            .collect(),
    })
}

/// Appends the low `n` bits of `value` at `at` of `stream`, dropping what lies past `total`.
fn put_bits(stream: &mut u128, at: &mut u32, total: u32, value: u32, n: u32) {
    if n > 0 && *at < total {
        let n = n.min(total - *at);
        *stream |= u128::from(value & ((1 << n) - 1)) << *at;
    }
    *at += n;
}

/// Integer sequence encoding of `indices` (value `high << bits | low`) in `range`; returns the stream and its length.
fn sequence(indices: &[u32], range: Range) -> (u128, u32) {
    let total = range.stream_bits(indices.len() as u32);
    let b = range.bits;
    let low_mask = (1u32 << b) - 1;
    let mut stream = 0u128;
    let mut at = 0u32;
    match range.packing {
        Packing::Bits => {
            for &i in indices {
                put_bits(&mut stream, &mut at, total, i, b);
            }
        }
        Packing::Trit | Packing::Quint => {
            let trit = range.packing == Packing::Trit;
            let (group, layout, symbols, packed_bits): (usize, &[(usize, u32, u32)], u32, u32) = if trit {
                (5, &[(0, 0, 2), (1, 2, 2), (2, 4, 1), (3, 5, 2), (4, 7, 1)], 256, 8)
            } else {
                (3, &[(0, 0, 3), (1, 3, 2), (2, 5, 2)], 128, 7)
            };
            for chunk in indices.chunks(group) {
                let digit = |i: usize| chunk.get(i).map_or(0, |&v| v >> b);
                let low = |i: usize| chunk.get(i).map_or(0, |&v| v & low_mask);
                let start = at;
                let visible = total.min(start + group as u32 * b + packed_bits) - start;
                // Bits of the packed trits or quints past the end of the stream read as zero in the decoder.
                let effective = |symbol: u32| {
                    let (mut position, mut kept) = (0, 0);
                    for &(_, shift, n) in layout {
                        position += b;
                        for k in 0..n {
                            if position + k < visible {
                                kept |= symbol & (1 << (shift + k));
                            }
                        }
                        position += n;
                    }
                    kept
                };
                let symbol = (0..symbols)
                    .map(effective)
                    .find(|&s| {
                        let decoded: Vec<u32> = if trit { trits(s).to_vec() } else { quints(s).to_vec() };
                        (0..chunk.len()).all(|i| decoded[i] == digit(i))
                    })
                    .unwrap_or(0);
                for &(i, shift, n) in layout {
                    put_bits(&mut stream, &mut at, total, low(i), b);
                    put_bits(&mut stream, &mut at, total, symbol >> shift, n);
                }
            }
        }
    }
    (stream, total)
}

/// The weight grid positions and their bilinear coefficients (in sixteenths) of every texel, as the decoder infills.
fn infill_taps(bw: u32, bh: u32, gw: u32, gh: u32) -> Vec<[(usize, u32); 4]> {
    let ds = (1024 + bw / 2) / (bw - 1);
    let dt = (1024 + bh / 2) / (bh - 1);
    let mut taps = Vec::with_capacity((bw * bh) as usize);
    for y in 0..bh {
        for x in 0..bw {
            let gs = (ds * x * (gw - 1) + 32) >> 6;
            let gt = (dt * y * (gh - 1) + 32) >> 6;
            let (js, fs, jt, ft) = (gs >> 4, gs & 0xF, gt >> 4, gt & 0xF);
            let w11 = (fs * ft + 8) >> 4;
            let (w10, w01) = (ft - w11, fs - w11);
            let w00 = 16 + w11 - fs - ft;
            let v0 = (js + jt * gw) as usize;
            let gw = gw as usize;
            taps.push([(v0, w00), (v0 + 1, w01), (v0 + gw, w10), (v0 + gw + 1, w11)]);
        }
    }
    taps
}

#[derive(Clone, Copy)]
struct Config {
    mode: u32,
    gw: u32,
    gh: u32,
    range: usize,
    weight_bits: u32,
    dual: bool,
    /// First bit of the colour endpoint stream: 17 with one partition, 29 with several (and one shared mode).
    colour_start: u32,
}

/// Weight grid and range choices a footprint can use, for opaque (6 values) or translucent (8 values) endpoints;
/// `dual` selects the two weight plane modes (alpha gets its own weights).
fn configs(bw: u32, bh: u32, values: u32, dual: bool, colour_start: u32) -> Vec<Config> {
    let planes = 1 + u32::from(dual);
    let mut all: Vec<Config> = Vec::new();
    for mode in 0..2048 {
        let Some((gw, gh, range, is_dual)) = block_mode(mode) else {
            continue;
        };
        if is_dual != dual {
            continue;
        }
        let count = gw * gh * planes;
        let weight_bits = RANGES[range].stream_bits(count);
        if gw > bw || gh > bh || count > 64 || !(24..=96).contains(&weight_bits) {
            continue;
        }
        let colour_bits = 128 - colour_start - 2 * u32::from(dual) - weight_bits;
        if RANGES[MIN_COLOUR_RANGE].stream_bits(values) > colour_bits {
            continue;
        }
        if !all.iter().any(|c| (c.gw, c.gh, c.range) == (gw, gh, range)) {
            all.push(Config {
                mode,
                gw,
                gh,
                range,
                weight_bits,
                dual,
                colour_start,
            });
        }
    }
    let aspect = (bw as f32 / bh as f32).ln();
    let mut grids: Vec<(u32, u32)> = all.iter().map(|c| (c.gw, c.gh)).collect();
    grids.sort_unstable();
    grids.dedup();
    grids.sort_by_key(|&(w, h)| std::cmp::Reverse(w * h));
    let fitting: Vec<(u32, u32)> = grids
        .iter()
        .copied()
        .filter(|&(w, h)| ((w as f32 / h as f32).ln() - aspect).abs() <= 0.5)
        .collect();
    let chosen: Vec<(u32, u32)> = if fitting.is_empty() { grids } else { fitting }
        .into_iter()
        .take(4)
        .collect();
    let mut out = Vec::new();
    for (w, h) in chosen {
        let mut of_grid: Vec<Config> = all.iter().copied().filter(|c| (c.gw, c.gh) == (w, h)).collect();
        of_grid.sort_by_key(|c| std::cmp::Reverse(c.range));
        out.extend(of_grid.into_iter().take(2));
    }
    out
}

struct Candidates {
    rgb: Vec<Config>,
    rgba: Vec<Config>,
    rgba_dual: Vec<Config>,
    /// Configs for 2 partitions (RGB, RGBA) and 3 partitions (RGB).
    split: [Vec<Config>; 3],
    /// Partition index of every texel for every seed, for 2 and 3 partitions.
    labels: [Vec<Vec<u8>>; 2],
}

fn flat_block(colour: Rgba) -> [u8; 16] {
    let mut block = 0x1FCu128 | (1 << 10) | (1 << 11);
    for i in 0..4 {
        block |= 0x1FFFu128 << (12 + 13 * i);
    }
    for (i, &c) in colour.iter().enumerate() {
        block |= u128::from(u16::from(c) * 257) << (64 + 16 * i);
    }
    block.to_le_bytes()
}

fn quantise_ends(ends: &[[f32; 4]; 2], channels: usize, range: usize) -> ([u32; 8], [[f32; 4]; 2]) {
    let table = &tables().colour[range];
    let mut indices = [0u32; 8];
    let mut real = [[0.0f32; 4]; 2];
    for c in 0..channels {
        for e in 0..2 {
            let (index, value) = table.nearest(ends[e][c]);
            indices[2 * c + e] = index;
            real[e][c] = value as f32;
        }
    }
    (indices, real)
}

/// Quantised endpoints with the pair ordered so the decoder does not blue-contract them.
fn quantise_ordered(ends: &[[f32; 4]; 2], channels: usize, range: usize) -> ([u32; 8], [[f32; 4]; 2]) {
    let (colour, real) = quantise_ends(ends, channels, range);
    if real[1][..3].iter().sum::<f32>() >= real[0][..3].iter().sum::<f32>() {
        return (colour, real);
    }
    let mut c = colour;
    for k in 0..3 {
        c.swap(2 * k, 2 * k + 1);
    }
    let mut r = [real[1], real[0]];
    if channels == 4 {
        (r[0][3], r[1][3]) = (real[0][3], real[1][3]);
    }
    (c, r)
}

fn assemble(config: Config, mode: u32, colour: &[u32], colour_range: usize, weights: &[u32]) -> [u8; 16] {
    let mut block = u128::from(config.mode) | (u128::from(mode) << 13);
    let (colour_stream, _) = sequence(colour, RANGES[colour_range]);
    block |= colour_stream << 17;
    let (weight_stream, _) = sequence(weights, RANGES[config.range]);
    block |= weight_stream.reverse_bits();
    if config.dual {
        block |= u128::from(ALPHA_PLANE) << (128 - config.weight_bits - 2);
    }
    block.to_le_bytes()
}

fn colour_range_for(config: Config, values: u32) -> usize {
    let colour_bits = 128 - config.colour_start - 2 * u32::from(config.dual) - config.weight_bits;
    (MIN_COLOUR_RANGE..RANGES.len())
        .rev()
        .find(|&r| RANGES[r].stream_bits(values) <= colour_bits)
        .unwrap_or(MIN_COLOUR_RANGE)
}

/// Error (sum of squares over RGBA) of the block as the decoder reconstructs it.
fn block_error(block: &[u8; 16], footprint: Footprint, pixels: &[Rgba]) -> u64 {
    let mut texels = [Texel::Error; 144];
    decode_block(block, footprint, &mut texels);
    pixels
        .iter()
        .zip(&texels)
        .map(|(p, t)| match t {
            Texel::Rgba(s) => (0..4)
                .map(|c| {
                    let v = match s[c] {
                        Sample::Unorm(v) => (v >> 8) as i64,
                        Sample::Half(_) => 0,
                    };
                    (v - i64::from(p[c])).pow(2) as u64
                })
                .sum(),
            Texel::Error => u64::MAX / 1024,
        })
        .sum()
}

fn principal_ends(pixels: &[Rgba], channels: usize) -> [[f32; 4]; 2] {
    let n = pixels.len() as f32;
    let mut mean = [0.0f32; 4];
    for p in pixels {
        for c in 0..channels {
            mean[c] += f32::from(p[c]) / n;
        }
    }
    let mut cov = [[0.0f32; 4]; 4];
    for p in pixels {
        let d: [f32; 4] = std::array::from_fn(|c| f32::from(p[c]) - mean[c]);
        for i in 0..channels {
            for j in 0..channels {
                cov[i][j] += d[i] * d[j];
            }
        }
    }
    let mut axis = [1.0f32; 4];
    for c in channels..4 {
        axis[c] = 0.0;
    }
    for _ in 0..8 {
        let next: [f32; 4] = std::array::from_fn(|i| (0..channels).map(|j| cov[i][j] * axis[j]).sum());
        let norm = next.iter().map(|v| v * v).sum::<f32>().sqrt();
        if norm < 1e-6 {
            break;
        }
        axis = next.map(|v| v / norm);
    }
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for p in pixels {
        let t: f32 = (0..channels).map(|c| (f32::from(p[c]) - mean[c]) * axis[c]).sum();
        lo = lo.min(t);
        hi = hi.max(t);
    }
    let end = |t: f32| -> [f32; 4] {
        std::array::from_fn(|c| {
            if c < channels {
                (mean[c] + axis[c] * t).clamp(0.0, 255.0)
            } else {
                255.0
            }
        })
    };
    let mut ends = [end(lo), end(hi)];
    let sum = |e: &[f32; 4]| e[..3].iter().sum::<f32>();
    if sum(&ends[1]) < sum(&ends[0]) {
        ends.swap(0, 1);
    }
    ends
}

/// Ideal weights (0..1) of the texels for the endpoints, measured over the channels of one weight plane.
fn ideal_weights(pixels: &[Rgba], ends: &[[f32; 4]; 2], plane: Range2) -> Vec<f32> {
    let d: [f32; 4] = std::array::from_fn(|c| ends[1][c] - ends[0][c]);
    let len2: f32 = plane.clone().map(|c| d[c] * d[c]).sum();
    pixels
        .iter()
        .map(|p| {
            if len2 < 1e-3 {
                return 0.0;
            }
            let t: f32 = plane.clone().map(|c| (f32::from(p[c]) - ends[0][c]) * d[c]).sum();
            (t / len2).clamp(0.0, 1.0)
        })
        .collect()
}

type Range2 = std::ops::Range<usize>;

fn try_config(
    pixels: &[Rgba],
    footprint: Footprint,
    config: Config,
    cem: u32,
    start: &[[f32; 4]; 2],
) -> Option<([u8; 16], u64)> {
    let channels = if cem == RGBA_MODE { 4 } else { 3 };
    let values = 2 * channels as u32;
    let planes: Vec<Range2> = if config.dual {
        vec![0..3, 3..4]
    } else {
        std::iter::once(0..channels).collect()
    };
    let colour_range = colour_range_for(config, values);
    let weight_table = &tables().weight[config.range];
    let taps = infill_taps(footprint.width, footprint.height, config.gw, config.gh);
    let grid_len = (config.gw * config.gh) as usize;
    let mut ends = *start;
    let mut best: Option<([u8; 16], u64)> = None;
    for round in 0..3 {
        let (colour, real) = quantise_ordered(&ends, channels, colour_range);
        let mut indices = vec![0u32; grid_len * planes.len()];
        let mut grids = Vec::new();
        for (p, plane) in planes.iter().enumerate() {
            let ideal = ideal_weights(pixels, &real, plane.clone());
            let mut num = vec![0.0f32; grid_len];
            let mut den = vec![0.0f32; grid_len];
            for (t, tap) in taps.iter().enumerate() {
                for &(k, w) in tap {
                    if w > 0 && k < grid_len {
                        num[k] += w as f32 * ideal[t];
                        den[k] += w as f32;
                    }
                }
            }
            let mut grid = Vec::with_capacity(grid_len);
            for k in 0..grid_len {
                let target = if den[k] > 0.0 { num[k] / den[k] } else { 0.0 };
                let (index, value) = weight_table.nearest(target * 64.0);
                indices[k * planes.len() + p] = index;
                grid.push(value);
            }
            grids.push(grid);
        }
        let block = assemble(config, cem, &colour[..values as usize], colour_range, &indices);
        let error = block_error(&block, footprint, pixels);
        if best.as_ref().is_none_or(|b| error < b.1) {
            best = Some((block, error));
        }
        if round == 2 {
            break;
        }
        let mut refined = ends;
        for (plane, grid) in planes.iter().zip(&grids) {
            let texel_weights: Vec<f32> = taps
                .iter()
                .map(|tap| {
                    let sum: u32 = tap.iter().map(|&(k, w)| grid.get(k).copied().unwrap_or(0) * w).sum();
                    ((sum + 8) >> 4) as f32 / 64.0
                })
                .collect();
            let Some(plane_ends) = least_squares_ends(pixels, &texel_weights, plane.clone()) else {
                return best;
            };
            for c in plane.clone() {
                refined[0][c] = plane_ends[0][c];
                refined[1][c] = plane_ends[1][c];
            }
        }
        ends = refined;
    }
    best
}

/// Endpoints that minimise the squared error of `e0 (1 - w) + e1 w` against the texels, for the channels of a plane.
fn least_squares_ends(pixels: &[Rgba], weights: &[f32], channels: Range2) -> Option<[[f32; 4]; 2]> {
    let (mut a11, mut a12, mut a22) = (0.0f32, 0.0f32, 0.0f32);
    for &w in weights {
        let (u, v) = (1.0 - w, w);
        a11 += u * u;
        a12 += u * v;
        a22 += v * v;
    }
    let det = a11 * a22 - a12.powi(2);
    if det.abs() < 1e-4 {
        return None;
    }
    let mut ends = [[255.0f32; 4]; 2];
    for c in channels {
        let (mut b1, mut b2) = (0.0f32, 0.0f32);
        for (p, &w) in pixels.iter().zip(weights) {
            let value = f32::from(p[c]);
            b1 += (1.0 - w) * value;
            b2 += w * value;
        }
        ends[0][c] = ((a22 * b1 - a12 * b2) / det).clamp(0.0, 255.0);
        ends[1][c] = ((a11 * b2 - a12 * b1) / det).clamp(0.0, 255.0);
    }
    Some(ends)
}

fn encode_block(pixels: &[Rgba], footprint: Footprint, candidates: &Candidates) -> [u8; 16] {
    if pixels.iter().all(|p| *p == pixels[0]) {
        return flat_block(pixels[0]);
    }
    let alpha = pixels.iter().any(|p| p[3] != 255);
    let (cem, list) = if alpha {
        (RGBA_MODE, &candidates.rgba)
    } else {
        (RGB_MODE, &candidates.rgb)
    };
    let channels = if alpha { 4 } else { 3 };
    let start = principal_ends(pixels, channels);
    let mut best: Option<([u8; 16], u64)> = None;
    let mut dual_start = principal_ends(pixels, 3);
    let (lo, hi) = pixels
        .iter()
        .fold((255u8, 0u8), |(lo, hi), p| (lo.min(p[3]), hi.max(p[3])));
    dual_start[0][3] = f32::from(lo);
    dual_start[1][3] = f32::from(hi);
    let dual: &[Config] = if alpha && lo != hi { &candidates.rgba_dual } else { &[] };
    for &config in list.iter().chain(dual) {
        let start = if config.dual { &dual_start } else { &start };
        if let Some((block, error)) = try_config(pixels, footprint, config, cem, start)
            && best.as_ref().is_none_or(|b| error < b.1)
        {
            best = Some((block, error));
        }
    }
    if let Some(single) = &best
        && single.1 > 4 * pixels.len() as u64
    {
        for (block, error) in part::split_candidates(pixels, footprint, candidates, cem, alpha) {
            if error < best.as_ref().map_or(u64::MAX, |b| b.1) {
                best = Some((block, error));
            }
        }
    }
    best.map_or_else(|| flat_block(pixels[0]), |b| b.0)
}

pub fn encode(image: &Image, bw: u32, bh: u32, threads: usize) -> Result<Vec<u8>> {
    if !super::SIZES.contains(&(bw, bh)) {
        return Err(unsupported(CODEC, format!("block footprint {bw}x{bh}")));
    }
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w > 0xFF_FFFF || h > 0xFF_FFFF {
        return Err(unsupported(CODEC, "images above 16777215 pixels in a direction"));
    }
    let channels = image.channels();
    if image.color() == ColorType::Cmyk {
        return Err(unsupported(CODEC, "CMYK images"));
    }
    let max = u32::from(image.max_value());
    let samples = image.samples_u16();
    let scale = |v: u16| ((u32::from(v) * 255 + max / 2) / max) as u8;
    let pixel = |x: usize, y: usize| -> Rgba {
        let at = (y.min(h - 1) * w + x.min(w - 1)) * channels;
        let s = &samples[at..at + channels];
        match image.color() {
            ColorType::Gray => {
                let g = scale(s[0]);
                [g, g, g, 255]
            }
            ColorType::GrayAlpha => {
                let g = scale(s[0]);
                [g, g, g, scale(s[1])]
            }
            ColorType::Rgb => [scale(s[0]), scale(s[1]), scale(s[2]), 255],
            ColorType::Rgba | ColorType::Cmyk => [scale(s[0]), scale(s[1]), scale(s[2]), scale(s[3])],
        }
    };
    let footprint = Footprint {
        width: bw,
        height: bh,
        profile: Profile::Ldr,
    };
    let candidates = Candidates {
        rgb: configs(bw, bh, 6, false, 17),
        rgba: configs(bw, bh, 8, false, 17),
        rgba_dual: configs(bw, bh, 8, true, 17),
        split: [
            configs(bw, bh, 12, false, 29),
            configs(bw, bh, 16, false, 29),
            configs(bw, bh, 18, false, 29),
        ],
        labels: [2, 3].map(|n| part::seed_labels(bw, bh, n)),
    };
    let blocks_x = w.div_ceil(bw as usize);
    let blocks_y = h.div_ceil(bh as usize);
    let mut out = Vec::with_capacity(16 + blocks_x * blocks_y * 16);
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&[bw as u8, bh as u8, 1]);
    for v in [w, h, 1] {
        out.extend_from_slice(&(v as u32).to_le_bytes()[..3]);
    }
    let mut blocks = vec![0u8; blocks_x * blocks_y * 16];
    let threads = if w * h >= crate::threads::MIN_PARALLEL_BYTES / 16 {
        threads
    } else {
        1
    };
    crate::threads::for_each_chunk_mut(&mut blocks, blocks_x * 16, threads, |by, row| {
        let mut pixels = Vec::with_capacity((bw * bh) as usize);
        for bx in 0..blocks_x {
            pixels.clear();
            for y in 0..bh as usize {
                for x in 0..bw as usize {
                    pixels.push(pixel(bx * bw as usize + x, by * bh as usize + y));
                }
            }
            row[bx * 16..bx * 16 + 16].copy_from_slice(&encode_block(&pixels, footprint, &candidates));
        }
    });
    out.extend_from_slice(&blocks);
    Ok(out)
}
