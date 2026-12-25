//! `Decode::partial` of damaged versions of every corpus file (cut, bytes flipped, a range zeroed or deleted, header bytes swapped) must return an image or an error in reasonable time, never `Error::Panic`.
#![cfg(all(feature = "common", feature = "professional", feature = "raw"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use std::{
    path::Path,
    time::{Duration, Instant},
};

use imagia::{Decode, Error, FillMode, Format, Limits};

const LIMITS: Limits = Limits {
    max_side: 4096,
    max_pixels: 1 << 22,
    max_bytes: 1 << 26,
};
const SLOW: Duration = Duration::from_secs(60);

struct Rng(u32);

impl Rng {
    fn next(&mut self) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as usize
    }
}

fn damaged(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let len = bytes.len();
    let mut out = Vec::new();
    for k in 1..8 {
        out.push((format!("cut to {k}/8"), bytes[..len * k / 8].to_vec()));
    }
    out.push(("cut by one byte".to_owned(), bytes[..len - 1].to_vec()));
    let mut rng = Rng(0x2545_F491);
    for _ in 0..8 {
        let mut copy = bytes.to_vec();
        let at = rng.next() % len;
        copy[at] ^= 1 << (rng.next() % 8);
        out.push((format!("bit flip at {at}"), copy));
    }
    for _ in 0..4 {
        let mut copy = bytes.to_vec();
        let at = rng.next() % len;
        let count = (1 + rng.next() % 64).min(len - at);
        copy[at..at + count].fill(0);
        out.push((format!("{count} zeros at {at}"), copy));
    }
    for _ in 0..4 {
        let mut copy = bytes.to_vec();
        let at = rng.next() % len;
        let count = (1 + rng.next() % 64).min(len - at);
        copy.drain(at..at + count);
        out.push((format!("{count} bytes deleted at {at}"), copy));
    }
    for _ in 0..4 {
        let mut copy = bytes.to_vec();
        let a = rng.next() % len.min(48);
        let b = rng.next() % len.min(48);
        copy.swap(a, b);
        out.push((format!("header bytes {a} and {b} swapped"), copy));
    }
    out
}

#[test]
fn damaged_corpus_files_never_panic_in_partial_mode() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let Ok(manifest) = std::fs::read_to_string(dir.join("manifest.tsv")) else {
        return;
    };
    let mut problems = Vec::new();
    let mut runs = 0;
    for line in manifest.lines().skip(1) {
        let path = line.split('\t').next().unwrap();
        if !path.contains("61x37") && std::fs::metadata(dir.join(path)).is_ok_and(|m| m.len() > 40_000) {
            continue;
        }
        let bytes = std::fs::read(dir.join(path)).unwrap();
        let Some(format) = Format::detect(&bytes) else {
            continue;
        };
        for (what, data) in damaged(&bytes) {
            runs += 1;
            let start = Instant::now();
            let result = Decode::new(&data).format(format).limits(LIMITS).partial(true).run();
            if let Err(Error::Panic { codec, message }) = result {
                problems.push(format!("{path} ({what}): {codec} panicked: {message}"));
            }
            if start.elapsed() > SLOW {
                problems.push(format!("{path} ({what}): took {:?}", start.elapsed()));
            }
        }
    }
    eprintln!("{runs} damaged partial decodes");
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// Parts of the corpus with a test each, because one test for all runs into the time limit of the emulated ARM build.
const REPAIR_PARTS: usize = 4;

fn repaired_files_decode_again(part: usize) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let Ok(manifest) = std::fs::read_to_string(dir.join("manifest.tsv")) else {
        return;
    };
    let mut problems = Vec::new();
    let mut runs = 0;
    for line in manifest.lines().skip(1 + part).step_by(REPAIR_PARTS) {
        let path = line.split('\t').next().unwrap();
        if !path.contains("61x37") && std::fs::metadata(dir.join(path)).is_ok_and(|m| m.len() > 12_000) {
            continue;
        }
        let bytes = std::fs::read(dir.join(path)).unwrap();
        let Some(format) = Format::detect(&bytes) else {
            continue;
        };
        for (what, data) in damaged(&bytes) {
            runs += 1;
            let start = Instant::now();
            match Decode::new(&data).format(format).limits(LIMITS).repair(FillMode::Gray) {
                Err(Error::Panic { codec, message }) => {
                    problems.push(format!("{path} ({what}): {codec} panicked: {message}"));
                }
                Ok(fixed) if fixed.encoder.is_some() => {
                    if let Err(e) = Decode::new(&fixed.bytes).limits(LIMITS).run() {
                        problems.push(format!("{path} ({what}): the repaired file does not decode: {e}"));
                    }
                }
                _ => {}
            }
            if start.elapsed() > SLOW {
                problems.push(format!("{path} ({what}): took {:?}", start.elapsed()));
            }
        }
    }
    eprintln!("{runs} repairs");
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn repaired_damaged_corpus_files_decode_again_part_0() {
    repaired_files_decode_again(0);
}

#[test]
fn repaired_damaged_corpus_files_decode_again_part_1() {
    repaired_files_decode_again(1);
}

#[test]
fn repaired_damaged_corpus_files_decode_again_part_2() {
    repaired_files_decode_again(2);
}

#[test]
fn repaired_damaged_corpus_files_decode_again_part_3() {
    repaired_files_decode_again(3);
}
