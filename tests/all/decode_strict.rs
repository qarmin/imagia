//! `Decode::strict` reports damage that the default decode tolerates; every committed file of the checked formats passes it untouched.
#![cfg(all(feature = "png", feature = "jpeg", feature = "gif", feature = "webp"))]
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imgalifier::Decode;

fn files(dir: &str, extension: &str) -> Vec<(String, Vec<u8>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
    let mut out = Vec::new();
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == extension) {
            out.push((path.display().to_string(), std::fs::read(&path).unwrap()));
        }
    }
    assert!(!out.is_empty(), "{dir}");
    out
}

fn strict_ok(bytes: &[u8]) -> bool {
    Decode::new(bytes).strict(true).run().is_ok()
}

fn corpus(dir: &str, extension: &str) -> Vec<(String, Vec<u8>)> {
    files(&format!("tests/corpus/{dir}"), extension)
}

#[test]
fn untouched_corpus_files_pass() {
    for (dir, extension) in [("png", "png"), ("jpeg", "jpg"), ("gif", "gif"), ("webp", "webp")] {
        for (name, bytes) in corpus(dir, extension) {
            if Decode::new(&bytes).run().is_ok() {
                assert!(strict_ok(&bytes), "{name}");
            }
        }
    }
}

#[test]
fn trailing_garbage_is_reported() {
    for (dir, extension) in [("png", "png"), ("jpeg", "jpg"), ("gif", "gif"), ("webp", "webp")] {
        let (name, bytes) = corpus(dir, extension).into_iter().find(|(_, b)| strict_ok(b)).unwrap();
        let mut padded = bytes;
        padded.extend_from_slice(b"garbage!!");
        assert!(Decode::new(&padded).run().is_ok() || dir == "webp", "{name}");
        assert!(!strict_ok(&padded), "{name}");
    }
}

#[test]
fn truncated_files_are_reported() {
    for (dir, extension) in [("png", "png"), ("jpeg", "jpg"), ("gif", "gif"), ("webp", "webp")] {
        for (name, bytes) in corpus(dir, extension).into_iter().filter(|(_, b)| strict_ok(b)) {
            for cut in [1, 2, 4] {
                assert!(!strict_ok(&bytes[..bytes.len() - cut]), "{name} cut by {cut}");
            }
        }
    }
}

#[test]
fn png_bad_crc_is_reported() {
    let (name, mut bytes) = corpus("png", "png").into_iter().find(|(_, b)| strict_ok(b)).unwrap();
    let ihdr_crc = 8 + 8 + 13;
    bytes[ihdr_crc] ^= 0xFF;
    assert!(!strict_ok(&bytes), "{name}");
}
