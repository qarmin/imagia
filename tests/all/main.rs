//! All integration tests in one binary (each file of `tests/` would otherwise link the whole crate again).

#[cfg(all(feature = "gif", feature = "png", feature = "webp"))]
mod animation;
#[cfg(feature = "png")]
mod apng_deep;
#[cfg(feature = "avif-encode")]
mod avif_animation;
#[cfg(feature = "avif")]
mod avif_common;
#[cfg(feature = "avif-encode")]
mod avif_encode;
#[cfg(feature = "avif")]
mod avif_encoded;
#[cfg(feature = "avif")]
mod avif_regressions;
mod avif_sequence;
mod bmp_damaged_files;
mod bmp_dib;
mod bmp_os2;
mod carve_partial;
#[cfg(all(feature = "common", feature = "professional", feature = "raw"))]
mod cmyk_image;
mod codecs;
#[cfg(all(feature = "common", feature = "professional", feature = "raw"))]
mod corpus;
#[cfg(all(feature = "common", feature = "professional", feature = "raw"))]
mod corpus_hostile;
#[cfg(all(feature = "common", feature = "professional", feature = "raw"))]
mod corpus_round_trip;
mod corpus_threads;
mod custom_decoder;
mod damage_partial;
mod damaged_middle;
mod dds_encoders;
mod dds_partial;
mod dds_snorm;
mod decode_report;
mod decode_rgba;
mod decode_strict;
mod decode_strict_jpeg_variants;
mod decode_strict_simple;
#[cfg(feature = "dicom-object")]
mod dicom_display;
mod dicom_frames;
#[cfg(feature = "dicom-rs")]
mod dicom_rs_adapter;
mod error_kind;
mod exif;
mod exr_deep;
mod exr_dwa;
#[cfg(all(feature = "exr", feature = "pnm", feature = "hdr", feature = "tiff", feature = "dds"))]
mod exr_dwa_encode;
mod exr_partial;
mod external;
mod ffmpeg_writers;
mod float_images;
#[cfg(all(feature = "tiff", feature = "metadata"))]
mod float_options;
mod format_list;
mod frame_limits;
mod frames_options;
mod gain_map_libavif;
#[cfg(feature = "gif")]
mod gif_local_palettes;
mod hdr_layouts;
mod hdr_xyze;
#[cfg(feature = "heif")]
mod heif_alpha;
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
mod heif_partial;
#[cfg(feature = "heif")]
mod heif_pipeline;
#[cfg(feature = "heif")]
mod heif_unci_compression;
mod heif_unci_libheif;
mod high_bit_depth;
#[cfg(feature = "htj2k")]
mod htj2k_openjph;
mod icc;
mod icc_convert;
mod icc_lut_lcms;
mod icc_reference;
mod icc_transform;
mod icon_selection;
mod image_sequences;
#[cfg(all(feature = "common", feature = "professional", feature = "raw"))]
mod info_matches_decode;
#[cfg(feature = "jpeg2000")]
mod j2k_components;
#[cfg(feature = "jpeg2000")]
mod j2k_part2;
mod j2k_partial;
mod j2k_precincts;
mod j2k_styles;
#[cfg(feature = "jpeg2000")]
mod j2k_subsampled;
#[cfg(all(feature = "jpeg", feature = "png"))]
mod jpeg_12bit;
mod jpeg_arithmetic_cmyk;
mod jpeg_cmyk;
mod jpeg_components;
#[cfg(all(feature = "jpeg", feature = "jpeg-lossless", feature = "jpeg-ls"))]
mod jpeg_damaged_files;
mod jpeg_hierarchical;
#[cfg(feature = "jpeg-lossless")]
mod jpeg_lossless_extended;
#[cfg(feature = "jpeg-ls")]
mod jpeg_lossless_partial;
mod jpeg_restart;
#[cfg(feature = "jpeg")]
mod jpeg_resync;
mod jpeg_scale_eighths;
mod jpeg_transform;
mod jpeg_trellis;
mod jpeg_wide_partial;
mod jpeg_wide_scaled;
mod jpeg_yuv;
mod jpegls_extras;
mod jpegls_partial;
mod jxl_cicp;
mod jxl_float_libjxl;
#[cfg(all(feature = "jxl", feature = "png"))]
mod jxl_libjxl;
mod jxl_lossy;
#[cfg(feature = "jxl")]
mod jxl_partial;
mod low_depth_encode;
mod meta_containers;
mod meta_dng;
mod meta_exif;
mod meta_exr;
mod meta_heif;
mod meta_iptc;
mod meta_jp2;
mod meta_shared_values;
mod meta_strip;
mod meta_tiff;
mod meta_xmp;
#[cfg(all(
    feature = "png",
    feature = "gif",
    feature = "jpeg",
    feature = "jxl",
    feature = "metadata",
    feature = "psd",
    feature = "tga",
    feature = "tiff",
    feature = "webp"
))]
mod metadata;
mod metadata_write;
mod metadata_write_heif;
mod metadata_write_jxl;
#[cfg(all(
    feature = "avif",
    feature = "heif",
    feature = "jpeg2000",
    feature = "htj2k",
    feature = "jxl"
))]
mod modern_damaged_files;
mod ops_adjust;
mod ops_alpha;
mod ops_compose;
mod ops_filter;
mod ops_float;
mod ops_orient;
mod ops_resize;
mod par;
#[cfg(feature = "webp")]
mod placed_frames;
#[cfg(feature = "png")]
mod png_info;
#[cfg(feature = "png")]
mod png_quantized;
mod png_raw;
mod png_resync;
mod png_scaled;
mod png_text;
#[cfg(feature = "proc")]
mod proc;
mod proc_compare;
mod proc_edge_cases;
mod proc_stats;
mod psd_layouts;
mod psd_oiio_files;
#[cfg(all(feature = "png", feature = "gif", feature = "webp", feature = "bmp"))]
mod raster_damaged_files;
mod raster_headers;
mod raster_partial;
mod raw_encode;
mod raw_makers;
mod raw_own;
mod repair;
mod report_extent;
#[cfg(all(feature = "png", feature = "gif", feature = "jpeg"))]
mod report_extent_coarse;
#[cfg(all(
    all(feature = "common", feature = "professional", feature = "raw"),
    feature = "slow-tests"
))]
mod round_trip_large;
#[cfg(all(feature = "common", feature = "professional"))]
mod simple_formats;
mod simple_info;
#[cfg(feature = "svg")]
mod svg;
#[cfg(feature = "svg")]
mod svg_animation;
mod svg_animation_values;
mod svg_colr;
mod svg_css;
mod svg_filters;
mod svg_hostile;
mod svg_stroke;
mod svg_text;
mod svg_tree;
mod svg_units;
mod target_size;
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
mod tiff_info;
mod tiff_old_jpeg;
mod tiff_partial_ifd;
mod tiff_partial_strips;
mod tiff_planar_jpeg;
#[cfg(feature = "tiff")]
mod tiff_planar_ycbcr;
#[cfg(feature = "tiff")]
mod tiff_reference_black_white;
#[cfg(feature = "tiff")]
mod tiff_variants;
mod tiff_ycbcr;
mod webp_info;
mod webp_lossy_quality;
#[cfg(feature = "webp")]
mod webp_resync;
mod wrapping_lengths;

/// A file that is not listed above is silently never compiled.
#[test]
fn every_test_file_is_a_module() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/all");
    let listed = include_str!("main.rs");
    let missing: Vec<_> = std::fs::read_dir(dir)
        .expect("the directory of this file")
        .filter_map(|entry| entry.ok()?.path().file_stem()?.to_str().map(str::to_owned))
        .filter(|name| name != "main" && !listed.contains(&format!("mod {name};")))
        .collect();
    assert!(missing.is_empty(), "not in main.rs: {missing:?}");
}
