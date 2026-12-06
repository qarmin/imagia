//! Prefix coded entropy streams of JPEG XL (no LZ77): clustered contexts, hybrid integers with the fixed configuration (4, 2, 0), canonical Huffman codes up to 15 bits.

use std::collections::BinaryHeap;

use super::bits::BitSink;

const SPLIT: u32 = 4;
const MSB: u32 = 2;
const MAX_LEN: u8 = 15;

/// Token, number of extra bits and their value for `v` under the hybrid configuration.
pub(crate) fn hybrid(v: u32) -> (u32, u32, u32) {
    if v < 1 << SPLIT {
        return (v, 0, 0);
    }
    let n = 31 - v.leading_zeros();
    let extra = n - MSB;
    let high = (v >> extra) & ((1 << MSB) - 1);
    let token = (1 << SPLIT) + ((extra - (SPLIT - MSB)) << MSB) + high;
    (token, extra, v & ((1 << extra) - 1))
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
        let mut heap: BinaryHeap<std::cmp::Reverse<(u64, usize)>> = weights
            .iter()
            .enumerate()
            .map(|(i, &w)| std::cmp::Reverse((w, i)))
            .collect();
        let mut next = used.len();
        while heap.len() > 1 {
            let (std::cmp::Reverse((wa, a)), std::cmp::Reverse((wb, b))) =
                (heap.pop().expect("two"), heap.pop().expect("two"));
            parent[a] = next;
            parent[b] = next;
            heap.push(std::cmp::Reverse((wa + wb, next)));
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
}

fn entropy_bits(counts: &[u64]) -> f64 {
    let total: u64 = counts.iter().sum();
    if total == 0 {
        return 0.0;
    }
    let t = total as f64;
    counts
        .iter()
        .filter(|&&c| c > 0)
        .map(|&c| -(c as f64) * (c as f64 / t).log2())
        .sum()
}

fn merged(a: &[u64], b: &[u64]) -> Vec<u64> {
    let n = a.len().max(b.len());
    (0..n)
        .map(|i| a.get(i).copied().unwrap_or(0) + b.get(i).copied().unwrap_or(0))
        .collect()
}

/// Approximate size in bits of a cluster: its symbols plus the description of its code.
fn cluster_cost(counts: &[u64]) -> f64 {
    let symbols = counts.iter().filter(|&&c| c > 0).count();
    entropy_bits(counts) + 14.0 + 4.5 * symbols as f64
}

const MAX_CLUSTERS: usize = 255;

struct Pair(f64, usize, usize);

impl PartialEq for Pair {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for Pair {}
impl PartialOrd for Pair {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Pair {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other.0.total_cmp(&self.0)
    }
}

impl Coder {
    /// Builds the code for `num_contexts` contexts from the (context, value) pairs of all `streams`.
    pub(crate) fn build<'a>(num_contexts: usize, streams: impl IntoIterator<Item = &'a [(u32, u32)]>) -> Self {
        let mut hist: Vec<Vec<u64>> = vec![Vec::new(); num_contexts];
        for stream in streams {
            for &(ctx, value) in stream {
                let token = hybrid(value).0 as usize;
                let h = &mut hist[ctx as usize];
                if h.len() <= token {
                    h.resize(token + 1, 0);
                }
                h[token] += 1;
            }
        }
        let used: Vec<usize> = (0..num_contexts).filter(|&c| !hist[c].is_empty()).collect();
        let mut groups: Vec<(Vec<u64>, Vec<usize>)> = used.iter().map(|&c| (hist[c].clone(), vec![c])).collect();
        if groups.is_empty() {
            groups.push((vec![1], Vec::new()));
        }
        let mut slots: Vec<Option<(Vec<u64>, Vec<usize>)>> = groups.into_iter().map(Some).collect();
        let mut alive = slots.len();
        let mut heap = BinaryHeap::new();
        let delta_of = |slots: &[Option<(Vec<u64>, Vec<usize>)>], i: usize, j: usize| {
            let (a, b) = (slots[i].as_ref().expect("alive"), slots[j].as_ref().expect("alive"));
            cluster_cost(&merged(&a.0, &b.0)) - cluster_cost(&a.0) - cluster_cost(&b.0)
        };
        for i in 0..slots.len() {
            for j in i + 1..slots.len() {
                heap.push(Pair(delta_of(&slots, i, j), i, j));
            }
        }
        while alive > 1 {
            let Some(Pair(delta, i, j)) = heap.pop() else { break };
            if slots[i].is_none() || slots[j].is_none() {
                continue;
            }
            if delta >= 0.0 && alive <= MAX_CLUSTERS {
                break;
            }
            let (ca, xa) = slots[i].take().expect("alive");
            let (cb, xb) = slots[j].take().expect("alive");
            slots.push(Some((merged(&ca, &cb), xa.into_iter().chain(xb).collect())));
            alive -= 1;
            let k = slots.len() - 1;
            for other in 0..k {
                if slots[other].is_some() {
                    heap.push(Pair(delta_of(&slots, other, k), other, k));
                }
            }
        }
        let groups: Vec<(Vec<u64>, Vec<usize>)> = slots.into_iter().flatten().collect();
        let mut map = vec![0u8; num_contexts];
        let mut clusters = Vec::new();
        for (k, (counts, contexts)) in groups.into_iter().enumerate() {
            for c in contexts {
                map[c] = k as u8;
            }
            let lengths = code_lengths(&counts, MAX_LEN);
            let codes = canonical(&lengths);
            clusters.push(Cluster { counts, lengths, codes });
        }
        Self { map, clusters }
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

    /// Writes LZ77 flag, context map, configurations and prefix codes.
    pub(crate) fn write_header(&self, out: &mut BitSink) {
        out.flag(false);
        write_cluster_map(out, &self.map, self.clusters.len());
        out.flag(true);
        for _ in &self.clusters {
            out.put(4, u64::from(SPLIT));
            out.put(bits_for(SPLIT), u64::from(MSB));
            out.put(bits_for(SPLIT - MSB), 0);
        }
        for c in &self.clusters {
            let size = (c.counts.len() as u32).max(1);
            if size > 1 {
                out.flag(true);
                let n = 31 - (size - 1).leading_zeros();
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
    out.flag(false);
    let tokens: Vec<(u32, u32)> = map.iter().map(|&c| (0, u32::from(c))).collect();
    let inner = Coder::build(1, [&tokens[..]]);
    inner.write_header(out);
    for &(ctx, v) in &tokens {
        inner.put(out, ctx, v);
    }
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
