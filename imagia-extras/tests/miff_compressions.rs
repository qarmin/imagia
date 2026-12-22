//! Compressed files written by `ImageMagick` 7.1.2 (MIFF `compression=LZMA` and `BZip`) decode to the same pixels as their Zip twins.
#![cfg(feature = "miff")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

fn decode(name: &str) -> imagia::Image {
    let path = format!("{}/tests/corpus/compressed/{name}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).expect(&path);
    common::try_decode(&bytes).expect(&path)
}

#[test]
fn miff_lzma_and_bzip_match_zip() {
    for kind in ["rgb", "rgb16", "cmyk", "pal"] {
        let zip = decode(&format!("{kind}_zip.miff"));
        assert_eq!(decode(&format!("{kind}_lzma.miff")), zip, "{kind}");
        assert_eq!(decode(&format!("{kind}_bzip.miff")), zip, "{kind}");
    }
}
