//! Pure-Rust image handling: decoding and encoding (every lossless DICOM codec among them), DCT-scaled JPEG
//! decoding, resizing, conversions and thumbnails. Every format and operation is behind its own feature.
//!
//! Every format, function and adapter is behind its own Cargo feature (`default = []`).
//!
//! | feature | what |
//! |---|---|
//! | `common` | JPEG, PNG, GIF, WebP, TIFF, BMP, ICO, TGA, QOI, PNM, HDR, OpenEXR, DDS, JPEG XL, AVIF, HEIF |
//! | `professional` | lossless JPEG, JPEG-LS, JPEG 2000, HTJ2K, DICOM RLE, FITS, DPX, Cineon, PSD, MIFF, NRRD, MAT, Bio-Rad, PGX |
//! | `uncommon` | farbfeld, PCX, SGI, Sun, WBMP, XBM, XPM, XWD, ICNS, AVS, MTV, VIFF, RLA, Softimage, Utah RLE, PIX, KTX, VTF, PKM, Palm, OTB, CUT, Xcursor, MSP, GIMP pattern and brush, FLI |
//! | `retro` | HRZ, Amiga ILBM, Sixel, Atari Degas and NEOchrome, GEM, ZX Spectrum, PlayStation TIM, C64 Koala, Art Studio and Doodle, MSX, MacPaint |
//! | `raw` | the own clean-room camera RAW decoder (`docs/FORMATS.md`) |
//! | `resize` | `Image::resize` through `fast_image_resize` |
//! | `proc` | `imageproc`-like processing in `imagia::proc`: morphology, perspective/affine warps, connected components and contours, drawing (`Canvas`), Canny, Harris and FAST corners, Hough lines, template matching, distance transform, integral image, Otsu and adaptive thresholds |
//! | `dicom-rs` | adapters that back the pixel data codecs of `dicom-rs` (the `dicom` module with frame codecs needs no feature) |
//! | `metadata` | changing EXIF tags (tag table with names and types), XMP properties and IPTC datasets; listing and stripping metadata need only the format's own feature |
//! | `catch-panics` | a panic inside a codec becomes `Error::Panic` instead of unwinding (off by default; the size limits are always on, `Limits::none()` removes them) |
//! | `all` | every format and `raw`; functions and adapters (`resize`, `metadata`, `dicom-rs`) and `catch-panics` are separate |
//!
//! A tour of the API is in `examples/readme.rs`.
#![cfg_attr(docsrs, feature(doc_cfg))]

mod animation;
mod auxiliary;
#[allow(dead_code)]
mod avx2;
pub mod codecs;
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
mod format;
mod gain_map;
mod icc;
mod image;
mod limits;
pub mod meta;
mod metadata;
mod metadata_write;
pub mod ops;
#[cfg(feature = "proc")]
pub mod proc;
#[cfg(feature = "png")]
pub mod png_raw {
    //! PNG scanlines in the file's own layout (palette indices, low bit depths) plus the chunks before `IDAT`: for tools that repair or rewrite a PNG without changing its colour model.
    pub use crate::codecs::png::raw::{RawChunk, RawColor, RawOptions, RawPng, decode_rows};
}
#[cfg(feature = "raw")]
pub mod raw {
    //! The clean-room camera raw decoder: sensor data and its description, and developing it (see `docs/FORMATS.md`).
    pub use crate::codecs::raw_own::{
        Calibration, Cfa, GainGrid, Maker, Opcode, OpcodeArea, RawMosaic, SensorLayout, Tone, decode_mosaic,
        decode_mosaic_limited, detect,
    };
}
mod recipes;
mod report;
#[cfg(feature = "avif")]
mod simd;
mod threading;
mod yuv;

#[cfg(feature = "avif")]
#[path = "../vendor/rav1d/mod.rs"]
#[rustfmt::skip]
mod rav1d;

pub use animation::{Frame, FrameIter, animation_loops, encode_frames};
pub use auxiliary::{AuxiliaryImage, decode_auxiliary_images, decode_thumbnails};
#[cfg(all(feature = "fuzzing", feature = "jpeg2000"))]
#[doc(hidden)]
pub use codecs::j2k::fuzz_own_roundtrip as fuzz_j2k_own;

#[cfg(all(feature = "fuzzing", feature = "jpeg2000"))]
#[doc(hidden)]
pub fn fuzz_ht_encode_block(coefficients: &[i32], w: usize, h: usize) -> (Vec<u8>, u32) {
    codecs::j2k_own::ht_enc::encode_block(coefficients, w, h)
}
#[cfg(all(feature = "fuzzing", feature = "jpeg2000"))]
#[doc(hidden)]
pub use codecs::j2k_own::ht_dec::decode_block_half as ht_decode_block_half;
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
pub use decode::{Decode, Info, Scale, decode, decode_file, decode_float, decode_scaled, info, read_file};
pub use encode::{BlockFormat, Encode, EncodeOptions, PngFilter, Subsampling, TiffCompression};
pub use error::{Error, ErrorKind, Result};
pub use float_image::{EncodeFloat, ExrCompression, FloatImage};
pub use format::{Format, FormatGroup};
pub use gain_map::{GainMapImage, GainMapMetadata, decode_gain_map};
#[cfg(feature = "jpeg")]
pub use gain_map::{decode_gain_map_jpeg, encode_ultra_hdr, encode_ultra_hdr_with};
pub use icc::to_srgb;
pub use image::{ColorType, Image, Pixels, max_value};
pub use limits::Limits;
#[cfg(feature = "metadata")]
pub use meta::TagInfo;
pub use meta::{
    Dataset, Entry, Exif, Ifd, IntoTag, Iptc, Kind, MetadataKinds, Report, Segment, Tag, Value, Xmp, XmpValue,
    edit_exif, edit_exif_file, edit_exif_in_place, edit_iptc, edit_iptc_file, edit_iptc_in_place, edit_xmp,
    edit_xmp_file, edit_xmp_in_place, inspect, read_exif, read_iptc, read_xmp, strip_metadata, strip_metadata_file,
    strip_metadata_in_place,
};
pub use metadata::{Cicp, Metadata, metadata};
pub use metadata_write::embed_metadata;
pub use recipes::{Thumbnail, thumbnail, thumbnail_file, thumbnail_image, transcode};
pub use report::{DecodeReport, Extent, FillMode, Verdict};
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
