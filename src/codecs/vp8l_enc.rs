//! WebP lossless (VP8L) encoder: palette with pixel bundling, or subtract-green plus a per-tile predictor transform and an optional cross-colour transform (kept when smaller),
//! LZ77 with a hash chain, an optional colour cache, an entropy image (8 tile clusters by residual size, kept when smaller) and length-limited prefix codes. Produces the VP8L chunk payload.

use crate::{collections::HashMap, prelude::*};

const MAX_CODE_LENGTH: u8 = 15;
pub(super) const MAX_LENGTH: usize = 4096;
pub(super) const MIN_MATCH: usize = 3;
pub(super) const MAX_DISTANCE: usize = (1 << 20) - 120;
pub(super) const HASH_BITS: u32 = 20;
const MAX_CHAIN: usize = 4;
const ALL_MODES: [u32; 14] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13];
/// Modes tried by the fast encoder: left, top, select and gradient.
const FAST_MODES: [u32; 4] = [1, 2, 11, 12];

const CODE_LENGTH_ORDER: [usize; 19] = [17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

const DISTANCE_MAP: [(i8, i8); 120] = [
    (0, 1),
    (1, 0),
    (1, 1),
    (-1, 1),
    (0, 2),
    (2, 0),
    (1, 2),
    (-1, 2),
    (2, 1),
    (-2, 1),
    (2, 2),
    (-2, 2),
    (0, 3),
    (3, 0),
    (1, 3),
    (-1, 3),
    (3, 1),
    (-3, 1),
    (2, 3),
    (-2, 3),
    (3, 2),
    (-3, 2),
    (0, 4),
    (4, 0),
    (1, 4),
    (-1, 4),
    (4, 1),
    (-4, 1),
    (3, 3),
    (-3, 3),
    (2, 4),
    (-2, 4),
    (4, 2),
    (-4, 2),
    (0, 5),
    (3, 4),
    (-3, 4),
    (4, 3),
    (-4, 3),
    (5, 0),
    (1, 5),
    (-1, 5),
    (5, 1),
    (-5, 1),
    (2, 5),
    (-2, 5),
    (5, 2),
    (-5, 2),
    (4, 4),
    (-4, 4),
    (3, 5),
    (-3, 5),
    (5, 3),
    (-5, 3),
    (0, 6),
    (6, 0),
    (1, 6),
    (-1, 6),
    (6, 1),
    (-6, 1),
    (2, 6),
    (-2, 6),
    (6, 2),
    (-6, 2),
    (4, 5),
    (-4, 5),
    (5, 4),
    (-5, 4),
    (3, 6),
    (-3, 6),
    (6, 3),
    (-6, 3),
    (0, 7),
    (7, 0),
    (1, 7),
    (-1, 7),
    (5, 5),
    (-5, 5),
    (7, 1),
    (-7, 1),
    (4, 6),
    (-4, 6),
    (6, 4),
    (-6, 4),
    (2, 7),
    (-2, 7),
    (7, 2),
    (-7, 2),
    (3, 7),
    (-3, 7),
    (7, 3),
    (-7, 3),
    (5, 6),
    (-5, 6),
    (6, 5),
    (-6, 5),
    (8, 0),
    (4, 7),
    (-4, 7),
    (7, 4),
    (-7, 4),
    (8, 1),
    (8, 2),
    (6, 6),
    (-6, 6),
    (8, 3),
    (5, 7),
    (-5, 7),
    (7, 5),
    (-7, 5),
    (8, 4),
    (6, 7),
    (-6, 7),
    (7, 6),
    (-7, 6),
    (8, 5),
    (7, 7),
    (-7, 7),
    (8, 6),
    (8, 7),
];

#[derive(Default)]
struct BitWriter {
    out: Vec<u8>,
    acc: u64,
    count: u32,
}

impl BitWriter {
    fn write(&mut self, value: u32, bits: u32) {
        debug_assert!(bits <= 32 && (bits == 32 || value < 1 << bits));
        self.acc |= u64::from(value) << self.count;
        self.count += bits;
        if self.count >= 32 {
            self.out.extend_from_slice(&(self.acc as u32).to_le_bytes());
            self.acc >>= 32;
            self.count -= 32;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        let mut left = self.count;
        while left > 0 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            left = left.saturating_sub(8);
        }
        self.out
    }
}

#[derive(Clone, Copy)]
pub(super) enum Token {
    Literal(u32),
    Cache(u32),
    Copy { length: u32, code: u32 },
}

/// Prefix code symbol and extra bits for a 1-based length or distance value.
pub(super) fn prefix_encode(value: u32) -> (u32, u32, u32) {
    if value <= 4 {
        return (value - 1, 0, 0);
    }
    let v = value - 1;
    let highest = v.ilog2();
    let second = (v >> (highest - 1)) & 1;
    let extra_bits = highest - 1;
    (2 * highest + second, extra_bits, v & ((1 << extra_bits) - 1))
}

fn cache_key(argb: u32, cache_bits: u32) -> usize {
    (argb.wrapping_mul(0x1e35_a7bd) >> (32 - cache_bits)) as usize
}

pub(super) fn hash3(p: &[u32]) -> usize {
    let h = p[0]
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add(p[1].wrapping_mul(0x85EB_CA6B))
        .wrapping_add(p[2].wrapping_mul(0xC2B2_AE35));
    (h >> (32 - HASH_BITS)) as usize
}

/// The distances of the first `count` entries of the distance map, which have the shortest codes.
pub(super) fn near_distances(width: usize, count: usize) -> Vec<usize> {
    let mut near: Vec<usize> = DISTANCE_MAP[..count]
        .iter()
        .filter_map(|&(dx, dy)| usize::try_from(i64::from(dx) + i64::from(dy) * width as i64).ok())
        .filter(|&d| d > 0)
        .collect();
    near.sort_unstable();
    near.dedup();
    near
}

pub(super) struct DistanceCodes {
    /// (plane distance, code) sorted by distance.
    plane: Vec<(usize, u32)>,
}

impl DistanceCodes {
    pub(super) fn new(width: usize) -> Self {
        let mut plane: Vec<(usize, u32)> = Vec::new();
        for (i, &(dx, dy)) in DISTANCE_MAP.iter().enumerate() {
            let d = i64::from(dx) + i64::from(dy) * width as i64;
            if d >= 1 && !plane.iter().any(|&(known, _)| known == d as usize) {
                plane.push((d as usize, i as u32 + 1));
            }
        }
        plane.sort_unstable();
        Self { plane }
    }

    pub(super) fn code(&self, distance: usize) -> u32 {
        match self.plane.binary_search_by_key(&distance, |&(d, _)| d) {
            Ok(i) => self.plane[i].1,
            Err(_) => distance as u32 + 120,
        }
    }
}

/// Short far copies cost more bits than the literals they replace.
fn min_length(distance: usize) -> usize {
    match distance {
        0..=64 => MIN_MATCH,
        _ => MIN_MATCH + 1 + (usize::BITS - distance.leading_zeros()) as usize / 5,
    }
}

fn lz77(pixels: &[u32], width: usize, max_chain: usize) -> Vec<(u32, u32)> {
    // (length, distance) for each position where a copy is taken, 0 length otherwise
    let n = pixels.len();
    let mut found = vec![(0u32, 0u32); n];
    if n < MIN_MATCH + 1 {
        return found;
    }
    let mut head = vec![u32::MAX; 1 << HASH_BITS];
    let mut prev = vec![u32::MAX; n];
    let insert = |head: &mut Vec<u32>, prev: &mut Vec<u32>, i: usize| {
        if i + 3 <= n {
            let h = hash3(&pixels[i..]);
            prev[i] = head[h];
            head[h] = i as u32;
        }
    };
    let mut i = 0;
    while i < n {
        let mut best = (0usize, 0usize);
        if i + MIN_MATCH <= n {
            let limit = MAX_LENGTH.min(n - i);
            let try_distance = |d: usize, best: &mut (usize, usize)| {
                if d == 0 || d > i || d > MAX_DISTANCE {
                    return;
                }
                let mut len = 0;
                while len < limit && pixels[i + len] == pixels[i + len - d] {
                    len += 1;
                }
                if len > best.0 {
                    *best = (len, d);
                }
            };
            try_distance(1, &mut best);
            try_distance(width, &mut best);
            let mut candidate = head[hash3(&pixels[i..])];
            let mut chain = 0;
            while candidate != u32::MAX && chain < max_chain && best.0 < limit {
                let d = i - candidate as usize;
                // a candidate that differs at the current best length cannot be longer
                if d <= MAX_DISTANCE && pixels[i + best.0] == pixels[i + best.0 - d] {
                    try_distance(d, &mut best);
                }
                candidate = prev[candidate as usize];
                chain += 1;
            }
        }
        if best.0 >= min_length(best.1) {
            found[i] = (best.0 as u32, best.1 as u32);
            for k in i..i + best.0 {
                insert(&mut head, &mut prev, k);
            }
            i += best.0;
        } else {
            insert(&mut head, &mut prev, i);
            i += 1;
        }
    }
    found
}

pub(super) fn tokenize(pixels: &[u32], width: usize, cache_bits: u32, matches: &[(u32, u32)]) -> Vec<Token> {
    let codes = DistanceCodes::new(width);
    let mut cache = vec![0u32; if cache_bits > 0 { 1 << cache_bits } else { 0 }];
    let mut tokens = Vec::with_capacity(pixels.len() / 2);
    let mut i = 0;
    while i < pixels.len() {
        let (length, distance) = matches[i];
        if length > 0 {
            tokens.push(Token::Copy {
                length,
                code: codes.code(distance as usize),
            });
            if cache_bits > 0 {
                for &p in &pixels[i..i + length as usize] {
                    cache[cache_key(p, cache_bits)] = p;
                }
            }
            i += length as usize;
            continue;
        }
        let p = pixels[i];
        if cache_bits > 0 {
            let key = cache_key(p, cache_bits);
            if cache[key] == p {
                tokens.push(Token::Cache(key as u32));
            } else {
                cache[key] = p;
                tokens.push(Token::Literal(p));
            }
        } else {
            tokens.push(Token::Literal(p));
        }
        i += 1;
    }
    tokens
}

/// Code lengths of a Huffman code over `counts`, none longer than `limit`.
fn code_lengths(counts: &[u32], limit: u8) -> Vec<u8> {
    let mut lengths = vec![0u8; counts.len()];
    let used: Vec<usize> = (0..counts.len()).filter(|&i| counts[i] > 0).collect();
    if used.len() < 2 {
        for &i in &used {
            lengths[i] = 1;
        }
        return lengths;
    }
    let mut floor = 1u64;
    loop {
        let mut leaves: Vec<(u64, usize)> = used.iter().map(|&i| (u64::from(counts[i]).max(floor), i)).collect();
        leaves.sort_unstable();
        let n = leaves.len();
        let mut weight: Vec<u64> = leaves.iter().map(|l| l.0).collect();
        let mut parent = vec![0usize; 2 * n - 1];
        let (mut leaf, mut node) = (0usize, n);
        for made in n..2 * n - 1 {
            let mut pick = || {
                let take_leaf = leaf < n && (node >= made || weight[leaf] <= weight[node]);
                if take_leaf {
                    leaf += 1;
                    leaf - 1
                } else {
                    node += 1;
                    node - 1
                }
            };
            let (a, b) = (pick(), pick());
            weight.push(weight[a] + weight[b]);
            parent[a] = made;
            parent[b] = made;
        }
        let mut depth = vec![0u8; 2 * n - 1];
        let mut deepest = 0;
        for i in (0..2 * n - 2).rev() {
            depth[i] = depth[parent[i]].saturating_add(1);
        }
        for (rank, &(_, symbol)) in leaves.iter().enumerate() {
            lengths[symbol] = depth[rank];
            deepest = deepest.max(depth[rank]);
        }
        if deepest <= limit {
            return lengths;
        }
        floor *= 2;
    }
}

/// Canonical codes already bit-reversed for the LSB-first writer.
fn canonical_codes(lengths: &[u8]) -> Vec<u32> {
    let mut counts = [0u32; 16];
    for &l in lengths {
        counts[usize::from(l)] += 1;
    }
    counts[0] = 0;
    let mut next = [0u32; 16];
    let mut code = 0;
    for len in 1..16 {
        code = (code + counts[len - 1]) << 1;
        next[len] = code;
    }
    lengths
        .iter()
        .map(|&l| {
            if l == 0 {
                return 0;
            }
            let c = next[usize::from(l)];
            next[usize::from(l)] += 1;
            c.reverse_bits() >> (32 - u32::from(l))
        })
        .collect()
}

struct Prefix {
    lengths: Vec<u8>,
    codes: Vec<u32>,
}

impl Prefix {
    fn emit(&self, w: &mut BitWriter, symbol: usize) {
        let (code, len) = self.entry(symbol);
        w.write(code, len);
    }

    #[inline(always)]
    fn entry(&self, symbol: usize) -> (u32, u32) {
        (self.codes[symbol], u32::from(self.lengths[symbol]))
    }

    /// Two symbols in one write (every code is at most 15 bits).
    #[inline(always)]
    fn emit_pair(&self, other: &Self, w: &mut BitWriter, first: usize, second: usize) {
        let (a, la) = self.entry(first);
        let (b, lb) = other.entry(second);
        w.write(a | b << la, la + lb);
    }
}

enum CodeToken {
    Literal(u8),
    Repeat { symbol: u8, bits: u32, extra: u32 },
}

fn run_length_tokens(lengths: &[u8]) -> Vec<CodeToken> {
    let mut tokens = Vec::new();
    let mut previous = 8u8;
    let mut i = 0;
    while i < lengths.len() {
        let value = lengths[i];
        let mut run = 1;
        while i + run < lengths.len() && lengths[i + run] == value {
            run += 1;
        }
        i += run;
        if value == 0 {
            while run >= 11 {
                let r = run.min(138);
                tokens.push(CodeToken::Repeat {
                    symbol: 18,
                    bits: 7,
                    extra: r as u32 - 11,
                });
                run -= r;
            }
            if run >= 3 {
                tokens.push(CodeToken::Repeat {
                    symbol: 17,
                    bits: 3,
                    extra: run as u32 - 3,
                });
                run = 0;
            }
        } else {
            if value != previous {
                tokens.push(CodeToken::Literal(value));
                previous = value;
                run -= 1;
            }
            while run >= 3 {
                let r = run.min(6);
                tokens.push(CodeToken::Repeat {
                    symbol: 16,
                    bits: 2,
                    extra: r as u32 - 3,
                });
                run -= r;
            }
        }
        for _ in 0..run {
            tokens.push(CodeToken::Literal(value));
        }
    }
    tokens
}

fn write_prefix(w: &mut BitWriter, counts: &[u32]) -> Prefix {
    let alphabet = counts.len();
    let mut used: Vec<usize> = (0..alphabet).filter(|&i| counts[i] > 0).collect();
    if used.is_empty() {
        used.push(0);
    }
    if used.len() == 1 && used[0] < 256 {
        let s = used[0] as u32;
        w.write(1, 1);
        w.write(0, 1);
        if s > 1 {
            w.write(1, 1);
            w.write(s, 8);
        } else {
            w.write(0, 1);
            w.write(s, 1);
        }
        return Prefix {
            lengths: vec![0; alphabet],
            codes: vec![0; alphabet],
        };
    }
    let mut padded = counts.to_vec();
    if used.len() == 1 {
        padded[0] = 1;
    }
    let lengths = code_lengths(&padded, MAX_CODE_LENGTH);
    w.write(0, 1);
    let tokens = run_length_tokens(&lengths);
    let mut meta_counts = [0u32; 19];
    for t in &tokens {
        match t {
            CodeToken::Literal(v) => meta_counts[usize::from(*v)] += 1,
            CodeToken::Repeat { symbol, .. } => meta_counts[usize::from(*symbol)] += 1,
        }
    }
    let meta_lengths = code_lengths(&meta_counts, 7);
    let meta_codes = canonical_codes(&meta_lengths);
    let mut count = 19;
    while count > 4 && meta_lengths[CODE_LENGTH_ORDER[count - 1]] == 0 {
        count -= 1;
    }
    w.write(count as u32 - 4, 4);
    for &slot in CODE_LENGTH_ORDER.iter().take(count) {
        w.write(u32::from(meta_lengths[slot]), 3);
    }
    w.write(0, 1);
    let single_meta = meta_counts.iter().filter(|&&c| c > 0).count() == 1;
    for t in &tokens {
        let symbol = match t {
            CodeToken::Literal(v) => usize::from(*v),
            CodeToken::Repeat { symbol, .. } => usize::from(*symbol),
        };
        if !single_meta {
            w.write(meta_codes[symbol], u32::from(meta_lengths[symbol]));
        }
        if let CodeToken::Repeat { bits, extra, .. } = t {
            w.write(*extra, *bits);
        }
    }
    let codes = canonical_codes(&lengths);
    Prefix { lengths, codes }
}

struct Histograms {
    green: Vec<u32>,
    red: [u32; 256],
    blue: [u32; 256],
    alpha: [u32; 256],
    dist: [u32; 40],
}

impl Histograms {
    fn new(cache_size: usize) -> Self {
        Self {
            green: vec![0; 256 + 24 + cache_size],
            red: [0; 256],
            blue: [0; 256],
            alpha: [0; 256],
            dist: [0; 40],
        }
    }
}

struct GroupCodes {
    green: Prefix,
    red: Prefix,
    blue: Prefix,
    alpha: Prefix,
    dist: Prefix,
}

impl GroupCodes {
    #[inline(always)]
    fn emit_literal(&self, w: &mut BitWriter, p: u32) {
        self.green
            .emit_pair(&self.red, w, ((p >> 8) & 255) as usize, ((p >> 16) & 255) as usize);
        self.blue
            .emit_pair(&self.alpha, w, (p & 255) as usize, (p >> 24) as usize);
    }
}

/// Tiles of `1 << bits` pixels sorted by their mean residual size and cut into `groups` equally large clusters;
/// returns the tile size bits, tiles per row, the cluster of every tile and the number of clusters.
fn plan_groups(pixels: &[u32], width: usize, groups: usize) -> Option<(u32, usize, Vec<usize>, usize)> {
    let bits = if pixels.len() > 1 << 18 { 5 } else { 4 };
    let height = pixels.len() / width.max(1);
    let tiles_w = width.div_ceil(1 << bits);
    let tiles = tiles_w * height.div_ceil(1 << bits);
    if tiles < 2 {
        return None;
    }
    let mut sum = vec![0u64; tiles];
    let mut count = vec![0u64; tiles];
    for (y, row) in pixels.chunks(width).enumerate() {
        for (tx, span) in row.chunks(1 << bits).enumerate() {
            let tile = (y >> bits) * tiles_w + tx;
            sum[tile] += span.iter().map(|&p| u64::from(residual_cost(p))).sum::<u64>();
            count[tile] += span.len() as u64;
        }
    }
    let mut order: Vec<usize> = (0..tiles).collect();
    order.sort_by_key(|&t| sum[t] * 1024 / count[t].max(1));
    let k = groups.min(tiles);
    let mut tile_group = vec![0usize; tiles];
    for (rank, &tile) in order.iter().enumerate() {
        tile_group[tile] = rank * k / tiles;
    }
    Some((bits, tiles_w, tile_group, k))
}

/// Writes one entropy-coded image (cache flag, optional meta prefix flag or entropy image, the prefix codes and the
/// data); `groups` above 1 splits the top-level image into that many tile clusters with their own prefix codes.
fn write_image(
    w: &mut BitWriter,
    pixels: &[u32],
    width: usize,
    level0: bool,
    cache_bits: u32,
    chain: usize,
    groups: usize,
    shared_matches: Option<&[(u32, u32)]>,
) {
    if cache_bits > 0 {
        w.write(1, 1);
        w.write(cache_bits, 4);
    } else {
        w.write(0, 1);
    }
    let plan = if level0 && groups > 1 {
        plan_groups(pixels, width, groups)
    } else {
        None
    };
    if level0 {
        match &plan {
            Some((bits, tiles_w, tile_group, _)) => {
                w.write(1, 1);
                w.write(bits - 2, 3);
                let entropy: Vec<u32> = tile_group.iter().map(|&g| 0xFF00_0000 | (g as u32) << 8).collect();
                write_image(w, &entropy, *tiles_w, false, 0, 0, 1, None);
            }
            None => w.write(0, 1),
        }
    }
    let literals_only = shared_matches.is_none() && chain == 0 && cache_bits == 0 && plan.is_none();
    let own_matches;
    let matches = match shared_matches {
        Some(m) => m,
        None if chain > 0 => {
            own_matches = lz77(pixels, width, chain);
            &own_matches
        }
        None => &[],
    };
    let tokens = if literals_only {
        Vec::new()
    } else {
        tokenize(pixels, width, cache_bits, matches)
    };
    let cache_size = if cache_bits > 0 { 1usize << cache_bits } else { 0 };
    let k = plan.as_ref().map_or(1, |p| p.3);
    let group_at = |x: usize, y: usize| -> usize {
        plan.as_ref().map_or(0, |(bits, tiles_w, tile_group, _)| {
            tile_group[(y >> bits) * tiles_w + (x >> bits)]
        })
    };
    let advance = |x: &mut usize, y: &mut usize, n: usize| {
        *x += n;
        if *x >= width {
            *y += *x / width;
            *x %= width;
        }
    };
    let mut hists: Vec<Histograms> = (0..k).map(|_| Histograms::new(cache_size)).collect();
    if literals_only {
        let h = &mut hists[0];
        let mut other = Histograms::new(0);
        let (pairs, rest) = pixels.as_chunks::<2>();
        for [a, b] in pairs {
            for (h, p) in [(&mut *h, *a), (&mut other, *b)] {
                h.alpha[(p >> 24) as usize] += 1;
                h.red[((p >> 16) & 255) as usize] += 1;
                h.green[((p >> 8) & 255) as usize] += 1;
                h.blue[(p & 255) as usize] += 1;
            }
        }
        for &p in rest {
            h.alpha[(p >> 24) as usize] += 1;
            h.red[((p >> 16) & 255) as usize] += 1;
            h.green[((p >> 8) & 255) as usize] += 1;
            h.blue[(p & 255) as usize] += 1;
        }
        for i in 0..256 {
            h.red[i] += other.red[i];
            h.green[i] += other.green[i];
            h.blue[i] += other.blue[i];
            h.alpha[i] += other.alpha[i];
        }
    }
    let (mut x, mut y) = (0usize, 0usize);
    for t in &tokens {
        let h = &mut hists[group_at(x, y)];
        match *t {
            Token::Literal(p) => {
                h.alpha[(p >> 24) as usize] += 1;
                h.red[((p >> 16) & 255) as usize] += 1;
                h.green[((p >> 8) & 255) as usize] += 1;
                h.blue[(p & 255) as usize] += 1;
                advance(&mut x, &mut y, 1);
            }
            Token::Cache(key) => {
                h.green[280 + key as usize] += 1;
                advance(&mut x, &mut y, 1);
            }
            Token::Copy { length, code } => {
                h.green[256 + prefix_encode(length).0 as usize] += 1;
                h.dist[prefix_encode(code).0 as usize] += 1;
                advance(&mut x, &mut y, length as usize);
            }
        }
    }
    let codes: Vec<GroupCodes> = hists
        .iter()
        .map(|h| GroupCodes {
            green: write_prefix(w, &h.green),
            red: write_prefix(w, &h.red),
            blue: write_prefix(w, &h.blue),
            alpha: write_prefix(w, &h.alpha),
            dist: write_prefix(w, &h.dist),
        })
        .collect();
    if literals_only {
        emit_literals(w, pixels, &codes[0], &hists[0]);
    }
    let (mut x, mut y) = (0usize, 0usize);
    for t in &tokens {
        let c = &codes[group_at(x, y)];
        match *t {
            Token::Literal(p) => {
                c.emit_literal(w, p);
                advance(&mut x, &mut y, 1);
            }
            Token::Cache(key) => {
                c.green.emit(w, 280 + key as usize);
                advance(&mut x, &mut y, 1);
            }
            Token::Copy { length, code } => {
                let (symbol, bits, extra) = prefix_encode(length);
                c.green.emit(w, 256 + symbol as usize);
                w.write(extra, bits);
                let (symbol, bits, extra) = prefix_encode(code);
                c.dist.emit(w, symbol as usize);
                w.write(extra, bits);
                advance(&mut x, &mut y, length as usize);
            }
        }
    }
}

/// Literal-only data: the bit buffer stays in registers and every pair of symbols is stored unconditionally, so no branch depends on the data.
fn emit_literals(w: &mut BitWriter, pixels: &[u32], c: &GroupCodes, h: &Histograms) {
    let table = |p: &Prefix| -> [u32; 256] {
        core::array::from_fn(|i| p.codes.get(i).map_or(0, |&code| code | u32::from(p.lengths[i]) << 16))
    };
    let (tg, tr, tb, ta) = (table(&c.green), table(&c.red), table(&c.blue), table(&c.alpha));
    let total_bits: u64 = [
        (&h.green[..256], &c.green),
        (&h.red[..], &c.red),
        (&h.blue[..], &c.blue),
        (&h.alpha[..], &c.alpha),
    ]
    .iter()
    .map(|(counts, p)| {
        counts
            .iter()
            .zip(&p.lengths)
            .map(|(&n, &l)| u64::from(n) * u64::from(l))
            .sum::<u64>()
    })
    .sum();
    while w.count >= 8 {
        w.out.push(w.acc as u8);
        w.acc >>= 8;
        w.count -= 8;
    }
    let start = w.out.len();
    w.out.resize(start + (total_bits / 8) as usize + 16, 0);
    let (mut acc, mut count, mut pos) = (w.acc, w.count, start);
    let out = &mut w.out[..];
    let code_of = |p: u32| -> (u64, u32) {
        let g = tg[((p >> 8) & 255) as usize];
        let r = tr[((p >> 16) & 255) as usize];
        let b = tb[(p & 255) as usize];
        let a = ta[(p >> 24) as usize];
        let (lg, lr, lb, la) = (g >> 16, r >> 16, b >> 16, a >> 16);
        let first = u64::from((g & 0xFFFF) | (r & 0xFFFF) << lg);
        let second = u64::from((b & 0xFFFF) | (a & 0xFFFF) << lb);
        (first | second << (lg + lr), lg + lr + lb + la)
    };
    let mut put = |value: u64, len: u32, acc: &mut u64, count: &mut u32, pos: &mut usize| {
        *acc |= value << *count;
        *count += len;
        out[*pos..*pos + 8].copy_from_slice(&acc.to_le_bytes());
        let bytes = *count >> 3;
        *pos += bytes as usize;
        *acc >>= bytes * 8;
        *count &= 7;
    };
    let (pairs, rest) = pixels.as_chunks::<2>();
    for &[p, q] in pairs {
        let (va, la) = code_of(p);
        let (vb, lb) = code_of(q);
        if la + lb <= 56 {
            put(va | vb << la, la + lb, &mut acc, &mut count, &mut pos);
        } else {
            for (v, l) in [(va, la), (vb, lb)] {
                if l <= 56 {
                    put(v, l, &mut acc, &mut count, &mut pos);
                } else {
                    put(v & 0xFFFF_FFFF, 32, &mut acc, &mut count, &mut pos);
                    put(v >> 32, l - 32, &mut acc, &mut count, &mut pos);
                }
            }
        }
    }
    for &p in rest {
        let (v, l) = code_of(p);
        if l <= 56 {
            put(v, l, &mut acc, &mut count, &mut pos);
        } else {
            put(v & 0xFFFF_FFFF, 32, &mut acc, &mut count, &mut pos);
            put(v >> 32, l - 32, &mut acc, &mut count, &mut pos);
        }
    }
    w.out.truncate(pos);
    w.acc = acc;
    w.count = count;
}

fn estimate_best<F: Fn(u32) -> Vec<u8>>(candidates: &[u32], encode: F) -> Vec<u8> {
    candidates
        .iter()
        .map(|&c| encode(c))
        .min_by_key(Vec::len)
        .unwrap_or_default()
}

/// Order-0 entropy in bits of the red and blue channels (the ones the cross-colour transform changes).
fn order0_bits(pixels: &[u32]) -> f64 {
    let mut red = [0u32; 256];
    let mut blue = [0u32; 256];
    for &p in pixels {
        red[((p >> 16) & 255) as usize] += 1;
        blue[(p & 255) as usize] += 1;
    }
    let total = pixels.len().max(1) as f64;
    [red, blue]
        .iter()
        .flatten()
        .filter(|&&c| c > 0)
        .map(|&c| f64::from(c) * (total / f64::from(c)).log2())
        .sum()
}

fn sub_pixels(a: u32, b: u32) -> u32 {
    let lanes = |a: u32, b: u32| ((a & 0x00FF_00FF) | 0x0100_0100).wrapping_sub(b & 0x00FF_00FF) & 0x00FF_00FF;
    lanes(a >> 8, b >> 8) << 8 | lanes(a, b)
}

fn average2(a: u32, b: u32) -> u32 {
    (((a ^ b) & 0xFEFE_FEFE) >> 1) + (a & b)
}

fn channels(p: u32) -> [i32; 4] {
    [
        (p >> 24) as i32,
        ((p >> 16) & 255) as i32,
        ((p >> 8) & 255) as i32,
        (p & 255) as i32,
    ]
}

fn pack(c: [i32; 4]) -> u32 {
    c.iter().fold(0u32, |a, &v| a << 8 | v.clamp(0, 255) as u32)
}

#[inline(always)]
fn abs_diff_sum(a: u32, b: u32) -> u32 {
    a.to_le_bytes()
        .iter()
        .zip(b.to_le_bytes())
        .map(|(&x, y)| u32::from(x.abs_diff(y)))
        .sum()
}

/// The left or the top pixel, whichever is closer to the gradient `l + t - tl` (the sum of channel distances to the gradient reduces to these two terms).
#[inline(always)]
fn select(l: u32, t: u32, tl: u32) -> u32 {
    if abs_diff_sum(t, tl) < abs_diff_sum(l, tl) {
        l
    } else {
        t
    }
}

/// `l + t - tl` per channel, clamped to 0..=255, on two 16-bit lanes at a time.
#[inline(always)]
fn gradient(l: u32, t: u32, tl: u32) -> u32 {
    let lanes = |l: u32, t: u32, tl: u32| {
        let biased = (l + t + 0x0100_0100) - tl;
        let in_range = ((biased >> 8) & 0x0001_0001) * 0xFF;
        let over = ((biased >> 9) & 0x0001_0001) * 0xFF;
        ((biased & 0x00FF_00FF) & in_range) | over
    };
    let m = 0x00FF_00FF;
    lanes(l & m, t & m, tl & m) | lanes((l >> 8) & m, (t >> 8) & m, (tl >> 8) & m) << 8
}

#[inline(always)]
fn predict(mode: u32, l: u32, t: u32, tr: u32, tl: u32) -> u32 {
    match mode {
        0 => 0xFF00_0000,
        1 => l,
        2 => t,
        3 => tr,
        4 => tl,
        5 => average2(average2(l, tr), t),
        6 => average2(l, tl),
        7 => average2(l, t),
        8 => average2(tl, t),
        9 => average2(t, tr),
        10 => average2(average2(l, tl), average2(t, tr)),
        11 => select(l, t, tl),
        12 => gradient(l, t, tl),
        _ => {
            let (a, b) = (channels(average2(l, t)), channels(tl));
            pack([0, 1, 2, 3].map(|i| a[i] + (a[i] - b[i]) / 2))
        }
    }
}

/// Sum of the absolute values of the four residual bytes read as signed numbers.
#[inline(always)]
fn residual_cost(r: u32) -> u32 {
    let negative = (r & 0x8080_8080) >> 7;
    let magnitude = (r ^ (negative * 0xFF)) + negative;
    let pairs = (magnitude & 0x00FF_00FF) + ((magnitude >> 8) & 0x00FF_00FF);
    (pairs + (pairs >> 16)) & 0xFFFF
}

#[inline(always)]
fn predict_all(l: u32, t: u32, tr: u32, tl: u32) -> [u32; 14] {
    core::array::from_fn(|mode| predict(mode as u32, l, t, tr, tl))
}

#[inline(always)]
fn residual_span(
    cur: &[u32],
    up: &[u32],
    out: &mut [u32],
    span: core::ops::Range<usize>,
    predict: impl Fn(u32, u32, u32, u32) -> u32,
) {
    let last = cur.len() - 1;
    let mut start = span.start;
    let mut end = span.end;
    if end > last {
        end = last;
        let x = last;
        if span.contains(&x) {
            out[x] = sub_pixels(cur[x], predict(cur[x - 1], up[x], cur[0], up[x - 1]));
        }
    }
    if start >= end {
        return;
    }
    start = start.min(end);
    let n = end - start;
    let (cs, us, os) = (&cur[start - 1..=end], &up[start - 1..=end], &mut out[start..end]);
    for i in 0..n {
        os[i] = sub_pixels(cs[i + 1], predict(cs[i], us[i + 1], us[i + 2], us[i]));
    }
}

#[inline(always)]
fn cost_span(
    cur: &[u32],
    up: &[u32],
    span: core::ops::Range<usize>,
    predict: impl Fn(u32, u32, u32, u32) -> u32,
) -> u32 {
    let last = cur.len() - 1;
    let mut total = 0;
    let mut start = span.start;
    let mut end = span.end;
    if end > last {
        end = last;
        if span.contains(&last) {
            total += residual_cost(sub_pixels(
                cur[last],
                predict(cur[last - 1], up[last], cur[0], up[last - 1]),
            ));
        }
    }
    if start >= end {
        return total;
    }
    start = start.min(end);
    let n = end - start;
    let (cs, us) = (&cur[start - 1..=end], &up[start - 1..=end]);
    for i in 0..n {
        total += residual_cost(sub_pixels(cs[i + 1], predict(cs[i], us[i + 1], us[i + 2], us[i])));
    }
    total
}

/// The predictor sub-image (mode per tile) and the residuals.
fn predictor_transform(
    pixels: &[u32],
    width: usize,
    height: usize,
    bits: u32,
    threads: usize,
    candidates: &[u32],
) -> (Vec<u32>, Vec<u32>) {
    let mut residuals = pixels.to_vec();
    let modes = predictor_transform_in_place(&mut residuals, width, height, bits, threads, candidates);
    (modes, residuals)
}

/// Like `predictor_transform` but the pixels are replaced by their residuals (rows are rewritten bottom-up so the row above is still unmodified).
fn predictor_transform_in_place(
    pixels: &mut [u32],
    width: usize,
    height: usize,
    bits: u32,
    threads: usize,
    candidates: &[u32],
) -> Vec<u32> {
    let tile = 1usize << bits;
    let row_step = if candidates.len() < 14 { 8 } else { 2 };
    let (tiles_x, tiles_y) = (width.div_ceil(tile), height.div_ceil(tile));
    let tile_rows: Vec<usize> = (0..tiles_y).collect();
    let mode_rows = crate::threading::map_parallel(&tile_rows, threads, |&ty| {
        let mut row = vec![0xFF00_0000u32; tiles_x];
        for (tx, mode_out) in row.iter_mut().enumerate() {
            let mut cost = [u32::MAX; 14];
            for &m in candidates {
                cost[m as usize] = 0;
            }
            let xs = (tx * tile).max(1)..((tx + 1) * tile).min(width);
            for y in ((ty * tile).max(1)..((ty + 1) * tile).min(height)).filter(|y| y % row_step == 0) {
                let cur = &pixels[y * width..(y + 1) * width];
                let up = &pixels[(y - 1) * width..y * width];
                if candidates.len() == 14 {
                    for x in xs.clone().filter(|x| x % 2 == 0) {
                        let tr = if x == width - 1 { cur[0] } else { up[x + 1] };
                        for (c, p) in cost.iter_mut().zip(predict_all(cur[x - 1], up[x], tr, up[x - 1])) {
                            *c += residual_cost(sub_pixels(cur[x], p));
                        }
                    }
                    continue;
                }
                for &m in candidates {
                    let xs = xs.clone();
                    cost[m as usize] += match m {
                        1 => cost_span(cur, up, xs, |l, _, _, _| l),
                        2 => cost_span(cur, up, xs, |_, t, _, _| t),
                        11 => cost_span(cur, up, xs, |l, t, _, tl| select(l, t, tl)),
                        12 => cost_span(cur, up, xs, |l, t, _, tl| predict(12, l, t, 0, tl)),
                        _ => cost_span(cur, up, xs, |l, t, tr, tl| predict(m, l, t, tr, tl)),
                    };
                }
            }
            let best = (0..14).min_by_key(|&m| (cost[m], m != 1 && m != 2)).unwrap_or(1);
            *mode_out = 0xFF00_0000 | (best as u32) << 8;
        }
        row
    });
    let modes: Vec<u32> = mode_rows.into_iter().flatten().collect();
    let band_rows = crate::threading::rows_per_band(height, threads);
    let above_rows: Vec<Vec<u32>> = (0..height.div_ceil(band_rows.max(1)))
        .map(|n| {
            let y = n * band_rows;
            if y == 0 {
                Vec::new()
            } else {
                pixels[(y - 1) * width..y * width].to_vec()
            }
        })
        .collect();
    crate::threading::for_each_chunk_mut(pixels, band_rows * width, threads, |n, band| {
        let mut row = vec![0u32; width];
        let rows_in_band = band.len() / width;
        for r in (0..rows_in_band).rev() {
            let y = n * band_rows + r;
            let (before, from) = band.split_at_mut(r * width);
            let cur_row = &mut from[..width];
            if y == 0 {
                row[0] = sub_pixels(cur_row[0], 0xFF00_0000);
                for x in 1..width {
                    row[x] = sub_pixels(cur_row[x], cur_row[x - 1]);
                }
                cur_row.copy_from_slice(&row);
                continue;
            }
            let up_row = if r == 0 {
                &above_rows[n][..]
            } else {
                &before[(r - 1) * width..]
            };
            row[0] = sub_pixels(cur_row[0], up_row[0]);
            let mode_row = &modes[(y >> bits) * tiles_x..];
            let mut x = 1;
            while x < width {
                let end = (((x >> bits) + 1) << bits).min(width);
                let mode = (mode_row[x >> bits] >> 8) & 15;
                let span = x..end;
                match mode {
                    1 => residual_span(cur_row, up_row, &mut row, span, |l, _, _, _| l),
                    2 => residual_span(cur_row, up_row, &mut row, span, |_, t, _, _| t),
                    11 => residual_span(cur_row, up_row, &mut row, span, |l, t, _, tl| select(l, t, tl)),
                    12 => residual_span(cur_row, up_row, &mut row, span, |l, t, _, tl| predict(12, l, t, 0, tl)),
                    _ => residual_span(cur_row, up_row, &mut row, span, |l, t, tr, tl| {
                        predict(mode, l, t, tr, tl)
                    }),
                }
                x = end;
            }
            cur_row.copy_from_slice(&row);
        }
    });
    modes
}

fn write_header(w: &mut BitWriter, width: usize, height: usize, has_alpha: bool, header: bool) {
    if !header {
        return;
    }
    w.write(width as u32 - 1, 14);
    w.write(height as u32 - 1, 14);
    w.write(u32::from(has_alpha), 1);
    w.write(0, 3);
}

fn finish(w: BitWriter, header: bool) -> Vec<u8> {
    let mut out = if header { vec![0x2F] } else { Vec::new() };
    out.extend(w.finish());
    out
}

fn colour_delta(multiplier: i32, value: i32) -> i32 {
    (i32::from(multiplier as i8) * i32::from(value as i8)) >> 5
}

const CROSS_CANDIDATES: [i32; 9] = [-64, -48, -32, -16, 0, 16, 32, 48, 64];

/// Cross-colour transform: per tile the multipliers that make red and blue the smallest, applied in place.
/// Returns the sub-image (`red_to_blue << 16 | green_to_blue << 8 | green_to_red`).
fn cross_colour_transform(pixels: &mut [u32], width: usize, height: usize, bits: u32) -> Vec<u32> {
    let tile = 1usize << bits;
    let (tiles_x, tiles_y) = (width.div_ceil(tile), height.div_ceil(tile));
    let mut params = vec![0xFF00_0000u32; tiles_x * tiles_y];
    let abs = |v: i32| i32::from((v as i8).unsigned_abs());
    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            let mut tile_pixels = Vec::with_capacity(tile * tile / 4);
            for y in (ty * tile..((ty + 1) * tile).min(height)).step_by(2) {
                for x in (tx * tile..((tx + 1) * tile).min(width)).step_by(2) {
                    let c = channels(pixels[y * width + x]);
                    tile_pixels.push((c[1], c[2], c[3]));
                }
            }
            let cost = |f: &dyn Fn(i32, i32, i32) -> i32| -> i64 {
                tile_pixels.iter().map(|&(r, g, b)| i64::from(abs(f(r, g, b)))).sum()
            };
            let best = |f: &dyn Fn(i32) -> i64| -> i32 {
                CROSS_CANDIDATES
                    .iter()
                    .copied()
                    .min_by_key(|&m| (f(m), m != 0))
                    .unwrap_or(0)
            };
            let g2r = best(&|m| cost(&|r, g, _| r - colour_delta(m, g)));
            let g2b = best(&|m| cost(&|_, g, b| b - colour_delta(m, g)));
            let r2b = best(&|m| cost(&|r, g, b| b - colour_delta(g2b, g) - colour_delta(m, r)));
            let (g2r, g2b, r2b) = (g2r & 255, g2b & 255, r2b & 255);
            params[ty * tiles_x + tx] = 0xFF00_0000 | (r2b as u32) << 16 | (g2b as u32) << 8 | g2r as u32;
            for y in ty * tile..((ty + 1) * tile).min(height) {
                for x in tx * tile..((tx + 1) * tile).min(width) {
                    let c = channels(pixels[y * width + x]);
                    let (r, g, b) = (c[1], c[2], c[3]);
                    let new_r = (r - colour_delta(g2r, g)) & 255;
                    let new_b = (b - colour_delta(g2b, g) - colour_delta(r2b, r)) & 255;
                    pixels[y * width + x] = pack([c[0], new_r, g, new_b]);
                }
            }
        }
    }
    params
}

fn encode_transformed(
    width: usize,
    height: usize,
    argb: &[u32],
    has_alpha: bool,
    header: bool,
    threads: usize,
) -> Vec<u8> {
    let threads = if width * height >= crate::threading::MIN_PARALLEL_BYTES / 4 {
        threads
    } else {
        1
    };
    let mut green_sub: Vec<u32> = argb
        .iter()
        .map(|&p| {
            let g = (p >> 8) & 255;
            sub_pixels(p, g << 16 | g)
        })
        .collect();
    let bits = if width * height > 1 << 20 { 5 } else { 4 };
    let (modes, residuals) = predictor_transform(&green_sub, width, height, bits, threads, &ALL_MODES);
    green_sub.clear();
    let tile = 1usize << bits;
    let cross_bits = 5u32;
    let mut crossed = residuals.clone();
    let cross_params = cross_colour_transform(&mut crossed, width, height, cross_bits);
    let use_cross = !cross_params.is_empty() && order0_bits(&crossed) < order0_bits(&residuals);
    let (pixels, cross): (&[u32], Option<&[u32]>) = if use_cross {
        (&crossed, Some(&cross_params[..]))
    } else {
        (&residuals, None)
    };
    let matches = super::vp8l_parse::optimal_matches(pixels, width, &lz77(pixels, width, MAX_CHAIN), threads);
    let build = |cache_bits: u32, groups: usize| {
        let mut w = BitWriter::default();
        write_header(&mut w, width, height, has_alpha, header);
        w.write(1, 1);
        w.write(2, 2);
        w.write(1, 1);
        w.write(0, 2);
        w.write(bits - 2, 3);
        write_image(&mut w, &modes, width.div_ceil(tile), false, 0, 8, 1, None);
        if let Some(params) = cross {
            w.write(1, 1);
            w.write(1, 2);
            w.write(cross_bits - 2, 3);
            write_image(&mut w, params, width.div_ceil(1 << cross_bits), false, 0, 8, 1, None);
        }
        w.write(0, 1);
        write_image(
            &mut w,
            pixels,
            width,
            true,
            cache_bits,
            MAX_CHAIN,
            groups,
            Some(&matches),
        );
        finish(w, header)
    };
    let mut built =
        crate::threading::map_parallel(&[0u32, 10], threads, |&cache_bits| build(cache_bits, 1)).into_iter();
    let (without, with) = (built.next().unwrap_or_default(), built.next().unwrap_or_default());
    let (best, cache_bits) = if with.len() < without.len() {
        (with, 10)
    } else {
        (without, 0)
    };
    if width * height < 64 * 64 {
        return best;
    }
    let grouped = build(cache_bits, 8);
    if grouped.len() < best.len() { grouped } else { best }
}

/// One pass: subtract green, a predictor from `FAST_MODES`, one prefix code for everything.
fn encode_fast(
    width: usize,
    height: usize,
    mut green_sub: Vec<u32>,
    has_alpha: bool,
    header: bool,
    threads: usize,
) -> Vec<u8> {
    let threads = if width * height >= crate::threading::MIN_PARALLEL_BYTES / 4 {
        threads
    } else {
        1
    };
    let bits = if width * height > 1 << 20 { 5 } else { 4 };
    let modes = predictor_transform_in_place(&mut green_sub, width, height, bits, threads, &FAST_MODES);
    let residuals = green_sub;
    let tile = 1usize << bits;
    let mut w = BitWriter::default();
    write_header(&mut w, width, height, has_alpha, header);
    w.write(1, 1);
    w.write(2, 2);
    w.write(1, 1);
    w.write(0, 2);
    w.write(bits - 2, 3);
    write_image(&mut w, &modes, width.div_ceil(tile), false, 0, 0, 1, None);
    w.write(0, 1);
    write_image(&mut w, &residuals, width, true, 0, 0, 1, None);
    finish(w, header)
}

fn encode_palette(
    width: usize,
    height: usize,
    argb: &[u32],
    has_alpha: bool,
    palette: &[u32],
    header: bool,
) -> Vec<u8> {
    let index: HashMap<u32, u32> = palette.iter().enumerate().map(|(i, &c)| (c, i as u32)).collect();
    let pack_bits = match palette.len() {
        0..=2 => 3,
        3..=4 => 2,
        5..=16 => 1,
        _ => 0,
    };
    let per = 1usize << pack_bits;
    let index_bits = 8 >> pack_bits;
    let packed_width = width.div_ceil(per);
    let mut packed = vec![0xFF00_0000u32; packed_width * height];
    for y in 0..height {
        for x in 0..width {
            let i = index[&argb[y * width + x]];
            packed[y * packed_width + x / per] |= (i << (index_bits * (x % per))) << 8;
        }
    }
    let deltas: Vec<u32> = (0..palette.len())
        .map(|i| {
            if i == 0 {
                palette[0]
            } else {
                sub_pixels(palette[i], palette[i - 1])
            }
        })
        .collect();
    let packed_matches =
        super::vp8l_parse::optimal_matches(&packed, packed_width, &lz77(&packed, packed_width, MAX_CHAIN), 1);
    estimate_best(&[0, 10], |cache_bits| {
        let mut w = BitWriter::default();
        write_header(&mut w, width, height, has_alpha, header);
        w.write(1, 1);
        w.write(3, 2);
        w.write(palette.len() as u32 - 1, 8);
        write_image(&mut w, &deltas, palette.len(), false, 0, 0, 1, None);
        w.write(0, 1);
        write_image(
            &mut w,
            &packed,
            packed_width,
            true,
            cache_bits,
            MAX_CHAIN,
            1,
            Some(&packed_matches),
        );
        finish(w, header)
    })
}

fn subtract_green(pixels: &mut [u32]) {
    for p in pixels {
        let g = (*p >> 8) & 255;
        *p = sub_pixels(*p, g << 16 | g);
    }
}

/// Fast mode on a pixel buffer that may be modified in place (no copy for the green subtraction).
pub(crate) fn encode_fast_owned(
    width: usize,
    height: usize,
    mut argb: Vec<u32>,
    has_alpha: bool,
    threads: usize,
) -> Vec<u8> {
    subtract_green(&mut argb);
    encode_fast(width, height, argb, has_alpha, true, threads)
}

/// `argb` holds one `0xAARRGGBB` pixel per entry; returns the VP8L chunk payload.
pub(crate) fn encode(
    width: usize,
    height: usize,
    argb: &[u32],
    has_alpha: bool,
    threads: usize,
    fast: bool,
) -> Vec<u8> {
    encode_stream(width, height, argb, has_alpha, true, threads, fast)
}

/// The compressed `ALPH` payload data: a VP8L stream without signature and header whose green channel holds the alpha plane.
pub(crate) fn encode_alpha_plane(width: usize, height: usize, alpha: &[u8], threads: usize) -> Vec<u8> {
    let argb: Vec<u32> = alpha.iter().map(|&a| 0xFF00_0000 | u32::from(a) << 8).collect();
    encode_stream(width, height, &argb, false, false, threads, false)
}

fn encode_stream(
    width: usize,
    height: usize,
    argb: &[u32],
    has_alpha: bool,
    header: bool,
    threads: usize,
    fast: bool,
) -> Vec<u8> {
    if fast {
        let mut green_sub = argb.to_vec();
        subtract_green(&mut green_sub);
        return encode_fast(width, height, green_sub, has_alpha, header, threads);
    }
    let direct = encode_transformed(width, height, argb, has_alpha, header, threads);
    let Some(palette) = small_palette(argb) else {
        return direct;
    };
    let indexed = encode_palette(width, height, argb, has_alpha, &palette, header);
    if indexed.len() <= direct.len() { indexed } else { direct }
}

/// The sorted distinct colours when there are at most 256 of them.
fn small_palette(argb: &[u32]) -> Option<Vec<u32>> {
    const SLOTS: usize = 1024;
    let mut table = [0u64; SLOTS];
    let mut colours = Vec::new();
    for &p in argb {
        let key = u64::from(p) | 1 << 32;
        let mut slot = (p.wrapping_mul(0x9E37_79B1) >> 22) as usize;
        loop {
            if table[slot] == key {
                break;
            }
            if table[slot] == 0 {
                if colours.len() == 256 {
                    return None;
                }
                table[slot] = key;
                colours.push(p);
                break;
            }
            slot = (slot + 1) & (SLOTS - 1);
        }
    }
    colours.sort_unstable();
    Some(colours)
}
