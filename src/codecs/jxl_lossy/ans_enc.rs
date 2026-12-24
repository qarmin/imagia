//! rANS coding of JPEG XL (12 bit distributions, alias tables, 16 bit renormalisation): distribution headers, and token streams written in reverse as rANS needs.

use super::bits::BitSink;
use crate::{codecs::jxl_dec::ans::AnsHistogram, prelude::*};

pub(super) const LOG_ALPHABET_SIZE: u32 = 8;
pub(super) const ALPHABET_SIZE: usize = 1 << LOG_ALPHABET_SIZE;
const TOTAL: u32 = 1 << 12;
const FINAL_STATE: u64 = 0x13_0000;
const MAX_SHIFT: u32 = 12;
const REPEAT_CODE: u32 = 13;
const MIN_REPEAT: usize = 4;

/// Distribution of one cluster and what the encoder needs to code with it.
pub(super) struct Table {
    freq: Vec<u16>,
    /// Per symbol, the low state bits that decode to it with each offset.
    inverse: Vec<Vec<u16>>,
    single: bool,
}

/// `counts` scaled to sum to `TOTAL`, every present symbol at least 1.
fn normalise(counts: &[u64]) -> Vec<u32> {
    let total: u64 = counts.iter().sum();
    let mut freq: Vec<u32> = counts
        .iter()
        .map(|&c| {
            if c == 0 {
                0
            } else {
                ((c * u64::from(TOTAL) + total / 2) / total).max(1) as u32
            }
        })
        .collect();
    let mut sum: i64 = freq.iter().map(|&f| i64::from(f)).sum();
    while sum != i64::from(TOTAL) {
        let step: i64 = if sum > i64::from(TOTAL) { -1 } else { 1 };
        let pick = (0..freq.len())
            .filter(|&i| freq[i] > 1 || (freq[i] == 1 && step > 0))
            .max_by_key(|&i| freq[i])
            .expect("a symbol to adjust");
        freq[pick] = (i64::from(freq[pick]) + step) as u32;
        sum += step;
    }
    freq
}

fn zeros_of(value: u32) -> u32 {
    value.ilog2()
}

fn mantissa_bits(zeros: u32, shift: u32) -> u32 {
    (shift as i32 - ((12 - zeros as i32) >> 1)).clamp(0, zeros as i32) as u32
}

/// `value` cut to the precision a distribution with `shift` can hold.
fn representable(value: u32, shift: u32) -> u32 {
    let zeros = zeros_of(value);
    let bits = mantissa_bits(zeros, shift);
    let drop = zeros - bits;
    (value >> drop) << drop
}

fn put_u8(out: &mut BitSink, value: usize) {
    if value == 0 {
        out.flag(false);
    } else {
        let n = value.ilog2();
        out.flag(true);
        out.put(3, u64::from(n));
        out.put(n, (value - (1 << n)) as u64);
    }
}

fn put_log_count(out: &mut BitSink, code: u32) {
    let (selector, flags): (u64, &[bool]) = match code {
        10 => (0, &[]),
        4 => (1, &[true]),
        0 => (1, &[false, true]),
        11 => (1, &[false, false, true]),
        REPEAT_CODE => (1, &[false, false, false, true]),
        12 => (1, &[false, false, false, false]),
        7 => (2, &[]),
        1 => (3, &[true]),
        3 => (3, &[false]),
        6 => (4, &[]),
        8 => (5, &[]),
        9 => (6, &[]),
        2 => (7, &[true]),
        _ => (7, &[false]),
    };
    out.put(3, selector);
    for &flag in flags {
        out.flag(flag);
    }
}

/// Quantised counts for `shift`: all but the symbol that absorbs the rounding are cut to a representable value.
fn quantise(freq: &[u32], shift: u32) -> Vec<u32> {
    let mut out: Vec<u32> = freq
        .iter()
        .map(|&f| if f == 0 { 0 } else { representable(f, shift) })
        .collect();
    let omit = omitted(&out);
    let others: u32 = out
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != omit)
        .map(|(_, &f)| f)
        .sum();
    out[omit] = TOTAL - others;
    out
}

/// The symbol the decoder derives from the others: the first with the largest log count.
fn omitted(values: &[u32]) -> usize {
    let mut best = (0u32, 0usize);
    let mut seen = false;
    for (i, &v) in values.iter().enumerate() {
        if v == 0 {
            continue;
        }
        let code = zeros_of(v) + 1;
        if !seen || code > best.0 {
            best = (code, i);
            seen = true;
        }
    }
    best.1
}

fn write_general(out: &mut BitSink, values: &[u32], shift: u32) {
    out.flag(false);
    out.flag(false);
    let len = (shift + 1).ilog2().min(3);
    for _ in 0..len {
        out.flag(true);
    }
    if len < 3 {
        out.flag(false);
    }
    out.put(len, u64::from(shift + 1 - (1 << len)));
    let alphabet = values.iter().rposition(|&v| v > 0).map_or(3, |p| p + 1).max(3);
    put_u8(out, alphabet - 3);
    let omit = omitted(values);
    let mut idx = 0;
    while idx < alphabet {
        if values[idx] == 0 {
            let run = values[idx..alphabet].iter().take_while(|&&v| v == 0).count();
            put_log_count(out, 0);
            if run > MIN_REPEAT {
                put_log_count(out, REPEAT_CODE);
                put_u8(out, run - 1 - MIN_REPEAT);
                idx += run;
            } else {
                idx += 1;
            }
            continue;
        }
        put_log_count(out, zeros_of(values[idx]) + 1);
        idx += 1;
    }
    for (idx, &v) in values.iter().enumerate().take(alphabet) {
        if v == 0 || idx == omit || zeros_of(v) == 0 {
            continue;
        }
        let zeros = zeros_of(v);
        let bits = mantissa_bits(zeros, shift);
        out.put(bits, u64::from((v - (1 << zeros)) >> (zeros - bits)));
    }
}

/// Writes the distribution of one cluster (`freq` sums to `TOTAL`) in the cheapest way and returns the counts the decoder will see.
fn write_distribution(out: &mut BitSink, freq: &[u32], counts: &[u64]) -> Vec<u32> {
    let used: Vec<usize> = (0..freq.len()).filter(|&i| freq[i] > 0).collect();
    if used.len() == 1 {
        out.flag(true);
        out.flag(false);
        put_u8(out, used[0]);
        return freq.to_vec();
    }
    if used.len() == 2 {
        out.flag(true);
        out.flag(true);
        put_u8(out, used[0]);
        put_u8(out, used[1]);
        out.put(12, u64::from(freq[used[0]]));
        return freq.to_vec();
    }
    let mut best: Option<(f64, u32, Vec<u32>)> = None;
    for shift in 3..=MAX_SHIFT {
        let q = quantise(freq, shift);
        let mut probe = BitSink::new();
        write_general(&mut probe, &q, shift);
        let payload: f64 = counts
            .iter()
            .zip(&q)
            .filter(|&(&c, _)| c > 0)
            .map(|(&c, &f)| -(c as f64) * (f64::from(f) / f64::from(TOTAL)).log2())
            .sum();
        let cost = payload + probe.bit_len() as f64;
        if best.as_ref().is_none_or(|b| cost < b.0) {
            best = Some((cost, shift, q));
        }
    }
    let (_, shift, q) = best.expect("a shift");
    write_general(out, &q, shift);
    q
}

impl Table {
    /// Writes the distribution for `counts` (raw token counts) and returns the table to code with.
    pub(super) fn write(out: &mut BitSink, counts: &[u64]) -> Self {
        let mut padded = counts.to_vec();
        padded.resize(ALPHABET_SIZE, 0);
        let freq = normalise(&padded);
        let used = freq.iter().filter(|&&f| f > 0).count();
        let freq = if used == 0 {
            let mut one = vec![0u32; ALPHABET_SIZE];
            one[0] = TOTAL;
            one
        } else {
            freq
        };
        let written = write_distribution(out, &freq, &padded);
        let dist: Vec<u16> = written.iter().map(|&f| f as u16).collect();
        let histogram = AnsHistogram::from_counts(dist.clone(), LOG_ALPHABET_SIZE).expect("a valid distribution");
        let mut inverse: Vec<Vec<u16>> = dist.iter().map(|&f| vec![0; usize::from(f)]).collect();
        for idx in 0..TOTAL {
            let (symbol, offset, _) = histogram.locate(idx);
            inverse[symbol as usize][offset as usize] = idx as u16;
        }
        Self {
            freq: dist,
            inverse,
            single: written.contains(&TOTAL),
        }
    }
}

/// Writes the 32 bit start state and the words and extra bits of `tokens` in decoding order; each token is (table, symbol, extra bit count, extra bits).
pub(super) fn write_tokens(out: &mut BitSink, tokens: &[(&Table, u32, u32, u32)]) {
    let mut state = FINAL_STATE;
    let mut words: Vec<Option<u16>> = vec![None; tokens.len()];
    for (i, &(table, symbol, _, _)) in tokens.iter().enumerate().rev() {
        if table.single {
            continue;
        }
        let f = u64::from(table.freq[symbol as usize]);
        if state >= f << 20 {
            words[i] = Some((state & 0xFFFF) as u16);
            state >>= 16;
        }
        let offset = (state % f) as usize;
        state = ((state / f) << 12) + u64::from(table.inverse[symbol as usize][offset]);
    }
    out.put(32, state);
    for (&word, &(_, _, bits, extra)) in words.iter().zip(tokens) {
        if let Some(word) = word {
            out.put(16, u64::from(word));
        }
        out.put(bits, u64::from(extra));
    }
}
