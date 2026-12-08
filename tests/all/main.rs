//! All integration tests in one binary (each file of `tests/` would otherwise link the whole crate again).

#[cfg(all(feature = "gif", feature = "png", feature = "webp"))]
mod animation;
mod astc_files;
#[cfg(feature = "avif")]
mod avif_common;
#[cfg(feature = "avif")]
mod avif_encoded;
#[cfg(feature = "avif")]
mod avif_regressions;
mod avif_sequence;
mod bmp_damaged_files;
#[cfg(feature = "all")]
mod codecs;
#[cfg(feature = "all")]
mod corpus;
#[cfg(feature = "all")]
mod corpus_hostile;
#[cfg(feature = "all")]
mod corpus_round_trip;
mod corpus_threads;
mod dds_encoders;
mod decode_strict;
mod dicom_frames;
#[cfg(feature = "dicom-rs")]
mod dicom_rs_adapter;
mod exif;
mod exr_deep;
mod exr_dwa;
mod fits_wide;
#[cfg(all(
    feature = "exr",
    feature = "pnm",
    feature = "fits",
    feature = "hdr",
    feature = "tiff",
    feature = "dds"
))]
mod float_images;
mod format_list;
mod frame_limits;
#[cfg(feature = "gif")]
mod gif_local_palettes;
mod hdr_xyze;
#[cfg(feature = "heif")]
mod heif_common;
mod heif_encode;
#[cfg(feature = "heif")]
mod heif_encoded_hevc;
#[cfg(feature = "heif")]
mod heif_jpeg_items;
#[cfg(feature = "heif")]
mod heif_mini;
#[cfg(feature = "heif")]
mod heif_pipeline;
#[cfg(feature = "heif")]
mod heif_unci_compression;
mod high_bit_depth;
mod icc;
mod j2k_own_differential;
mod j2k_own_encoder;
#[cfg(feature = "jpeg2000")]
mod j2k_part2;
#[cfg(feature = "jpeg2000")]
mod j2k_reference;
#[cfg(all(feature = "jpeg", feature = "png"))]
mod jpeg_12bit;
mod jpeg_cmyk;
#[cfg(all(feature = "jpeg", feature = "jpeg-lossless", feature = "jpeg-ls"))]
mod jpeg_damaged_files;
mod jpeg_hierarchical;
#[cfg(feature = "jpeg-lossless")]
mod jpeg_lossless_extended;
mod jpeg_restart;
mod jpeg_transform;
mod jpeg_wide_scaled;
#[cfg(feature = "jpeg-ls")]
mod jpegls_differential;
mod jpegls_extras;
mod jxl_cicp;
mod jxl_lossy_encoder;
mod jxl_own_differential;
#[cfg(feature = "jxl")]
mod jxl_reference;
mod ktx_files;
mod low_depth_encode;
mod meta_exif;
mod meta_heif;
mod meta_iptc;
mod meta_strip;
mod meta_tiff;
mod meta_xmp;
#[cfg(all(
    feature = "png",
    feature = "gif",
    feature = "jpeg",
    feature = "jxl",
    feature = "psd",
    feature = "tga",
    feature = "tiff",
    feature = "webp"
))]
mod metadata;
mod metadata_write;
mod metadata_write_heif;
mod metadata_write_jxl;
mod miff_cmyk;
mod miff_compressions;
#[cfg(all(
    feature = "avif",
    feature = "heif",
    feature = "jpeg2000",
    feature = "htj2k",
    feature = "jxl"
))]
mod modern_damaged_files;
mod nrrd_files;
mod ops_adjust;
mod ops_compose;
mod ops_filter;
mod pkm_etc;
#[cfg(feature = "png")]
mod png_differential;
mod psd_oiio_files;
#[cfg(all(feature = "png", feature = "gif", feature = "webp", feature = "bmp"))]
mod raster_damaged_files;
mod raw_encode;
mod raw_own;
mod readme_example;
mod rla_files;
#[cfg(all(feature = "all", feature = "slow-tests"))]
mod round_trip_large;
#[cfg(all(
    feature = "common",
    feature = "professional",
    feature = "uncommon",
    feature = "retro"
))]
mod simple_formats;
#[cfg(all(feature = "png", feature = "tiff"))]
mod threading;
mod threading_batch;
#[cfg(all(feature = "exr", feature = "dds"))]
mod threading_float;
#[cfg(feature = "heif")]
mod threading_heif;
mod threading_j2k;
#[cfg(feature = "jpeg")]
mod threading_jpeg;
#[cfg(feature = "jxl")]
mod threading_jxl;
#[cfg(feature = "webp")]
mod threading_webp;
mod thumbnail_heif_orientation;
mod thumbnails;
mod tiff_compressions;
#[cfg(feature = "tiff")]
mod tiff_damaged_files;
#[cfg(feature = "tiff")]
mod tiff_differential;
#[cfg(feature = "tiff")]
mod tiff_encoder;
mod tiff_old_jpeg;
mod tiff_planar_jpeg;
#[cfg(feature = "tiff")]
mod tiff_planar_ycbcr;
#[cfg(feature = "tiff")]
mod tiff_reference_black_white;
#[cfg(feature = "tiff")]
mod tiff_variants;
mod tiff_ycbcr;
mod vtf_files;
#[cfg(feature = "webp")]
mod webp_lossless;
