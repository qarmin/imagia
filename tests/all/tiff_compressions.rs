//! TIFF compressions beyond the baseline: Zstandard (50000; `tiffcp -c zstd` and one strip compressed by the `zstd`
//! tool at level 19) decodes to the same pixels as the LZW twins, WebP (50001; lossless tiles written by
//! tifffile/imagecodecs, lossy RGBA strips by `tiffcp -c webp`) to the source and to libwebp's decode, lossless JPEG
//! 2000 (34712) and JPEG XL (50002, 52546) strips and padded tiles of tifffile/imagecodecs to the source.
#![cfg(feature = "tiff")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use imgalifier::Decode;

fn decode(dir: &str, name: &str) -> imgalifier::Image {
    let path = format!("{}/tests/data/{dir}/{name}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).expect(&path);
    Decode::new(&bytes).run().expect(&path)
}

#[test]
fn tiff_zstd_matches_lzw() {
    for name in ["zstd.tif", "zstd_predictor.tif", "zstd_tiled.tif"] {
        assert_eq!(decode("zstd", name), decode("compressed", "lzw.tif"), "{name}");
    }
    assert_eq!(
        decode("zstd", "zstd_16bit_predictor.tif"),
        decode("compressed", "lzw_16bit.tif")
    );
    assert_eq!(decode("zstd", "text_level19.tif"), decode("zstd", "text_lzw.tif"));
}

#[cfg(feature = "webp")]
#[test]
fn tiff_webp_lossless_tiles_match_the_source() {
    assert_eq!(
        decode("tiff", "webp-lossless-tiled.tif"),
        decode("compressed", "lzw.tif")
    );
}

#[cfg(all(feature = "webp", feature = "png"))]
#[test]
fn tiff_webp_lossy_rgba_strips_match_libwebp() {
    assert_eq!(
        decode("tiff", "webp-lossy-rgba-strips.tif"),
        decode("tiff", "webp-lossy-rgba-strips.libwebp.png")
    );
}

#[cfg(feature = "jpeg2000")]
#[test]
fn tiff_jpeg2000_matches_the_source() {
    assert_eq!(decode("tiff", "jpeg2000-tile.tif"), decode("compressed", "lzw.tif"));
    assert_eq!(
        decode("tiff", "jpeg2000-16bit.tif"),
        decode("compressed", "lzw_16bit.tif")
    );
}

#[cfg(feature = "jxl")]
#[test]
fn tiff_jpeg_xl_matches_the_source() {
    assert_eq!(decode("tiff", "jpegxl-lossless.tif"), decode("compressed", "lzw.tif"));
    assert_eq!(
        decode("tiff", "jpegxl-dng-16bit-tile.tif"),
        decode("compressed", "lzw_16bit.tif")
    );
}
