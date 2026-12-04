//! Every committed TIFF variant, truncated and with single bytes damaged, must decode to an error or an image, never to `Error::Panic`.
#![cfg(feature = "tiff")]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use imgalifier::{Decode, Error, Limits};

const LIMITS: Limits = Limits {
    max_side: 4096,
    max_pixels: 1 << 22,
    max_bytes: 1 << 26,
};

fn check(name: &str, what: &str, bytes: &[u8], problems: &mut Vec<String>) {
    if let Err(Error::Panic { codec, message }) = Decode::new(bytes).limits(LIMITS).run() {
        problems.push(format!("{name} ({what}): {codec} panicked: {message}"));
    }
}

#[test]
fn damaged_committed_tiff_files_never_panic() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tiff");
    let mut problems = Vec::new();
    let mut files = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(&path).unwrap();
        files += 1;
        let step = (bytes.len() / 400).max(1);
        for len in (0..bytes.len()).step_by(step).chain(0..bytes.len().min(256)) {
            check(&name, &format!("truncated to {len}"), &bytes[..len], &mut problems);
        }
        for at in (0..bytes.len()).step_by(step).chain(0..bytes.len().min(256)) {
            for value in [0x00, 0xFF, bytes[at] ^ 0x80] {
                let mut copy = bytes.clone();
                copy[at] = value;
                check(&name, &format!("byte {at} set to {value:#x}"), &copy, &mut problems);
            }
        }
    }
    eprintln!("{files} TIFF files");
    assert!(files > 0);
    assert!(problems.is_empty(), "{} panics:\n{}", problems.len(), problems.join("\n"));
}
