//! One module per format family, each behind its own feature.
//!
//! Only `heif` and `avif` are public: they are the pipeline API for callers that need items, grids, the YUV planes or
//! their own AV1/HEVC backend (`Container`, `Decoder`, `CodecBackend`, `Av1Backend`, `HevcBackend`, the `decode_*` and
//! `*_info` functions and the decoding hooks); that surface follows semver once the crate is 1.0. Everything else in
//! this module is private: use `decode`, `Decode`, `Encode` and `encode_frames`.

use crate::prelude::*;

#[cfg(feature = "avif")]
pub mod avif;
#[cfg(feature = "dds")]
pub(crate) mod bcn;
#[cfg(feature = "dds")]
pub(crate) mod bcn_enc;
#[cfg(feature = "dds")]
mod bcn_enc_alpha;
#[cfg(feature = "dds")]
mod bcn_enc_bc6h;
#[cfg(feature = "dds")]
mod bcn_enc_subsets;
#[cfg(feature = "bmp")]
mod bmp;
#[cfg(any(
    feature = "jxl",
    feature = "svg",
    all(feature = "unci-compression", any(feature = "heif", feature = "avif"))
))]
pub(crate) mod brotli;
#[cfg(feature = "dds")]
mod dds;
#[cfg(feature = "raw")]
mod dng;
#[cfg(feature = "dpx")]
mod dpx;
#[cfg(feature = "exr")]
mod exr;
#[cfg(feature = "exr")]
pub(crate) use exr::attributes as exr_attributes;
#[cfg(any(feature = "tiff", feature = "zstd"))]
mod fail;
#[cfg(feature = "gif")]
mod gif;
#[cfg(feature = "gif")]
mod gif_placed;
#[cfg(feature = "hdr")]
mod hdr;
#[cfg(any(feature = "heif", feature = "avif"))]
pub mod heif;
#[cfg(feature = "htj2k")]
pub(crate) mod htj2k;
#[cfg(feature = "icns")]
mod icns;
#[cfg(feature = "ico")]
mod ico;
#[cfg(feature = "jpeg2000")]
pub(crate) mod j2k;
#[cfg(feature = "jpeg2000")]
#[allow(dead_code, reason = "building blocks of the own JPEG 2000 port, not wired in yet")]
pub(crate) mod j2k_own;
#[cfg(feature = "jpeg")]
pub(crate) mod jpeg;
#[cfg(any(feature = "jpeg", feature = "jpeg-lossless"))]
mod jpeg_arith;
#[cfg(any(feature = "jpeg", feature = "jpeg-lossless"))]
mod jpeg_hierarchy;
#[cfg(any(feature = "jpeg", feature = "jpeg-lossless"))]
mod jpeg_huffman;
#[cfg(feature = "jpeg-lossless")]
pub(crate) mod jpeg_lossless;
#[cfg(feature = "jpeg-ls")]
pub(crate) mod jpegls;
#[cfg(feature = "jxl")]
mod jxl;
#[cfg(feature = "jxl")]
#[allow(dead_code)]
pub(crate) mod jxl_dec;
#[cfg(feature = "jxl")]
mod jxl_enc;
#[cfg(feature = "jxl")]
mod jxl_lossy;
#[cfg(feature = "jxl")]
mod jxl_sequence;
#[cfg(feature = "tiff")]
mod lzma;
#[cfg(any(feature = "gif", feature = "png"))]
mod neuquant;
#[cfg(any(feature = "bmp", feature = "tga"))]
mod palette;
#[cfg(feature = "png")]
pub(crate) mod png;
#[cfg(feature = "pnm")]
mod pnm;
#[cfg(feature = "psd")]
mod psd;
#[cfg(feature = "qoi")]
mod qoi;
#[cfg(any(feature = "gif", feature = "png"))]
mod quantize;
#[cfg(feature = "raw")]
pub mod raw_own;
#[cfg(any(feature = "gif", feature = "qoi"))]
mod realign;
#[cfg(feature = "rle")]
pub(crate) mod rle;
pub(crate) mod strict;
#[cfg(any(feature = "jpeg2000", feature = "htj2k"))]
mod target_size;
#[cfg(feature = "tga")]
mod tga;
#[cfg(feature = "tiff")]
mod tiff;
#[cfg(feature = "webp")]
mod vp8l;
#[cfg(feature = "webp")]
mod vp8l_enc;
#[cfg(feature = "webp")]
mod vp8l_parse;
#[cfg(feature = "webp")]
mod webp;
#[cfg(feature = "webp")]
mod webp_placed;
#[cfg(any(feature = "tiff", feature = "zstd"))]
pub(crate) mod zstd;
#[cfg(feature = "webp")]
#[rustfmt::skip]
mod webp_lossy;
#[cfg(feature = "svg")]
mod gzip;
#[cfg(feature = "svg")]
mod svg;
#[cfg(feature = "svg")]
pub(crate) use svg::Metrics as SvgMetrics;
#[cfg(feature = "svg")]
pub(crate) use svg::resources::intern as intern_svg_dir;
#[cfg(feature = "svg")]
pub use svg::{
    SvgBox, SvgElement, SvgFit, SvgFonts, SvgGlyphBox, SvgOptions, SvgPaint, SvgResolver, SvgSegment, SvgShape, SvgTree,
};

/// A gzip stream whose content is an SVG document (`.svgz`); detection inflates only the head.
pub(crate) fn looks_like_svgz(bytes: &[u8]) -> bool {
    #[cfg(feature = "svg")]
    return svg::looks_like_svgz(bytes);
    #[cfg(not(feature = "svg"))]
    return {
        let _ = bytes;
        false
    };
}

/// A bare DIB (a `.dib` file) has no signature either.
pub(crate) fn is_dib(bytes: &[u8]) -> bool {
    #[cfg(feature = "bmp")]
    return bmp::is_dib(bytes);
    #[cfg(not(feature = "bmp"))]
    return {
        let _ = bytes;
        false
    };
}

/// TGA has no signature, so detection asks the codec when it is compiled in.
pub(crate) fn looks_like_tga(bytes: &[u8]) -> bool {
    #[cfg(feature = "tga")]
    return tga::looks_like_tga(bytes);
    #[cfg(not(feature = "tga"))]
    return {
        let _ = bytes;
        false
    };
}

use crate::{Encode, Error, Format, Image, Info, Limits, Result, Scale, error::guard};

// Which codecs read which fields depends on the enabled features.
#[allow(dead_code, reason = "which fields a codec reads depends on the enabled features")]
#[derive(Debug, Clone, Copy)]
pub(crate) struct DecodeOptions {
    pub scale: Scale,
    pub limits: Limits,
    pub threads: usize,
    pub partial: bool,
    pub strict: bool,
    /// Camera RAW: the embedded JPEG instead of developing the sensor data.
    pub raw_preview: bool,
    /// Camera RAW: the smallest longer side of an embedded JPEG that is used as the preview (0 for any).
    pub raw_preview_min_long_edge: u32,
    /// Camera RAW: apply the orientation of the file.
    pub orient: bool,
    /// TIFF: convert CMYK samples through the CMYK ICC profile of the file.
    pub to_srgb: bool,
    /// With `to_srgb`: the rendering intent of the CMYK profile tables.
    pub intent: crate::RenderingIntent,
    /// Partial decode of JPEG without a frame header: width and height of the picture.
    pub size_hint: Option<(u32, u32)>,
    /// Vector formats: the box the picture is fitted into, keeping the aspect ratio.
    pub render_size: Option<(u32, u32)>,
    /// SVG: the fonts of `text` elements (the system fonts when not set).
    #[cfg(feature = "svg")]
    pub svg_fonts: Option<&'static SvgFonts>,
    /// SVG: the directory files referred to by `image` and `feImage` are read from.
    #[cfg(feature = "svg")]
    pub svg_base_dir: Option<&'static std::path::Path>,
    /// SVG: dpi and default font size.
    #[cfg(feature = "svg")]
    pub svg_metrics: SvgMetrics,
}

impl Default for DecodeOptions {
    fn default() -> Self {
        Self {
            scale: Scale::Full,
            limits: Limits::default(),
            threads: 0,
            partial: false,
            strict: false,
            raw_preview: false,
            raw_preview_min_long_edge: 0,
            orient: false,
            to_srgb: false,
            intent: crate::RenderingIntent::default(),
            size_hint: None,
            render_size: None,
            #[cfg(feature = "svg")]
            svg_fonts: None,
            #[cfg(feature = "svg")]
            svg_base_dir: None,
            #[cfg(feature = "svg")]
            svg_metrics: SvgMetrics::default(),
        }
    }
}

#[cfg(feature = "gif")]
pub(crate) fn gif_encode_frames(frames: &[crate::Frame], loops: u16) -> Result<Vec<u8>> {
    guard("gif", || gif::encode_frames(frames, loops))
}

#[cfg(feature = "gif")]
pub(crate) fn gif_encode_placed(canvas: (u32, u32), frames: &[crate::PlacedFrame], loops: u16) -> Result<Vec<u8>> {
    guard("gif", || gif_placed::encode(canvas, frames, loops))
}

#[cfg(feature = "gif")]
pub(crate) use gif::Frames as GifFrames;

#[cfg(feature = "gif")]
pub(crate) fn gif_frame_iter(bytes: &[u8], options: &DecodeOptions) -> Result<gif::Frames> {
    guard("gif", || gif::Frames::open(bytes, options))
}

#[cfg(feature = "gif")]
pub(crate) fn gif_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::Frame>> {
    guard("gif", || {
        gif::decode_frames(bytes, options).map(|frames| {
            frames
                .into_iter()
                .map(|(image, delay_ms)| crate::Frame { image, delay_ms })
                .collect()
        })
    })
}

#[cfg(feature = "ico")]
pub(crate) fn ico_encode_images(images: &[&Image], png: bool) -> Result<Vec<u8>> {
    guard("ico", || ico::encode_images(images, png))
}

#[cfg(feature = "dds")]
pub(crate) fn dds_pages(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<Image>> {
    guard("dds", || dds::decode_pages(bytes, options))
}

#[cfg(feature = "tiff")]
pub(crate) fn tiff_pages(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<Image>> {
    guard("tiff", || tiff::decode_pages(bytes, options))
}

#[cfg(feature = "tiff")]
pub(crate) fn tiff_encode_pages(images: &[&Image], compression: crate::TiffCompression) -> Result<Vec<u8>> {
    guard("tiff", || tiff::encode_pages(images, compression, 0))
}

#[cfg(feature = "png")]
pub(crate) fn png_embed_metadata(bytes: &[u8], meta: &crate::Metadata) -> Result<Vec<u8>> {
    guard("png", || png::embed_metadata(bytes, meta))
}

#[cfg(feature = "png")]
pub(crate) fn png_encode_frames(frames: &[crate::Frame], loops: u16) -> Result<Vec<u8>> {
    guard("png", || png::encode_frames(frames, loops))
}

#[cfg(feature = "jxl")]
pub(crate) fn jxl_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::Frame>> {
    guard("jxl", || jxl::decode_frames(bytes, options))
}

#[cfg(any(feature = "heif", feature = "avif"))]
pub(crate) use heif::frames::Frames as SequenceFrames;
#[cfg(any(feature = "heif", feature = "avif"))]
pub(crate) use heif::sequence_plays;

#[cfg(feature = "avif")]
pub(crate) fn avif_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::Frame>> {
    guard("avif", || {
        heif::frames::decode_all(avif::adapter::for_each_frame, bytes, options)
    })
}

#[cfg(feature = "avif")]
pub(crate) fn avif_frame_iter(bytes: &[u8], options: &DecodeOptions) -> Result<SequenceFrames> {
    SequenceFrames::open("avif", avif::adapter::for_each_frame, bytes, options)
}

#[cfg(feature = "heif")]
pub(crate) fn heif_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::Frame>> {
    guard("heif", || {
        heif::frames::decode_all(heif::adapter::for_each_frame, bytes, options)
    })
}

#[cfg(feature = "heif")]
pub(crate) fn heif_frame_iter(bytes: &[u8], options: &DecodeOptions) -> Result<SequenceFrames> {
    SequenceFrames::open("heif", heif::adapter::for_each_frame, bytes, options)
}

#[cfg(feature = "jxl")]
pub(crate) use jxl::Frames as JxlFrames;

#[cfg(feature = "jxl")]
pub(crate) fn jxl_frame_iter(bytes: &[u8], options: &DecodeOptions) -> Result<jxl::Frames> {
    guard("jxl", || jxl::Frames::open(bytes, options))
}

#[cfg(feature = "png")]
pub(crate) fn png_encode_placed(canvas: (u32, u32), frames: &[crate::PlacedFrame], loops: u16) -> Result<Vec<u8>> {
    guard("png", || png::placed::encode(canvas, frames, loops))
}

#[cfg(feature = "avif-encode")]
pub(crate) fn avif_encode_frames(frames: &[crate::Frame], how: Encode, plays: u16) -> Result<Vec<u8>> {
    guard("avif", || avif::sequence::encode_frames(frames, how, plays))
}

#[cfg(feature = "jxl")]
pub(crate) use jxl_sequence::Coder as JxlCoder;

#[cfg(feature = "jxl")]
pub(crate) fn jxl_encode_frames(frames: &[crate::Frame], loops: u16, coder: JxlCoder) -> Result<Vec<u8>> {
    guard("jxl", || jxl_sequence::encode_frames(frames, loops, coder))
}

#[cfg(feature = "jxl")]
pub(crate) fn jxl_encode_placed(
    canvas: (u32, u32),
    frames: &[crate::PlacedFrame],
    loops: u16,
    coder: JxlCoder,
) -> Result<Vec<u8>> {
    guard("jxl", || jxl_sequence::encode_placed(canvas, frames, loops, coder))
}

#[cfg(feature = "jxl")]
pub(crate) fn jxl_icc(bytes: &[u8]) -> Option<Vec<u8>> {
    guard("jxl", || Ok(jxl::original_icc(bytes))).ok().flatten()
}

#[cfg(feature = "jxl")]
pub(crate) fn jxl_cicp(bytes: &[u8]) -> Option<crate::Cicp> {
    guard("jxl", || Ok(jxl::original_cicp(bytes))).ok().flatten()
}

#[cfg(feature = "jxl")]
pub(crate) fn jxl_loops(bytes: &[u8]) -> Option<u16> {
    jxl::loops(bytes)
}

#[cfg(feature = "png")]
pub(crate) fn png_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::Frame>> {
    guard("png", || png::decode_frames(bytes, options))
}

#[cfg(feature = "png")]
pub(crate) use png::Frames as PngFrames;

#[cfg(feature = "png")]
pub(crate) fn png_frame_iter(bytes: &[u8], options: &DecodeOptions) -> Result<png::Frames> {
    guard("png", || png::Frames::open(bytes, options))
}

#[cfg(feature = "webp")]
pub(crate) fn webp_encode_frames(frames: &[crate::Frame], loops: u16, lossy: Option<u8>) -> Result<Vec<u8>> {
    guard("webp", || webp::encode_frames(frames, loops, lossy))
}

#[cfg(feature = "webp")]
pub(crate) fn webp_encode_placed(
    canvas: (u32, u32),
    frames: &[crate::PlacedFrame],
    loops: u16,
    lossy: Option<u8>,
) -> Result<Vec<u8>> {
    guard("webp", || webp_placed::encode(canvas, frames, loops, lossy))
}

#[cfg(feature = "webp")]
pub(crate) use webp::Frames as WebpFrames;

#[cfg(feature = "webp")]
pub(crate) fn webp_frame_iter(bytes: &[u8], options: &DecodeOptions) -> Result<webp::Frames> {
    guard("webp", || webp::Frames::open(bytes, options))
}

#[cfg(feature = "webp")]
pub(crate) fn webp_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::Frame>> {
    guard("webp", || webp::decode_frames(bytes, options))
}

fn disabled<T>(format: Format, what: &'static str) -> Result<T> {
    Err(Error::FeatureDisabled {
        what,
        feature: format.feature(),
    })
}

/// The pixels of the own JPEG decoder (opaque RGBA with `rgba`) written straight into `buffer`; `None` for other
/// formats and streams it does not handle (the caller decodes them the usual way).
#[cfg_attr(
    not(feature = "jpeg"),
    allow(
        unused_variables,
        clippy::unnecessary_wraps,
        clippy::ptr_arg,
        clippy::needless_pass_by_ref_mut,
        reason = "without JPEG there is nothing to decode into the buffer"
    )
)]
pub(crate) fn decode_into(
    format: Format,
    bytes: &[u8],
    options: &DecodeOptions,
    rgba: bool,
    buffer: &mut Vec<u8>,
) -> Result<Option<Info>> {
    match format {
        #[cfg(feature = "jpeg")]
        Format::Jpeg => guard(format.feature(), || {
            if options.strict {
                strict::check(format, bytes)?;
            }
            if rgba {
                jpeg::decode_rgba_into(bytes, options, buffer)
            } else {
                jpeg::decode_into(bytes, options, buffer)
            }
        }),
        _ => Ok(None),
    }
}

/// Unconverted YCbCr planes (JPEG only) written into `buffer`.
#[cfg_attr(
    not(feature = "jpeg"),
    allow(
        unused_variables,
        clippy::unnecessary_wraps,
        clippy::ptr_arg,
        clippy::needless_pass_by_ref_mut,
        reason = "without JPEG there is nothing to decode into the buffer"
    )
)]
pub(crate) fn decode_yuv(
    format: Format,
    bytes: &[u8],
    options: &DecodeOptions,
    buffer: &mut Vec<u8>,
) -> Result<crate::YuvLayout> {
    match format {
        #[cfg(feature = "jpeg")]
        Format::Jpeg => guard(format.feature(), || {
            if options.strict {
                strict::check(format, bytes)?;
            }
            jpeg::decode_yuv(bytes, options, buffer)
        }),
        #[cfg(not(feature = "jpeg"))]
        Format::Jpeg => disabled(format, "decoding"),
        other => Err(Error::unsupported(
            other.feature(),
            "YCbCr planes are decoded from JPEG only",
        )),
    }
}

/// Decoded image and whether `options.scale` is already applied (JPEG scales in the DCT).
#[allow(
    unused_variables,
    reason = "arguments are unused when no decoding feature is enabled"
)]
pub(crate) fn decode(format: Format, bytes: &[u8], options: &DecodeOptions) -> Result<(Image, bool)> {
    let codec = format.feature();
    guard(codec, || {
        if options.strict {
            strict::check(format, bytes)?;
        }
        let full = |image: Result<Image>| image.map(|i| (i, false));
        match format {
            #[cfg(feature = "jpeg")]
            Format::Jpeg => jpeg::decode(bytes, options),
            #[cfg(feature = "jpeg-lossless")]
            Format::JpegLossless => full(jpeg_lossless::decode(bytes, options)),
            #[cfg(feature = "jpeg-ls")]
            Format::JpegLs => full(jpegls::decode(bytes, options)),
            #[cfg(feature = "png")]
            Format::Png => png::decode(bytes, options),
            #[cfg(feature = "tiff")]
            Format::Tiff => full(tiff::decode(bytes, options)),
            #[cfg(feature = "webp")]
            Format::Webp => full(webp::decode(bytes, options)),
            #[cfg(feature = "jpeg2000")]
            Format::Jpeg2000 => full(j2k::decode(bytes, options)),
            #[cfg(feature = "htj2k")]
            Format::Htj2k => full(htj2k::decode(bytes, options)),
            #[cfg(feature = "jxl")]
            Format::Jxl => full(jxl::decode(bytes, options)),
            #[cfg(feature = "avif")]
            Format::Avif => full(avif::adapter::decode(bytes, options)),
            #[cfg(feature = "heif")]
            Format::Heif => full(heif::adapter::decode(bytes, options)),
            #[cfg(feature = "raw")]
            Format::Raw => full(raw_own::decode(bytes, options)),
            #[cfg(feature = "qoi")]
            Format::Qoi => full(qoi::decode(bytes, options)),
            #[cfg(feature = "pnm")]
            Format::Pnm => full(pnm::decode(bytes, options)),
            #[cfg(feature = "gif")]
            Format::Gif => full(gif::decode(bytes, options)),
            #[cfg(feature = "ico")]
            Format::Ico => full(ico::decode(bytes, options)),
            #[cfg(feature = "svg")]
            Format::Svg => svg::decode(bytes, options).map(|image| (image, true)),
            #[cfg(feature = "exr")]
            Format::Exr => full(exr::decode(bytes, options)),
            #[cfg(feature = "hdr")]
            Format::Hdr => full(hdr::decode(bytes, options)),
            #[cfg(feature = "icns")]
            Format::Icns => full(icns::decode(bytes, options)),
            #[cfg(feature = "dpx")]
            Format::Dpx => full(dpx::decode(bytes, options)),
            #[cfg(feature = "dds")]
            Format::Dds => full(dds::decode(bytes, options)),
            #[cfg(feature = "psd")]
            Format::Psd => full(psd::decode(bytes, options)),
            #[cfg(feature = "bmp")]
            Format::Bmp => full(bmp::decode(bytes, options)),
            #[cfg(feature = "tga")]
            Format::Tga => full(tga::decode(bytes, options)),
            #[cfg(feature = "rle")]
            Format::Rle => Err(Error::InvalidArgument(
                "RLE has no header: use imagia::dicom::decode_frame".into(),
            )),
            #[allow(unreachable_patterns)]
            other => disabled(other, "decoding"),
        }
    })
}

#[allow(
    unused_variables,
    reason = "arguments are unused when no encoding feature is enabled"
)]
/// Decodes a format of [`holds_float`].
pub(crate) fn decode_float(format: Format, bytes: &[u8], options: &DecodeOptions) -> Result<crate::FloatImage> {
    let codec = format.feature();
    guard(codec, || {
        if options.strict {
            strict::check(format, bytes)?;
        }
        match format {
            #[cfg(feature = "exr")]
            Format::Exr => exr::decode_float(bytes, options),
            #[cfg(feature = "hdr")]
            Format::Hdr => hdr::decode_float(bytes, options),
            #[cfg(feature = "pnm")]
            Format::Pnm => pnm::decode_float(bytes, options),
            #[cfg(feature = "tiff")]
            Format::Tiff => tiff::decode_float(bytes, options),
            #[cfg(feature = "dds")]
            Format::Dds => dds::decode_float(bytes, options),
            #[cfg(feature = "psd")]
            Format::Psd => psd::decode_float(bytes, options),
            #[cfg(feature = "jxl")]
            Format::Jxl => jxl::decode_float(bytes, options),
            _ => decode(format, bytes, options).map(|(image, _)| crate::FloatImage::from_image(&image)),
        }
    })
}

/// Formats whose files can hold float samples.
pub(crate) const fn holds_float(format: Format) -> bool {
    matches!(
        format,
        Format::Exr | Format::Hdr | Format::Pnm | Format::Tiff | Format::Dds | Format::Psd | Format::Jxl
    )
}

#[allow(unused_variables, reason = "unused when no float encoder is enabled")]
pub(crate) fn encode_float(image: &crate::FloatImage, how: crate::EncodeFloat, threads: usize) -> Result<Vec<u8>> {
    use crate::EncodeFloat;
    let format = match how {
        EncodeFloat::Exr { .. } | EncodeFloat::ExrWith { .. } | EncodeFloat::ExrTiled { .. } => Format::Exr,
        EncodeFloat::Hdr => Format::Hdr,
        EncodeFloat::Pfm => Format::Pnm,
        EncodeFloat::Tiff => Format::Tiff,
        EncodeFloat::DdsBc6h | EncodeFloat::DdsBc6hSigned => Format::Dds,
    };
    guard(format.feature(), || match how {
        #[cfg(feature = "exr")]
        EncodeFloat::Exr { half } => exr::encode_float(image, half),
        #[cfg(feature = "exr")]
        EncodeFloat::ExrWith { half, compression } => exr::encode_float_with(image, half, compression, threads),
        #[cfg(feature = "exr")]
        EncodeFloat::ExrTiled {
            half,
            compression,
            tile,
        } => exr::encode_float_tiled(image, half, compression, Some(usize::from(tile)), threads),
        #[cfg(feature = "hdr")]
        EncodeFloat::Hdr => Ok(hdr::encode_float(image)),
        #[cfg(feature = "pnm")]
        EncodeFloat::Pfm => Ok(pnm::encode_pfm_float(image)),
        #[cfg(feature = "tiff")]
        EncodeFloat::Tiff => Ok(tiff::encode_float(image)),
        #[cfg(feature = "dds")]
        EncodeFloat::DdsBc6h => Ok(bcn_enc::encode_bc6h(image, threads, false)),
        #[cfg(feature = "dds")]
        EncodeFloat::DdsBc6hSigned => Ok(bcn_enc::encode_bc6h(image, threads, true)),
        #[allow(unreachable_patterns, reason = "every variant is handled when its feature is on")]
        _ => Err(Error::unsupported(format.feature(), "feature not enabled")),
    })
}

#[allow(unused_variables, reason = "only some codecs read the thread count")]
/// Encoders whose format has no sample depth below 8 bits (or whose decoders return 8 bits): images of 1 to 7 bits
/// are scaled to the full 8-bit range for them; PNG then packs 1, 2 and 4-bit gray levels back into rows of that depth.
const fn scales_low_depth(how: Encode) -> bool {
    matches!(
        how,
        Encode::Png
            | Encode::PngWith { .. }
            | Encode::PngQuantized { .. }
            | Encode::PngQuantizedTo { .. }
            | Encode::PngQuantizedWith { .. }
            | Encode::PngInterlaced
            | Encode::Jxl
            | Encode::JxlLossy { .. }
            | Encode::JxlLosslessWp
            | Encode::JxlCicp { .. }
            | Encode::Jpeg { .. }
            | Encode::JpegOptimized { .. }
            | Encode::JpegTrellis { .. }
            | Encode::JpegProgressiveTrellis { .. }
            | Encode::JpegYcck { .. }
            | Encode::JpegRestart { .. }
            | Encode::JpegProgressive { .. }
            | Encode::JpegProgressiveRestart { .. }
            | Encode::JpegArithmetic { .. }
            | Encode::JpegArithmeticProgressive { .. }
            | Encode::JpegArithmeticRestart { .. }
            | Encode::JpegArithmeticConditioned { .. }
            | Encode::Webp
            | Encode::WebpFast
            | Encode::WebpLossy { .. }
            | Encode::Qoi
            | Encode::Tga
            | Encode::TgaRle
            | Encode::Gif
            | Encode::GifQuantized { .. }
            | Encode::GifQuantizedWith { .. }
            | Encode::IcoPng
            | Encode::HeifJpeg { .. }
            | Encode::HeifUncompressed
            | Encode::Avif { .. }
            | Encode::AvifWith { .. }
    )
}

#[allow(unused_variables, reason = "without codec features no encoder reads them")]
pub(crate) fn encode(image: &Image, how: Encode, threads: usize) -> Result<Vec<u8>> {
    let scaled;
    let image = if image.bits() < 8 && scales_low_depth(how) {
        scaled = crate::ops::to_8bit(image);
        &scaled
    } else {
        image
    };
    let format = how.format();
    let rgb;
    let image = if image.color() == crate::ColorType::Cmyk && format != Format::Jpeg {
        rgb = image.to_color(crate::ColorType::Rgb);
        &rgb
    } else {
        image
    };
    guard(format.feature(), || match how {
        #[cfg(feature = "jpeg")]
        Encode::Jpeg { quality, subsampling } if image.color() == crate::ColorType::Cmyk => {
            jpeg::enc_cmyk::encode_image(image, quality, false, subsampling)
        }
        #[cfg(feature = "jpeg")]
        Encode::JpegYcck { quality, subsampling } => {
            if image.color() == crate::ColorType::Cmyk {
                jpeg::enc_cmyk::encode_image(image, quality, true, subsampling)
            } else {
                jpeg::enc_cmyk::encode_image(&image.to_color(crate::ColorType::Cmyk), quality, true, subsampling)
            }
        }
        #[cfg(feature = "jpeg")]
        Encode::Jpeg { quality, subsampling } => jpeg::enc::encode(image, quality, subsampling),
        #[cfg(feature = "jpeg")]
        Encode::JpegArithmeticProgressive { quality, subsampling } => {
            jpeg::enc::encode_arithmetic_progressive(image, quality, subsampling)
        }
        #[cfg(feature = "jpeg")]
        Encode::JpegArithmetic { quality, subsampling } => jpeg::enc::encode_arithmetic(image, quality, subsampling),
        #[cfg(feature = "jpeg")]
        Encode::JpegProgressive { quality, subsampling } => jpeg::enc::encode_progressive(image, quality, subsampling),
        #[cfg(feature = "jpeg")]
        Encode::JpegRestart {
            quality,
            subsampling,
            interval,
            optimize,
        } => jpeg::enc::encode_restart_threaded(image, quality, subsampling, interval, optimize, threads),
        #[cfg(feature = "jpeg")]
        Encode::JpegProgressiveRestart {
            quality,
            subsampling,
            interval,
        } => jpeg::enc::encode_progressive_restart(image, quality, subsampling, interval),
        #[cfg(feature = "jpeg")]
        Encode::JpegArithmeticRestart {
            quality,
            subsampling,
            interval,
            progressive,
        } => jpeg::enc::encode_arithmetic_restart(image, quality, subsampling, interval, progressive),
        #[cfg(feature = "jpeg")]
        Encode::JpegArithmeticConditioned {
            quality,
            subsampling,
            dc_l,
            dc_u,
            ac_kx,
            chroma,
            progressive,
        } => jpeg::enc::encode_arithmetic_conditioned(
            image,
            quality,
            subsampling,
            dc_l,
            dc_u,
            ac_kx,
            chroma,
            progressive,
        ),
        #[cfg(feature = "jpeg")]
        Encode::Jpeg12 { quality, subsampling } => jpeg::enc12::encode(image, quality, subsampling),
        #[cfg(feature = "jpeg")]
        Encode::JpegOptimized { quality, subsampling } => jpeg::enc::encode_optimized(image, quality, subsampling),
        #[cfg(feature = "jpeg")]
        Encode::JpegTrellis { quality, subsampling } => jpeg::enc::encode_trellis(image, quality, subsampling),
        #[cfg(feature = "jpeg")]
        Encode::JpegProgressiveTrellis { quality, subsampling } => {
            jpeg::enc::encode_progressive_trellis(image, quality, subsampling)
        }
        #[cfg(feature = "jpeg-lossless")]
        Encode::JpegLossless { predictor } => jpeg_lossless::encode(image, predictor),
        #[cfg(feature = "jpeg-ls")]
        Encode::JpegLs => jpegls::encode(image, 0),
        #[cfg(feature = "jpeg-ls")]
        Encode::JpegLsNear { near } => jpegls::encode(image, near),
        #[cfg(feature = "jpeg-ls")]
        Encode::JpegLsSample { near } => jpegls::encode_sample_interleaved(image, near),
        #[cfg(feature = "jpeg-ls")]
        Encode::JpegLsRestart { near, rows } => jpegls::encode_restart(image, near, rows),
        #[cfg(feature = "jpeg-ls")]
        Encode::JpegLsHp { near, transform } => jpegls::encode_hp(image, near, transform),
        #[cfg(feature = "jpeg-ls")]
        Encode::JpegLsSeparate { near } => jpegls::encode_separate_scans(image, near),
        #[cfg(feature = "png")]
        Encode::Png => Ok(png::encode_with(
            image,
            png::Settings {
                threads,
                ..png::DEFAULT
            },
        )),
        #[cfg(feature = "png")]
        Encode::PngWith { level, filter } => Ok(png::encode_with(
            image,
            png::Settings {
                deflate: if level > 10 {
                    png::Deflate::Optimal
                } else {
                    png::Deflate::Level(level)
                },
                threads,
                filter: match filter {
                    crate::PngFilter::Adaptive => None,
                    crate::PngFilter::None => Some(0),
                    crate::PngFilter::Sub => Some(1),
                    crate::PngFilter::Up => Some(2),
                    crate::PngFilter::Average => Some(3),
                    crate::PngFilter::Paeth => Some(4),
                },
            },
        )),
        #[cfg(feature = "png")]
        Encode::PngQuantized { colors, dither } => Ok(png::encode_with(
            &quantize::reduce_colors(image, colors, dither, crate::Quantizer::MedianCut)?,
            png::Settings {
                threads,
                ..png::DEFAULT
            },
        )),
        #[cfg(feature = "png")]
        Encode::PngQuantizedWith {
            colors,
            dither,
            quantizer,
        } => Ok(png::encode_with(
            &quantize::reduce_colors(image, colors, dither, quantizer)?,
            png::Settings {
                threads,
                ..png::DEFAULT
            },
        )),
        #[cfg(feature = "png")]
        Encode::PngQuantizedTo {
            max_colors,
            max_error,
            dither,
        } => Ok(png::encode_with(
            &quantize::reduce_colors_within(image, max_colors, max_error, dither)?,
            png::Settings {
                threads,
                ..png::DEFAULT
            },
        )),
        #[cfg(feature = "png")]
        Encode::PngInterlaced => Ok(png::encode_interlaced(image, threads)),
        #[cfg(feature = "tiff")]
        Encode::Tiff => tiff::encode(image, crate::TiffCompression::Deflate, threads),
        #[cfg(feature = "tiff")]
        Encode::TiffWith { compression } => tiff::encode(image, compression, threads),
        #[cfg(feature = "tiff")]
        Encode::BigTiff { compression, tile } => tiff::encode_big(image, compression, tile.map(usize::from), threads),
        #[cfg(feature = "tiff")]
        Encode::TiffTiled { compression, tile } => tiff::encode_tiled(image, compression, usize::from(tile), threads),
        #[cfg(feature = "webp")]
        Encode::Webp => webp::encode(image, threads, false),
        #[cfg(feature = "webp")]
        Encode::WebpFast => webp::encode(image, threads, true),
        #[cfg(feature = "webp")]
        Encode::WebpLossy { quality } => webp::encode_lossy(image, quality, threads),
        #[cfg(feature = "jpeg2000")]
        Encode::Jpeg2000 { resolutions, codeblock } => j2k::encode(image, resolutions, codeblock, threads),
        #[cfg(feature = "jpeg2000")]
        Encode::Jpeg2000With {
            resolutions,
            codeblock,
            style,
            tile,
            layers,
            order,
        } => j2k::encode_with_options(image, resolutions, codeblock, style, tile, layers, order, threads),
        #[cfg(feature = "jpeg2000")]
        Encode::Jpeg2000TileParts {
            resolutions,
            codeblock,
            tile,
            layers,
            order,
            parts,
        } => j2k::encode_profile(
            image,
            resolutions,
            codeblock,
            threads,
            None,
            j2k_own::encoder::Profile {
                tile,
                layers: u32::from(layers),
                order,
                tile_parts: u32::from(parts),
                ..Default::default()
            },
        ),
        #[cfg(feature = "jpeg2000")]
        Encode::Jpeg2000Layered {
            resolutions,
            codeblock,
            tile,
            layers,
            order,
            quality,
        } => j2k::encode_profile(
            image,
            resolutions,
            codeblock,
            threads,
            quality,
            j2k_own::encoder::Profile {
                tile,
                layers: u32::from(layers),
                order,
                rd_layers: true,
                ..Default::default()
            },
        ),
        #[cfg(feature = "jpeg2000")]
        Encode::Jpeg2000TilePartsAt {
            resolutions,
            codeblock,
            tile,
            layers,
            order,
            split,
        } => j2k::encode_profile(
            image,
            resolutions,
            codeblock,
            threads,
            None,
            j2k_own::encoder::Profile {
                tile,
                layers: u32::from(layers),
                order,
                tile_split: split,
                ..Default::default()
            },
        ),
        #[cfg(feature = "jpeg2000")]
        Encode::Jpeg2000Lossy {
            quality,
            resolutions,
            codeblock,
        } => j2k::encode_quality(image, resolutions, codeblock, threads, Some(quality)),
        #[cfg(feature = "jpeg2000")]
        Encode::Jpeg2000LossyTiled {
            quality,
            resolutions,
            codeblock,
            tile,
            parts,
        } => j2k::encode_profile(
            image,
            resolutions,
            codeblock,
            threads,
            Some(quality),
            j2k_own::encoder::Profile {
                tile,
                tile_parts: u32::from(parts),
                ..Default::default()
            },
        ),
        #[cfg(feature = "jpeg2000")]
        Encode::Jpeg2000Precincts {
            resolutions,
            codeblock,
            precinct,
            tile,
            layers,
            order,
            quality,
        } => j2k::encode_profile(
            image,
            resolutions,
            codeblock,
            threads,
            quality,
            j2k_own::encoder::Profile {
                tile,
                layers: u32::from(layers),
                order,
                precinct,
                ..Default::default()
            },
        ),
        #[cfg(feature = "jpeg2000")]
        Encode::Jpeg2000Size {
            max_bytes,
            resolutions,
            codeblock,
        } => target_size::fit(max_bytes, |quality| {
            j2k::encode_quality(image, resolutions, codeblock, threads, Some(quality))
        }),
        #[cfg(feature = "htj2k")]
        Encode::Htj2kSize {
            max_bytes,
            decompositions,
        } => target_size::fit(max_bytes, |quality| {
            htj2k::encode(image, decompositions, false, Some(quality), threads)
        }),
        #[cfg(feature = "htj2k")]
        Encode::Htj2kTiled {
            decompositions,
            rpcl,
            quality,
            tile,
            parts,
        } => htj2k::encode_tiled(image, decompositions, rpcl, quality, tile, parts, threads),
        #[cfg(feature = "htj2k")]
        Encode::Htj2kPrecincts {
            decompositions,
            precinct,
            tile,
            order,
            quality,
        } => htj2k::encode_precincts(image, decompositions, precinct, tile, order, quality, threads),
        #[cfg(feature = "htj2k")]
        Encode::Htj2k { decompositions, rpcl } => htj2k::encode(image, decompositions, rpcl, None, threads),
        #[cfg(feature = "htj2k")]
        Encode::Htj2kLossy {
            quality,
            decompositions,
        } => htj2k::encode(image, decompositions, false, Some(quality), threads),
        #[cfg(feature = "htj2k")]
        Encode::Htj2kLossyRefined {
            quality,
            decompositions,
        } => htj2k::encode_refined(image, decompositions, quality, false, threads),
        #[cfg(feature = "htj2k")]
        Encode::Htj2kLossyRefinedLayers {
            quality,
            decompositions,
        } => htj2k::encode_refined(image, decompositions, quality, true, threads),
        #[cfg(feature = "jxl")]
        Encode::Jxl => jxl::encode(image, threads),
        #[cfg(feature = "jxl")]
        Encode::JxlLossy { quality } => jxl::encode_lossy(image, quality, threads),
        #[cfg(feature = "jxl")]
        Encode::JxlLosslessWp => jxl::encode_lossless_wp(image, threads),
        #[cfg(feature = "jxl")]
        Encode::JxlCicp { primaries, transfer } => jxl::encode_cicp(image, primaries, transfer, threads),
        #[cfg(feature = "rle")]
        Encode::Rle => Ok(rle::encode(image)),
        #[cfg(feature = "qoi")]
        Encode::Qoi => qoi::encode(image),
        #[cfg(feature = "pnm")]
        Encode::Pnm => Ok(pnm::encode(image)),
        #[cfg(feature = "pnm")]
        Encode::PnmAscii => Ok(pnm::encode_ascii(image)),
        #[cfg(feature = "pnm")]
        Encode::Pfm => Ok(pnm::encode_pfm_float(&crate::FloatImage::from_image(image))),
        #[cfg(feature = "gif")]
        Encode::Gif => gif::encode(image),
        #[cfg(feature = "ico")]
        Encode::Ico => ico::encode(image),
        #[cfg(feature = "ico")]
        Encode::Cur { x, y } => ico::encode_cursor(image, (x, y)),
        #[cfg(feature = "ico")]
        Encode::IcoPng => ico::encode_png(image),
        #[cfg(feature = "gif")]
        Encode::GifQuantized { dither } => gif::encode_quantized(image, dither, crate::Quantizer::MedianCut),
        #[cfg(feature = "gif")]
        Encode::GifQuantizedWith { dither, quantizer } => gif::encode_quantized(image, dither, quantizer),
        #[cfg(feature = "bmp")]
        Encode::BmpRle => bmp::encode_rle8(image),
        #[cfg(feature = "bmp")]
        Encode::BmpPalette => bmp::encode_palette(image),
        #[cfg(feature = "tga")]
        Encode::TgaRle => tga::encode_rle(image),
        #[cfg(feature = "tga")]
        Encode::TgaPalette { rle } => tga::encode_palette(image, rle),
        #[cfg(feature = "heif")]
        Encode::HeifJpeg { quality, subsampling } => heif::encode::encode(image, quality, subsampling),
        #[cfg(feature = "heif")]
        Encode::HeifUncompressed => Ok(heif::encode::encode_uncompressed(image)),
        #[cfg(feature = "avif-encode")]
        Encode::Avif { .. } | Encode::AvifWith { .. } => avif::enc::encode(image, how, threads),
        #[cfg(feature = "raw")]
        Encode::Dng => dng::encode(image),
        #[cfg(feature = "psd")]
        Encode::Psd => psd::encode(image),
        #[cfg(feature = "hdr")]
        Encode::Hdr => Ok(hdr::encode(image)),
        #[cfg(feature = "exr")]
        Encode::Exr => exr::encode(image),
        #[cfg(feature = "icns")]
        Encode::Icns => icns::encode(image),
        #[cfg(feature = "dpx")]
        Encode::Dpx => dpx::encode(image),
        #[cfg(feature = "dds")]
        Encode::Dds => dds::encode(image),
        #[cfg(feature = "dds")]
        Encode::DdsMips => dds::encode_mips(image),
        #[cfg(feature = "dds")]
        Encode::DdsBlock { format } => bcn_enc::encode(image, format, threads),
        #[cfg(feature = "bmp")]
        Encode::Bmp => bmp::encode(image),
        #[cfg(feature = "tga")]
        Encode::Tga => tga::encode(image),
        #[allow(unreachable_patterns)]
        _ => disabled(format, "encoding"),
    })
}

/// The size and layout from the headers, when the format allows it without decoding the picture (`None` otherwise). A JPEG has the components of the file here, four for CMYK.
pub(crate) fn header_info(format: Format, bytes: &[u8]) -> Option<Result<Info>> {
    if matches!(format, Format::Jpeg | Format::JpegLossless | Format::JpegLs) {
        return Some(jpeg_family_info(format, bytes));
    }
    #[cfg(feature = "png")]
    if format == Format::Png {
        return Some(guard("png", || png::info(bytes)));
    }
    #[cfg(feature = "tiff")]
    if format == Format::Tiff
        && let Some(info) = tiff::info(bytes)
    {
        return Some(Ok(info));
    }
    #[cfg(feature = "webp")]
    if format == Format::Webp
        && let Some(info) = webp::info(bytes)
    {
        return Some(Ok(info));
    }
    #[cfg(feature = "gif")]
    if format == Format::Gif
        && let Some(info) = gif::info(bytes)
    {
        return Some(Ok(info));
    }
    #[cfg(feature = "bmp")]
    if format == Format::Bmp
        && let Some(info) = bmp::info(bytes)
    {
        return Some(Ok(info));
    }
    #[cfg(feature = "qoi")]
    if format == Format::Qoi
        && let Some(info) = qoi::info(bytes)
    {
        return Some(Ok(info));
    }
    #[cfg(feature = "pnm")]
    if format == Format::Pnm {
        return Some(guard("pnm", || pnm::info(bytes)));
    }
    #[cfg(feature = "tga")]
    if format == Format::Tga {
        return Some(guard("tga", || tga::info(bytes)));
    }
    #[cfg(feature = "hdr")]
    if format == Format::Hdr {
        return Some(guard("hdr", || hdr::info(bytes)));
    }
    #[cfg(feature = "dpx")]
    if format == Format::Dpx {
        return Some(guard("dpx", || dpx::info(bytes)));
    }
    #[cfg(feature = "exr")]
    if format == Format::Exr {
        return Some(guard("exr", || exr::info(bytes)));
    }
    #[cfg(feature = "psd")]
    if format == Format::Psd
        && let Some(info) = psd::info(bytes)
    {
        return Some(Ok(info));
    }
    #[cfg(feature = "dds")]
    if format == Format::Dds
        && let Some(info) = dds::info(bytes)
    {
        return Some(Ok(info));
    }
    #[cfg(feature = "jpeg2000")]
    if matches!(format, Format::Jpeg2000 | Format::Htj2k)
        && let Some(info) = j2k_own::decoder::info(format, bytes)
    {
        return Some(Ok(info));
    }
    #[cfg(feature = "jxl")]
    if format == Format::Jxl
        && let Some(info) = jxl_dec::still::info(bytes)
    {
        return Some(Ok(info));
    }
    #[cfg(feature = "avif")]
    if format == Format::Avif
        && let Some(info) = avif::adapter::info(bytes)
    {
        return Some(Ok(info));
    }
    #[cfg(feature = "heif")]
    if format == Format::Heif
        && let Some(info) = heif::adapter::info(bytes)
    {
        return Some(Ok(info));
    }
    #[cfg(feature = "svg")]
    if format == Format::Svg {
        return Some(
            guard("svg", || svg::info(bytes, &DecodeOptions::default())).map(|(width, height)| Info {
                format,
                width,
                height,
                bits: 8,
                channels: 4,
            }),
        );
    }
    None
}

pub(crate) fn info(format: Format, bytes: &[u8]) -> Result<Info> {
    if let Some(info) = header_info(format, bytes) {
        return info.map(|info| Info {
            // CMYK and YCCK files decode to RGB
            channels: if format == Format::Jpeg && info.channels == crate::ColorType::Cmyk.channels() {
                crate::ColorType::Rgb.channels()
            } else {
                info.channels
            },
            ..info
        });
    }
    let options = DecodeOptions {
        scale: Scale::Full,
        limits: Limits::default(),
        threads: 0,
        partial: false,
        ..Default::default()
    };
    let (image, _) = decode(format, bytes, &options)?;
    Ok(Info {
        format,
        width: image.width(),
        height: image.height(),
        bits: image.bits(),
        channels: image.channels(),
    })
}

/// The `SOFn` segment of any JPEG family stream: precision, height, width, components.
pub(crate) fn jpeg_family_info(format: Format, bytes: &[u8]) -> Result<Info> {
    let mut at = 2;
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xFF {
            break;
        }
        let marker = bytes[at + 1];
        if marker == 0xFF {
            at += 1;
            continue;
        }
        let len = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        let is_sof = matches!(marker, 0xC0..=0xCF | 0xDE | 0xF7) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if is_sof {
            let s = bytes
                .get(at + 4..at + 10)
                .ok_or_else(|| Error::corrupt("jpeg", "short SOF"))?;
            let (mut height, mut width) = (
                u32::from(u16::from_be_bytes([s[1], s[2]])),
                u32::from(u16::from_be_bytes([s[3], s[4]])),
            );
            if format == Format::JpegLs
                && (height == 0 || width == 0)
                && let Some((h, w)) = jpegls_oversize_dimensions(bytes, at + 2 + len)
            {
                (height, width) = (h, w);
            }
            return Ok(Info {
                format,
                bits: s[0],
                height,
                width,
                channels: usize::from(s[5]),
            });
        }
        at += 2 + len;
    }
    Err(Error::corrupt("jpeg", "no SOF segment"))
}

/// Height and width of a JPEG-LS oversize image dimension segment (LSE type 4) among the segments from `at` on.
fn jpegls_oversize_dimensions(bytes: &[u8], mut at: usize) -> Option<(u32, u32)> {
    while let Some(&[0xFF, marker, a, b]) = bytes.get(at..at + 4) {
        let len = usize::from(u16::from_be_bytes([a, b]));
        if marker == 0xDA {
            return None;
        }
        if marker == 0xF8 && bytes.get(at + 4) == Some(&4) {
            let wxy = usize::from(*bytes.get(at + 5)?);
            let field = |i: usize| {
                let b = bytes.get(at + 6 + i * wxy..at + 6 + (i + 1) * wxy)?;
                u32::try_from(b.iter().fold(0_u64, |v, &x| (v << 8) | u64::from(x))).ok()
            };
            return (2..=4).contains(&wxy).then(|| Some((field(0)?, field(1)?))).flatten();
        }
        at += 2 + len;
    }
    None
}

/// The damage kind of a failed zlib stream: a cut stream is truncated, a wrong Adler-32 is a checksum failure.
#[cfg(any(feature = "png", feature = "psd", feature = "tiff", feature = "exr"))]
pub(crate) fn zlib_error_kind(status: miniz_oxide::inflate::TINFLStatus) -> crate::ErrorKind {
    use miniz_oxide::inflate::TINFLStatus;
    match status {
        TINFLStatus::FailedCannotMakeProgress | TINFLStatus::NeedsMoreInput => crate::ErrorKind::Truncated,
        TINFLStatus::Adler32Mismatch => crate::ErrorKind::BadChecksum,
        _ => crate::ErrorKind::Corrupt,
    }
}

/// `decompress_to_vec_zlib_with_limit` through `fdeflate` into a buffer of the expected size; `miniz_oxide` handles what it rejects (and gives the partial output of damaged streams).
#[cfg(any(feature = "png", feature = "tiff", feature = "exr"))]
pub(crate) fn inflate_zlib_with_limit(
    data: &[u8],
    expected: usize,
) -> core::result::Result<Vec<u8>, miniz_oxide::inflate::DecompressError> {
    let mut out = vec![0u8; expected];
    let mut decoder = crate::fdeflate::Decompressor::new();
    let (mut consumed, mut produced) = (0, 0);
    while !decoder.is_done() && produced < expected {
        match decoder.read(&data[consumed..], &mut out, produced, true) {
            Ok((used, made)) if used > 0 || made > 0 => {
                consumed += used;
                produced += made;
            }
            _ => break,
        }
    }
    if decoder.is_done() {
        out.truncate(produced);
        return Ok(out);
    }
    inflate_zlib_exact(data, expected)
}

/// The `miniz_oxide` decompression into a buffer of `expected` bytes; unlike `decompress_to_vec_zlib_with_limit` the output of a damaged stream ends where the data did instead of being padded with zeros.
#[cfg(any(feature = "png", feature = "tiff", feature = "exr"))]
fn inflate_zlib_exact(
    data: &[u8],
    expected: usize,
) -> core::result::Result<Vec<u8>, miniz_oxide::inflate::DecompressError> {
    use miniz_oxide::inflate::{
        DecompressError, TINFLStatus,
        core::{DecompressorOxide, decompress, inflate_flags},
    };
    let mut out = vec![0u8; expected];
    let mut state = DecompressorOxide::new();
    let flags = inflate_flags::TINFL_FLAG_PARSE_ZLIB_HEADER | inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
    let (status, _, written) = decompress(&mut state, data, &mut out, 0, flags);
    out.truncate(written);
    match status {
        TINFLStatus::Done => Ok(out),
        status => Err(DecompressError { status, output: out }),
    }
}
