//! Damaged versions of every corpus file (truncated at every eighth, bytes flipped, zeroed header) must decode to an
//! error or to an image, never to `Error::Panic`.
#![cfg(all(feature = "common", feature = "professional", feature = "raw"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use std::path::Path;

use imagia::{Decode, Error, Format, Limits};

const LIMITS: Limits = Limits {
    max_side: 4096,
    max_pixels: 1 << 22,
    max_bytes: 1 << 26,
};

fn damaged(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for k in 0..8 {
        out.push((format!("truncated to {k}/8"), bytes[..bytes.len() * k / 8].to_vec()));
    }
    let mut state = 0x9E37_79B9u32;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as usize
    };
    for n in 0..24 {
        let mut copy = bytes.to_vec();
        let at = if n < 12 {
            next() % copy.len().min(64)
        } else {
            next() % copy.len()
        };
        copy[at] ^= 1 << (next() % 8);
        out.push((format!("bit flip at {at}"), copy));
    }
    let mut zeroed = bytes.to_vec();
    zeroed.iter_mut().take(32).skip(4).for_each(|b| *b = 0);
    out.push(("zeroed header".to_owned(), zeroed));
    let mut ones = bytes.to_vec();
    ones.iter_mut().take(32).skip(4).for_each(|b| *b = 0xFF);
    out.push(("0xFF header".to_owned(), ones));
    out
}

#[test]
fn damaged_corpus_files_never_panic() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let Ok(manifest) = std::fs::read_to_string(dir.join("manifest.tsv")) else {
        return;
    };
    let mut problems = Vec::new();
    let mut runs = 0;
    for line in manifest.lines().skip(1) {
        let path = line.split('\t').next().unwrap();
        if !path.contains("61x37") {
            continue;
        }
        let bytes = std::fs::read(dir.join(path)).unwrap();
        let Some(format) = Format::detect(&bytes) else {
            continue;
        };
        for (what, data) in damaged(&bytes) {
            runs += 1;
            let result = Decode::new(&data).format(format).limits(LIMITS).run();
            if let Err(Error::Panic { codec, message }) = result {
                problems.push(format!("{path} ({what}): {codec} panicked: {message}"));
            }
        }
    }
    eprintln!("{runs} damaged decodes");
    assert!(
        problems.is_empty(),
        "{} panics:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn zero_and_extreme_header_fields_never_panic() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let Ok(manifest) = std::fs::read_to_string(dir.join("manifest.tsv")) else {
        return;
    };
    let patterns: [&[u8]; 6] = [
        &[0],
        &[0, 0],
        &[0, 0, 0, 0],
        &[0x80, 0, 0, 0],
        &[0, 0, 0, 1],
        &[1, 0, 0, 0],
    ];
    let files: Vec<(&str, Vec<u8>, Format)> = manifest
        .lines()
        .skip(1)
        .map(|line| line.split('\t').next().unwrap())
        .filter(|path| path.contains("61x37"))
        .filter_map(|path| {
            let bytes = std::fs::read(dir.join(path)).unwrap();
            let format = Format::detect(&bytes)?;
            Some((path, bytes, format))
        })
        .collect();
    let problems = crate::par::for_each(&files, |(path, bytes, format), problems| {
        for at in 0..bytes.len().min(48) {
            for pattern in patterns {
                let mut data = bytes.clone();
                for (k, &b) in pattern.iter().enumerate() {
                    if let Some(slot) = data.get_mut(at + k) {
                        *slot = b;
                    }
                }
                let result = Decode::new(&data).format(*format).limits(LIMITS).run();
                if let Err(Error::Panic { codec, message }) = result {
                    problems.push(format!(
                        "{path} byte {at} pattern {pattern:02x?}: {codec} panicked: {message}"
                    ));
                }
            }
        }
    });
    assert!(
        problems.is_empty(),
        "{} panics:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn committed_truncated_and_damaged_files_never_panic() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus_broken");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut problems = Vec::new();
    let mut files = 0;
    for entry in entries {
        let path = entry.unwrap().path();
        let bytes = std::fs::read(&path).unwrap();
        files += 1;
        let result = Decode::new(&bytes).limits(LIMITS).run();
        if let Err(Error::Panic { codec, message }) = result {
            problems.push(format!("{}: {codec} panicked: {message}", path.display()));
        }
        let _ = Decode::new(&bytes).limits(LIMITS).frames();
    }
    eprintln!("{files} broken files");
    assert!(
        problems.is_empty(),
        "{} panics:\n{}",
        problems.len(),
        problems.join("\n")
    );
}
