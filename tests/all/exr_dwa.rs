//! DWAA and DWAB files against the pictures oiiotool (OpenEXR) decodes them to. The inverse DCT follows OpenEXR's scalar
//! one, but OpenEXR picks an SSE2 or AVX variant with another order of the float operations, so a few samples still
//! differ by one nonlinear half step (up to four linear half float steps).
#![cfg(feature = "exr")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use std::path::Path;

use imgalifier::{Decode, FloatImage};

fn decode(path: &Path) -> FloatImage {
    imgalifier::decode_float(&std::fs::read(path).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Distance in half float steps (units in the last place of a 10 bit mantissa) and the number of samples that differ.
fn compare(ours: &FloatImage, reference: &FloatImage) -> (i64, usize) {
    assert_eq!(
        (ours.width(), ours.height(), ours.color()),
        (reference.width(), reference.height(), reference.color())
    );
    let steps = |a: f32, b: f32| {
        let half = |v: f32| i64::from(f32_to_half_bits(v));
        (half(a) - half(b)).abs()
    };
    let (mut worst, mut differing) = (0, 0);
    for (&a, &b) in ours.data().iter().zip(reference.data()) {
        // Values this close to zero are denormal halves; their steps are meaningless
        if (a - b).abs() < 1e-5 {
            continue;
        }
        let d = steps(a, b);
        worst = worst.max(d);
        differing += usize::from(d > 0);
    }
    (worst, differing)
}

/// Positive and negative halves ordered as integers.
fn f32_to_half_bits(v: f32) -> i32 {
    let sign = if v < 0.0 { -1 } else { 1 };
    let bits = v.abs().to_bits() as i32;
    // 13 low mantissa bits of an f32 are dropped by the half float
    sign * (bits >> 13)
}

fn check(name: &str, path: &Path, reference: &Path) -> usize {
    let (worst, differing) = compare(&decode(path), &decode(reference));
    eprintln!("{name}: worst {worst} steps, {differing} samples differ");
    assert!(worst <= 4, "{name}: worst difference {worst} half float steps");
    1
}

#[test]
fn dwa_fixtures_match_openexr() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/exr_dwa");
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        if path.is_dir() || name.ends_with(".ref.exr") {
            continue;
        }
        let reference = dir.join(name.replace(".exr", ".ref.exr"));
        if reference.exists() {
            checked += check(&name, &path, &reference);
        }
    }
    assert!(checked >= 5, "only {checked} fixtures");
}

#[test]
fn dwa_corpus_files_match_openexr() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut checked = 0;
    for entry in std::fs::read_dir(root.join("tests/corpus/exr")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        if name.contains("dwa") {
            checked += check(&name, &path, &root.join("tests/data/exr_dwa/refs").join(&name));
        }
    }
    assert!(checked >= 8, "only {checked} corpus files");
}

#[test]
fn damaged_dwa_files_never_panic() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(root.join("tests/data/exr_dwa/half-rgba-dwaa.exr")).unwrap();
    let limits = imgalifier::Limits::default();
    for at in (0..bytes.len()).step_by(3) {
        for value in [0u8, 0xFF] {
            let mut damaged = bytes.clone();
            damaged[at] = value;
            let _ = Decode::new(&damaged).limits(limits).run();
        }
    }
    for len in (0..bytes.len()).step_by(11) {
        let _ = Decode::new(&bytes[..len]).limits(limits).run();
    }
}
