//! Raw metadata and orientation from the files in tests/metadata (written by scripts/make_metadata_fixtures.py).
#![allow(clippy::unwrap_used)]
use std::path::Path;

use imgalifier::ops::Orientation;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/metadata").join(name)).unwrap()
}

#[test]
fn every_container_gives_exif_orientation_icc_and_xmp() {
    let (icc, xmp) = (fixture("icc.bin"), fixture("xmp.bin"));
    for name in ["tagged.jpg", "tagged.png", "tagged.webp", "tagged.tif"] {
        let meta = imgalifier::metadata(&fixture(name)).unwrap();
        assert_eq!(meta.orientation, Some(Orientation::Rotate90), "{name}");
        assert_eq!(meta.icc.as_deref(), Some(&icc[..]), "{name} icc");
        assert_eq!(meta.xmp.as_deref(), Some(&xmp[..]), "{name} xmp");
        if name != "tagged.tif" {
            assert!(
                meta.exif
                    .as_deref()
                    .is_some_and(|e| e.starts_with(b"II") || e.starts_with(b"MM")),
                "{name} exif"
            );
        }
    }
}

#[test]
fn jxl_container_boxes() {
    let Ok(bytes) = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/metadata/tagged.jxl")) else {
        return;
    };
    let meta = imgalifier::metadata(&bytes).unwrap();
    assert_eq!(meta.orientation, Some(Orientation::Rotate90));
    assert!(meta.xmp.as_deref().is_some_and(|x| x.windows(5).any(|w| w == b"hello")));
}

#[cfg(any(feature = "heif", feature = "avif"))]
#[test]
fn heif_and_avif_items() {
    for name in ["tagged.heic", "tagged.avif"] {
        let Ok(bytes) = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/metadata").join(name)) else {
            continue;
        };
        let meta = imgalifier::metadata(&bytes).unwrap();
        assert_eq!(meta.orientation, Some(Orientation::Rotate90), "{name}");
        assert!(
            meta.xmp.as_deref().is_some_and(|x| x.windows(5).any(|w| w == b"hello")),
            "{name} xmp"
        );
    }
}

#[test]
fn plain_files_and_garbage() {
    let jpeg = fixture("tagged.jpg");
    let plain = &jpeg[..2];
    assert_eq!(imgalifier::metadata(plain).unwrap(), imgalifier::Metadata::default());
    imgalifier::metadata(b"not an image").unwrap_err();
    for name in [
        "tagged.jpg",
        "tagged.png",
        "tagged.webp",
        "tagged.tif",
        "tagged.jxl",
        "tagged.heic",
        "tagged.avif",
    ] {
        let Ok(bytes) = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/metadata").join(name)) else {
            continue;
        };
        for cut in 0..bytes.len() {
            let _ = imgalifier::metadata(&bytes[..cut]);
        }
        for at in 0..bytes.len().min(400) {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0xFF;
            let _ = imgalifier::metadata(&damaged);
        }
    }
}

#[test]
fn decode_can_apply_the_orientation() {
    for name in ["tagged.jpg", "tagged.png", "tagged.webp", "tagged.tif"] {
        let bytes = fixture(name);
        let plain = imgalifier::Decode::new(&bytes).run().unwrap();
        let upright = imgalifier::Decode::new(&bytes).orient(true).run().unwrap();
        assert_eq!((plain.width(), plain.height()), (8, 4), "{name}");
        assert_eq!((upright.width(), upright.height()), (4, 8), "{name}");
    }
}
