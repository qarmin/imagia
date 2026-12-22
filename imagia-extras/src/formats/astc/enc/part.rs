//! Blocks with 2 or 3 partitions that share one colour endpoint mode (RGB or RGBA direct endpoints, one weight plane).

use super::{
    Candidates, Config, Footprint, RGB_MODE, RGBA_MODE, Rgba, block_error, colour_range_for, infill_taps,
    least_squares_ends, partition_of, principal_ends, quantise_ordered, sequence, tables,
};
use crate::formats::astc::RANGES;

/// Seeds kept per partition count for the full encode.
const SEEDS_KEPT: usize = 2;
/// Weight grid and range choices tried per seed.
const CONFIGS_TRIED: usize = 4;

pub(super) fn seed_labels(bw: u32, bh: u32, partitions: u32) -> Vec<Vec<u8>> {
    let small = bw * bh < 31;
    (0..1024)
        .map(|seed| {
            (0..bh)
                .flat_map(|y| (0..bw).map(move |x| (x, y)))
                .map(|(x, y)| partition_of(seed, x, y, partitions, small) as u8)
                .collect()
        })
        .collect()
}

/// Sum of squared distances of the texels to the mean of their partition; `None` if a partition is empty.
fn spread(pixels: &[Rgba], labels: &[u8], partitions: usize, channels: usize) -> Option<f32> {
    let mut sum = [[0.0f32; 4]; 3];
    let mut count = [0.0f32; 3];
    for (p, &l) in pixels.iter().zip(labels) {
        count[l as usize] += 1.0;
        for c in 0..channels {
            sum[l as usize][c] += f32::from(p[c]);
        }
    }
    if count[..partitions].contains(&0.0) {
        return None;
    }
    let mut total = 0.0;
    for (p, &l) in pixels.iter().zip(labels) {
        for c in 0..channels {
            total += (f32::from(p[c]) - sum[l as usize][c] / count[l as usize]).powi(2);
        }
    }
    Some(total)
}

pub(super) fn split_candidates(
    pixels: &[Rgba],
    footprint: Footprint,
    candidates: &Candidates,
    cem: u32,
    alpha: bool,
) -> Vec<([u8; 16], u64)> {
    let channels = if alpha { 4 } else { 3 };
    let mut out = Vec::new();
    for partitions in 2..=if alpha { 2 } else { 3 } {
        let configs = match (alpha, partitions) {
            (false, 2) => &candidates.split[0],
            (true, _) => &candidates.split[1],
            _ => &candidates.split[2],
        };
        let mut ranked: Vec<(f32, usize)> = candidates.labels[partitions - 2]
            .iter()
            .enumerate()
            .filter_map(|(seed, labels)| Some((spread(pixels, labels, partitions, channels)?, seed)))
            .collect();
        ranked.sort_by(|a, b| a.0.total_cmp(&b.0));
        for &(_, seed) in ranked.iter().take(SEEDS_KEPT) {
            let labels = &candidates.labels[partitions - 2][seed];
            for &config in configs.iter().take(CONFIGS_TRIED) {
                if let Some(found) = try_partitioned(pixels, footprint, config, cem, labels, seed as u32, partitions) {
                    out.push(found);
                }
            }
        }
    }
    out
}

fn try_partitioned(
    pixels: &[Rgba],
    footprint: Footprint,
    config: Config,
    cem: u32,
    labels: &[u8],
    seed: u32,
    partitions: usize,
) -> Option<([u8; 16], u64)> {
    debug_assert!(cem == RGB_MODE || cem == RGBA_MODE);
    let channels = if cem == RGBA_MODE { 4 } else { 3 };
    let values = partitions * 2 * channels;
    let colour_range = colour_range_for(config, values as u32);
    let members: Vec<Vec<usize>> = (0..partitions)
        .map(|p| (0..pixels.len()).filter(|&t| labels[t] as usize == p).collect())
        .collect();
    let subsets: Vec<Vec<Rgba>> = members.iter().map(|m| m.iter().map(|&t| pixels[t]).collect()).collect();
    let weight_table = &tables().weight[config.range];
    let taps = infill_taps(footprint.width, footprint.height, config.gw, config.gh);
    let grid_len = (config.gw * config.gh) as usize;
    let mut ends: Vec<[[f32; 4]; 2]> = subsets.iter().map(|s| principal_ends(s, channels)).collect();
    let mut best: Option<([u8; 16], u64)> = None;
    for round in 0..3 {
        let mut colour = Vec::with_capacity(values);
        let mut real = Vec::with_capacity(partitions);
        for e in &ends {
            let (c, r) = quantise_ordered(e, channels, colour_range);
            colour.extend_from_slice(&c[..2 * channels]);
            real.push(r);
        }
        let mut ideal = vec![0.0f32; pixels.len()];
        for p in 0..partitions {
            let d: [f32; 4] = std::array::from_fn(|c| real[p][1][c] - real[p][0][c]);
            let len2: f32 = (0..channels).map(|c| d[c] * d[c]).sum();
            for &t in &members[p] {
                if len2 >= 1e-3 {
                    let proj: f32 = (0..channels)
                        .map(|c| (f32::from(pixels[t][c]) - real[p][0][c]) * d[c])
                        .sum();
                    ideal[t] = (proj / len2).clamp(0.0, 1.0);
                }
            }
        }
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
        let mut indices = Vec::with_capacity(grid_len);
        let mut grid = Vec::with_capacity(grid_len);
        for k in 0..grid_len {
            let target = if den[k] > 0.0 { num[k] / den[k] } else { 0.0 };
            let (index, value) = weight_table.nearest(target * 64.0);
            indices.push(index);
            grid.push(value);
        }
        let block = assemble(config, cem, seed, partitions, &colour, colour_range, &indices);
        let error = block_error(&block, footprint, pixels);
        if best.as_ref().is_none_or(|b| error < b.1) {
            best = Some((block, error));
        }
        if round == 2 {
            break;
        }
        let texel_weights: Vec<f32> = taps
            .iter()
            .map(|tap| {
                let sum: u32 = tap.iter().map(|&(k, w)| grid.get(k).copied().unwrap_or(0) * w).sum();
                ((sum + 8) >> 4) as f32 / 64.0
            })
            .collect();
        for p in 0..partitions {
            let w: Vec<f32> = members[p].iter().map(|&t| texel_weights[t]).collect();
            let Some(refined) = least_squares_ends(&subsets[p], &w, 0..channels) else {
                return best;
            };
            ends[p] = refined;
            if channels == 3 {
                ends[p][0][3] = 255.0;
                ends[p][1][3] = 255.0;
            }
        }
    }
    best
}

/// Block with `partitions` partitions, all using endpoint mode `cem`: its four bits sit at 25 and the colour stream
/// follows the 2 zero bits that select "same mode" at 23.
fn assemble(
    config: Config,
    cem: u32,
    seed: u32,
    partitions: usize,
    colour: &[u32],
    colour_range: usize,
    weights: &[u32],
) -> [u8; 16] {
    let mut block = u128::from(config.mode) | (((partitions - 1) as u128) << 11) | (u128::from(seed) << 13);
    block |= u128::from(cem) << 25;
    block |= sequence(colour, RANGES[colour_range]).0 << 29;
    block |= sequence(weights, RANGES[config.range]).0.reverse_bits();
    block.to_le_bytes()
}
