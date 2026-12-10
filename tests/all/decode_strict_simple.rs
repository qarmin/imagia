//! `Decode::strict` for QOI, farbfeld and bare JPEG 2000 codestreams: every committed file passes untouched, damage is reported.
#![cfg(all(feature = "qoi", feature = "farbfeld", feature = "jpeg2000"))]
#![allow(clippy::unwrap_used)]

use std::path::Path;

use imgalifier::Decode;

fn corpus(dir: &str, extension: &str) -> Vec<(String, Vec<u8>)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus").join(dir);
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

fn check(dir: &str, extension: &str, only_codestreams: bool) {
    let mut checked = 0;
    for (name, bytes) in corpus(dir, extension) {
        if only_codestreams && !bytes.starts_with(&[0xFF, 0x4F]) {
            continue;
        }
        assert!(strict_ok(&bytes), "{name}");
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(!strict_ok(&longer), "{name} with a trailing byte");
        let shorter = &bytes[..bytes.len() - 1];
        assert!(!strict_ok(shorter), "{name} without the last byte");
        checked += 1;
    }
    assert!(checked >= 2, "{dir}: {checked}");
}

#[test]
fn qoi_end_marker_is_checked() {
    check("qoi", "qoi", false);
}

#[test]
fn farbfeld_size_is_checked() {
    check("farbfeld", "ff", false);
}

#[test]
fn jpeg2000_codestream_eoc_is_checked() {
    check("jpeg2000", "j2k", true);
}
