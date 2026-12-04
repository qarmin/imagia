//! Committed PNG, GIF, WebP and BMP files (corpus, animations), truncated and with single bytes damaged, must decode to an error or an image, never to `Error::Panic`.
#![cfg(all(feature = "png", feature = "gif", feature = "webp", feature = "bmp"))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::path::Path;

use imgalifier::{Decode, Error, Limits};

const LIMITS: Limits = Limits {
    max_side: 4096,
    max_pixels: 1 << 22,
    max_bytes: 1 << 26,
};

const DIRS: [&str; 7] = [
    "tests/corpus/png",
    "tests/corpus/gif",
    "tests/corpus/webp",
    "tests/corpus/bmp",
    "tests/animation",
    "tests/data/webp_anim",
    "tests/metadata",
];

const EXTENSIONS: [&str; 4] = ["png", "gif", "webp", "bmp"];

fn check(name: &str, what: &str, bytes: &[u8], problems: &mut Vec<String>) {
    if let Err(Error::Panic { codec, message }) = Decode::new(bytes).limits(LIMITS).run() {
        problems.push(format!("{name} ({what}): {codec} panicked: {message}"));
    }
}

fn damage_file(name: &str, bytes: &[u8], problems: &mut Vec<String>) {
    let step = (bytes.len() / 200).max(1);
    let positions = || (0..bytes.len()).step_by(step).chain(0..bytes.len().min(128));
    for len in positions() {
        check(name, &format!("truncated to {len}"), &bytes[..len], problems);
    }
    for at in positions() {
        for value in [0x00, 0xFF, bytes[at] ^ 0x80] {
            let mut copy = bytes.to_vec();
            copy[at] = value;
            check(name, &format!("byte {at} set to {value:#x}"), &copy, problems);
        }
    }
}

#[test]
fn damaged_committed_raster_files_never_panic() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut problems = Vec::new();
    let mut files = 0;
    for dir in DIRS {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
            if !extension.is_some_and(|e| EXTENSIONS.contains(&e.as_str())) {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            if bytes.is_empty() {
                continue;
            }
            files += 1;
            damage_file(&format!("{dir}/{}", path.file_name().unwrap().to_string_lossy()), &bytes, &mut problems);
        }
    }
    eprintln!("{files} raster files");
    assert!(files > 0);
    assert!(problems.is_empty(), "{} panics:\n{}", problems.len(), problems.join("\n"));
}
