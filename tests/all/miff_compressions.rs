//! Compressed files written by ImageMagick 7.1.2 (MIFF `compression=LZMA` and `BZip`) and libtiff 4 (`tiffcp -c lzma`,
//! compression 34925) decode to the same pixels as their Zip / LZW twins.
#![cfg(all(feature = "miff", feature = "tiff"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imgalifier::Decode;

fn decode(name: &str) -> imgalifier::Image {
    let path = format!("{}/tests/data/compressed/{name}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).expect(&path);
    Decode::new(&bytes).run().expect(&path)
}

#[test]
fn miff_lzma_and_bzip_match_zip() {
    for kind in ["rgb", "rgb16", "cmyk", "pal"] {
        let zip = decode(&format!("{kind}_zip.miff"));
        assert_eq!(decode(&format!("{kind}_lzma.miff")), zip, "{kind}");
        assert_eq!(decode(&format!("{kind}_bzip.miff")), zip, "{kind}");
    }
}

#[test]
fn tiff_lzma_matches_lzw() {
    for name in [
        "lzma.tif",
        "lzma_predictor.tif",
        "lzma_tiled.tif",
        "lzma_16bit_predictor.tif",
    ] {
        let reference = if name.contains("16bit") {
            "lzw_16bit.tif"
        } else {
            "lzw.tif"
        };
        assert_eq!(decode(name), decode(reference), "{name}");
    }
}
