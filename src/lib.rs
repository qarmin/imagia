//! Pure-Rust image handling: decoding and encoding (every lossless DICOM codec among them), DCT-scaled JPEG
//! decoding, resizing, conversions and thumbnails. Every format and operation is behind its own feature.
//!
#![cfg_attr(feature = "all", doc = include_str!("../doc/readme_example.md"))]
#![doc = include_str!("../doc/features.md")]
#![cfg_attr(docsrs, feature(doc_cfg))]

mod animation;
mod auxiliary;
pub mod codecs;
mod decode;
pub mod dicom;
#[cfg(feature = "dicom-rs")]
pub mod dicom_rs;
mod encode;
mod error;
mod exif;
mod float_image;
mod format;
mod gain_map;
mod icc;
mod image;
mod limits;
mod metadata;
mod metadata_write;
pub mod ops;
mod recipes;
mod threading;
#[cfg(feature = "avif")]
mod simd;

#[cfg(feature = "avif")]
#[path = "../vendor/rav1d/mod.rs"]
#[rustfmt::skip]
mod rav1d;

pub use animation::{Frame, FrameIter, animation_loops, encode_frames};
pub use auxiliary::{AuxiliaryImage, decode_auxiliary_images, decode_thumbnails};
#[cfg(feature = "jpeg")]
pub use codecs::jpeg::transform::{auto_orient_jpeg, crop_jpeg, transform_jpeg, transform_jpeg_trimmed};
pub use decode::{Decode, Info, Scale, decode, decode_float, decode_scaled, info};
pub use encode::{BlockFormat, Encode, PngFilter, Subsampling, TiffCompression};
pub use error::{Error, Result};
pub use exif::{Exif, ExifEntry, ExifValue, Ifd, MakerNote};
pub use float_image::{EncodeFloat, ExrCompression, FloatImage};
pub use format::Format;
pub use gain_map::{GainMapImage, GainMapMetadata, decode_gain_map};
#[cfg(feature = "jpeg")]
pub use gain_map::{decode_gain_map_jpeg, encode_ultra_hdr, encode_ultra_hdr_with};
pub use icc::to_srgb;
pub use image::{ColorType, Image, Pixels, max_value};
pub use limits::Limits;
pub use metadata::{Cicp, Metadata, metadata};
pub use metadata_write::embed_metadata;
pub use recipes::{thumbnail, transcode};
pub use threading::Batch;
#[cfg(all(feature = "fuzzing", feature = "avif", target_arch = "x86_64"))]
#[doc(hidden)]
pub use simd::{fuzz_cdef_avx2, fuzz_wiener_avx2};
#[cfg(all(feature = "fuzzing", feature = "jpeg", target_arch = "x86_64"))]
#[doc(hidden)]
pub use codecs::jpeg::enc::fuzz_avx2_matches_portable as fuzz_jpeg_avx2;
#[cfg(all(feature = "fuzzing", feature = "jpeg", target_arch = "x86_64"))]
#[doc(hidden)]
pub use codecs::jpeg::enc::fuzz_avx2_fdct_matches_portable as fuzz_jpeg_fdct_avx2;
#[cfg(all(feature = "fuzzing", feature = "jpeg", target_arch = "x86_64"))]
#[doc(hidden)]
pub use codecs::jpeg::enc::fuzz_avx2_ycc_matches_portable as fuzz_jpeg_ycc_avx2;
#[cfg(all(feature = "fuzzing", feature = "jpeg", target_arch = "x86_64"))]
#[doc(hidden)]
pub use codecs::jpeg::dec::fuzz_avx2_kernels_match_scalar as fuzz_jpeg_idct_avx2;
#[cfg(all(feature = "fuzzing", feature = "jpeg2000"))]
#[doc(hidden)]
pub use codecs::j2k::fuzz_own_roundtrip as fuzz_j2k_own;
#[cfg(all(feature = "fuzzing", feature = "png"))]
#[doc(hidden)]
pub use codecs::png::fuzz_filters_match_scalar as fuzz_png_filters;

#[cfg(all(feature = "fuzzing", feature = "png"))]
#[doc(hidden)]
pub use codecs::png::fuzz_parallel_deflate_roundtrip as fuzz_png_deflate;

/// Width, height and interleaved C, M, Y, K ink amounts (0 none, 255 full) of an 8-bit four-component JPEG (CMYK or
/// YCCK, Adobe inversion undone), for callers that colour-manage CMYK themselves; `decode` converts such files to RGB.
#[cfg(feature = "jpeg")]
pub fn decode_jpeg_cmyk(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let (w, h, data) = codecs::jpeg::decode_cmyk(bytes, &Limits::default())?;
    Ok((w as u32, h as u32, data))
}

/// The own JPEG 2000 decoder (not used by `decode` yet), for the differential test against openjp2.
#[cfg(feature = "jpeg2000")]
#[doc(hidden)]
pub fn decode_j2k_own(bytes: &[u8]) -> Result<Image> {
    decode_j2k_own_threads(bytes, 0)
}

/// `decode_j2k_own` with a thread bound, for the benchmark.
#[cfg(feature = "jpeg2000")]
#[doc(hidden)]
pub fn decode_j2k_own_threads(bytes: &[u8], threads: usize) -> Result<Image> {
    let options = codecs::DecodeOptions {
        scale: Scale::Full,
        limits: Limits::default(),
        threads,
        partial: false,
    };
    codecs::j2k_own::decoder::decode(bytes, &options)
}

/// The own JPEG XL decoder (not used by `decode` yet), for the differential test against jxl-oxide.
#[cfg(feature = "jxl")]
#[doc(hidden)]
pub fn decode_jxl_own(bytes: &[u8], threads: usize) -> Result<Image> {
    let options = codecs::DecodeOptions {
        scale: Scale::Full,
        limits: Limits::default(),
        threads,
        partial: false,
    };
    codecs::jxl_dec::still::decode_still(bytes, &options)
}

/// Every visible frame of a file through the own JPEG XL decoder, with the delay in milliseconds, for the differential test.
#[cfg(feature = "jxl")]
#[doc(hidden)]
pub fn decode_jxl_frames_own(bytes: &[u8], threads: usize) -> Result<Vec<Frame>> {
    let options = codecs::DecodeOptions {
        scale: Scale::Full,
        limits: Limits::default(),
        threads,
        partial: false,
    };
    let ticks = codecs::jxl_dec::read_header(bytes)?.header.metadata.animation.map(|a| (u64::from(a.tps_numerator), u64::from(a.tps_denominator)));
    let frames = codecs::jxl_dec::still::decode_frames(bytes, &options, usize::MAX)?;
    Ok(frames
        .into_iter()
        .map(|(image, duration)| {
            let delay_ms = ticks.map_or(0, |(numerator, denominator)| if numerator == 0 { 0 } else { (u64::from(duration) * 1000 * denominator / numerator) as u32 });
            Frame { image, delay_ms }
        })
        .collect())
}

/// The own JPEG decoder without the zune-jpeg fallback, for the benchmark's identity check.
#[cfg(feature = "jpeg")]
#[doc(hidden)]
pub fn decode_jpeg_without_fallback(bytes: &[u8], scale: Scale) -> Result<Image> {
    codecs::jpeg::dec::decode(bytes, scale, &Limits::default())
}
