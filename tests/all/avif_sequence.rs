//! Animated AVIF (`avis`): every frame through `Decode::frames` against the pictures libavif writes (`avifdec -u nearest --index N`, the chroma upsampling of our pipeline).
#![cfg(all(feature = "avif", feature = "png"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use std::path::Path;

use imagia::{ColorType, Decode, Image};

fn dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/avif_fixtures/sequence")
}

fn largest_difference(a: &Image, b: &Image) -> u16 {
    assert_eq!((a.width(), a.height(), a.color()), (b.width(), b.height(), b.color()));
    a.samples_u16()
        .iter()
        .zip(b.samples_u16())
        .map(|(x, y)| x.abs_diff(y))
        .max()
        .unwrap()
}

fn check(name: &str, frames: usize, delay_ms: u32, color: ColorType, tolerance: u16) {
    let got = Decode::new(&std::fs::read(dir().join(format!("{name}.avif"))).unwrap())
        .frames()
        .unwrap();
    assert_eq!(got.len(), frames, "{name}: frame count");
    for (index, frame) in got.iter().enumerate() {
        assert_eq!(frame.delay_ms, delay_ms, "{name}: delay of frame {index}");
        assert_eq!(frame.image.color(), color, "{name}: colour type");
        let reference = Decode::new(&std::fs::read(dir().join(format!("ref-{name}-{index}.png"))).unwrap())
            .run()
            .unwrap();
        let reference = if color == ColorType::Rgba && reference.color() == ColorType::Rgb {
            panic!("{name}: reference without alpha");
        } else {
            reference
        };
        let worst = largest_difference(&frame.image, &reference);
        eprintln!("{name} frame {index}: largest difference {worst}");
        assert!(worst <= tolerance, "{name}: frame {index} differs by {worst}");
    }
}

#[test]
fn animated_avif_frames_match_libavif() {
    check("anim", 5, 40, ColorType::Rgb, 1);
}

#[test]
fn animated_avif_with_an_alpha_track_matches_libavif() {
    check("anim-alpha", 5, 100, ColorType::Rgba, 3);
}

#[test]
fn damaged_sequences_never_panic() {
    let bytes = std::fs::read(dir().join("anim.avif")).unwrap();
    let limits = imagia::Limits::default();
    for len in (0..bytes.len()).step_by(7) {
        let _ = Decode::new(&bytes[..len]).limits(limits).frames();
    }
    for at in (0..bytes.len().min(900)).chain(bytes.len().saturating_sub(300)..bytes.len()) {
        for value in [0u8, 0xFF] {
            let mut damaged = bytes.clone();
            damaged[at] = value;
            let _ = Decode::new(&damaged).limits(limits).frames();
        }
    }
}

#[test]
fn the_metadata_of_a_sequence_is_listed_but_not_stripped() {
    use imagia::{ErrorKind, MetadataKinds, inspect, strip_metadata};
    for name in ["anim.avif", "anim-alpha.avif"] {
        let bytes = std::fs::read(dir().join(name)).unwrap();
        inspect(&bytes).unwrap();
        let error = strip_metadata(&bytes, MetadataKinds::all()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Unsupported, "{name}");
    }
}
