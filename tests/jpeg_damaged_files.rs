//! Committed JPEG, lossless JPEG and JPEG-LS corpus files, truncated and with single bytes damaged, must decode to an error or an image, never to `Error::Panic`.
#![cfg(all(feature = "jpeg", feature = "jpeg-lossless", feature = "jpeg-ls"))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::path::Path;

use imgalifier::{Decode, Error, Limits};

const LIMITS: Limits = Limits {
    max_side: 4096,
    max_pixels: 1 << 22,
    max_bytes: 1 << 26,
};

const DIRS: [&str; 3] = ["tests/corpus/jpeg", "tests/corpus/jpeg-lossless", "tests/corpus/jpeg-ls"];

const EXTENSIONS: [&str; 3] = ["jpg", "ljpg", "jls"];

fn check(name: &str, what: &str, bytes: &[u8], problems: &mut Vec<String>) {
    if let Err(Error::Panic { codec, message }) = Decode::new(bytes).limits(LIMITS).run() {
        problems.push(format!("{name} ({what}): {codec} panicked: {message}"));
    }
}

fn damage_file(name: &str, bytes: &[u8], problems: &mut Vec<String>) {
    let step = (bytes.len() / 400).max(1);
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
fn damaged_committed_jpeg_files_never_panic() {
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
    eprintln!("{files} jpeg files");
    assert!(files > 0);
    assert!(problems.is_empty(), "{} panics:\n{}", problems.len(), problems.join("\n"));
}

#[test]
fn damaged_generated_jpeg_variants_never_panic() {
    use imgalifier::{ColorType, Encode, Image, Subsampling};

    let (w, h) = (80u32, 56u32);
    let pixel = |x: usize, y: usize, c: usize| ((x * 3 + y * 5 + c * 40) as u32 ^ ((x * y) as u32 >> 4)) as u8;
    let rgb_data: Vec<u8> = (0..(w * h * 3) as usize)
        .map(|i| pixel((i / 3) % w as usize, (i / 3) / w as usize, i % 3))
        .collect();
    let rgb = Image::from_u8(w, h, ColorType::Rgb, rgb_data).unwrap();
    let (quality, subsampling) = (80, Subsampling::S420);

    let encodings = [
        ("baseline", Encode::Jpeg { quality, subsampling }),
        ("optimized", Encode::JpegOptimized { quality, subsampling }),
        ("progressive", Encode::JpegProgressive { quality, subsampling }),
        ("arithmetic", Encode::JpegArithmetic { quality, subsampling }),
        ("arithmetic progressive", Encode::JpegArithmeticProgressive { quality, subsampling }),
        ("restart", Encode::JpegRestart { quality, subsampling, interval: 3, optimize: false }),
        ("progressive restart", Encode::JpegProgressiveRestart { quality, subsampling, interval: 3 }),
        ("lossless", Encode::JpegLossless { predictor: 7 }),
        ("jpeg-ls", Encode::JpegLs),
        ("jpeg-ls separate", Encode::JpegLsSeparate { near: 0 }),
    ];
    let mut problems = Vec::new();
    for (name, encode) in encodings {
        let bytes = rgb.encode(encode).unwrap();
        damage_file(&format!("generated {name}"), &bytes, &mut problems);
    }
    assert!(problems.is_empty(), "{} panics:\n{}", problems.len(), problems.join("\n"));
}
