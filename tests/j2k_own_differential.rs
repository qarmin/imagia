//! Differential test: the own JPEG 2000 decoder against openjp2 (through `decode`) on the corpus.
#![cfg(feature = "jpeg2000")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stderr)]

use imgalifier::{decode, decode_j2k_own};

#[test]
fn own_decoder_matches_openjp2_on_the_corpus() {
    let mut compared = 0;
    let mut unsupported = Vec::new();
    for entry in std::fs::read_dir("tests/corpus/jpeg2000").unwrap() {
        let path = entry.unwrap().path();
        let bytes = std::fs::read(&path).unwrap();
        let Ok(reference) = decode(&bytes) else { continue };
        match decode_j2k_own(&bytes) {
            Ok(image) => {
                assert_eq!(image, reference, "{}", path.display());
                compared += 1;
            }
            Err(e) => unsupported.push(format!("{}: {e}", path.display())),
        }
    }
    for line in &unsupported {
        eprintln!("not handled: {line}");
    }
    assert!(compared > 0, "the own decoder handled no corpus file");
}
