//! Zstandard compression: greedy hash-chain LZ77, sequences coded with predefined, repeated-symbol or fitted FSE tables, literals Huffman
//! coded (`huff.rs`), stored raw or as one RLE run. One frame with a 128 KiB window, content checksum, no dictionary.

use super::{
    Fse, LL_CODES, LL_DEFAULT, MAGIC, MAX_BLOCK, ML_CODES, ML_DEFAULT, OF_DEFAULT, huff::Table, resolve_offset,
};
use crate::prelude::*;

const WINDOW_LOG: u32 = 17;
const WINDOW: usize = 1 << WINDOW_LOG;
const MIN_MATCH: usize = 4;
const HASH_BITS: u32 = 16;
const CHAIN_DEPTH: usize = 24;
const REPEAT_CODES: usize = 3;
/// Bytes a repeat code is worth over a longer match at a new offset.
const REPEAT_BONUS: usize = 2;
/// Extra bytes a match one position later must have to replace the current one.
const LAZY_GAIN: usize = 1;
const INITIAL_REPS: [usize; 3] = [1, 4, 8];

struct Sequence {
    literals: usize,
    offset: usize,
    length: usize,
}

struct Matcher<'a> {
    data: &'a [u8],
    head: Vec<u32>,
    prev: Vec<u32>,
}

impl<'a> Matcher<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            head: vec![0; 1 << HASH_BITS],
            prev: vec![0; WINDOW],
        }
    }

    fn hash(&self, at: usize) -> usize {
        let [a, b, c, d] = [0, 1, 2, 3].map(|k| self.data[at + k]);
        let word = u32::from_le_bytes([a, b, c, d]);
        (word.wrapping_mul(0x9E37_79B1) >> (32 - HASH_BITS)) as usize
    }

    fn insert(&mut self, at: usize) {
        if at + MIN_MATCH <= self.data.len() {
            let h = self.hash(at);
            self.prev[at & (WINDOW - 1)] = self.head[h];
            self.head[h] = at as u32 + 1;
        }
    }

    fn match_length(&self, at: usize, offset: usize, limit: usize) -> usize {
        if offset == 0 || offset > at || offset > WINDOW {
            return 0;
        }
        self.data[at - offset..at - offset + limit]
            .iter()
            .zip(&self.data[at..at + limit])
            .take_while(|(a, b)| a == b)
            .count()
    }

    /// Longest match at `at` of at most `limit` bytes as (offset, length).
    fn find(&self, at: usize, limit: usize) -> Option<(usize, usize)> {
        if limit < MIN_MATCH || at + MIN_MATCH > self.data.len() {
            return None;
        }
        let mut best = (0, 0);
        let mut candidate = self.head[self.hash(at)];
        let mut last = at;
        for _ in 0..CHAIN_DEPTH {
            if candidate == 0 {
                break;
            }
            let pos = candidate as usize - 1;
            if pos >= last || at - pos > WINDOW {
                break;
            }
            last = pos;
            let length = self.data[pos..pos + limit]
                .iter()
                .zip(&self.data[at..at + limit])
                .take_while(|(a, b)| a == b)
                .count();
            if length > best.1 {
                best = (at - pos, length);
                if length == limit {
                    break;
                }
            }
            candidate = self.prev[pos & (WINDOW - 1)];
        }
        (best.1 >= MIN_MATCH).then_some(best)
    }
}

/// LSB-first bit writer; `finish` appends the end marker the backward reader expects.
#[derive(Default)]
pub(super) struct BitWriter {
    bytes: Vec<u8>,
    acc: u64,
    bits: u32,
}

impl BitWriter {
    pub(super) fn put(&mut self, value: u32, n: u32) {
        debug_assert!(n == 0 || u64::from(value) < 1 << n);
        self.acc |= u64::from(value) << self.bits;
        self.bits += n;
        while self.bits >= 8 {
            self.bytes.push(self.acc as u8);
            self.acc >>= 8;
            self.bits -= 8;
        }
    }

    pub(super) fn finish(mut self) -> Vec<u8> {
        self.put(1, 1);
        self.flush()
    }

    pub(super) fn flush(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.bytes.push(self.acc as u8);
        }
        self.bytes
    }
}

/// Encoder view of a decoding table: the cells that carry each symbol.
pub(super) struct Cells<'a> {
    fse: &'a Fse,
    by_symbol: Vec<Vec<u16>>,
}

/// Per sequence state of one stream plus the bits that lead from it to the next sequence's state.
pub(super) struct Track {
    pub(super) states: Vec<u16>,
    pub(super) update: Vec<(u32, u32)>,
}

impl<'a> Cells<'a> {
    pub(super) fn new(fse: &'a Fse, symbols: usize) -> Self {
        let mut by_symbol = vec![Vec::new(); symbols];
        for (state, entry) in fse.table.iter().enumerate() {
            by_symbol[usize::from(entry.symbol)].push(state as u16);
        }
        Self { fse, by_symbol }
    }

    /// `bits_left` makes the final state one that consumes bits, which a reader that detects the end by overflow needs.
    pub(super) fn track(&self, symbols: &[usize], bits_left: bool) -> Track {
        let n = symbols.len();
        let mut states = vec![0_u16; n];
        let mut update = vec![(0, 0); n];
        let last = &self.by_symbol[symbols[n - 1]];
        states[n - 1] = bits_left
            .then(|| last.iter().copied().find(|&c| self.fse.table[usize::from(c)].bits > 0))
            .flatten()
            .unwrap_or(last[0]);
        for i in (0..n - 1).rev() {
            let next = u32::from(states[i + 1]);
            let cell = self.by_symbol[symbols[i]]
                .iter()
                .copied()
                .find(|&c| {
                    let e = self.fse.table[usize::from(c)];
                    let base = u32::from(e.baseline);
                    next >= base && next < base + (1 << e.bits)
                })
                .expect("predefined tables reach every state");
            let e = self.fse.table[usize::from(cell)];
            states[i] = cell;
            update[i] = (next - u32::from(e.baseline), u32::from(e.bits));
        }
        Track { states, update }
    }
}

fn length_code(value: usize, table: &[(u32, u32)], direct: usize, bias: usize) -> (usize, u32, u32) {
    if value - bias < direct {
        return (value - bias, 0, 0);
    }
    let index = table
        .iter()
        .rposition(|&(base, _)| base as usize <= value)
        .expect("value above the first base");
    let (base, bits) = table[index];
    (direct + index, bits, value as u32 - base)
}

/// One of the three sequence symbol streams: its mode bits, table description and the decoding table the encoder uses.
#[derive(Clone)]
struct Stream {
    mode: u8,
    description: Vec<u8>,
    fse: Fse,
    /// Normalised counts of the table (empty for a single repeated symbol), for costing a later repeat.
    counts: Vec<i16>,
}

/// The tables of the last compressed block that was written: literal length, offset and match length.
type Tables = [Option<Stream>; 3];

/// Sequence tables, the Huffman table and the offset history that a following block may repeat.
struct State {
    tables: Tables,
    huffman: Option<Table>,
    reps: [usize; 3],
}

impl Default for State {
    fn default() -> Self {
        Self {
            tables: Tables::default(),
            huffman: None,
            reps: INITIAL_REPS,
        }
    }
}

/// Offset value of the smallest repeat code that resolves to `offset`, else the offset plus 3; updates the history like the decoder.
fn offset_value(offset: usize, literals: usize, reps: &mut [usize; 3]) -> usize {
    for code in 1..=REPEAT_CODES {
        let mut trial = *reps;
        if resolve_offset(code, literals, &mut trial) == Ok(offset) {
            *reps = trial;
            return code;
        }
    }
    *reps = [offset, reps[0], reps[1]];
    offset + REPEAT_CODES
}

/// Longest match at one of the offsets a repeat code can name here, as (offset, length).
fn repeated_match(
    matcher: &Matcher<'_>,
    at: usize,
    limit: usize,
    literals: usize,
    reps: &[usize; 3],
) -> Option<(usize, usize)> {
    let lowered = (literals == 0).then(|| reps[0].saturating_sub(1));
    let candidates = reps.iter().copied().chain(lowered);
    candidates
        .map(|offset| (offset, matcher.match_length(at, offset, limit)))
        .filter(|&(_, length)| length >= MIN_MATCH)
        .max_by_key(|&(_, length)| length)
}

/// The match to emit at `at`: the hash chain's longest, or a repeated offset that is at most `REPEAT_BONUS` shorter.
fn best_match(
    matcher: &Matcher<'_>,
    at: usize,
    end: usize,
    literals: usize,
    reps: &[usize; 3],
) -> Option<(usize, usize)> {
    let found = matcher.find(at, end - at);
    match (found, repeated_match(matcher, at, end - at, literals, reps)) {
        (Some((_, length)), Some((offset, rep_length))) if rep_length + REPEAT_BONUS >= length => {
            Some((offset, rep_length))
        }
        (None, repeated) => repeated,
        (found, _) => found,
    }
}

fn ceil_log2(n: usize) -> u32 {
    usize::BITS - n.saturating_sub(1).leading_zeros()
}

/// Cheapest of the previous block's table, the predefined table, one repeated symbol and a table fitted to the symbol counts.
fn choose_stream(
    symbols: &[usize],
    alphabet: usize,
    default: &[i16],
    default_log: u32,
    max_log: u32,
    previous: Option<&Stream>,
) -> Stream {
    let repeat = |p: &Stream| Stream {
        mode: 3,
        description: Vec::new(),
        ..p.clone()
    };
    let mut histogram = vec![0_usize; alphabet];
    for &s in symbols {
        histogram[s] += 1;
    }
    let distinct = histogram.iter().filter(|&&c| c > 0).count();
    if distinct == 1 {
        let symbol = histogram.iter().position(|&c| c > 0).expect("one symbol present");
        let fse = Fse::rle(symbol as u8);
        if let Some(p) = previous.filter(|p| p.counts.is_empty() && p.fse.table[0].symbol == symbol as u8) {
            return repeat(p);
        }
        return Stream {
            mode: 1,
            description: vec![symbol as u8],
            fse,
            counts: Vec::new(),
        };
    }
    let cost = |counts: &[i16], log: u32| -> f64 {
        histogram
            .iter()
            .enumerate()
            .filter(|&(_, &h)| h > 0)
            .map(|(s, &h)| match counts.get(s).copied().unwrap_or(0) {
                0 => f64::INFINITY,
                c => h as f64 * (f64::from(log) - f64::from(c.max(1)).log2()),
            })
            .sum()
    };
    let log = symbols.len().ilog2().clamp(ceil_log2(distinct).max(5), max_log);
    let counts = super::huff::normalised_counts(&histogram, log);
    let description = super::huff::write_table(&counts, log);
    let fitted = cost(&counts, log) + 8.0 * description.len() as f64;
    let default_cost = cost(default, default_log);
    if let Some(p) = previous
        && cost(&p.counts, p.fse.log) <= default_cost.min(fitted)
    {
        return repeat(p);
    }
    if default_cost <= fitted {
        let fse = Fse::from_counts(default, default_log).expect("predefined table");
        return Stream {
            mode: 0,
            description: Vec::new(),
            fse,
            counts: default.to_vec(),
        };
    }
    Stream {
        mode: 2,
        description,
        fse: Fse::from_counts(&counts, log).expect("normalised counts fill the table"),
        counts,
    }
}

fn encode_sequences(sequences: &[Sequence], previous: &State) -> (Vec<u8>, Tables, [usize; 3]) {
    let mut reps = previous.reps;
    let n = sequences.len();
    let mut ll_sym = Vec::with_capacity(n);
    let mut of_sym = Vec::with_capacity(n);
    let mut ml_sym = Vec::with_capacity(n);
    let mut extras = Vec::with_capacity(n);
    for s in sequences {
        let (ll, ll_bits, ll_extra) = length_code(s.literals, &LL_CODES, 16, 0);
        let (ml, ml_bits, ml_extra) = length_code(s.length, &ML_CODES, 32, 3);
        let of_value = offset_value(s.offset, s.literals, &mut reps);
        let of = (usize::BITS - 1 - of_value.leading_zeros()) as usize;
        ll_sym.push(ll);
        ml_sym.push(ml);
        of_sym.push(of);
        extras.push((
            (ll_bits, ll_extra),
            (ml_bits, ml_extra),
            (of as u32, (of_value - (1 << of)) as u32),
        ));
    }
    let ll_stream = choose_stream(&ll_sym, 36, &LL_DEFAULT, 6, 9, previous.tables[0].as_ref());
    let of_stream = choose_stream(&of_sym, 32, &OF_DEFAULT, 5, 8, previous.tables[1].as_ref());
    let ml_stream = choose_stream(&ml_sym, 53, &ML_DEFAULT, 6, 9, previous.tables[2].as_ref());
    let ll = Cells::new(&ll_stream.fse, 36).track(&ll_sym, false);
    let of = Cells::new(&of_stream.fse, 32).track(&of_sym, false);
    let ml = Cells::new(&ml_stream.fse, 53).track(&ml_sym, false);
    let (ll_fse, of_fse, ml_fse) = (&ll_stream.fse, &of_stream.fse, &ml_stream.fse);
    let mut w = BitWriter::default();
    for i in (0..n).rev() {
        if i + 1 < n {
            for t in [&of, &ml, &ll] {
                w.put(t.update[i].0, t.update[i].1);
            }
        }
        let ((lb, lx), (mb, mx), (ob, ox)) = extras[i];
        w.put(lx, lb);
        w.put(mx, mb);
        w.put(ox, ob);
    }
    w.put(u32::from(ml.states[0]), ml_fse.log);
    w.put(u32::from(of.states[0]), of_fse.log);
    w.put(u32::from(ll.states[0]), ll_fse.log);
    let mut out = vec![(ll_stream.mode << 6) | (of_stream.mode << 4) | (ml_stream.mode << 2)];
    for stream in [&ll_stream, &of_stream, &ml_stream] {
        out.extend_from_slice(&stream.description);
    }
    out.extend_from_slice(&w.finish());
    (out, [Some(ll_stream), Some(of_stream), Some(ml_stream)], reps)
}

fn literals_section(literals: &[u8], previous: Option<&Table>, out: &mut Vec<u8>) -> Option<Table> {
    if let Some((section, table)) = super::huff::literals_section(literals, previous) {
        out.extend_from_slice(&section);
        return Some(table);
    }
    let size = literals.len();
    let rle = size > 1 && literals.iter().all(|&b| b == literals[0]);
    let kind = usize::from(rle);
    match size {
        0..32 => out.push(((size << 3) | kind) as u8),
        32..4096 => out.extend_from_slice(&((size << 4) | 4 | kind).to_le_bytes()[..2]),
        _ => out.extend_from_slice(&((size << 4) | 0xC | kind).to_le_bytes()[..3]),
    }
    out.extend_from_slice(if rle { &literals[..1] } else { literals });
    previous.cloned()
}

fn block_header(out: &mut Vec<u8>, last: bool, kind: u32, size: usize) {
    let header = u32::from(last) | (kind << 1) | ((size as u32) << 3);
    out.extend_from_slice(&header.to_le_bytes()[..3]);
}

fn compressed_block(
    data: &[u8],
    range: core::ops::Range<usize>,
    matcher: &mut Matcher<'_>,
    previous: &State,
) -> Option<(Vec<u8>, State)> {
    let mut sequences = Vec::new();
    let mut literals = Vec::new();
    let (mut at, mut run_start) = (range.start, range.start);
    let mut reps = previous.reps;
    while at < range.end {
        let chosen = best_match(matcher, at, range.end, at - run_start, &reps);
        let better_next = chosen.is_some_and(|(_, length)| {
            at + 1 < range.end
                && best_match(matcher, at + 1, range.end, at + 1 - run_start, &reps)
                    .is_some_and(|(_, next)| next > length + LAZY_GAIN)
        });
        if let Some((offset, length)) = chosen.filter(|_| !better_next) {
            offset_value(offset, at - run_start, &mut reps);
            literals.extend_from_slice(&data[run_start..at]);
            sequences.push(Sequence {
                literals: at - run_start,
                offset,
                length,
            });
            for p in at..at + length {
                matcher.insert(p);
            }
            at += length;
            run_start = at;
        } else {
            matcher.insert(at);
            at += 1;
        }
    }
    literals.extend_from_slice(&data[run_start..range.end]);
    if sequences.is_empty() {
        return None;
    }
    let mut body = Vec::new();
    let huffman = literals_section(&literals, previous.huffman.as_ref(), &mut body);
    let n = sequences.len();
    match n {
        0..128 => body.push(n as u8),
        128..0x7F00 => body.extend_from_slice(&[(n >> 8) as u8 + 128, n as u8]),
        _ => {
            body.push(255);
            body.extend_from_slice(&((n - 0x7F00) as u16).to_le_bytes());
        }
    }
    let (encoded, tables, reps) = encode_sequences(&sequences, previous);
    body.extend_from_slice(&encoded);
    Some((body, State { tables, huffman, reps }))
}

pub(crate) fn compress(data: &[u8]) -> Vec<u8> {
    let mut out = MAGIC.to_le_bytes().to_vec();
    let window_byte = ((WINDOW_LOG - 10) << 3) as u8;
    if u32::try_from(data.len()).is_ok() {
        out.extend_from_slice(&[0x84, window_byte]);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    } else {
        out.extend_from_slice(&[0xC4, window_byte]);
        out.extend_from_slice(&(data.len() as u64).to_le_bytes());
    }
    let mut matcher = Matcher::new(data);
    let mut state = State::default();
    let mut start = 0;
    loop {
        let end = (start + MAX_BLOCK).min(data.len());
        let last = end == data.len();
        let block = &data[start..end];
        if !block.is_empty() && block.iter().all(|&b| b == block[0]) {
            block_header(&mut out, last, 1, block.len());
            out.push(block[0]);
            for p in start..end {
                matcher.insert(p);
            }
        } else {
            match compressed_block(data, start..end, &mut matcher, &state) {
                Some((body, used)) if body.len() < block.len() => {
                    block_header(&mut out, last, 2, body.len());
                    out.extend_from_slice(&body);
                    state = used;
                }
                _ => {
                    block_header(&mut out, last, 0, block.len());
                    out.extend_from_slice(block);
                }
            }
        }
        if last {
            out.extend_from_slice(&(super::xxh::xxh64(data) as u32).to_le_bytes());
            return out;
        }
        start = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codecs::zstd::decompress;

    fn sample(n: usize) -> Vec<u8> {
        let mut state = 12345_u32;
        (0..n)
            .map(|i| {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
                if i % 7 < 4 {
                    (i / 50) as u8
                } else {
                    (state >> 24) as u8 & 0x0F
                }
            })
            .collect()
    }

    #[test]
    fn round_trips_through_the_own_decoder() {
        for n in [0, 1, 5, 100, 4000, 130_000, 400_000] {
            let data = sample(n);
            let packed = compress(&data);
            assert_eq!(decompress(&packed, usize::MAX).unwrap(), data, "{n} bytes");
        }
        let zeros = vec![0_u8; 300_000];
        assert_eq!(decompress(&compress(&zeros), usize::MAX).unwrap(), zeros);
        let text = b"abcabcabcabc hello hello hello world ".repeat(5000);
        let packed = compress(&text);
        assert!(packed.len() < text.len() / 10);
        assert_eq!(decompress(&packed, usize::MAX).unwrap(), text);
    }

    #[test]
    fn content_checksum_is_written_and_verified() {
        let data = sample(5000);
        let mut packed = compress(&data);
        let last = packed.len() - 1;
        packed[last] ^= 1;
        decompress(&packed, usize::MAX).unwrap_err();
    }

    /// Skewed bytes with no repeats, so nearly everything stays a literal: `spread` distinct values.
    fn skewed(n: usize, spread: u32) -> Vec<u8> {
        let mut state = 987_654_321_u32;
        (0..n)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let r = (state >> 8) % (spread * spread);
                (spread - 1 - (r as f64).sqrt() as u32) as u8
            })
            .collect()
    }

    #[test]
    fn huffman_literals_shrink_skewed_data_and_round_trip() {
        for (n, spread) in [
            (40, 8),
            (900, 20),
            (5000, 100),
            (5000, 256),
            (60_000, 256),
            (130_000, 200),
            (130_000, 3),
        ] {
            let data = skewed(n, spread);
            let packed = compress(&data);
            assert_eq!(
                decompress(&packed, usize::MAX).unwrap(),
                data,
                "{n} bytes, spread {spread}"
            );
            if n >= 5000 && spread < 256 {
                assert!(
                    packed.len() < n * 95 / 100,
                    "{n} bytes spread {spread} gave {}",
                    packed.len()
                );
            }
        }
    }

    #[test]
    fn huffman_literals_are_read_by_the_zstd_tool() {
        if crate::external::command("zstd").arg("-V").output().is_err() {
            return;
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/zstd_huff");
        std::fs::create_dir_all(&dir).unwrap();
        for (n, spread) in [
            (40, 8),
            (900, 20),
            (5000, 100),
            (5000, 256),
            (60_000, 256),
            (130_000, 200),
            (130_000, 3),
        ] {
            let data = skewed(n, spread);
            let packed = dir.join(format!("{n}_{spread}.zst"));
            std::fs::write(&packed, compress(&data)).unwrap();
            let out = crate::external::command("zstd")
                .arg("-dc")
                .arg(&packed)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{n} {spread}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(out.stdout, data, "{n} {spread}");
        }
    }

    #[test]
    fn treeless_literals_reuse_the_previous_table_and_round_trip() {
        let first = skewed(3000, 60);
        let (_, table) = super::super::huff::literals_section(&first, None).unwrap();
        let second: Vec<u8> = skewed(3000, 60).into_iter().rev().take(200).collect();
        let (section, _) = super::super::huff::literals_section(&second, Some(&table)).unwrap();
        assert_eq!(section[0] & 3, 3, "second block does not reuse the table");

        let mut data = Vec::new();
        for k in 0..8 {
            let mut part = skewed(60_000, 90);
            for p in part.chunks_mut(5000) {
                p[..40].copy_from_slice(&[k; 40]);
            }
            data.extend(part);
        }
        let packed = compress(&data);
        assert_eq!(decompress(&packed, usize::MAX).unwrap(), data);
        if crate::external::command("zstd").arg("-V").output().is_err() {
            return;
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/zstd_treeless");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("data.zst");
        std::fs::write(&file, &packed).unwrap();
        let out = crate::external::command("zstd").arg("-dc").arg(&file).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(out.stdout, data);
    }

    #[test]
    fn sequence_streams_pick_rle_fitted_or_predefined_tables() {
        assert_eq!(choose_stream(&[7; 50], 36, &LL_DEFAULT, 6, 9, None).mode, 1);
        let skewed: Vec<usize> = (0..4000)
            .map(|i| usize::from(i % 9 == 0) * 3 + usize::from(i % 50 == 0) * 11)
            .collect();
        assert_eq!(choose_stream(&skewed, 36, &LL_DEFAULT, 6, 9, None).mode, 2);
        let spread: Vec<usize> = (0..40).map(|i| i % 20).collect();
        assert_eq!(choose_stream(&spread, 36, &LL_DEFAULT, 6, 9, None).mode, 0);
        let fitted = choose_stream(&skewed, 36, &LL_DEFAULT, 6, 9, None);
        let again = choose_stream(&skewed, 36, &LL_DEFAULT, 6, 9, Some(&fitted));
        assert_eq!((again.mode, again.description.len()), (3, 0));
        let rle = choose_stream(&[7; 50], 36, &LL_DEFAULT, 6, 9, None);
        assert_eq!(choose_stream(&[7; 9], 36, &LL_DEFAULT, 6, 9, Some(&rle)).mode, 3);
        assert_eq!(choose_stream(&[8; 9], 36, &LL_DEFAULT, 6, 9, Some(&rle)).mode, 1);
        assert_eq!(choose_stream(&skewed, 36, &LL_DEFAULT, 6, 9, Some(&rle)).mode, 2);
    }

    #[test]
    fn fitted_sequence_tables_round_trip_in_both_decoders() {
        let record: Vec<u8> = (0..4000_u32)
            .flat_map(|i| [(i % 251) as u8, 7, 7, (i / 40) as u8, 0, 0, 0, 1])
            .collect();
        let text = b"the quick brown fox jumps over the lazy dog, ".repeat(3000);
        let blocks: Vec<u8> = (0..60_000_u32)
            .map(|i| {
                if i % 13 < 9 {
                    (i / 13 % 5) as u8
                } else {
                    (i * 31 % 251) as u8
                }
            })
            .collect();
        let many_blocks: Vec<u8> = (0..700_000_u32)
            .map(|i| {
                if i % 11 < 7 {
                    (i / 11 % 7) as u8
                } else {
                    (i.wrapping_mul(2_654_435_761) >> 24) as u8
                }
            })
            .collect();
        let tool = crate::external::command("zstd").arg("-V").output().is_ok();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/zstd_fse");
        std::fs::create_dir_all(&dir).unwrap();
        for (k, data) in [record, text, blocks, many_blocks].iter().enumerate() {
            let packed = compress(data);
            assert_eq!(&decompress(&packed, usize::MAX).unwrap(), data, "input {k}");
            if tool {
                let path = dir.join(format!("{k}.zst"));
                std::fs::write(&path, &packed).unwrap();
                let out = crate::external::command("zstd").arg("-dc").arg(&path).output().unwrap();
                assert!(out.status.success(), "{k}: {}", String::from_utf8_lossy(&out.stderr));
                assert_eq!(&out.stdout, data, "input {k}");
            }
        }
    }

    #[test]
    fn read_by_the_zstd_tool() {
        if crate::external::command("zstd").arg("-V").output().is_err() {
            return;
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/zstd_enc");
        std::fs::create_dir_all(&dir).unwrap();
        let data = sample(300_000);
        let (src, packed) = (dir.join("data.bin"), dir.join("data.bin.zst"));
        std::fs::write(&src, &data).unwrap();
        std::fs::write(&packed, compress(&data)).unwrap();
        let out = crate::external::command("zstd")
            .arg("-dc")
            .arg(&packed)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(out.stdout, data);
    }

    fn records(n: usize) -> Vec<u8> {
        let mut state = 99_u32;
        let template: Vec<u8> = (0..40).map(|i| (i * 7 + 3) as u8).collect();
        let mut out = Vec::new();
        for _ in 0..n {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let mut record = template.clone();
            record[11] = (state >> 16) as u8;
            record[27] = (state >> 24) as u8;
            out.extend_from_slice(&record);
        }
        out
    }

    #[test]
    fn repeated_offsets_use_the_short_codes() {
        let mut reps = INITIAL_REPS;
        assert_eq!(offset_value(100, 5, &mut reps), 103);
        assert_eq!(reps, [100, 1, 4]);
        assert_eq!(offset_value(100, 2, &mut reps), 1);
        assert_eq!(offset_value(1, 2, &mut reps), 2);
        assert_eq!(reps, [1, 100, 4]);
        assert_eq!(offset_value(4, 3, &mut reps), 3);
        assert_eq!(reps, [4, 1, 100]);
        assert_eq!(offset_value(3, 0, &mut reps), 3);
        assert_eq!(reps, [3, 4, 1]);
        assert_eq!(offset_value(4, 0, &mut reps), 1);
        assert_eq!(reps, [4, 3, 1]);
    }

    #[test]
    fn records_with_repeated_offsets_round_trip_and_shrink() {
        let data = records(4000);
        let packed = compress(&data);
        assert_eq!(decompress(&packed, data.len()).unwrap(), data);
        assert!(packed.len() < data.len() / 9, "{} bytes", packed.len());
        if crate::external::command("zstd").arg("-V").output().is_err() {
            return;
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp/test_out/zstd_enc");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("records.zst");
        std::fs::write(&file, &packed).unwrap();
        let out = crate::external::command("zstd").arg("-dc").arg(&file).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(out.stdout, data);
    }
}
