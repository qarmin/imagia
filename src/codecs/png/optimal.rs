//! Deflate with an iterated shortest-path choice of the matches (the idea of Zopfli): every pass prices literals and
//! matches with the code lengths of the previous one, and the tokens are cut into blocks with their own Huffman codes.

use super::huffman::{BitWriter, code_lengths, codes_of};
use crate::prelude::*;

const WINDOW: usize = 32 * 1024;
const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 258;
const CHAIN: usize = 1024;
const HASH_BITS: u32 = 15;
const PASSES: usize = 5;
const BLOCK_TOKENS: usize = 1 << 15;
const END_OF_BLOCK: usize = 256;
const LITERAL_CODES: usize = 286;
const DISTANCE_CODES: usize = 30;
const MAX_CODE_BITS: u8 = 15;
const MAX_HEADER_CODE_BITS: u8 = 7;
const UNSEEN_BITS: f32 = 12.0;
const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const HEADER_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

#[derive(Clone, Copy)]
enum Token {
    Literal(u8),
    Match { length: u16, distance: u16 },
}

fn length_symbol(length: usize) -> usize {
    LENGTH_BASE.partition_point(|&b| usize::from(b) <= length) - 1
}

/// Distance code and its extra bits: the number of extra bits and their value.
fn distance_symbol(distance: usize) -> (usize, u32, u32) {
    let v = distance - 1;
    if v < 4 {
        return (v, 0, 0);
    }
    let high = v.ilog2();
    let extra = high - 1;
    (
        2 * high as usize + ((v >> extra) & 1),
        extra,
        (v & ((1 << extra) - 1)) as u32,
    )
}

struct Histogram {
    literal: [u32; LITERAL_CODES],
    distance: [u32; DISTANCE_CODES],
}

impl Histogram {
    fn of(tokens: &[Token]) -> Self {
        let mut h = Self {
            literal: [0; LITERAL_CODES],
            distance: [0; DISTANCE_CODES],
        };
        for &t in tokens {
            match t {
                Token::Literal(b) => h.literal[usize::from(b)] += 1,
                Token::Match { length, distance } => {
                    h.literal[257 + length_symbol(usize::from(length))] += 1;
                    h.distance[distance_symbol(usize::from(distance)).0] += 1;
                }
            }
        }
        h.literal[END_OF_BLOCK] = 1;
        h
    }
}

struct Costs {
    literal: [f32; LITERAL_CODES],
    distance: [f32; DISTANCE_CODES],
}

impl Costs {
    fn of(h: &Histogram) -> Self {
        let price = |counts: &[u32], out: &mut [f32]| {
            let total = counts.iter().sum::<u32>().max(1) as f32;
            for (o, &c) in out.iter_mut().zip(counts) {
                *o = if c == 0 { UNSEEN_BITS } else { (total / c as f32).log2() };
            }
        };
        let mut costs = Self {
            literal: [0.0; LITERAL_CODES],
            distance: [0.0; DISTANCE_CODES],
        };
        price(&h.literal, &mut costs.literal);
        price(&h.distance, &mut costs.distance);
        costs
    }

    /// Before the first pass: literals at 8 bits, short copies cheap.
    fn flat() -> Self {
        Self {
            literal: core::array::from_fn(|s| if s < 256 { 8.0 } else { 7.0 }),
            distance: [5.0; DISTANCE_CODES],
        }
    }
}

struct Matcher<'a> {
    data: &'a [u8],
    head: Vec<u32>,
    previous: Vec<u32>,
}

fn hash(data: &[u8]) -> usize {
    let v = u32::from(data[0]) | u32::from(data[1]) << 8 | u32::from(data[2]) << 16;
    (v.wrapping_mul(0x9E37_79B1) >> (32 - HASH_BITS)) as usize
}

impl<'a> Matcher<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            head: vec![u32::MAX; 1 << HASH_BITS],
            previous: vec![u32::MAX; data.len()],
        }
    }

    fn insert(&mut self, at: usize) {
        if at + MIN_MATCH <= self.data.len() {
            let h = hash(&self.data[at..]);
            self.previous[at] = self.head[h];
            self.head[h] = at as u32;
        }
    }

    /// `(length, distance)` pairs with strictly growing length, nearest first, for matches at `at` ending before `end`.
    fn candidates(&self, at: usize, end: usize, out: &mut Vec<(usize, usize)>) {
        out.clear();
        let limit = MAX_MATCH.min(end - at);
        if limit < MIN_MATCH {
            return;
        }
        let mut best = MIN_MATCH - 1;
        let mut candidate = self.head[hash(&self.data[at..])];
        let mut chain = 0;
        while candidate != u32::MAX && chain < CHAIN {
            let from = candidate as usize;
            let distance = at - from;
            if distance > WINDOW {
                break;
            }
            if self.data[at + best.min(limit - 1)] == self.data[from + best.min(limit - 1)] {
                let length = (0..limit)
                    .take_while(|&k| self.data[at + k] == self.data[from + k])
                    .count();
                if length > best {
                    best = length;
                    out.push((length, distance));
                    if length == limit {
                        break;
                    }
                }
            }
            candidate = self.previous[from];
            chain += 1;
        }
    }
}

/// The matches of every position of a piece, found once and priced by every pass.
struct Candidates {
    offsets: Vec<u32>,
    list: Vec<(u16, u16)>,
}

fn gather(data: &[u8], start: usize) -> Candidates {
    let n = data.len() - start;
    let mut matcher = Matcher::new(data);
    for at in start.saturating_sub(WINDOW)..start {
        matcher.insert(at);
    }
    let mut cands = Candidates {
        offsets: Vec::with_capacity(n + 1),
        list: Vec::new(),
    };
    let mut found = Vec::new();
    let mut skip_until = 0;
    for i in 0..n {
        cands.offsets.push(cands.list.len() as u32);
        if i >= skip_until {
            matcher.candidates(start + i, data.len(), &mut found);
            cands.list.extend(found.iter().map(|&(l, d)| (l as u16, d as u16)));
            if found.last().is_some_and(|&(l, _)| l == MAX_MATCH) {
                skip_until = i + MAX_MATCH;
            }
        }
        matcher.insert(start + i);
    }
    cands.offsets.push(cands.list.len() as u32);
    cands
}

/// Tokens of `data[start..]` (the bytes before `start` only serve as the window) by a shortest path priced with `costs`.
fn parse(data: &[u8], start: usize, cands: &Candidates, costs: &Costs) -> Vec<Token> {
    let n = data.len() - start;
    let mut cost = vec![f32::INFINITY; n + 1];
    let mut step = vec![(1u16, 0u16); n + 1];
    cost[0] = 0.0;
    let length_price: Vec<f32> = (0..=MAX_MATCH)
        .map(|l| {
            if l < MIN_MATCH {
                return 0.0;
            }
            let s = length_symbol(l);
            costs.literal[257 + s] + f32::from(LENGTH_EXTRA[s])
        })
        .collect();
    for i in 0..n {
        let here = cost[i];
        let literal = here + costs.literal[usize::from(data[start + i])];
        if literal < cost[i + 1] {
            cost[i + 1] = literal;
            step[i + 1] = (1, 0);
        }
        let mut from = MIN_MATCH;
        for &(length, distance) in &cands.list[cands.offsets[i] as usize..cands.offsets[i + 1] as usize] {
            let (symbol, extra, _) = distance_symbol(usize::from(distance));
            let distance_price = costs.distance[symbol] + extra as f32;
            for l in from..=usize::from(length) {
                let total = here + length_price[l] + distance_price;
                if total < cost[i + l] {
                    cost[i + l] = total;
                    step[i + l] = (l as u16, distance);
                }
            }
            from = usize::from(length) + 1;
        }
    }
    let mut tokens = Vec::new();
    let mut at = n;
    while at > 0 {
        let (length, distance) = step[at];
        tokens.push(if distance == 0 {
            Token::Literal(data[start + at - 1])
        } else {
            Token::Match { length, distance }
        });
        at -= usize::from(length);
    }
    tokens.reverse();
    tokens
}

fn estimated_bits(tokens: &[Token], costs: &Costs) -> f32 {
    tokens
        .iter()
        .map(|&t| match t {
            Token::Literal(b) => costs.literal[usize::from(b)],
            Token::Match { length, distance } => {
                let s = length_symbol(usize::from(length));
                let (d, extra, _) = distance_symbol(usize::from(distance));
                costs.literal[257 + s] + f32::from(LENGTH_EXTRA[s]) + costs.distance[d] + extra as f32
            }
        })
        .sum()
}

fn fixed_lengths() -> (Vec<u8>, Vec<u8>) {
    let literal = (0..288)
        .map(|s| match s {
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        })
        .collect();
    (literal, vec![5; 30])
}

/// Header tokens of the code lengths: (symbol, extra bits, extra value).
fn header_tokens(lengths: &[u8]) -> Vec<(usize, u32, u32)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < lengths.len() {
        let value = lengths[i];
        let run = lengths[i..].iter().take_while(|&&l| l == value).count();
        if value == 0 && run >= 3 {
            let take = run.min(138);
            if take >= 11 {
                out.push((18, 7, (take - 11) as u32));
            } else {
                out.push((17, 3, (take - 3) as u32));
            }
            i += take;
        } else if value != 0 && run >= 4 {
            out.push((usize::from(value), 0, 0));
            let take = (run - 1).min(6);
            out.push((16, 2, (take - 3) as u32));
            i += 1 + take;
        } else {
            out.push((usize::from(value), 0, 0));
            i += 1;
        }
    }
    out
}

struct Block<'a> {
    tokens: &'a [Token],
    last: bool,
}

fn write_block(w: &mut BitWriter, block: &Block) {
    let h = Histogram::of(block.tokens);
    let literal_lengths = code_lengths(&h.literal, MAX_CODE_BITS);
    let mut distance_lengths = code_lengths(&h.distance, MAX_CODE_BITS);
    if distance_lengths.iter().all(|&l| l == 0) {
        distance_lengths[0] = 1;
    }
    let literal_count = literal_lengths
        .iter()
        .rposition(|&l| l > 0)
        .map_or(257, |p| p + 1)
        .max(257);
    let distance_count = distance_lengths.iter().rposition(|&l| l > 0).map_or(1, |p| p + 1);
    let mut joined = literal_lengths[..literal_count].to_vec();
    joined.extend_from_slice(&distance_lengths[..distance_count]);
    let tokens = header_tokens(&joined);
    let mut header_counts = [0u32; 19];
    for &(s, _, _) in &tokens {
        header_counts[s] += 1;
    }
    let header_lengths = code_lengths(&header_counts, MAX_HEADER_CODE_BITS);
    let header_count = HEADER_ORDER
        .iter()
        .rposition(|&s| header_lengths[s] > 0)
        .map_or(4, |p| p + 1)
        .max(4);
    let body_bits = |literal: &[u8], distance: &[u8]| -> u64 {
        h.literal
            .iter()
            .zip(literal)
            .map(|(&c, &l)| u64::from(c) * u64::from(l))
            .sum::<u64>()
            + h.distance
                .iter()
                .zip(distance)
                .map(|(&c, &l)| u64::from(c) * u64::from(l))
                .sum::<u64>()
            + block
                .tokens
                .iter()
                .map(|&t| match t {
                    Token::Literal(_) => 0,
                    Token::Match { length, distance } => {
                        u64::from(LENGTH_EXTRA[length_symbol(usize::from(length))])
                            + u64::from(distance_symbol(usize::from(distance)).1)
                    }
                })
                .sum::<u64>()
    };
    let header_bits: u64 = 14
        + 3 * header_count as u64
        + tokens
            .iter()
            .map(|&(s, e, _)| u64::from(header_lengths[s]) + u64::from(e))
            .sum::<u64>();
    let dynamic = header_bits + body_bits(&literal_lengths, &distance_lengths);
    let (fixed_literal, fixed_distance) = fixed_lengths();
    let fixed = body_bits(&fixed_literal[..LITERAL_CODES], &fixed_distance);
    w.put(u32::from(block.last), 1);
    let (literal_lengths, distance_lengths) = if fixed < dynamic {
        w.put(1, 2);
        (fixed_literal, fixed_distance)
    } else {
        w.put(2, 2);
        w.put((literal_count - 257) as u32, 5);
        w.put((distance_count - 1) as u32, 5);
        w.put((header_count - 4) as u32, 4);
        for &s in &HEADER_ORDER[..header_count] {
            w.put(u32::from(header_lengths[s]), 3);
        }
        let header_codes = codes_of(&header_lengths);
        for &(s, extra_bits, extra) in &tokens {
            w.put(header_codes[s], u32::from(header_lengths[s]));
            w.put(extra, extra_bits);
        }
        (literal_lengths, distance_lengths)
    };
    let literal_codes = codes_of(&literal_lengths);
    let distance_codes = codes_of(&distance_lengths);
    for &t in block.tokens {
        match t {
            Token::Literal(b) => w.put(
                literal_codes[usize::from(b)],
                u32::from(literal_lengths[usize::from(b)]),
            ),
            Token::Match { length, distance } => {
                let s = length_symbol(usize::from(length));
                w.put(literal_codes[257 + s], u32::from(literal_lengths[257 + s]));
                w.put(u32::from(length - LENGTH_BASE[s]), u32::from(LENGTH_EXTRA[s]));
                let (d, extra, value) = distance_symbol(usize::from(distance));
                w.put(distance_codes[d], u32::from(distance_lengths[d]));
                w.put(value, extra);
            }
        }
    }
    w.put(literal_codes[END_OF_BLOCK], u32::from(literal_lengths[END_OF_BLOCK]));
}

/// Deflate blocks for `data[start..]` (the bytes before only serve as the window); `last` marks the final block of the stream.
pub(super) fn compress_piece(data: &[u8], start: usize, last: bool) -> BitWriter {
    let mut costs = Costs::flat();
    let mut best: Option<(f32, Vec<Token>)> = None;
    let cands = gather(data, start);
    for _ in 0..PASSES {
        let tokens = parse(data, start, &cands, &costs);
        let histogram = Histogram::of(&tokens);
        let next = Costs::of(&histogram);
        let bits = estimated_bits(&tokens, &next);
        if best.as_ref().is_none_or(|b| bits < b.0) {
            best = Some((bits, tokens));
        }
        costs = next;
    }
    let tokens = best.map(|b| b.1).unwrap_or_default();
    let mut w = BitWriter::default();
    let blocks = tokens.chunks(BLOCK_TOKENS).count().max(1);
    if tokens.is_empty() {
        write_block(&mut w, &Block { tokens: &[], last });
        return w;
    }
    for (n, chunk) in tokens.chunks(BLOCK_TOKENS).enumerate() {
        write_block(
            &mut w,
            &Block {
                tokens: chunk,
                last: last && n + 1 == blocks,
            },
        );
    }
    w
}

#[cfg(test)]
mod tests {
    use super::super::deflate::{Deflate, compress_with};

    fn patterned(len: usize) -> Vec<u8> {
        let mut seed = 7u32;
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            match seed >> 28 {
                0..=5 => out.extend((0..(seed >> 20 & 63)).map(|k| (k * 3) as u8)),
                6..=9 if out.len() > 100 => {
                    let from = out.len() - 1 - (seed as usize >> 8) % out.len().min(40_000);
                    let n = (seed >> 3 & 255) as usize;
                    for k in 0..n {
                        out.push(out[from + k % (out.len() - from)]);
                    }
                }
                _ => out.push((seed >> 16) as u8),
            }
        }
        out.truncate(len);
        out
    }

    #[test]
    fn streams_inflate_to_the_input() {
        for len in [0, 1, 2, 3, 300, 70_000, 600_000] {
            let data = patterned(len);
            let packed = compress_with(&data, Deflate::Optimal, 3);
            let back = miniz_oxide::inflate::decompress_to_vec_zlib(&packed).expect("valid zlib stream");
            assert!(back == data, "len {len}");
        }
    }

    #[test]
    fn output_does_not_depend_on_threads() {
        let data = patterned(600_000);
        assert!(compress_with(&data, Deflate::Optimal, 1) == compress_with(&data, Deflate::Optimal, 2));
    }
}
