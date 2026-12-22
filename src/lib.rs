//! Pure-Rust image handling: decoding and encoding (every lossless DICOM codec among them), DCT-scaled JPEG
//! decoding, resizing, conversions and thumbnails. Every format and operation is behind its own feature.
//!
//! Every format, function and adapter is behind its own Cargo feature (the only default feature is `std`).
//!
//! | feature | what |
//! |---|---|
//! | `common` | JPEG, PNG, GIF, WebP, TIFF, BMP, ICO, TGA, QOI, PNM, HDR, `OpenEXR`, DDS, JPEG XL, AVIF, HEIF, SVG, ICNS |
//! | `professional` | lossless JPEG, JPEG-LS, JPEG 2000, HTJ2K, DICOM RLE, DPX, PSD |
//! | `raw` | the own clean-room camera RAW decoder (`docs/FORMATS.md`) |
//! | `resize` | `Image::resize` through `fast_image_resize` |
//! | `proc` | `imageproc`-like processing in `imagia::proc`: morphology (shapes, L1/L2/Linf norms, custom masks), perspective/affine warps, connected components and contours (and `find_hole_contours`), drawing (`Canvas`, antialiased lines, cubic Bezier), Canny, Harris and FAST corners, Hough lines, template matching (also `match_template_fft`), distance transform, integral image, average, difference and perceptual hashes, Otsu, Kapur and adaptive thresholds (and `adaptive_threshold_parallel`), threshold types, histogram matching, Sobel/Scharr/Prewitt gradients, Laplacian, percentiles, PSNR/RMSE, comparison with a tolerance and a picture of the differences (`compare`, `diff_image`, and `compare_u8`, `write_diff_u8` on borrowed buffers), noise, `warp_with` (and `warp_parallel`, `warp_with_parallel`), rotation without cropping, `separable_filter` (and `separable_filter_parallel`), `map_pixels` (and `map_pixels_parallel`), `map_samples_parallel`, `zip_samples_parallel`, `dilate_parallel`/`erode_parallel` (and `open_parallel`, `close_parallel`, `morphological_gradient_parallel`, `top_hat_parallel`, `black_hat_parallel`), `match_template_parallel`, `harris_corners_parallel`, `fast_corners_parallel`, `canny_parallel`, `gradients_parallel`, `laplacian_filter_parallel`, `sharpen3x3_parallel`, `translate_parallel`, `rotate_about_center_no_crop_parallel`, `stretch_contrast_parallel`, `threshold_parallel`, `threshold_value_parallel`, `threshold_otsu_parallel`, `match_histogram_parallel`, `hog_parallel`, `local_binary_patterns_parallel`, `lbp_histogram_parallel`, `flood_fill`, `bilateral_filter` (and `bilateral_filter_parallel`), squared distance transform (and `distance_transform_parallel`), polygon area, arc length, `min_area_rect`, seam carving, `Rect` and `Point`, local binary patterns, HOG and Haar-like features, BRIEF descriptors (also rotation-aware) with Hamming matching |
//! | `dicom-rs` | adapters that back the pixel data codecs of `dicom-rs` (the `dicom` module with frame codecs needs no feature) |
//! | `dicom-object` | `dicom_rs::display`: a frame of a parsed `dicom-object` dataset decoded, windowed or palette expanded for display (implies `dicom-rs`) |
//! | `metadata` | changing EXIF tags (tag table with names and types), XMP properties and IPTC datasets; listing and stripping metadata need only the format's own feature |
//! | `std` | on by default: files (`decode_file`, `read_file`, `Image::save`, `*_file` functions), scoped threads, the global decoder registry, runtime CPU detection through `std`; without it the crate is `no_std` + `alloc` and needs the `alloc` feature |
//! | `alloc` | what a build without `std` needs: `libm` for floating point maths, `hashbrown` for hash maps, `spin` for locks; the formats that work without `std` are listed in `docs/DECISIONS.md` (JPEG, PNG, GIF, WebP, TIFF, BMP, ICO, ICNS, TGA, QOI, PNM, HDR, `OpenEXR`, DDS, the professional formats, `metadata`); a feature that needs `std` is refused at compile time |
//! | `catch-panics` | a panic inside a codec becomes `Error::Panic` instead of unwinding (off by default; the size limits are always on, `Limits::none()` removes them) |
//! | `all` | every format and `raw`; functions and adapters (`resize`, `metadata`, `dicom-rs`) and `catch-panics` are separate |
//!
//! A tour of the API is in `examples/readme.rs`.
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(all(not(feature = "std"), not(test)), no_std)]
// keeps the `no_std` subset of the crate buildable: paths that exist in `core` or `alloc` must not go through `std`
#![warn(
    clippy::std_instead_of_core,
    clippy::std_instead_of_alloc,
    clippy::alloc_instead_of_core
)]

extern crate alloc;

#[cfg(not(feature = "std"))]
use prelude::*;
// with `std` the standard library does what these crates do for a build without it
#[cfg(all(feature = "std", feature = "alloc"))]
use {hashbrown as _, libm as _, spin as _};

#[cfg(not(any(feature = "std", feature = "alloc")))]
compile_error!("imagia without the `std` feature needs the `alloc` feature (libm, hashbrown and spin)");

#[cfg(all(
    not(feature = "std"),
    any(
        feature = "rayon",
        feature = "catch-panics",
        feature = "svg",
        feature = "avif",
        feature = "avif-encode",
        feature = "heif",
        feature = "jxl",
        feature = "resize",
        feature = "raw",
        feature = "dicom-rs",
        feature = "dicom-object",
        feature = "proc",
    )
))]
compile_error!(
    "the features `rayon`, `catch-panics`, `svg`, `avif`, `avif-encode`, `heif`, `jxl`, `resize`, `raw`, `dicom-rs`, `dicom-object` and `proc` need the `std` feature"
);

mod animation;
mod auxiliary;
#[allow(dead_code)]
mod avx2;
pub mod codecs;
mod collections;
mod cpu;
mod custom;
mod decode;
pub mod dicom;
#[cfg(feature = "dicom-rs")]
pub mod dicom_rs;
mod encode;
mod error;
#[cfg(test)]
#[path = "../tests/all/external.rs"]
mod external;
mod float_image;
#[cfg(not(feature = "std"))]
mod fmath;
mod format;
mod frame_count;
mod gain_map;
mod icc;
mod image;
mod limits;
pub mod meta;
mod metadata;
pub(crate) mod metadata_write;
pub mod ops;
mod prelude;
#[cfg(feature = "proc")]
pub mod proc;
#[cfg(feature = "dds")]
pub mod bcn {
    //! BC1 to BC7 block decoders and the block encoders of the DDS codec, for other texture containers (KTX, VTF and the like). Decoders take the bytes of one 4x4 block; encoders take a whole image.
    pub use crate::codecs::{
        bcn::{bc1_block, bc4_block, bc4_block_signed, bc6h_block, bc7_block, half_to_f32, half_to_unit_u16},
        bcn_enc::{block_bytes, encode_bc6h_blocks, encode_blocks},
    };
}
#[cfg(any(feature = "tiff", feature = "zstd"))]
pub mod zstd {
    //! Zstandard (RFC 8878) without dictionaries: the decompressor of the TIFF codec and the compressor of its `Zstd` mode.
    pub use crate::codecs::zstd::{compress, decompress_partial, decompress_to_vec as decompress};
}
#[cfg(feature = "png")]
pub mod png_raw {
    //! PNG scanlines in the file's own layout (palette indices, low bit depths) plus the chunks before `IDAT`: for tools that repair or rewrite a PNG without changing its colour model.
    pub use crate::codecs::png::raw::{RawChunk, RawColor, RawOptions, RawPng, decode_rows};
}
#[cfg(feature = "png")]
pub mod png_text {
    //! PNG text chunks as keyword and value pairs: reading them and writing them into an encoded PNG.
    pub use crate::codecs::png::text::{read, write};
}
#[cfg(feature = "raw")]
pub mod raw {
    //! The clean-room camera raw decoder: sensor data and its description, and developing it (see `docs/FORMATS.md`).
    pub use crate::codecs::raw_own::{
        Adjust, Calibration, Cfa, GainGrid, Maker, Opcode, OpcodeArea, RawMosaic, SensorLayout, Tone, decode_mosaic,
        decode_mosaic_limited, detect,
    };
}
mod recipes;
mod repair;
mod report;
mod save;
#[cfg(feature = "avif")]
mod simd;
mod sync;
mod threading;
mod yuv;

#[cfg(any(feature = "png", feature = "tiff", feature = "exr"))]
#[path = "../vendor/fdeflate/mod.rs"]
#[rustfmt::skip]
mod fdeflate;

#[cfg(feature = "avif")]
#[path = "../vendor/rav1d/mod.rs"]
#[rustfmt::skip]
mod rav1d;

#[cfg(feature = "avif-encode")]
#[path = "../vendor/rav1e/mod.rs"]
#[rustfmt::skip]
mod rav1e;

pub use animation::{
    BlendMode, DisposeMode, Frame, FrameIter, PlacedFrame, animation_loops, encode_frames, encode_placed_frames,
};
pub use auxiliary::{AuxiliaryImage, decode_auxiliary_images, decode_thumbnails};
#[cfg(all(feature = "fuzzing", feature = "jpeg2000"))]
#[doc(hidden)]
pub use codecs::j2k::fuzz_own_roundtrip as fuzz_j2k_own;

#[cfg(all(feature = "fuzzing", feature = "jpeg2000"))]
#[doc(hidden)]
pub fn fuzz_ht_encode_block(coefficients: &[i32], w: usize, h: usize) -> (Vec<u8>, u32) {
    codecs::j2k_own::ht_enc::encode_block(coefficients, w, h)
}
#[cfg(feature = "jpeg2000")]
pub use codecs::j2k_own::components::{Jpeg2000Colour, Jpeg2000Components, Jpeg2000Request};
#[cfg(all(feature = "fuzzing", feature = "jpeg2000"))]
#[doc(hidden)]
pub use codecs::j2k_own::ht_dec::decode_block_half as ht_decode_block_half;
#[cfg(feature = "jpeg")]
pub use codecs::jpeg::components::{JpegComponents, YccOutput};
#[cfg(all(feature = "fuzzing", feature = "jpeg", target_arch = "x86_64"))]
#[doc(hidden)]
pub use codecs::jpeg::dec::fuzz_avx2_kernels_match_scalar as fuzz_jpeg_idct_avx2;
#[cfg(all(feature = "fuzzing", feature = "jpeg", target_arch = "x86_64"))]
#[doc(hidden)]
pub use codecs::jpeg::enc::fuzz_avx2_fdct_matches_portable as fuzz_jpeg_fdct_avx2;
#[cfg(all(feature = "fuzzing", feature = "jpeg", target_arch = "x86_64"))]
#[doc(hidden)]
pub use codecs::jpeg::enc::fuzz_avx2_matches_portable as fuzz_jpeg_avx2;
#[cfg(all(feature = "fuzzing", feature = "jpeg", target_arch = "x86_64"))]
#[doc(hidden)]
pub use codecs::jpeg::enc::fuzz_avx2_ycc_matches_portable as fuzz_jpeg_ycc_avx2;
#[cfg(feature = "jpeg")]
pub use codecs::jpeg::transform::{auto_orient_jpeg, crop_jpeg, transform_jpeg, transform_jpeg_trimmed};
#[cfg(all(feature = "fuzzing", feature = "png"))]
#[doc(hidden)]
pub use codecs::png::fuzz_filters_match_scalar as fuzz_png_filters;
#[cfg(all(feature = "fuzzing", feature = "png"))]
#[doc(hidden)]
pub use codecs::png::fuzz_parallel_deflate_roundtrip as fuzz_png_deflate;
#[cfg(feature = "svg")]
pub use codecs::{
    SvgBox, SvgElement, SvgFit, SvgFonts, SvgGlyphBox, SvgOptions, SvgPaint, SvgResolver, SvgSegment, SvgShape, SvgTree,
};
pub use custom::{CustomContext, CustomDecoder, CustomInfo, custom_format_name, register_decoder, unregister_decoder};
pub use decode::{Decode, Info, Scale, decode, decode_float, decode_scaled, frame_count, info};
#[cfg(feature = "svg")]
pub use decode::{MAX_SVG_FRAMES, SvgFrames};
#[cfg(feature = "std")]
pub use decode::{decode_file, read_file};
pub use encode::{
    BlockFormat, Encode, EncodeOptions, PngFilter, Quantizer, Subsampling, TiffCompression, TilePartSplit,
};
pub use error::{Error, ErrorKind, Result};
pub use float_image::{EncodeFloat, ExrCompression, FloatImage};
pub use format::{Format, FormatGroup};
pub use gain_map::{GainMapImage, GainMapMetadata, decode_gain_map};
#[cfg(feature = "jpeg")]
pub use gain_map::{decode_gain_map_jpeg, encode_ultra_hdr, encode_ultra_hdr_with};
pub use icc::{
    ColourSpace, RenderingIntent, SrgbTransform, cmyk_to_srgb, cmyk_to_srgb_with, colour_space, convert_profile,
    convert_profile_with, to_srgb, to_srgb_with,
};
pub use image::{ColorType, Image, Pixels, max_value};
pub use limits::Limits;
#[cfg(feature = "metadata")]
pub use meta::TagInfo;
pub use meta::{
    Dataset, Entry, Exif, Ifd, IntoTag, Iptc, Kind, MetadataKinds, Report, Segment, Tag, Value, Xmp, XmpValue,
    edit_exif, edit_exif_in_place, edit_iptc, edit_iptc_in_place, edit_xmp, edit_xmp_in_place, inspect, read_exif,
    read_iptc, read_xmp, strip_metadata, strip_metadata_in_place,
};
#[cfg(feature = "std")]
pub use meta::{edit_exif_file, edit_iptc_file, edit_xmp_file, strip_metadata_file};
pub use metadata::{Cicp, Metadata, Resolution, ResolutionUnit, metadata};
pub use metadata_write::embed_metadata;
#[cfg(feature = "resize")]
pub use ops::Filter;
#[cfg(feature = "std")]
pub use recipes::thumbnail_file;
pub use recipes::{Thumbnail, thumbnail, thumbnail_image, transcode};
pub use repair::Repaired;
pub use report::{DecodeReport, Extent, FillMode, Verdict};
pub use save::DEFAULT_QUALITY;
#[cfg(all(feature = "fuzzing", feature = "avif", target_arch = "x86_64"))]
#[doc(hidden)]
pub use simd::{fuzz_cdef_avx2, fuzz_wiener_avx2};
pub use threading::Batch;
pub use yuv::{YuvImage, YuvLayout, YuvPlane};

/// Width, height and interleaved C, M, Y, K ink amounts (0 none, 255 full) of an 8-bit four-component JPEG (CMYK or
/// YCCK, Adobe inversion undone), for callers that colour-manage CMYK themselves; `decode` converts such files to RGB.
#[cfg(feature = "jpeg")]
pub fn decode_jpeg_cmyk(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let (w, h, data) = codecs::jpeg::decode_cmyk(bytes, &Limits::default())?;
    Ok((w as u32, h as u32, data))
}

/// The interleaved 8-bit samples of every component of a JPEG as a PDF reader's `DCTDecode` filter needs them:
/// upsampled to full size and left as stored (CMYK and YCCK keep the Adobe inversion, any component count), except
/// gray, RGB, and YCbCr that `ycc` asks to convert, which come from the fast decoder.
#[cfg(feature = "jpeg")]
pub fn decode_jpeg_components(bytes: &[u8], ycc: YccOutput) -> Result<JpegComponents> {
    codecs::jpeg::components::decode(bytes, ycc, &Limits::default())
}

/// The planes of a JPEG 2000 file or bare codestream as a PDF reader's `JPXDecode` filter needs them: each channel at the
/// precision of the image, with the colour space and alpha the JP2 boxes or `request` name, optionally at a reduced
/// resolution or with palette indices left unmapped. `decode` gives the same image as RGB or gray instead.
#[cfg(feature = "jpeg2000")]
pub fn decode_jpeg2000_components(bytes: &[u8], request: Jpeg2000Request) -> Result<Jpeg2000Components> {
    codecs::j2k_own::components::decode(bytes, request, &Limits::default())
}

/// Width, height, precision (8 or 12) and interleaved C, M, Y, K ink amounts (0 none, `2^bits - 1` full) of a CMYK or
/// YCCK JPEG, like `decode_jpeg_cmyk` but also for 12-bit extended sequential streams.
#[cfg(feature = "jpeg")]
pub fn decode_jpeg_cmyk16(bytes: &[u8]) -> Result<(u32, u32, u8, Vec<u16>)> {
    let (w, h, bits, data) = codecs::jpeg::decode_cmyk16(bytes, &Limits::default())?;
    Ok((w as u32, h as u32, bits as u8, data))
}

/// `encode_jpeg_cmyk` for samples of `bits` (8 or 12) bits: 12-bit streams are extended sequential (SOF1).
#[cfg(feature = "jpeg")]
pub fn encode_jpeg_cmyk16(width: u32, height: u32, bits: u8, cmyk: &[u16], quality: u8, ycck: bool) -> Result<Vec<u8>> {
    codecs::jpeg::enc_cmyk::encode_bits(width, height, bits, cmyk, quality, ycck, Subsampling::S444)
}

/// Baseline JPEG of interleaved C, M, Y, K ink amounts (0 none, 255 full) with an Adobe marker, as Photoshop writes
/// them (inverted samples); `ycck` stores the inks as YCbCr plus K instead of plain CMYK. `decode_jpeg_cmyk` reads the
/// result back.
#[cfg(feature = "jpeg")]
pub fn encode_jpeg_cmyk(width: u32, height: u32, cmyk: &[u8], quality: u8, ycck: bool) -> Result<Vec<u8>> {
    codecs::jpeg::enc_cmyk::encode(width, height, cmyk, quality, ycck, Subsampling::S444)
}

/// `encode_jpeg_cmyk` with chroma subsampling of the Cb and Cr planes of a YCCK file (Y and K keep full resolution);
/// plain CMYK (`ycck` false) accepts only `Subsampling::S444`.
#[cfg(feature = "jpeg")]
pub fn encode_jpeg_cmyk_with(
    width: u32,
    height: u32,
    cmyk: &[u8],
    quality: u8,
    ycck: bool,
    subsampling: Subsampling,
) -> Result<Vec<u8>> {
    codecs::jpeg::enc_cmyk::encode(width, height, cmyk, quality, ycck, subsampling)
}

/// Lossless JPEG-LS file of palette indices (any depth of 2 to 16 bits) with a mapping table (T.87 LSE types 2 and 3):
/// readers apply `table` to every sample, so decoding gives the table's entries (8 bit when all fit, else 16 bit).
/// Every index must be below `table.len()`.
#[cfg(feature = "jpeg-ls")]
pub fn encode_jpegls_mapped(indices: &Image, table: &[u16]) -> Result<Vec<u8>> {
    codecs::jpegls::encode_mapped(indices, table)
}

/// JPEG-LS file with a point transform (T.87 scan Al field): the `shift` low bits of each sample are dropped before
/// coding and restored as zeros on decoding (lossless apart from those bits when `near` is 0).
#[cfg(feature = "jpeg-ls")]
pub fn encode_jpegls_point_transform(image: &Image, near: u8, shift: u8) -> Result<Vec<u8>> {
    codecs::jpegls::encode_point_transform(image, near, shift)
}

/// The own JPEG decoder without the zune-jpeg fallback, for the benchmark's identity check.
#[cfg(feature = "jpeg")]
#[doc(hidden)]
pub fn decode_jpeg_without_fallback(bytes: &[u8], scale: Scale) -> Result<Image> {
    codecs::jpeg::dec::decode(bytes, scale, &Limits::default())
}
