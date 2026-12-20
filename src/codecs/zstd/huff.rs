//! Zstandard Huffman coded literals: length limited canonical code, tree description with direct or FSE coded weights,
//! one stream or four.

use alloc::collections::BinaryHeap;
use core::cmp::Reverse;

use super::{
    Fse, HUF_MAX_BITS,
    enc::{BitWriter, Cells},
};
use crate::prelude::*;

const WEIGHT_LOG: u32 = 6;

fn code_lengths(histogram: &[usize; 256]) -> [u8; 256] {
    let mut counts = *histogram;
    loop {
        let lengths = huffman_lengths(&counts);
        if lengths.iter().all(|&l| u32::from(l) <= HUF_MAX_BITS) {
            return lengths;
        }
        for c in counts.iter_mut().filter(|c| **c > 0) {
            *c = (*c).div_ceil(2);
        }
    }
}

fn huffman_lengths(counts: &[usize; 256]) -> [u8; 256] {
    let mut parent = vec![usize::MAX; 512];
    let mut heap: BinaryHeap<Reverse<(usize, usize)>> = (0..256)
        .filter(|&s| counts[s] > 0)
        .map(|s| Reverse((counts[s], s)))
        .collect();
    let mut next = 256;
    while heap.len() > 1 {
        let Reverse((wa, a)) = heap.pop().expect("two nodes");
        let Reverse((wb, b)) = heap.pop().expect("two nodes");
        parent[a] = next;
        parent[b] = next;
        heap.push(Reverse((wa + wb, next)));
        next += 1;
    }
    let mut lengths = [0_u8; 256];
    for s in (0..256).filter(|&s| counts[s] > 0) {
        let (mut node, mut depth) = (s, 0);
        while parent[node] != usize::MAX {
            node = parent[node];
            depth += 1;
        }
        lengths[s] = depth;
    }
    lengths
}

/// Table description for weights `1 + max_bits - length`, the last symbol's weight left to the reader.
fn tree_description(weights: &[u8]) -> Option<Vec<u8>> {
    let compressed = compress_weights(weights).map(|body| {
        let mut out = vec![body.len() as u8];
        out.extend_from_slice(&body);
        out
    });
    if weights.len() > 128 {
        return compressed;
    }
    let mut direct = vec![127 + weights.len() as u8];
    direct.extend(weights.chunks(2).map(|p| (p[0] << 4) | p.get(1).copied().unwrap_or(0)));
    Some(compressed.filter(|c| c.len() < direct.len()).unwrap_or(direct))
}

/// Counts that sum to `1 << log`, every present symbol at least 1, trailing absent symbols dropped.
pub(super) fn normalised_counts(histogram: &[usize], log: u32) -> Vec<i16> {
    let size = 1_i32 << log;
    let total: usize = histogram.iter().sum();
    let mut norm: Vec<i32> = histogram
        .iter()
        .map(|&c| {
            if c == 0 {
                0
            } else {
                ((c * size as usize + total / 2) / total).max(1) as i32
            }
        })
        .collect();
    let mut excess = norm.iter().sum::<i32>() - size;
    while excess != 0 {
        let largest = (0..norm.len()).max_by_key(|&s| norm[s]).expect("non-empty");
        let step = excess.signum();
        norm[largest] -= step;
        excess -= step;
    }
    let last = norm.iter().rposition(|&c| c > 0).expect("weights present");
    norm[..=last].iter().map(|&c| c as i16).collect()
}

pub(super) fn write_table(counts: &[i16], log: u32) -> Vec<u8> {
    let mut w = BitWriter::default();
    w.put(log - 5, 4);
    let mut remaining = (1_i32 << log) + 1;
    let mut threshold = 1_i32 << log;
    let mut bits = log + 1;
    let mut s = 0;
    while s < counts.len() {
        let count = i32::from(counts[s]);
        let value = count + 1;
        let max = 2 * threshold - 1 - remaining;
        if value < max {
            w.put(value as u32, bits - 1);
        } else if value >= threshold {
            w.put((value + max) as u32, bits);
        } else {
            w.put(value as u32, bits);
        }
        remaining -= count;
        s += 1;
        if count == 0 {
            let mut run = 0;
            while counts.get(s + run) == Some(&0) {
                run += 1;
            }
            s += run;
            while run >= 3 {
                w.put(3, 2);
                run -= 3;
            }
            w.put(run as u32, 2);
        }
        while remaining < threshold && bits > 1 {
            bits -= 1;
            threshold >>= 1;
        }
    }
    w.flush()
}

fn compress_weights(weights: &[u8]) -> Option<Vec<u8>> {
    let mut histogram = [0_usize; HUF_MAX_BITS as usize + 1];
    for &w in weights {
        histogram[usize::from(w)] += 1;
    }
    let counts = normalised_counts(&histogram, WEIGHT_LOG);
    if counts.iter().filter(|&&c| c > 0).count() < 2 {
        return None;
    }
    let fse = Fse::from_counts(&counts, WEIGHT_LOG).ok()?;
    let cells = Cells::new(&fse, counts.len());
    let symbols = |parity: usize| -> Vec<usize> {
        weights
            .iter()
            .skip(parity)
            .step_by(2)
            .map(|&w| usize::from(w))
            .collect()
    };
    let (a, b) = (cells.track(&symbols(0), true), cells.track(&symbols(1), true));
    let (a_len, b_len) = (a.states.len(), b.states.len());
    let mut reads = Vec::new();
    for k in 0..a_len {
        if k + 1 < a_len {
            reads.push(a.update[k]);
        }
        if k + 1 < b_len {
            reads.push(b.update[k]);
        }
    }
    let mut w = BitWriter::default();
    for &(value, bits) in reads.iter().rev() {
        w.put(value, bits);
    }
    w.put(u32::from(b.states[0]), WEIGHT_LOG);
    w.put(u32::from(a.states[0]), WEIGHT_LOG);
    let mut out = write_table(&counts, WEIGHT_LOG);
    out.extend_from_slice(&w.finish());
    (out.len() < 128).then_some(out)
}

/// Codes of the canonical tree the reader builds from the weights.
fn canonical_codes(lengths: &[u8; 256], max_bits: u32) -> [u16; 256] {
    let mut codes = [0_u16; 256];
    let mut pos = 0_u32;
    for w in 1..=max_bits {
        let length = max_bits + 1 - w;
        for s in (0..256).filter(|&s| u32::from(lengths[s]) == length) {
            codes[s] = (pos >> (w - 1)) as u16;
            pos += 1 << (w - 1);
        }
    }
    codes
}

fn encode_stream(symbols: &[u8], lengths: &[u8; 256], codes: &[u16; 256]) -> Vec<u8> {
    let mut w = BitWriter::default();
    for &s in symbols.iter().rev() {
        w.put(u32::from(codes[usize::from(s)]), u32::from(lengths[usize::from(s)]));
    }
    w.finish()
}

/// The code lengths of the last Huffman table written, which a treeless literals section reuses.
#[derive(Clone)]
pub(super) struct Table {
    lengths: [u8; 256],
    max_bits: u32,
}

fn section(literals: &[u8], table: &Table, description: Option<&[u8]>) -> Option<Vec<u8>> {
    let size = literals.len();
    let codes = canonical_codes(&table.lengths, table.max_bits);
    let mut body = description.map_or_else(Vec::new, <[u8]>::to_vec);
    let single = size < 1024;
    if single {
        body.extend_from_slice(&encode_stream(literals, &table.lengths, &codes));
    } else {
        let each = size.div_ceil(4);
        let streams: Vec<Vec<u8>> = literals
            .chunks(each)
            .map(|c| encode_stream(c, &table.lengths, &codes))
            .collect();
        if streams.len() != 4 {
            return None;
        }
        for s in &streams[..3] {
            body.extend_from_slice(&u16::try_from(s.len()).ok()?.to_le_bytes());
        }
        for s in &streams {
            body.extend_from_slice(s);
        }
    }
    let (format, field, header) = if single {
        (0_u64, 10, 3)
    } else if size < 1 << 14 && body.len() < 1 << 14 {
        (2, 14, 4)
    } else {
        (3, 18, 5)
    };
    if body.len() >= 1 << field {
        return None;
    }
    let kind = if description.is_some() { 2 } else { 3 };
    let h = kind | (format << 2) | ((size as u64) << 4) | ((body.len() as u64) << (4 + field));
    let mut out = h.to_le_bytes()[..header].to_vec();
    out.extend_from_slice(&body);
    Some(out)
}

/// A complete literals section (header included) with Huffman coded literals, or `None` when it does not pay off.
/// Either a new table is written or the previous one is reused (treeless), whichever is shorter.
pub(super) fn literals_section(literals: &[u8], previous: Option<&Table>) -> Option<(Vec<u8>, Table)> {
    let size = literals.len();
    if size < 32 {
        return None;
    }
    let mut histogram = [0_usize; 256];
    for &b in literals {
        histogram[usize::from(b)] += 1;
    }
    let reusable = previous.filter(|p| (0..256).all(|s| histogram[s] == 0 || p.lengths[s] > 0));
    let mut best = reusable.and_then(|prev| section(literals, prev, None).map(|out| (out, prev.clone())));
    if histogram.iter().filter(|&&c| c > 0).count() >= 2 {
        let lengths = code_lengths(&histogram);
        let max_bits = u32::from(*lengths.iter().max().expect("non-empty"));
        let last = lengths.iter().rposition(|&l| l > 0).expect("symbols present");
        let weights: Vec<u8> = lengths[..last]
            .iter()
            .map(|&l| if l == 0 { 0 } else { (max_bits + 1 - u32::from(l)) as u8 })
            .collect();
        if let Some(description) = tree_description(&weights) {
            let table = Table { lengths, max_bits };
            let new = section(literals, &table, Some(&description));
            if let Some(out) = new.filter(|out| best.as_ref().is_none_or(|(b, _)| out.len() < b.len())) {
                best = Some((out, table));
            }
        }
    }
    best.filter(|(out, _)| out.len() < size)
}
