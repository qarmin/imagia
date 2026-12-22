//! Length-limited Huffman codes and the bit writer of the deflate encoder.

use crate::prelude::*;

#[derive(Default)]
pub(super) struct BitWriter {
    bytes: Vec<u8>,
    accumulator: u64,
    count: u32,
}

impl BitWriter {
    pub(super) fn put(&mut self, value: u32, bits: u32) {
        self.accumulator |= u64::from(value) << self.count;
        self.count += bits;
        while self.count >= 8 {
            self.bytes.push(self.accumulator as u8);
            self.accumulator >>= 8;
            self.count -= 8;
        }
    }

    pub(super) fn append(&mut self, other: &Self) {
        if self.count == 0 {
            self.bytes.extend_from_slice(&other.bytes);
        } else {
            for &byte in &other.bytes {
                self.put(u32::from(byte), 8);
            }
        }
        self.put(other.accumulator as u32, other.count);
    }

    pub(super) fn finish(mut self) -> Vec<u8> {
        if self.count > 0 {
            self.bytes.push(self.accumulator as u8);
        }
        self.bytes
    }
}

/// Code lengths of at most `limit` bits (package-merge); a single used symbol gets one bit.
pub(super) fn code_lengths(counts: &[u32], limit: u8) -> Vec<u8> {
    let mut used: Vec<(u64, usize)> = counts
        .iter()
        .enumerate()
        .filter(|&(_, &c)| c > 0)
        .map(|(s, &c)| (u64::from(c), s))
        .collect();
    let mut lengths = vec![0u8; counts.len()];
    match used.len() {
        0 => return lengths,
        1 => {
            lengths[used[0].1] = 1;
            return lengths;
        }
        _ => {}
    }
    used.sort_unstable();
    let leaves: Vec<(u64, Vec<u16>)> = used.iter().map(|&(w, s)| (w, vec![s as u16])).collect();
    let mut list = leaves.clone();
    for _ in 1..limit {
        let packages: Vec<(u64, Vec<u16>)> = list
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| (pair[0].0 + pair[1].0, [&pair[0].1[..], &pair[1].1[..]].concat()))
            .collect();
        let mut merged = Vec::with_capacity(leaves.len() + packages.len());
        let (mut a, mut b) = (leaves.iter().peekable(), packages.into_iter().peekable());
        loop {
            match (a.peek(), b.peek()) {
                (Some(x), Some(y)) if y.0 < x.0 => merged.push(b.next().unwrap_or_default()),
                (Some(_), _) => merged.push(a.next().cloned().unwrap_or_default()),
                (None, Some(_)) => merged.push(b.next().unwrap_or_default()),
                (None, None) => break,
            }
        }
        list = merged;
    }
    for (_, symbols) in list.iter().take(2 * used.len() - 2) {
        for &s in symbols {
            lengths[usize::from(s)] += 1;
        }
    }
    lengths
}

/// Canonical codes, bit-reversed as deflate writes them.
pub(super) fn codes_of(lengths: &[u8]) -> Vec<u32> {
    let mut per_length = [0u32; 16];
    for &l in lengths {
        per_length[usize::from(l)] += 1;
    }
    per_length[0] = 0;
    let mut next = [0u32; 17];
    let mut code = 0;
    for bits in 1..=15 {
        code = (code + per_length[bits - 1]) << 1;
        next[bits] = code;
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

#[cfg(test)]
mod tests {
    #[test]
    fn code_lengths_respect_the_limit_and_the_kraft_sum() {
        let counts: Vec<u32> = (0..40).map(|k| 1 << (k % 30)).collect();
        let lengths = super::code_lengths(&counts, 15);
        assert!(lengths.iter().all(|&l| (1..=15).contains(&l)));
        let kraft: f64 = lengths.iter().map(|&l| 0.5f64.powi(i32::from(l))).sum();
        assert!(kraft <= 1.0 + 1e-9);
    }
}
