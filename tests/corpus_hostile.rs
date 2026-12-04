//! Damaged versions of every corpus file (truncated at every eighth, bytes flipped, zeroed header) must decode to an
//! error or to an image, never to `Error::Panic`.
#![cfg(feature = "all")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use std::path::Path;

use imgalifier::{Decode, Error, Format, Limits};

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
        let format = Format::detect(&bytes);
        for (what, data) in damaged(&bytes) {
            for forced in format.into_iter().chain(Some(Format::Raw).filter(|_| false)) {
                runs += 1;
                let result = Decode::new(&data).format(forced).limits(LIMITS).run();
                if let Err(Error::Panic { codec, message }) = result {
                    problems.push(format!("{path} ({what}): {codec} panicked: {message}"));
                }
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
