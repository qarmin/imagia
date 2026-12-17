//! zlib compression of the filtered image in independent blocks (the technique of pigz): every block is compressed on
//! its own thread without the dictionary of the previous one and ends on a byte boundary, so the pieces concatenate to
//! one valid stream. The cost is a slightly larger file (matches do not cross blocks).

use miniz_oxide::deflate::core::{
    CompressorOxide, TDEFLFlush, TDEFLStatus, compress, create_comp_flags_from_zip_params,
};

use crate::threading;

const BLOCK: usize = 512 * 1024;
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

fn deflate_block(piece: &[u8], level: u8, last: bool) -> Option<Vec<u8>> {
    let flags = create_comp_flags_from_zip_params(i32::from(level.min(10)), 0, 0);
    let mut compressor = CompressorOxide::new(flags);
    let flush = if last { TDEFLFlush::Finish } else { TDEFLFlush::Sync };
    let mut out = Vec::with_capacity(piece.len() / 2 + 64);
    let mut buf = vec![0u8; 64 * 1024];
    let mut done = 0;
    loop {
        let (status, used_in, used_out) = compress(&mut compressor, &piece[done..], &mut buf, flush);
        out.extend_from_slice(&buf[..used_out]);
        done += used_in;
        match status {
            TDEFLStatus::Done => return Some(out),
            TDEFLStatus::Okay
                if !last && done == piece.len() && used_out < buf.len() && out.ends_with(&SYNC_MARKER) =>
            {
                return Some(out);
            }
            TDEFLStatus::Okay => {}
            _ => return None,
        }
    }
}

/// Which compressor writes the stream.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Deflate {
    /// `miniz_oxide` at a level 0 to 10 in parallel blocks, except level 1: fdeflate, a few times faster than miniz's
    /// level 1 and about as small on photos, much larger on drawings and text.
    Level(u8),
    /// Level 1 when a sample of the data compresses about as well with fdeflate as with miniz's level 1, else level 4.
    Auto,
}

/// Bytes `Deflate::Auto` compresses both ways to decide; smaller inputs always take level 4.
const SAMPLE: usize = 64 * 1024;

fn fast_is_enough(data: &[u8]) -> bool {
    if data.len() < 4 * SAMPLE {
        return false;
    }
    let sample = &data[data.len() / 2 - SAMPLE / 2..][..SAMPLE];
    let fast = fdeflate::compress_to_vec(sample).len();
    let level1 = miniz_oxide::deflate::compress_to_vec_zlib(sample, 1).len();
    fast * 100 <= level1 * 105
}

pub(super) fn compress_with(data: &[u8], how: Deflate, threads: usize) -> Vec<u8> {
    match how {
        Deflate::Level(1) => fdeflate::compress_to_vec(data),
        Deflate::Level(level) => compress_zlib(data, level, threads),
        Deflate::Auto if fast_is_enough(data) => fdeflate::compress_to_vec(data),
        Deflate::Auto => compress_zlib(data, 4, threads),
    }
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
    let blocks = threading::map_parallel(&indices, workers, |&n| deflate_block(pieces[n], level, n == last));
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
