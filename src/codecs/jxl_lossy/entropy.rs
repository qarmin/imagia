//! Prefix coded entropy streams of JPEG XL (no LZ77): clustered contexts, hybrid integers with the fixed configuration (4, 2, 0), canonical Huffman codes up to 15 bits.

use alloc::collections::BinaryHeap;

use super::{
    ans_enc::{self, Table},
    bits::BitSink,
};
use crate::prelude::*;

const SPLIT: u32 = 4;
const MSB: u32 = 2;
const MAX_LEN: u8 = 15;

/// Token, number of extra bits and their value for `v` under the hybrid configuration.
pub(crate) fn hybrid(v: u32) -> (u32, u32, u32) {
    if v < 1 << SPLIT {
        return (v, 0, 0);
    }
    let n = v.ilog2();
    let extra = n - MSB;
    let high = (v >> extra) & ((1 << MSB) - 1);
    let token = (1 << SPLIT) + ((extra - (SPLIT - MSB)) << MSB) + high;
    (token, extra, v & ((1 << extra) - 1))
}

/// Number of extra bits that follow `token`.
pub(super) fn extra_bits_of(token: u32) -> u32 {
    if token < 1 << SPLIT {
        0
    } else {
        (SPLIT - MSB) + ((token - (1 << SPLIT)) >> MSB)
    }
}

pub(crate) fn pack_signed(v: i32) -> u32 {
    if v >= 0 {
        (v as u32) << 1
    } else {
        (((-(v as i64)) as u32) << 1) - 1
    }
}

fn bits_for(x: u32) -> u32 {
    32 - x.leading_zeros()
}

/// Huffman code lengths for `counts` (0 for absent symbols), at most `MAX_LEN` bits.
fn code_lengths(counts: &[u64], max_len: u8) -> Vec<u8> {
    let used: Vec<usize> = (0..counts.len()).filter(|&i| counts[i] > 0).collect();
    let mut lengths = vec![0u8; counts.len()];
    match used.len() {
        0 => return lengths,
        1 => {
            lengths[used[0]] = 1;
            return lengths;
        }
        _ => {}
    }
    let mut weights: Vec<u64> = used.iter().map(|&i| counts[i]).collect();
    loop {
        let mut parent = vec![usize::MAX; used.len() * 2];
        let mut heap: BinaryHeap<core::cmp::Reverse<(u64, usize)>> = weights
            .iter()
            .enumerate()
            .map(|(i, &w)| core::cmp::Reverse((w, i)))
            .collect();
        let mut next = used.len();
        while heap.len() > 1 {
            let (core::cmp::Reverse((wa, a)), core::cmp::Reverse((wb, b))) =
                (heap.pop().expect("two"), heap.pop().expect("two"));
            parent[a] = next;
            parent[b] = next;
            heap.push(core::cmp::Reverse((wa + wb, next)));
            next += 1;
        }
        let depth = |mut i: usize| {
            let mut d = 0u8;
            while parent[i] != usize::MAX {
                i = parent[i];
                d += 1;
            }
            d
        };
        let depths: Vec<u8> = (0..used.len()).map(depth).collect();
        if depths.iter().all(|&d| d <= max_len) {
            for (k, &i) in used.iter().enumerate() {
                lengths[i] = depths[k];
            }
            return lengths;
        }
        for w in &mut weights {
            *w = (*w).div_ceil(2).max(1);
        }
    }
}

/// Canonical codes (already bit reversed for least significant bit first output).
fn canonical(lengths: &[u8]) -> Vec<u16> {
    let mut count = [0u32; MAX_LEN as usize + 2];
    for &l in lengths {
        count[l as usize] += 1;
    }
    count[0] = 0;
    let mut next = [0u32; MAX_LEN as usize + 2];
    let mut code = 0u32;
    for l in 1..=MAX_LEN as usize {
        code = (code + count[l - 1]) << 1;
        next[l] = code;
    }
    lengths
        .iter()
        .map(|&l| {
            if l == 0 {
                return 0;
            }
            let c = next[l as usize];
            next[l as usize] += 1;
            (c.reverse_bits() >> (32 - u32::from(l))) as u16
        })
        .collect()
}

struct Cluster {
    counts: Vec<u64>,
    lengths: Vec<u8>,
    codes: Vec<u16>,
}

/// Code of a set of contexts: which cluster every context uses and the prefix code of every cluster.
pub(crate) struct Coder {
    map: Vec<u8>,
    clusters: Vec<Cluster>,
    ans: bool,
    /// The rANS tables, made when the header is written.
    tables: Vec<Table>,
}

/// `n * log2(n)` for the counts of histograms, small ones from a table.
pub(super) struct WeightedLog(Vec<f64>);

impl WeightedLog {
    const TABLE: u64 = 4096;

    fn new(largest: u64) -> Self {
        Self((0..=largest.min(Self::TABLE)).map(Self::exact).collect())
    }

    pub(super) fn exact(n: u64) -> f64 {
        if n == 0 { 0.0 } else { n as f64 * (n as f64).log2() }
    }

    fn of(&self, n: u64) -> f64 {
        self.0.get(n as usize).copied().unwrap_or_else(|| Self::exact(n))
    }
}

fn sum_at(a: &[u64], b: &[u64], i: usize) -> u64 {
    a.get(i).copied().unwrap_or(0) + b.get(i).copied().unwrap_or(0)
}

fn merged(a: &[u64], b: &[u64]) -> Vec<u64> {
    (0..a.len().max(b.len())).map(|i| sum_at(a, b, i)).collect()
}

/// Approximate size in bits of a cluster of both histograms: its symbols plus the description of its code.
fn cluster_cost(a: &[u64], b: &[u64], ans: bool, logs: &WeightedLog) -> f64 {
    let (mut symbols, mut total, mut weighted) = (0, 0, 0.0);
    for i in 0..a.len().max(b.len()) {
        let count = sum_at(a, b, i);
        symbols += u32::from(count > 0);
        total += count;
        weighted += logs.of(count);
    }
    let payload = if symbols <= 1 {
        0.0
    } else if ans {
        logs.of(total) - weighted
    } else {
        let counts = merged(a, b);
        let lengths = code_lengths(&counts, MAX_LEN);
        counts
            .iter()
            .zip(&lengths)
            .map(|(&c, &l)| c as f64 * f64::from(l))
            .sum()
    };
    payload + 14.0 + 4.5 * f64::from(symbols)
}

const MAX_CLUSTERS: usize = 255;

struct Group {
    counts: Vec<u64>,
    contexts: Vec<usize>,
    cost: f64,
}

impl Group {
    fn new(counts: Vec<u64>, contexts: Vec<usize>, ans: bool, logs: &WeightedLog) -> Self {
        let cost = cluster_cost(&counts, &[], ans, logs);
        Self { counts, contexts, cost }
    }
}

/// Two clusters and what their merger costs in [`COST_STEPS`]; the greatest one is the cheapest, among equal ones the one of the first clusters.
#[derive(PartialEq, Eq)]
struct Pair(i64, usize, usize);

/// Parts of a bit in which mergers are compared, so that rounding errors decide nothing.
pub(super) const COST_STEPS: f64 = 1024.0;

impl PartialOrd for Pair {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Pair {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        (other.0, other.1, other.2).cmp(&(self.0, self.1, self.2))
    }
}

/// Adds the (context, value) pairs of `stream` to the histograms of their contexts.
pub(crate) fn count_tokens(histograms: &mut [Vec<u64>], stream: &[(u32, u32)]) {
    for &(ctx, value) in stream {
        let token = hybrid(value).0 as usize;
        let h = &mut histograms[ctx as usize];
        if h.len() <= token {
            h.resize(token + 1, 0);
        }
        h[token] += 1;
    }
}

/// Adds the counts of `other` to `histograms`.
pub(crate) fn add_histograms(histograms: &mut [Vec<u64>], other: &[Vec<u64>]) {
    for (h, o) in histograms.iter_mut().zip(other) {
        *h = merged(h, o);
    }
}

impl Coder {
    /// Builds a prefix code for `num_contexts` contexts from the (context, value) pairs of all `streams`.
    pub(crate) fn build<'a>(num_contexts: usize, streams: impl IntoIterator<Item = &'a [(u32, u32)]>) -> Self {
        Self::build_with(num_contexts, streams, false)
    }

    /// Like `build` with an rANS code (every stream then starts with a 32 bit state).
    pub(crate) fn build_ans<'a>(num_contexts: usize, streams: impl IntoIterator<Item = &'a [(u32, u32)]>) -> Self {
        Self::build_with(num_contexts, streams, true)
    }

    fn build_with<'a>(num_contexts: usize, streams: impl IntoIterator<Item = &'a [(u32, u32)]>, ans: bool) -> Self {
        let mut histograms = vec![Vec::new(); num_contexts];
        for stream in streams {
            count_tokens(&mut histograms, stream);
        }
        Self::from_histograms(&histograms, ans)
    }

    /// The code for tokens counted per context by [`count_tokens`].
    pub(crate) fn from_histograms(hist: &[Vec<u64>], ans: bool) -> Self {
        let num_contexts = hist.len();
        let logs = WeightedLog::new(hist.iter().flatten().sum());
        let mut slots: Vec<Option<Group>> = hist
            .iter()
            .enumerate()
            .filter(|(_, counts)| !counts.is_empty())
            .map(|(context, counts)| Some(Group::new(counts.clone(), vec![context], ans, &logs)))
            .collect();
        if slots.is_empty() {
            slots.push(Some(Group::new(vec![1], Vec::new(), ans, &logs)));
        }
        let mut alive = slots.len();
        let mut heap = BinaryHeap::new();
        // a pair that saves nothing is only merged while there are too many clusters
        let consider = |heap: &mut BinaryHeap<Pair>, slots: &[Option<Group>], alive: usize, i: usize, j: usize| {
            let (Some(a), Some(b)) = (&slots[i], &slots[j]) else {
                return;
            };
            let delta = cluster_cost(&a.counts, &b.counts, ans, &logs) - a.cost - b.cost;
            let delta = (delta * COST_STEPS).round() as i64;
            if delta < 0 || alive > MAX_CLUSTERS {
                heap.push(Pair(delta, i, j));
            }
        };
        for i in 0..slots.len() {
            for j in i + 1..slots.len() {
                consider(&mut heap, &slots, alive, i, j);
            }
        }
        while alive > 1 {
            let Some(Pair(delta, i, j)) = heap.pop() else { break };
            if slots[i].is_none() || slots[j].is_none() {
                continue;
            }
            if delta >= 0 && alive <= MAX_CLUSTERS {
                break;
            }
            let (a, b) = (slots[i].take().expect("alive"), slots[j].take().expect("alive"));
            let contexts = a.contexts.into_iter().chain(b.contexts).collect();
            slots.push(Some(Group::new(merged(&a.counts, &b.counts), contexts, ans, &logs)));
            alive -= 1;
            let newest = slots.len() - 1;
            for other in 0..newest {
                consider(&mut heap, &slots, alive, other, newest);
            }
        }
        let mut groups: Vec<Group> = slots.into_iter().flatten().collect();
        groups.sort_by_key(|group| group.contexts.iter().copied().min());
        let mut map = vec![0u8; num_contexts];
        let mut clusters = Vec::new();
        for (k, Group { counts, contexts, .. }) in groups.into_iter().enumerate() {
            for c in contexts {
                map[c] = k as u8;
            }
            let lengths = code_lengths(&counts, MAX_LEN);
            let codes = canonical(&lengths);
            clusters.push(Cluster { counts, lengths, codes });
        }
        let mut previous = 0;
        for (c, h) in hist.iter().enumerate() {
            if h.is_empty() {
                map[c] = previous;
            } else {
                previous = map[c];
            }
        }
        Self {
            map,
            clusters,
            ans,
            tables: Vec::new(),
        }
    }

    pub(crate) fn put(&self, out: &mut BitSink, ctx: u32, value: u32) {
        let cluster = &self.clusters[self.map[ctx as usize] as usize];
        let (token, extra_bits, extra) = hybrid(value);
        let token = token as usize;
        let length = u32::from(cluster.lengths[token]);
        if cluster.counts.iter().filter(|&&c| c > 0).count() > 1 {
            out.put(length, u64::from(cluster.codes[token]));
        }
        out.put(extra_bits, u64::from(extra));
    }

    /// Writes the LZ77 flag, context map, configurations and distributions.
    pub(crate) fn write_header(&mut self, out: &mut BitSink) {
        out.flag(false);
        write_cluster_map(out, &self.map, self.clusters.len());
        out.flag(!self.ans);
        if self.ans {
            out.put(2, u64::from(ans_enc::LOG_ALPHABET_SIZE - 5));
        }
        for _ in &self.clusters {
            out.put(
                if self.ans {
                    bits_for(ans_enc::LOG_ALPHABET_SIZE)
                } else {
                    4
                },
                u64::from(SPLIT),
            );
            out.put(bits_for(SPLIT), u64::from(MSB));
            out.put(bits_for(SPLIT - MSB), 0);
        }
        if self.ans {
            self.tables = self.clusters.iter().map(|c| Table::write(out, &c.counts)).collect();
            return;
        }
        for c in &self.clusters {
            let size = (c.counts.len() as u32).max(1);
            if size > 1 {
                out.flag(true);
                let n = (size - 1).ilog2();
                out.put(4, u64::from(n));
                out.put(n, u64::from(size - 1 - (1 << n)));
            } else {
                out.flag(false);
            }
        }
        for c in &self.clusters {
            write_prefix_code(out, &c.counts, &c.lengths);
        }
    }

    /// Writes `tokens` as one stream; the header must be written before.
    pub(crate) fn write_stream(&self, out: &mut BitSink, tokens: &[(u32, u32)]) {
        if !self.ans {
            for &(ctx, value) in tokens {
                self.put(out, ctx, value);
            }
            return;
        }
        let coded: Vec<(&Table, u32, u32, u32)> = tokens
            .iter()
            .map(|&(ctx, value)| {
                let (token, bits, extra) = hybrid(value);
                (&self.tables[self.map[ctx as usize] as usize], token, bits, extra)
            })
            .collect();
        ans_enc::write_tokens(out, &coded);
    }
}

pub(crate) fn write_cluster_map(out: &mut BitSink, map: &[u8], clusters: usize) {
    if map.len() == 1 {
        return;
    }
    if clusters <= 8 {
        out.flag(true);
        let bits = bits_for(clusters as u32 - 1);
        out.put(2, u64::from(bits));
        for &c in map {
            out.put(bits, u64::from(c));
        }
        return;
    }
    out.flag(false);
    let plain: Vec<(u32, u32)> = map.iter().map(|&c| (0, u32::from(c))).collect();
    let mut order: Vec<u8> = (0..=u8::MAX).collect();
    let moved: Vec<(u32, u32)> = map
        .iter()
        .map(|&c| {
            let at = order.iter().position(|&o| o == c).expect("every byte value is listed");
            order[..=at].rotate_right(1);
            (0, at as u32)
        })
        .collect();
    let (mut with_mtf, mut without) = (BitSink::new(), BitSink::new());
    for (sink, tokens) in [(&mut with_mtf, &moved), (&mut without, &plain)] {
        let mut inner = Coder::build(1, [&tokens[..]]);
        inner.write_header(sink);
        for &(ctx, v) in tokens {
            inner.put(sink, ctx, v);
        }
    }
    let use_mtf = with_mtf.bit_len() < without.bit_len();
    out.flag(use_mtf);
    out.append_bits(if use_mtf { &with_mtf } else { &without });
}

const CL_ORDER: [usize; 18] = [1, 2, 3, 4, 0, 5, 17, 6, 16, 7, 8, 9, 10, 11, 12, 13, 14, 15];

fn write_prefix_code(out: &mut BitSink, counts: &[u64], lengths: &[u8]) {
    let size = counts.len().max(1);
    if size == 1 {
        return;
    }
    let used: Vec<usize> = (0..size).filter(|&i| counts[i] > 0).collect();
    if used.len() <= 1 {
        let symbol = used.first().copied().unwrap_or(0);
        out.put(2, 1);
        out.put(2, 0);
        out.put(bits_for(size as u32 - 1), symbol as u64);
        return;
    }
    out.put(2, 0);
    let last = used[used.len() - 1];
    let mut cl_counts = [0u64; 18];
    for &l in &lengths[..=last] {
        cl_counts[l as usize] += 1;
    }
    if cl_counts.iter().filter(|&&c| c > 0).count() < 2 {
        cl_counts[usize::from(cl_counts[0] > 0)] += 1;
    }
    let cl_lengths = code_lengths(&cl_counts, 5);
    let cl_codes = canonical(&cl_lengths);
    let last_cl = CL_ORDER
        .iter()
        .rposition(|&s| cl_lengths[s] != 0)
        .expect("two code length symbols");
    for &symbol in &CL_ORDER[..=last_cl] {
        let (n, bits) = [(2, 0), (4, 7), (3, 3), (2, 2), (2, 1), (4, 15)][cl_lengths[symbol] as usize];
        out.put(n, bits);
    }
    for &l in &lengths[..=last] {
        out.put(u32::from(cl_lengths[l as usize]), u64::from(cl_codes[l as usize]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codecs::jxl_dec::{bitreader::BitReader, entropy::Decoder};

    fn tokens(seed: &mut u64, contexts: u32, n: usize) -> Vec<(u32, u32)> {
        let mut next = || {
            *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (*seed >> 33) as u32
        };
        (0..n)
            .map(|_| {
                let ctx = next() % contexts;
                let skew = next() % 100;
                let value = match ctx % 4 {
                    0 => 0,
                    1 => u32::from(skew > 90),
                    2 => skew / 8,
                    _ => (next() % 5000) >> (next() % 12),
                };
                (ctx, value)
            })
            .collect()
    }

    #[test]
    fn rans_streams_decode_to_the_tokens() {
        let mut seed = 3;
        for (contexts, n) in [(1u32, 10usize), (5, 0), (5, 1), (7, 3000), (40, 20000)] {
            let first = tokens(&mut seed, contexts, n);
            let second = tokens(&mut seed, contexts, n / 2 + 1);
            let mut coder = Coder::build_ans(contexts as usize, [&first[..], &second[..]]);
            let mut out = BitSink::new();
            coder.write_header(&mut out);
            let mut stream_starts = Vec::new();
            for stream in [&first, &second] {
                out.pad_to_byte();
                stream_starts.push(out.bit_len() / 8);
                coder.write_stream(&mut out, stream);
            }
            let bytes = out.finish();
            let mut reader = BitReader::new(&bytes);
            let mut decoder = Decoder::parse(&mut reader, contexts as usize).unwrap();
            for (stream, &start) in [&first, &second].into_iter().zip(&stream_starts) {
                let mut r = BitReader::new(&bytes[start..]);
                decoder.begin(&mut r).unwrap();
                for (i, &(ctx, value)) in stream.iter().enumerate() {
                    assert_eq!(
                        decoder.read(&mut r, ctx as usize, 0).unwrap(),
                        value,
                        "{contexts} contexts, token {i}"
                    );
                }
                decoder.finalize(&r).unwrap();
            }
        }
    }
}
