//! Committed AVIF, HEIF, JPEG 2000, HTJ2K and JPEG XL corpus files, truncated and with single bytes damaged, must decode to an error or an image, never to `Error::Panic`.
#![cfg(all(
    feature = "avif",
    feature = "heif",
    feature = "jpeg2000",
    feature = "htj2k",
    feature = "jxl"
))]
#![allow(clippy::unwrap_used, clippy::print_stderr)]

use std::path::Path;

use imagia::{Decode, Error, Limits};

const LIMITS: Limits = Limits {
    max_side: 4096,
    max_pixels: 1 << 18,
    max_bytes: 1 << 22,
};

const DIRS: [&str; 5] = [
    "tests/corpus/avif",
    "tests/corpus/heif",
    "tests/corpus/jpeg2000",
    "tests/corpus/htj2k",
    "tests/corpus/jxl",
];

const EXTENSIONS: [&str; 7] = ["avif", "heic", "j2k", "jp2", "j2c", "jxl", "heif"];

fn check(name: &str, what: &str, bytes: &[u8], problems: &mut Vec<String>) {
    if let Err(Error::Panic { codec, message }) = Decode::new(bytes).limits(LIMITS).run() {
        problems.push(format!("{name} ({what}): {codec} panicked: {message}"));
    }
}

fn damage_file(name: &str, bytes: &[u8], problems: &mut Vec<String>) {
    let step = (bytes.len() / 50).max(1);
    let positions = || (0..bytes.len()).step_by(step).chain(0..bytes.len().min(48));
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

/// Parts of the files with a test each, because one test for all runs into the time limit of the emulated ARM build.
const PARTS: usize = 3;

fn damaged_committed_files_never_panic(part: usize) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for dir in DIRS {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
            if !extension.is_some_and(|e| EXTENSIONS.contains(&e.as_str())) {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            if !bytes.is_empty() {
                files.push((format!("{dir}/{}", path.file_name().unwrap().to_string_lossy()), bytes));
            }
        }
    }
    eprintln!("{} files", files.len());
    assert!(files.len() >= PARTS);
    files.sort();
    let files: Vec<_> = files.into_iter().skip(part).step_by(PARTS).collect();
    let problems = crate::par::for_each(&files, |(name, bytes), problems| damage_file(name, bytes, problems));
    assert!(
        problems.is_empty(),
        "{} panics:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn damaged_committed_modern_files_never_panic_part_0() {
    damaged_committed_files_never_panic(0);
}

#[test]
fn damaged_committed_modern_files_never_panic_part_1() {
    damaged_committed_files_never_panic(1);
}

#[test]
fn damaged_committed_modern_files_never_panic_part_2() {
    damaged_committed_files_never_panic(2);
}

#[test]
fn damaged_generated_modern_files_never_panic() {
    use imagia::{ColorType, Encode, Image, Subsampling};

    let (w, h) = (40u32, 24u32);
    let pixel = |x: usize, y: usize, c: usize| ((x * 5 + y * 3 + c * 50) as u32 ^ ((x * y) as u32 >> 3)) as u8;
    let data: Vec<u8> = (0..(w * h * 3) as usize)
        .map(|i| pixel((i / 3) % w as usize, (i / 3) / w as usize, i % 3))
        .collect();
    let rgb = Image::from_u8(w, h, ColorType::Rgb, data).unwrap();

    let encodings = [
        (
            "jpeg 2000",
            Encode::Jpeg2000 {
                resolutions: 3,
                codeblock: 32,
            },
        ),
        (
            "htj2k",
            Encode::Htj2k {
                decompositions: 3,
                rpcl: false,
            },
        ),
        (
            "htj2k rpcl",
            Encode::Htj2k {
                decompositions: 2,
                rpcl: true,
            },
        ),
        ("jxl", Encode::Jxl),
        ("heif uncompressed", Encode::HeifUncompressed),
        (
            "heif jpeg",
            Encode::HeifJpeg {
                quality: 80,
                subsampling: Subsampling::S420,
            },
        ),
    ];
    let files: Vec<(&str, Vec<u8>)> = encodings
        .into_iter()
        .map(|(name, encode)| (name, rgb.encode(encode).unwrap()))
        .collect();
    let problems = crate::par::for_each(&files, |(name, bytes), problems| {
        damage_file(&format!("generated {name}"), bytes, problems);
    });
    assert!(
        problems.is_empty(),
        "{} panics:\n{}",
        problems.len(),
        problems.join("\n")
    );
}
