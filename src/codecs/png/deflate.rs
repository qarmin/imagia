//! zlib compression of the filtered image in independent blocks (the technique of pigz): every block is compressed on
//! its own thread, primed with the last 32 KB of the previous piece (the window the inflater has there), and ends on a
//! byte boundary, so the pieces concatenate to one valid stream. The cost is a slightly larger file (matches do not
//! reach further back than the primed window).

use miniz_oxide::deflate::core::{
    CompressorOxide, TDEFLFlush, TDEFLStatus, compress, create_comp_flags_from_zip_params,
};

use crate::{prelude::*, threading};

const BLOCK: usize = 512 * 1024;
const WINDOW: usize = 32 * 1024;
// A sync flush may finish on a later call than the one that consumed the input (seen at level 1).
const SYNC_MARKER: [u8; 4] = [0, 0, 0xFF, 0xFF];
const ZLIB_HEADER: [u8; 2] = [0x78, 0x9C];

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &x in chunk {
            a += u32::from(x);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

/// Compresses `data` with `flush` and appends the output to `out`; false when the compressor reports an error.
fn feed(compressor: &mut CompressorOxide, data: &[u8], flush: TDEFLFlush, out: &mut Vec<u8>) -> bool {
    let mut buf = vec![0u8; 64 * 1024];
    let mut done = 0;
    let start = out.len();
    loop {
        let (status, used_in, used_out) = compress(compressor, &data[done..], &mut buf, flush);
        out.extend_from_slice(&buf[..used_out]);
        done += used_in;
        match status {
            TDEFLStatus::Done => return true,
            TDEFLStatus::Okay
                if flush == TDEFLFlush::Sync
                    && done == data.len()
                    && used_out < buf.len()
                    && out[start..].ends_with(&SYNC_MARKER) =>
            {
                return true;
            }
            TDEFLStatus::Okay => {}
            _ => return false,
        }
    }
}

/// `prime` is the end of the previous piece: the inflater has it in its window when it reaches this piece, so matches may
/// point into it; its own output is dropped (the previous piece wrote those bytes already).
fn deflate_block(piece: &[u8], prime: &[u8], level: u8, last: bool) -> Option<Vec<u8>> {
    let flags = create_comp_flags_from_zip_params(i32::from(level.min(10)), 0, 0);
    let mut compressor = CompressorOxide::new(flags);
    if !prime.is_empty() && !feed(&mut compressor, prime, TDEFLFlush::Sync, &mut Vec::new()) {
        return None;
    }
    let flush = if last { TDEFLFlush::Finish } else { TDEFLFlush::Sync };
    let mut out = Vec::with_capacity(piece.len() / 2 + 64);
    feed(&mut compressor, piece, flush, &mut out).then_some(out)
}

/// Which compressor writes the stream.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Deflate {
    /// `miniz_oxide` at a level 0 to 10 in parallel blocks, except level 1: fdeflate, a few times faster than miniz's
    /// level 1 and about as small on photos, much larger on drawings and text.
    Level(u8),
    /// Level 1 when a sample of the data compresses about as well with fdeflate as with miniz's levels 1 and 4, else level 4.
    Auto,
    /// An iterated shortest-path choice of the matches (`optimal.rs`): several times slower than level 10 and a few percent smaller.
    Optimal,
}

/// Bytes `Deflate::Auto` compresses both ways to decide; smaller inputs always take level 4.
const SAMPLE: usize = 64 * 1024;

fn fast_is_enough(data: &[u8]) -> bool {
    if data.len() < 4 * SAMPLE {
        return false;
    }
    let sample = &data[data.len() / 2 - SAMPLE / 2..][..SAMPLE];
    let fast = crate::fdeflate::compress_to_vec(sample).len();
    let level1 = miniz_oxide::deflate::compress_to_vec_zlib(sample, 1).len();
    let level4 = miniz_oxide::deflate::compress_to_vec_zlib(sample, 4).len();
    fast * 100 <= level1 * 105 && fast * 100 <= level4 * 110
}

pub(super) fn compress_with(data: &[u8], how: Deflate, threads: usize) -> Vec<u8> {
    match how {
        Deflate::Level(1) => crate::fdeflate::compress_to_vec(data),
        Deflate::Level(level) => compress_zlib(data, level, threads),
        Deflate::Optimal => compress_optimal(data, threads),
        Deflate::Auto if fast_is_enough(data) => crate::fdeflate::compress_to_vec(data),
        Deflate::Auto => compress_zlib(data, 4, threads),
    }
}

fn compress_optimal(data: &[u8], threads: usize) -> Vec<u8> {
    let starts: Vec<usize> = (0..data.len().max(1)).step_by(BLOCK).collect();
    let last = starts.len() - 1;
    let pieces = threading::map_parallel(&starts, threads, |&start| {
        let from = start.saturating_sub(WINDOW);
        let end = (start + BLOCK).min(data.len());
        super::optimal::compress_piece(&data[from..end], start - from, start == starts[last])
    });
    let mut stream = super::huffman::BitWriter::default();
    for piece in &pieces {
        stream.append(piece);
    }
    let mut out = vec![ZLIB_HEADER[0], 0xDA];
    out.extend(stream.finish());
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn prime_of(data: &[u8], n: usize) -> &[u8] {
    let start = n * BLOCK;
    &data[start.saturating_sub(WINDOW)..start]
}

/// A zlib stream of `data`; `threads` is the upper bound of worker threads (1 compresses on the calling thread).
fn compress_zlib(data: &[u8], level: u8, threads: usize) -> Vec<u8> {
    let workers = threading::resolve(threads);
    if workers <= 1 || data.len() < 2 * BLOCK {
        return miniz_oxide::deflate::compress_to_vec_zlib(data, level);
    }
    let pieces: Vec<&[u8]> = data.chunks(BLOCK).collect();
    let last = pieces.len() - 1;
    let indices: Vec<usize> = (0..pieces.len()).collect();
    let blocks = threading::map_parallel(&indices, workers, |&n| {
        deflate_block(pieces[n], prime_of(data, n), level, n == last)
    });
    let mut out = Vec::with_capacity(data.len() / 2 + 64);
    out.extend_from_slice(&ZLIB_HEADER);
    for block in blocks {
        match block {
            Some(b) => out.extend_from_slice(&b),
            None => return miniz_oxide::deflate::compress_to_vec_zlib(data, level),
        }
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// Parallel deflate blocks must inflate to the input for any thread count and level.
#[cfg(feature = "fuzzing")]
pub fn fuzz_parallel_deflate_roundtrip(data: &[u8]) {
    let [level, threads, len_blocks, rest @ ..] = data else {
        return;
    };
    if rest.is_empty() {
        return;
    }
    let level = *level % 10;
    let threads = 2 + usize::from(*threads) % 4;
    let len = usize::from(*len_blocks % 4) * BLOCK + usize::from(*len_blocks) * 31 + 2 * BLOCK;
    let input: Vec<u8> = (0..len)
        .map(|i| rest[i % rest.len()].wrapping_add((i / rest.len() / 3) as u8))
        .collect();
    let z = compress_zlib(&input, level, threads);
    let back = miniz_oxide::inflate::decompress_to_vec_zlib(&z).expect("valid zlib stream");
    assert!(back == input, "level {level} threads {threads} len {len}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(len: usize) -> Vec<u8> {
        let mut state = 7u32;
        (0..len)
            .map(|i| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                if i % 5 < 2 { (state >> 24) as u8 } else { (i / 97) as u8 }
            })
            .collect()
    }

    #[test]
    fn blocks_inflate_to_the_input() {
        for len in [2 * BLOCK, 3 * BLOCK + 17, 5 * BLOCK - 1] {
            let data = sample(len);
            for threads in [2, 4] {
                for level in [1u8, 4, 9] {
                    let z = compress_zlib(&data, level, threads);
                    let back = miniz_oxide::inflate::decompress_to_vec_zlib(&z).expect("valid zlib stream");
                    assert!(back == data, "len {len} threads {threads} level {level}");
                }
            }
        }
    }

    #[test]
    fn priming_lets_matches_cross_blocks() {
        let unit = sample(20_000);
        let data: Vec<u8> = unit.iter().copied().cycle().take(3 * BLOCK).collect();
        let z = compress_zlib(&data, 6, 2);
        assert!(miniz_oxide::inflate::decompress_to_vec_zlib(&z).unwrap() == data);
        let unprimed: usize = data
            .chunks(BLOCK)
            .map(|piece| deflate_block(piece, &[], 6, false).unwrap().len())
            .sum();
        assert!(z.len() < unprimed, "{} against {unprimed}", z.len());
    }

    #[test]
    fn flat_filtered_rows_inflate_at_level_one() {
        let (w, h) = (1100usize, 1000usize);
        let mut data = Vec::new();
        for y in 0..h {
            data.push(0u8);
            for i in 0..w * 4 {
                let x = i / 4;
                data.push(((x * 3 + y * 5 + (i % 4) * 40) as u32 ^ ((x * y) as u32 >> 6)) as u8);
            }
        }
        let z = compress_zlib(&data, 1, 4);
        assert!(miniz_oxide::inflate::decompress_to_vec_zlib(&z).expect("valid zlib stream") == data);
    }

    #[test]
    fn one_thread_is_the_plain_stream() {
        let data = sample(3 * BLOCK);
        assert_eq!(
            compress_zlib(&data, 4, 1),
            miniz_oxide::deflate::compress_to_vec_zlib(&data, 4)
        );
    }

    #[test]
    fn adler_of_known_text() {
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn every_choice_inflates_back() {
        let mut state = 7u32;
        let noisy: Vec<u8> = (0..600_000)
            .map(|i| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((i / 3) as u8).wrapping_add((state >> 29) as u8)
            })
            .collect();
        let text: Vec<u8> = b"the quick brown fox ".iter().copied().cycle().take(600_000).collect();
        for data in [&noisy, &text] {
            for how in [Deflate::Auto, Deflate::Level(1), Deflate::Level(4), Deflate::Level(0)] {
                let z = compress_with(data, how, 2);
                assert_eq!(&miniz_oxide::inflate::decompress_to_vec_zlib(&z).unwrap(), data);
            }
        }
        assert!(!fast_is_enough(&text));
    }
}
