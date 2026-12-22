//! Cost based choice of the copies of a VP8L image: a shortest path over the pixels priced with the code lengths of a first pass.

use super::vp8l_enc::{
    DistanceCodes, HASH_BITS, MAX_DISTANCE, MAX_LENGTH, MIN_MATCH, Token, hash3, near_distances, prefix_encode,
    tokenize,
};
use crate::prelude::*;

/// Fixed, so that the output does not depend on the number of threads; copies do not cross bands.
const BAND_ROWS: usize = 256;
const PASSES: usize = 2;
const CHAIN: usize = 8;
/// A copy this long is taken as it is: the search for better ones costs more than it can save.
const TAKE_LENGTH: usize = 256;
const MAX_LENGTHS_PER_DISTANCE: usize = 6;
const UNSEEN_EXTRA_BITS: f32 = 3.0;
const NEAR_DISTANCES: usize = 12;

struct Costs {
    green: Vec<f32>,
    red: [f32; 256],
    blue: [f32; 256],
    alpha: [f32; 256],
    dist: [f32; 40],
}

fn bits_of(counts: &[u32]) -> Vec<f32> {
    let total: u32 = counts.iter().sum::<u32>().max(1);
    let unseen = (total as f32).log2() + UNSEEN_EXTRA_BITS;
    counts
        .iter()
        .map(|&c| {
            if c == 0 {
                unseen
            } else {
                (total as f32 / c as f32).log2()
            }
        })
        .collect()
}

impl Costs {
    fn from_tokens(tokens: &[Token]) -> Self {
        let mut green = vec![0u32; 256 + 24];
        let (mut red, mut blue, mut alpha, mut dist) = ([0u32; 256], [0u32; 256], [0u32; 256], [0u32; 40]);
        for token in tokens {
            match *token {
                Token::Literal(p) => {
                    green[((p >> 8) & 255) as usize] += 1;
                    red[((p >> 16) & 255) as usize] += 1;
                    blue[(p & 255) as usize] += 1;
                    alpha[(p >> 24) as usize] += 1;
                }
                Token::Copy { length, code } => {
                    green[256 + prefix_encode(length).0 as usize] += 1;
                    dist[prefix_encode(code).0 as usize] += 1;
                }
                Token::Cache(_) => {}
            }
        }
        let array = |v: Vec<f32>| -> [f32; 256] { v.try_into().unwrap_or([0.0; 256]) };
        Self {
            green: bits_of(&green),
            red: array(bits_of(&red)),
            blue: array(bits_of(&blue)),
            alpha: array(bits_of(&alpha)),
            dist: bits_of(&dist).try_into().unwrap_or([0.0; 40]),
        }
    }

    fn literal(&self, p: u32) -> f32 {
        self.green[((p >> 8) & 255) as usize]
            + self.red[((p >> 16) & 255) as usize]
            + self.blue[(p & 255) as usize]
            + self.alpha[(p >> 24) as usize]
    }

    fn copy(&self, length: u32, code: u32) -> f32 {
        let (ls, lb, _) = prefix_encode(length);
        let (ds, db, _) = prefix_encode(code);
        self.green[256 + ls as usize] + lb as f32 + self.dist[ds as usize] + db as f32
    }
}

/// Lengths worth pricing for a longest match of `longest`: it and the first length of each smaller prefix bucket.
fn lengths_to_try(longest: usize, out: &mut Vec<usize>) {
    out.clear();
    let mut length = longest;
    while length >= MIN_MATCH && out.len() < MAX_LENGTHS_PER_DISTANCE {
        out.push(length);
        let bits = prefix_encode(length as u32).1;
        let bucket_start = (((length as u32 - 1) >> bits) << bits) as usize + 1;
        length = if bucket_start < length {
            bucket_start
        } else {
            length - 1
        };
    }
}

/// `(length, distance)` at every start of a copy, like `lz77`, chosen by price instead of greedily.
pub(super) fn optimal_matches(pixels: &[u32], width: usize, greedy: &[(u32, u32)], threads: usize) -> Vec<(u32, u32)> {
    let rows = pixels.len() / width.max(1);
    let band_len = BAND_ROWS.min(rows.max(1)) * width;
    let ranges: Vec<(usize, usize)> = (0..pixels.len())
        .step_by(band_len.max(1))
        .map(|start| (start, (start + band_len).min(pixels.len())))
        .collect();
    crate::threading::map_parallel(&ranges, threads, |&(start, end)| {
        let band = &pixels[start..end];
        // copies of the first pass that reach out of the band are dropped by clamping to the band
        let mut matches: Vec<(u32, u32)> = greedy[start..end]
            .iter()
            .enumerate()
            .map(|(i, &(length, distance))| {
                if length > 0 && (distance as usize > start + i || i + length as usize > end - start) {
                    (0, 0)
                } else {
                    (length, distance)
                }
            })
            .collect();
        for _ in 0..PASSES {
            matches = parse(band, width, &matches);
        }
        matches
    })
    .concat()
}

fn parse(pixels: &[u32], width: usize, greedy: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let n = pixels.len();
    let codes = DistanceCodes::new(width);
    let costs = Costs::from_tokens(&tokenize(pixels, width, 0, greedy));
    let mut cost = vec![f32::INFINITY; n + 1];
    let mut step = vec![(1u32, 0u32); n + 1];
    cost[0] = 0.0;
    let mut head = vec![u32::MAX; 1 << HASH_BITS];
    let mut prev = vec![u32::MAX; n];
    let near = near_distances(width, NEAR_DISTANCES);
    let mut skip_until = 0;
    let mut lengths = Vec::new();
    let mut seen: Vec<usize> = Vec::new();
    for i in 0..n {
        let here = cost[i];
        let literal = here + costs.literal(pixels[i]);
        if literal < cost[i + 1] {
            cost[i + 1] = literal;
            step[i + 1] = (1, 0);
        }
        if i + MIN_MATCH <= n && i >= skip_until {
            seen.clear();
            let limit = MAX_LENGTH.min(n - i);
            let mut longest_overall = 0;
            let consider = |d: usize, seen: &mut Vec<usize>| -> usize {
                if d == 0 || d > i || d > MAX_DISTANCE || seen.contains(&d) {
                    return 0;
                }
                seen.push(d);
                let mut len = 0;
                while len < limit && pixels[i + len] == pixels[i + len - d] {
                    len += 1;
                }
                len
            };
            let mut found: Vec<(usize, usize)> = Vec::new();
            for &d in &near {
                let len = consider(d, &mut seen);
                if len >= MIN_MATCH {
                    found.push((len, d));
                }
            }
            let mut candidate = head[hash3(&pixels[i..])];
            let mut chain = 0;
            while candidate != u32::MAX && chain < CHAIN {
                let len = consider(i - candidate as usize, &mut seen);
                if len >= MIN_MATCH {
                    found.push((len, i - candidate as usize));
                }
                candidate = prev[candidate as usize];
                chain += 1;
            }
            for &(len, d) in &found {
                longest_overall = longest_overall.max(len);
                lengths_to_try(len, &mut lengths);
                let code = codes.code(d);
                for &l in &lengths {
                    let total = here + costs.copy(l as u32, code);
                    if total < cost[i + l] {
                        cost[i + l] = total;
                        step[i + l] = (l as u32, d as u32);
                    }
                }
            }
            if longest_overall >= TAKE_LENGTH {
                skip_until = i + longest_overall;
            }
        }
        if i + 3 <= n {
            let h = hash3(&pixels[i..]);
            prev[i] = head[h];
            head[h] = i as u32;
        }
    }
    let mut found = vec![(0u32, 0u32); n];
    let mut at = n;
    while at > 0 {
        let (length, distance) = step[at];
        if length > 1 || distance > 0 {
            found[at - length as usize] = (length, distance);
        }
        at -= length as usize;
    }
    found
}
