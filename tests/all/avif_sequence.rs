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
fn the_metadata_of_a_sequence_is_listed() {
    for name in ["anim.avif", "anim-alpha.avif"] {
        let bytes = std::fs::read(dir().join(name)).unwrap();
        imagia::inspect(&bytes).unwrap();
        let stripped = imagia::strip_metadata(&bytes, imagia::MetadataKinds::all()).unwrap();
        assert!(matches!(stripped, std::borrow::Cow::Borrowed(_)), "{name}");
    }
}

#[test]
fn stripping_a_profile_from_a_sequence_moves_the_sample_offsets() {
    use imagia::{MetadataKinds, strip_metadata};
    const NCLX_COLR: [u8; 8] = *b"colrnclx";
    let mut bytes = std::fs::read(dir().join("anim.avif")).unwrap();
    let at = bytes.windows(8).position(|w| w == NCLX_COLR).unwrap() - 4;
    let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    bytes[at + 8..at + 12].copy_from_slice(b"prof");
    assert!(imagia::inspect(&bytes).unwrap().kinds().contains(MetadataKinds::ICC));

    let stripped = strip_metadata(&bytes, MetadataKinds::ICC).unwrap();
    let removed = bytes.len() - stripped.len();
    assert!(
        (size..=size + 1).contains(&removed),
        "the box and one ipma association: {removed}"
    );
    assert!(!imagia::inspect(&stripped).unwrap().kinds().contains(MetadataKinds::ICC));
    let before = Decode::new(&bytes).frames().unwrap();
    let after = Decode::new(&stripped).frames().unwrap();
    assert_eq!(before.len(), after.len());
    for (a, b) in before.iter().zip(&after) {
        assert_eq!(a.image.samples_u16(), b.image.samples_u16());
    }
}

#[test]
fn embedding_exif_and_xmp_into_a_sequence_moves_the_sample_offsets() {
    let mut exif = b"II*\0\x08\0\0\0".to_vec();
    exif.extend_from_slice(&[1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]);
    let meta = imagia::Metadata {
        exif: Some(exif),
        xmp: Some(b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"></x:xmpmeta>".to_vec()),
        ..imagia::Metadata::default()
    };
    for name in ["anim.avif", "anim-alpha.avif"] {
        let bytes = std::fs::read(dir().join(name)).unwrap();
        let with = imagia::embed_metadata(&bytes, &meta).unwrap();
        assert!(with.len() > bytes.len(), "{name}");
        let back = imagia::metadata(&with).unwrap();
        assert_eq!(back.exif, meta.exif, "{name}");
        assert_eq!(back.xmp, meta.xmp, "{name}");
        let before = Decode::new(&bytes).frames().unwrap();
        let after = Decode::new(&with).frames().unwrap();
        assert_eq!(before.len(), after.len(), "{name}");
        for (a, b) in before.iter().zip(&after) {
            assert_eq!(a.image, b.image, "{name}");
        }
        let stripped = imagia::strip_metadata(&with, imagia::MetadataKinds::all()).unwrap();
        let rest = Decode::new(&stripped).frames().unwrap();
        assert_eq!(rest.len(), before.len(), "{name}");
    }
}

#[test]
fn frame_iterator_gives_the_same_frames_as_frames() {
    for name in ["anim", "anim-alpha"] {
        let bytes = std::fs::read(dir().join(format!("{name}.avif"))).unwrap();
        let eager = Decode::new(&bytes).frames().unwrap();
        let lazy: Vec<_> = Decode::new(&bytes).frame_iter().unwrap().map(Result::unwrap).collect();
        assert_eq!(lazy.len(), eager.len(), "{name}");
        for (a, b) in lazy.iter().zip(&eager) {
            assert_eq!(a.delay_ms, b.delay_ms);
            assert_eq!(a.image.samples_u16(), b.image.samples_u16());
        }
    }
}

#[test]
fn dropping_the_frame_iterator_early_and_broken_files_are_fine() {
    let bytes = std::fs::read(dir().join("anim.avif")).unwrap();
    let mut iter = Decode::new(&bytes).frame_iter().unwrap();
    iter.next().unwrap().unwrap();
    drop(iter);
    assert!(Decode::new(&bytes[..40]).frame_iter().is_err());
    let limits = imagia::Limits::default();
    for len in (0..bytes.len()).step_by(97) {
        if let Ok(iter) = Decode::new(&bytes[..len]).limits(limits).frame_iter() {
            let _ = iter.count();
        }
    }
}
