//! Differential tests: the own codecs against independent implementations (openjp2, jxl-oxide, png, tiff, image-webp, CharLS port, zune-jpeg, proptest).
//! A separate crate so that the library's `Cargo.toml` and `Cargo.lock` carry none of these dependencies.

use std::path::PathBuf;

mod ht_decoder;
mod ht_encoder;
mod ht_stream;
mod j2k_own_differential;
mod j2k_own_encoder;
mod j2k_reference;
mod jpeg_zune;
mod jpegls_differential;
mod jxl_lossy_encoder;
mod jxl_own_differential;
mod jxl_reference;
mod png_differential;
mod proptest_round_trip;
mod svg_gtk_animation;
mod svg_resvg;
mod tiff_differential;
mod tiff_encoder;
mod webp_lossless;

pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}
