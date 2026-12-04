//! The own VP8L decoder against image-webp on every lossless WebP of the corpus, plus damaged input.
#![allow(clippy::unwrap_used)]
use std::io::Cursor;
use std::path::Path;

fn corpus_files() -> Vec<std::path::PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/webp");
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    files.sort();
    files
}

fn is_lossless(bytes: &[u8]) -> bool {
    bytes.windows(4).any(|w| w == b"VP8L") && !bytes.windows(4).any(|w| w == b"VP8 ")
}

#[test]
fn matches_image_webp_bit_for_bit() {
    let mut checked = 0;
    for path in corpus_files() {
        let bytes = std::fs::read(&path).unwrap();
        if !is_lossless(&bytes) {
            continue;
        }
        let ours = imgalifier::decode(&bytes).unwrap();
        let mut reference = image_webp::WebPDecoder::new(Cursor::new(&bytes[..])).unwrap();
        let mut expected = vec![0; reference.output_buffer_size().unwrap()];
        reference.read_image(&mut expected).unwrap();
        assert_eq!(ours.as_u8().unwrap(), &expected[..], "{path:?}");
        checked += 1;
    }
    assert!(checked >= 8, "only {checked} lossless files");
}

fn panicked(bytes: &[u8]) -> bool {
    matches!(imgalifier::decode(bytes), Err(imgalifier::Error::Panic { .. }))
}

#[test]
fn damaged_streams_are_errors_not_panics() {
    for path in corpus_files() {
        let bytes = std::fs::read(&path).unwrap();
        if !is_lossless(&bytes) {
            continue;
        }
        for cut in (0..bytes.len()).step_by(7) {
            assert!(!panicked(&bytes[..cut]), "{path:?} cut at {cut}");
        }
        for at in (20..bytes.len().min(300)).step_by(3) {
            for flip in [0x01u8, 0x80, 0xFF] {
                let mut damaged = bytes.clone();
                damaged[at] ^= flip;
                assert!(!panicked(&damaged), "{path:?} byte {at} ^ {flip:#x}");
            }
        }
    }
}
