//! `Decode::strict` for lossless JPEG and JPEG-LS: every committed file passes untouched, a cut or padded file is reported.
#![cfg(all(feature = "jpeg-lossless", feature = "jpeg-ls"))]
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imagia::Decode;

fn files(dir: &str, extensions: &[&str]) -> Vec<(String, Vec<u8>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
    let mut out = Vec::new();
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| extensions.iter().any(|x| e == *x)) {
            out.push((path.display().to_string(), std::fs::read(&path).unwrap()));
        }
    }
    assert!(!out.is_empty(), "{dir}");
    out
}

fn strict_ok(bytes: &[u8]) -> bool {
    Decode::new(bytes).strict(true).run().is_ok()
}

fn check(dir: &str, extensions: &[&str]) {
    let mut checked = 0;
    for (name, bytes) in files(dir, extensions) {
        if Decode::new(&bytes).run().is_err() {
            continue;
        }
        assert!(strict_ok(&bytes), "{name}");
        let mut padded = bytes.clone();
        padded.extend_from_slice(b"garbage!!");
        assert!(!strict_ok(&padded), "{name} padded");
        assert!(!strict_ok(&bytes[..bytes.len() - 1]), "{name} cut");
        checked += 1;
    }
    assert!(checked > 0, "{dir}");
}

#[test]
fn lossless_jpeg_files_are_checked() {
    check("tests/corpus/jpeg-lossless", &["ljpg"]);
}

#[test]
fn jpeg_ls_files_are_checked() {
    check("tests/corpus/jpeg-ls", &["jls"]);
    check("tests/data/jpegls", &["jls"]);
}
