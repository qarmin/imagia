//! One module per format family, each behind its own feature.
//!
//! Only `heif`, `avif` and `jpeg` are public: `heif` and `avif` are the pipeline API for callers that need items, grids,
//! the YUV planes or their own AV1/HEVC backend (`Container`, `Decoder`, `CodecBackend`, `Av1Backend`, the `decode_*`
//! and `*_info` functions and the decoding hooks); that surface follows semver once the crate is 1.0, the types in
//! `heif::container` and `heif::hevc` are implementation detail that happens to be reachable and may change in any
//! release. Everything else in this module is private: use `decode`, `Decode`, `Encode` and `encode_frames`.

#[cfg(feature = "artstudio")]
mod artstudio;
#[cfg(any(feature = "astc", feature = "ktx"))]
mod astc;
#[cfg(feature = "avif")]
pub mod avif;
#[cfg(feature = "avs")]
mod avs;
#[cfg(any(feature = "dds", feature = "ktx"))]
mod bcn;
#[cfg(feature = "dds")]
mod bcn_enc;
#[cfg(feature = "dds")]
mod bcn_enc_alpha;
#[cfg(feature = "dds")]
mod bcn_enc_bc6h;
#[cfg(feature = "dds")]
mod bcn_enc_subsets;
#[cfg(feature = "biorad")]
mod biorad;
#[cfg(feature = "bmp")]
mod bmp;
#[cfg(any(feature = "miff", feature = "nrrd"))]
mod bzip2;
#[cfg(feature = "cineon")]
mod cineon;
#[cfg(feature = "cut")]
mod cut;
#[cfg(feature = "dds")]
mod dds;
#[cfg(feature = "degas")]
mod degas;
#[cfg(feature = "raw")]
mod dng;
#[cfg(feature = "doodle")]
mod doodle;
#[cfg(feature = "dpx")]
mod dpx;
#[cfg(any(feature = "pkm", feature = "ktx"))]
mod etc;
#[cfg(feature = "exr")]
mod exr;
#[cfg(feature = "farbfeld")]
mod farbfeld;
#[cfg(feature = "fits")]
mod fits;
#[cfg(feature = "fli")]
mod fli;
#[cfg(feature = "gem")]
mod gem;
#[cfg(feature = "gif")]
mod gif;
#[cfg(feature = "gif")]
mod gif_placed;
#[cfg(feature = "gimpbrush")]
mod gimpbrush;
#[cfg(feature = "gimppat")]
mod gimppat;
#[cfg(feature = "hdr")]
mod hdr;
#[cfg(any(feature = "heif", feature = "avif"))]
pub mod heif;
#[cfg(feature = "hrz")]
mod hrz;
#[cfg(feature = "htj2k")]
pub(crate) mod htj2k;
#[cfg(feature = "icns")]
mod icns;
#[cfg(feature = "ico")]
mod ico;
#[cfg(feature = "ilbm")]
mod ilbm;
#[cfg(feature = "jpeg2000")]
pub(crate) mod j2k;
#[cfg(feature = "jpeg2000")]
#[allow(dead_code, reason = "building blocks of the own JPEG 2000 port, not wired in yet")]
pub(crate) mod j2k_own;
#[cfg(feature = "jpeg")]
pub mod jpeg;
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
#[cfg(feature = "koala")]
mod koala;
#[cfg(feature = "ktx")]
mod ktx;
#[cfg(any(feature = "miff", feature = "tiff"))]
mod lzma;
#[cfg(feature = "macpaint")]
mod macpaint;
#[cfg(feature = "mat")]
mod mat;
#[cfg(feature = "miff")]
mod miff;
#[cfg(feature = "msp")]
mod msp;
#[cfg(feature = "msx")]
mod msx;
#[cfg(feature = "mtv")]
mod mtv;
#[cfg(feature = "neochrome")]
mod neochrome;
#[cfg(any(feature = "gif", feature = "png"))]
mod neuquant;
#[cfg(feature = "nrrd")]
mod nrrd;
#[cfg(feature = "otb")]
mod otb;
#[cfg(any(
    feature = "bmp",
    feature = "tga",
    feature = "gem",
    feature = "pcx",
    feature = "tim",
    feature = "degas",
    feature = "neochrome"
))]
mod palette;
#[cfg(feature = "palm")]
mod palm;
#[cfg(feature = "pcx")]
mod pcx;
#[cfg(feature = "pgx")]
mod pgx;
#[cfg(feature = "pix")]
mod pix;
#[cfg(feature = "pkm")]
mod pkm;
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
#[cfg(feature = "rla")]
mod rla;
#[cfg(feature = "rle")]
pub(crate) mod rle;
#[cfg(feature = "scr")]
mod scr;
#[cfg(feature = "sgi")]
mod sgi;
#[cfg(feature = "sixel")]
mod sixel;
#[cfg(feature = "softimage")]
mod softimage;
pub(crate) mod strict;
#[cfg(feature = "sun")]
mod sun;
#[cfg(feature = "ktx")]
mod texture;
#[cfg(feature = "tga")]
mod tga;
#[cfg(feature = "tiff")]
mod tiff;
#[cfg(feature = "tim")]
mod tim;
#[cfg(feature = "utahrle")]
mod utahrle;
#[cfg(feature = "viff")]
mod viff;
#[cfg(feature = "webp")]
mod vp8l;
#[cfg(feature = "webp")]
mod vp8l_enc;
#[cfg(feature = "vtf")]
mod vtf;
#[cfg(feature = "wbmp")]
mod wbmp;
#[cfg(feature = "webp")]
mod webp;
#[cfg(feature = "webp")]
mod webp_placed;
#[cfg(feature = "xcursor")]
mod xcursor;
#[cfg(any(feature = "tiff", feature = "ktx"))]
mod zstd;
#[cfg(feature = "webp")]
#[rustfmt::skip]
mod webp_lossy;
#[cfg(any(feature = "nrrd", feature = "svg"))]
mod gzip;
#[cfg(feature = "svg")]
mod svg;
#[cfg(feature = "svg")]
pub(crate) use svg::Metrics as SvgMetrics;
#[cfg(feature = "svg")]
pub use svg::SvgFonts;
#[cfg(feature = "svg")]
pub(crate) use svg::resources::intern as intern_svg_dir;
#[cfg(feature = "xbm")]
mod xbm;
#[cfg(feature = "xpm")]
mod xpm;
#[cfg(feature = "xwd")]
mod xwd;

/// MacPaint has no signature either; without the codec nothing is recognised.
pub(crate) fn looks_like_macpaint(bytes: &[u8]) -> bool {
    #[cfg(feature = "macpaint")]
    return macpaint::looks_like_macpaint(bytes);
    #[cfg(not(feature = "macpaint"))]
    return {
        let _ = bytes;
        false
    };
}

/// Bio-Rad PIC is recognised by a file id inside the header, so detection asks the codec when it is compiled in.
pub(crate) fn looks_like_biorad(bytes: &[u8]) -> bool {
    #[cfg(feature = "biorad")]
    return biorad::looks_like_biorad(bytes);
    #[cfg(not(feature = "biorad"))]
    return {
        let _ = bytes;
        false
    };
}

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

#[cfg(feature = "xcursor")]
pub(crate) fn xcursor_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::Frame>> {
    guard("xcursor", || xcursor::decode_frames(bytes, options))
}

#[cfg(feature = "xcursor")]
pub(crate) fn xcursor_encode_frames(frames: &[crate::Frame]) -> Result<Vec<u8>> {
    guard("xcursor", || xcursor::encode_frames(frames))
}

#[cfg(feature = "pcx")]
pub(crate) fn dcx_pages(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<Image>> {
    guard("pcx", || pcx::decode_dcx_pages(bytes, options))
}

#[cfg(feature = "ico")]
pub(crate) fn ico_encode_images(images: &[&Image], png: bool) -> Result<Vec<u8>> {
    guard("ico", || ico::encode_images(images, png))
}

#[cfg(feature = "pcx")]
pub(crate) fn dcx_encode_pages(images: &[&Image]) -> Result<Vec<u8>> {
    guard("pcx", || pcx::encode_dcx(images))
}

#[cfg(feature = "ktx")]
pub(crate) fn ktx_pages(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<Image>> {
    guard("ktx", || ktx::decode_pages(bytes, options))
}

#[cfg(feature = "ktx")]
pub(crate) fn ktx_pages_float(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::FloatImage>> {
    guard("ktx", || ktx::decode_pages_float(bytes, options))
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

#[cfg(feature = "avif")]
pub(crate) fn avif_frames(bytes: &[u8], options: &DecodeOptions) -> Result<Vec<crate::Frame>> {
    guard("avif", || avif::adapter::decode_frames(bytes, options))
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

#[cfg(feature = "jxl")]
pub(crate) fn jxl_encode_frames(frames: &[crate::Frame], loops: u16) -> Result<Vec<u8>> {
    guard("jxl", || jxl::encode_frames(frames, loops))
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
            Format::Png => full(png::decode(bytes, options)),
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
            #[cfg(feature = "farbfeld")]
            Format::Farbfeld => full(farbfeld::decode(bytes, options)),
            #[cfg(feature = "pnm")]
            Format::Pnm => full(pnm::decode(bytes, options)),
            #[cfg(feature = "gif")]
            Format::Gif => full(gif::decode(bytes, options)),
            #[cfg(feature = "ico")]
            Format::Ico => full(ico::decode(bytes, options)),
            #[cfg(feature = "pcx")]
            Format::Pcx => full(pcx::decode(bytes, options)),
            #[cfg(feature = "pcx")]
            Format::Dcx => full(pcx::decode_dcx(bytes, options)),
            #[cfg(feature = "mtv")]
            Format::Mtv => full(mtv::decode(bytes, options)),
            #[cfg(feature = "mat")]
            Format::Mat => full(mat::decode(bytes, options)),
            #[cfg(feature = "otb")]
            Format::Otb => full(otb::decode(bytes, options)),
            #[cfg(feature = "cut")]
            Format::Cut => full(cut::decode(bytes, options)),
            #[cfg(feature = "softimage")]
            Format::Softimage => full(softimage::decode(bytes, options)),
            #[cfg(feature = "rla")]
            Format::Rla => full(rla::decode(bytes, options)),
            #[cfg(feature = "msp")]
            Format::Msp => full(msp::decode(bytes, options)),
            #[cfg(feature = "ktx")]
            Format::Ktx => full(ktx::decode(bytes, options)),
            #[cfg(feature = "vtf")]
            Format::Vtf => full(vtf::decode(bytes, options)),
            #[cfg(feature = "gimppat")]
            Format::GimpPat => full(gimppat::decode(bytes, options)),
            #[cfg(feature = "gimpbrush")]
            Format::GimpBrush => full(gimpbrush::decode(bytes, options)),
            #[cfg(feature = "pkm")]
            Format::Pkm => full(pkm::decode(bytes, options)),
            #[cfg(feature = "astc")]
            Format::Astc => full(astc::decode(bytes, options)),
            #[cfg(feature = "fli")]
            Format::Fli => full(fli::decode(bytes, options)),
            #[cfg(feature = "nrrd")]
            Format::Nrrd => full(nrrd::decode(bytes, options)),
            #[cfg(feature = "biorad")]
            Format::Biorad => full(biorad::decode(bytes, options)),
            #[cfg(feature = "xcursor")]
            Format::Xcursor => full(xcursor::decode(bytes, options)),
            #[cfg(feature = "utahrle")]
            Format::UtahRle => full(utahrle::decode(bytes, options)),
            #[cfg(feature = "ilbm")]
            Format::Ilbm => full(ilbm::decode(bytes, options)),
            #[cfg(feature = "tim")]
            Format::Tim => full(tim::decode(bytes, options)),
            #[cfg(feature = "scr")]
            Format::Scr => full(scr::decode(bytes, options)),
            #[cfg(feature = "koala")]
            Format::Koala => full(koala::decode(bytes, options)),
            #[cfg(feature = "artstudio")]
            Format::ArtStudio => full(artstudio::decode(bytes, options)),
            #[cfg(feature = "doodle")]
            Format::Doodle => full(doodle::decode(bytes, options)),
            #[cfg(feature = "msx")]
            Format::Msx => full(msx::decode(bytes, options)),
            #[cfg(feature = "macpaint")]
            Format::MacPaint => full(macpaint::decode(bytes, options)),
            #[cfg(feature = "gem")]
            Format::Gem => full(gem::decode(bytes, options)),
            #[cfg(feature = "degas")]
            Format::Degas => full(degas::decode(bytes, options)),
            #[cfg(feature = "neochrome")]
            Format::Neochrome => full(neochrome::decode(bytes, options)),
            #[cfg(feature = "sixel")]
            Format::Sixel => full(sixel::decode(bytes, options)),
            #[cfg(feature = "pix")]
            Format::Pix => full(pix::decode(bytes, options)),
            #[cfg(feature = "palm")]
            Format::Palm => full(palm::decode(bytes, options)),
            #[cfg(feature = "hrz")]
            Format::Hrz => full(hrz::decode(bytes, options)),
            #[cfg(feature = "viff")]
            Format::Viff => full(viff::decode(bytes, options)),
            #[cfg(feature = "sgi")]
            Format::Sgi => full(sgi::decode(bytes, options)),
            #[cfg(feature = "sun")]
            Format::Sun => full(sun::decode(bytes, options)),
            #[cfg(feature = "wbmp")]
            Format::Wbmp => full(wbmp::decode(bytes, options)),
            #[cfg(feature = "xbm")]
            Format::Xbm => full(xbm::decode(bytes, options)),
            #[cfg(feature = "svg")]
            Format::Svg => svg::decode(bytes, options).map(|image| (image, true)),
            #[cfg(feature = "exr")]
            Format::Exr => full(exr::decode(bytes, options)),
            #[cfg(feature = "hdr")]
            Format::Hdr => full(hdr::decode(bytes, options)),
            #[cfg(feature = "xpm")]
            Format::Xpm => full(xpm::decode(bytes, options)),
            #[cfg(feature = "icns")]
            Format::Icns => full(icns::decode(bytes, options)),
            #[cfg(feature = "pgx")]
            Format::Pgx => full(pgx::decode(bytes, options)),
            #[cfg(feature = "miff")]
            Format::Miff => full(miff::decode(bytes, options)),
            #[cfg(feature = "xwd")]
            Format::Xwd => full(xwd::decode(bytes, options)),
            #[cfg(feature = "fits")]
            Format::Fits => full(fits::decode(bytes, options)),
            #[cfg(feature = "dpx")]
            Format::Dpx => full(dpx::decode(bytes, options)),
            #[cfg(feature = "cineon")]
            Format::Cineon => full(cineon::decode(bytes, options)),
            #[cfg(feature = "dds")]
            Format::Dds => full(dds::decode(bytes, options)),
            #[cfg(feature = "psd")]
            Format::Psd => full(psd::decode(bytes, options)),
            #[cfg(feature = "avs")]
            Format::Avs => full(avs::decode(bytes, options)),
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
pub(crate) fn decode_float(format: Format, bytes: &[u8], options: &DecodeOptions) -> Result<crate::FloatImage> {
    let codec = format.feature();
    guard(codec, || match format {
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
        #[cfg(feature = "fits")]
        Format::Fits => fits::decode_float(bytes, options),
        #[cfg(feature = "nrrd")]
        Format::Nrrd => nrrd::decode_float(bytes, options),
        #[cfg(feature = "rla")]
        Format::Rla => rla::decode_float(bytes, options),
        #[cfg(feature = "psd")]
        Format::Psd => psd::decode_float(bytes, options),
        #[cfg(feature = "ktx")]
        Format::Ktx => ktx::decode_float(bytes, options),
        #[cfg(feature = "astc")]
        Format::Astc => astc::decode_float(bytes, options),
        #[cfg(feature = "jxl")]
        Format::Jxl => jxl::decode_float(bytes, options),
        _ => decode(format, bytes, options).map(|(image, _)| crate::FloatImage::from_image(&image)),
    })
}

#[allow(unused_variables, reason = "unused when no float encoder is enabled")]
pub(crate) fn encode_float(image: &crate::FloatImage, how: crate::EncodeFloat, threads: usize) -> Result<Vec<u8>> {
    use crate::EncodeFloat;
    let format = match how {
        EncodeFloat::Exr { .. } | EncodeFloat::ExrWith { .. } | EncodeFloat::ExrTiled { .. } => Format::Exr,
        EncodeFloat::Hdr => Format::Hdr,
        EncodeFloat::Pfm => Format::Pnm,
        EncodeFloat::Fits => Format::Fits,
        EncodeFloat::Tiff => Format::Tiff,
        EncodeFloat::DdsBc6h | EncodeFloat::DdsBc6hSigned => Format::Dds,
        EncodeFloat::Ktx2 { .. }
        | EncodeFloat::Ktx2Zstd { .. }
        | EncodeFloat::Ktx2Mips { .. }
        | EncodeFloat::Ktx2ZstdMips { .. }
        | EncodeFloat::Ktx2Bc6h { .. } => Format::Ktx,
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
        #[cfg(feature = "fits")]
        EncodeFloat::Fits => Ok(fits::encode_float(image)),
        #[cfg(feature = "tiff")]
        EncodeFloat::Tiff => Ok(tiff::encode_float(image)),
        #[cfg(feature = "dds")]
        EncodeFloat::DdsBc6h => Ok(bcn_enc::encode_bc6h(image, threads, false)),
        #[cfg(feature = "dds")]
        EncodeFloat::DdsBc6hSigned => Ok(bcn_enc::encode_bc6h(image, threads, true)),
        #[cfg(feature = "ktx")]
        EncodeFloat::Ktx2 { half, zlib } => ktx::encode2_float(image, half, ktx::Supercompression::zlib(zlib), false),
        #[cfg(feature = "ktx")]
        EncodeFloat::Ktx2Zstd { half } => ktx::encode2_float(image, half, ktx::Supercompression::Zstd, false),
        #[cfg(feature = "ktx")]
        EncodeFloat::Ktx2Mips { half, zlib } => {
            ktx::encode2_float(image, half, ktx::Supercompression::zlib(zlib), true)
        }
        #[cfg(feature = "ktx")]
        EncodeFloat::Ktx2ZstdMips { half } => ktx::encode2_float(image, half, ktx::Supercompression::Zstd, true),
        #[cfg(feature = "ktx")]
        EncodeFloat::Ktx2Bc6h { signed, zlib, mips } => {
            ktx::encode2_bc6h(image, signed, ktx::Supercompression::zlib(zlib), mips, threads)
        }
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
            | Encode::JxlCicp { .. }
            | Encode::Jpeg { .. }
            | Encode::JpegOptimized { .. }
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
            | Encode::HeifJpeg { .. }
            | Encode::HeifUncompressed
            | Encode::Avif { .. }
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
    guard(format.feature(), || match how {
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
                deflate: png::Deflate::Level(level.min(10)),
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
        #[cfg(feature = "htj2k")]
        Encode::Htj2kTiled {
            decompositions,
            rpcl,
            quality,
            tile,
            parts,
        } => htj2k::encode_tiled(image, decompositions, rpcl, quality, tile, parts, threads),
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
        } => htj2k::encode_refined(image, decompositions, quality, threads),
        #[cfg(feature = "jxl")]
        Encode::Jxl => jxl::encode(image, threads),
        #[cfg(feature = "jxl")]
        Encode::JxlLossy { quality } => jxl::encode_lossy(image, quality),
        #[cfg(feature = "jxl")]
        Encode::JxlCicp { primaries, transfer } => jxl::encode_cicp(image, primaries, transfer, threads),
        #[cfg(feature = "rle")]
        Encode::Rle => Ok(rle::encode(image)),
        #[cfg(feature = "qoi")]
        Encode::Qoi => qoi::encode(image),
        #[cfg(feature = "farbfeld")]
        Encode::Farbfeld => Ok(farbfeld::encode(image)),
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
        #[cfg(feature = "pcx")]
        Encode::Pcx => pcx::encode(image),
        #[cfg(feature = "pcx")]
        Encode::Dcx => pcx::encode_dcx(&[image]),
        #[cfg(feature = "mtv")]
        Encode::Mtv => mtv::encode(image),
        #[cfg(feature = "mat")]
        Encode::Mat => mat::encode(image),
        #[cfg(feature = "otb")]
        Encode::Otb => otb::encode(image),
        #[cfg(feature = "cut")]
        Encode::Cut => cut::encode(image),
        #[cfg(feature = "softimage")]
        Encode::Softimage => softimage::encode(image),
        #[cfg(feature = "rla")]
        Encode::Rla => rla::encode(image),
        #[cfg(feature = "msp")]
        Encode::Msp => msp::encode(image),
        #[cfg(feature = "ktx")]
        Encode::Ktx => ktx::encode(image),
        #[cfg(feature = "ktx")]
        Encode::Ktx2 => ktx::encode2(image, ktx::Supercompression::None, false),
        #[cfg(feature = "ktx")]
        Encode::Ktx2Zlib => ktx::encode2(image, ktx::Supercompression::Zlib, false),
        #[cfg(feature = "ktx")]
        Encode::Ktx2Zstd => ktx::encode2(image, ktx::Supercompression::Zstd, false),
        #[cfg(feature = "ktx")]
        Encode::Ktx2Block {
            format,
            zlib,
            mips,
            srgb,
        } => ktx::encode2_blocks(image, format, srgb, ktx::Supercompression::zlib(zlib), mips, threads),
        #[cfg(feature = "ktx")]
        Encode::Ktx2BlockZstd { format, mips, srgb } => {
            ktx::encode2_blocks(image, format, srgb, ktx::Supercompression::Zstd, mips, threads)
        }
        #[cfg(feature = "ktx")]
        Encode::Ktx2Etc1 {
            zlib,
            mips,
            alpha,
            srgb,
        } => ktx::encode2_etc1(image, alpha, srgb, ktx::Supercompression::zlib(zlib), mips),
        #[cfg(feature = "ktx")]
        Encode::Ktx2Etc2A1 { zlib, mips, srgb } => {
            ktx::encode2_etc2_a1(image, srgb, ktx::Supercompression::zlib(zlib), mips)
        }
        #[cfg(feature = "ktx")]
        Encode::Ktx2Eac {
            two_channels,
            signed,
            zlib,
            mips,
        } => ktx::encode2_eac(image, two_channels, signed, ktx::Supercompression::zlib(zlib), mips),
        #[cfg(feature = "ktx")]
        Encode::Ktx2Astc {
            block_width,
            block_height,
            srgb,
            zlib,
            mips,
        } => ktx::encode2_astc(
            image,
            (u32::from(block_width), u32::from(block_height)),
            srgb,
            ktx::Supercompression::zlib(zlib),
            mips,
            threads,
        ),
        #[cfg(feature = "ktx")]
        Encode::Ktx2ZstdMips => ktx::encode2(image, ktx::Supercompression::Zstd, true),
        #[cfg(feature = "ktx")]
        Encode::Ktx2Mips { zlib } => ktx::encode2(image, ktx::Supercompression::zlib(zlib), true),
        #[cfg(feature = "astc")]
        Encode::Astc {
            block_width,
            block_height,
        } => astc::enc::encode(image, u32::from(block_width), u32::from(block_height), threads),
        #[cfg(feature = "vtf")]
        Encode::Vtf => vtf::encode(image),
        #[cfg(feature = "gimppat")]
        Encode::GimpPat => gimppat::encode(image),
        #[cfg(feature = "gimpbrush")]
        Encode::GimpBrush => gimpbrush::encode(image),
        #[cfg(feature = "pkm")]
        Encode::Pkm => pkm::encode(image),
        #[cfg(feature = "fli")]
        Encode::Fli => fli::encode(image),
        #[cfg(feature = "nrrd")]
        Encode::Nrrd => nrrd::encode(image),
        #[cfg(feature = "biorad")]
        Encode::Biorad => biorad::encode(image),
        #[cfg(feature = "xcursor")]
        Encode::Xcursor => xcursor::encode(image),
        #[cfg(feature = "utahrle")]
        Encode::UtahRle => utahrle::encode(image),
        #[cfg(feature = "sun")]
        Encode::SunRle => sun::encode_rle(image),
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
        #[cfg(feature = "pcx")]
        Encode::PcxPalette => pcx::encode_palette(image),
        #[cfg(feature = "miff")]
        Encode::MiffRle => miff::encode_rle(image),
        #[cfg(feature = "miff")]
        Encode::MiffZip => miff::encode_zip(image),
        #[cfg(feature = "ilbm")]
        Encode::Ilbm => ilbm::encode(image),
        #[cfg(feature = "tim")]
        Encode::Tim => tim::encode(image),
        #[cfg(feature = "scr")]
        Encode::Scr => scr::encode(image),
        #[cfg(feature = "koala")]
        Encode::Koala => koala::encode(image),
        #[cfg(feature = "artstudio")]
        Encode::ArtStudio => artstudio::encode(image),
        #[cfg(feature = "doodle")]
        Encode::Doodle => doodle::encode(image),
        #[cfg(feature = "msx")]
        Encode::Msx => msx::encode(image),
        #[cfg(feature = "macpaint")]
        Encode::MacPaint => macpaint::encode(image),
        #[cfg(feature = "gem")]
        Encode::Gem => gem::encode(image),
        #[cfg(feature = "degas")]
        Encode::Degas => degas::encode(image, false),
        #[cfg(feature = "neochrome")]
        Encode::Neochrome => neochrome::encode(image),
        #[cfg(feature = "degas")]
        Encode::DegasPacked => degas::encode(image, true),
        #[cfg(feature = "sixel")]
        Encode::Sixel => sixel::encode(image),
        #[cfg(feature = "pix")]
        Encode::Pix => pix::encode(image),
        #[cfg(feature = "palm")]
        Encode::Palm => palm::encode(image),
        #[cfg(feature = "heif")]
        Encode::HeifJpeg { quality, subsampling } => heif::encode::encode(image, quality, subsampling),
        #[cfg(feature = "heif")]
        Encode::HeifUncompressed => Ok(heif::encode::encode_uncompressed(image)),
        #[cfg(feature = "avif-encode")]
        Encode::Avif {
            quality,
            speed,
            alpha_quality,
            bits,
        } => avif::enc::encode(
            image,
            avif::enc::Options {
                quality,
                speed,
                alpha_quality,
                bits,
                threads,
            },
        ),
        #[cfg(feature = "raw")]
        Encode::Dng => dng::encode(image),
        #[cfg(feature = "hrz")]
        Encode::Hrz => hrz::encode(image),
        #[cfg(feature = "viff")]
        Encode::Viff => viff::encode(image),
        #[cfg(feature = "psd")]
        Encode::Psd => psd::encode(image),
        #[cfg(feature = "sgi")]
        Encode::Sgi => sgi::encode(image),
        #[cfg(feature = "sun")]
        Encode::Sun => sun::encode(image),
        #[cfg(feature = "wbmp")]
        Encode::Wbmp => wbmp::encode(image),
        #[cfg(feature = "xbm")]
        Encode::Xbm => xbm::encode(image),
        #[cfg(feature = "xpm")]
        Encode::Xpm => xpm::encode(image),
        #[cfg(feature = "xwd")]
        Encode::Xwd => xwd::encode(image),
        #[cfg(feature = "miff")]
        Encode::Miff => miff::encode(image),
        #[cfg(feature = "pgx")]
        Encode::Pgx => pgx::encode(image),
        #[cfg(feature = "hdr")]
        Encode::Hdr => Ok(hdr::encode(image)),
        #[cfg(feature = "exr")]
        Encode::Exr => exr::encode(image),
        #[cfg(feature = "icns")]
        Encode::Icns => icns::encode(image),
        #[cfg(feature = "fits")]
        Encode::Fits => fits::encode(image),
        #[cfg(feature = "dpx")]
        Encode::Dpx => dpx::encode(image),
        #[cfg(feature = "cineon")]
        Encode::Cineon => cineon::encode(image),
        #[cfg(feature = "dds")]
        Encode::Dds => dds::encode(image),
        #[cfg(feature = "dds")]
        Encode::DdsMips => dds::encode_mips(image),
        #[cfg(feature = "dds")]
        Encode::DdsBlock { format } => bcn_enc::encode(image, format, threads),
        #[cfg(feature = "avs")]
        Encode::Avs => avs::encode(image),
        #[cfg(feature = "bmp")]
        Encode::Bmp => bmp::encode(image),
        #[cfg(feature = "tga")]
        Encode::Tga => tga::encode(image),
        #[allow(unreachable_patterns)]
        _ => disabled(format, "encoding"),
    })
}

pub(crate) fn info(format: Format, bytes: &[u8]) -> Result<Info> {
    if matches!(format, Format::Jpeg | Format::JpegLossless | Format::JpegLs) {
        return jpeg_family_info(format, bytes);
    }
    #[cfg(feature = "svg")]
    if format == Format::Svg {
        let (width, height) = guard("svg", || svg::info(bytes, &DecodeOptions::default()))?;
        return Ok(Info {
            format,
            width,
            height,
            bits: 8,
            channels: 4,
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

/// The SOFn segment of any JPEG family stream: precision, height, width, components.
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

/// `decompress_to_vec_zlib_with_limit` through `fdeflate` into a buffer of the expected size; `miniz_oxide` handles what it rejects (and gives the partial output of damaged streams).
#[cfg(any(feature = "png", feature = "tiff", feature = "exr"))]
pub(crate) fn inflate_zlib_with_limit(
    data: &[u8],
    expected: usize,
) -> std::result::Result<Vec<u8>, miniz_oxide::inflate::DecompressError> {
    let mut out = vec![0u8; expected];
    let mut decoder = fdeflate::Decompressor::new();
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
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(data, expected)
}
