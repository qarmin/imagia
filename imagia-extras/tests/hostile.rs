//! Damaged versions of every corpus file and of every encoder's output (truncated at every eighth, bytes flipped, header zeroed) decode to an error or to an image, never to a panic or an allocation beyond the limits.
#![allow(clippy::unwrap_used)]

use imagia::{Limits, Result};
use imagia_extras::{Format, Options};

const LIMITS: Limits = Limits {
    max_side: 4096,
    max_pixels: 1 << 22,
    max_bytes: 1 << 26,
};

fn options() -> Options {
    Options {
        limits: LIMITS,
        threads: 1,
        strict: false,
        partial: false,
    }
}

fn damaged(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<_> = (0..8)
        .map(|k| (format!("truncated to {k}/8"), bytes[..bytes.len() * k / 8].to_vec()))
        .collect();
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
            next() % copy.len().min(256)
        } else {
            next() % copy.len()
        };
        copy[at] ^= 1 << (next() % 8);
        out.push((format!("bit flipped at {at}"), copy));
    }
    let mut zeroed = bytes.to_vec();
    zeroed.iter_mut().take(64).for_each(|b| *b = 0);
    out.push(("header zeroed".into(), zeroed));
    out
}

fn check(format: Format, name: &str, bytes: &[u8]) {
    for (what, copy) in damaged(bytes) {
        let result: Result<_> = format.decode(&copy, &options());
        if let Ok(image) = result {
            assert!(
                u64::from(image.width()) * u64::from(image.height()) <= LIMITS.max_pixels,
                "{name} {what}: {}x{} is beyond the limits",
                image.width(),
                image.height()
            );
        }
    }
}

#[test]
fn damaged_corpus_files_never_panic() {
    let root = format!("{}/tests/corpus", env!("CARGO_MANIFEST_DIR"));
    let mut checked = 0;
    for dir in std::fs::read_dir(&root).unwrap() {
        let dir = dir.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        for file in std::fs::read_dir(&dir).unwrap() {
            let path = file.unwrap().path();
            let bytes = std::fs::read(&path).unwrap();
            let Some(format) = Format::detect(&bytes) else { continue };
            check(format, &path.display().to_string(), &bytes);
            checked += 1;
        }
    }
    assert!(checked > 100, "{checked} files");
}

#[test]
fn damaged_encoder_output_never_panics() {
    use imagia::{ColorType, Image};
    let samples = (0..61 * 37 * 3).map(|i| (i * 7 % 251) as u8).collect();
    let rgb = Image::from_u8(61, 37, ColorType::Rgb, samples).unwrap();
    let gray = rgb.to_color(ColorType::Gray);
    for &format in Format::ALL {
        for image in [&rgb, &gray] {
            if let Ok(bytes) = format.encode(image) {
                check(format, &format!("{format:?}"), &bytes);
            }
        }
    }
}
