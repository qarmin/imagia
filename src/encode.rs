use crate::{Format, Image, Result, codecs, prelude::*};

/// Where [`Encode::Jpeg2000TilePartsAt`] ends a tile-part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TilePartSplit {
    /// The packets are divided evenly (the `parts` of [`Encode::Jpeg2000TileParts`]).
    #[default]
    Even,
    /// A new tile-part starts at every change of resolution in progression order (a resolution is one run with RLCP, RPCL, PCRL and CPRL only when the order keeps it together), so a decoder can stop after the low resolutions.
    Resolution,
    /// A new tile-part starts at every change of quality layer in progression order.
    Layer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Subsampling {
    S444,
    S422,
    #[default]
    S420,
}

/// What `Encode::AvifWith` does with the colour of transparent pixels. Opaque pictures are coded the same way in all modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AvifAlpha {
    /// Colours are coded as they are, also where the picture is fully transparent.
    #[default]
    Straight,
    /// The colour of fully transparent pixels is replaced by a smooth continuation of the visible ones: smaller files,
    /// the same visible picture.
    Cleaned,
    /// Colours are multiplied by alpha and the file says so (`prem` item reference); readers divide them again, which
    /// loses precision where alpha is low.
    Premultiplied,
}

/// Strip compression of the TIFF encoder; LZW, Deflate and Zstd use the horizontal predictor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TiffCompression {
    None,
    Lzw,
    PackBits,
    #[default]
    Deflate,
    /// Zstandard (compression 50000), predictor 2 like Deflate.
    Zstd,
    /// CCITT Group 4 for 1-bit gray images (strips only, photometric `WhiteIsZero`).
    CcittG4,
}

/// Row filter of the PNG encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PngFilter {
    /// The filter with the smallest sum of absolute residuals, chosen per row.
    #[default]
    Adaptive,
    None,
    Sub,
    Up,
    Average,
    Paeth,
}

/// How a palette is chosen for lossy palette encoders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quantizer {
    /// Median cut over the distinct colours: fast and exact for images with few colours.
    #[default]
    MedianCut,
    /// `NeuQuant` neural network trained on every `sample_factor`-th pixel (1 to 30; 1 is the best and slowest): smoother palettes for photos.
    NeuQuant { sample_factor: u8 },
}

/// Block compression of a DDS file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockFormat {
    /// BC1 / DXT1: RGB, or RGB with one-bit alpha.
    Bc1,
    /// BC2 / DXT3: RGB with 4-bit explicit alpha.
    Bc2,
    /// BC3 / DXT5: RGB with an interpolated alpha block.
    Bc3,
    /// BC4: one channel (the first).
    Bc4,
    /// BC5: two channels (the first two).
    Bc5,
    /// BC7 (DX10 header), written in mode 6 only: one subset, RGBA endpoints of 7 bits plus a shared p-bit, 4-bit indices.
    Bc7,
}

/// What `Image::encode_with` adds to the encoded file.
#[derive(Debug, Clone, Default)]
pub struct EncodeOptions {
    pub metadata: Option<crate::Metadata>,
}

/// What to encode to; every variant names its format, never the library behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encode {
    Jpeg {
        quality: u8,
        subsampling: Subsampling,
    },
    /// Like `Jpeg` with per-image optimal Huffman tables (two passes, smaller file, same pixels).
    JpegOptimized {
        quality: u8,
        subsampling: Subsampling,
    },
    /// Like `JpegOptimized` with rate distortion optimised quantisation (levels that cost many bits for little error
    /// are lowered or dropped): about 5 to 10 percent smaller files at the same PSNR; slower.
    JpegTrellis {
        quality: u8,
        subsampling: Subsampling,
    },
    /// `JpegProgressive` with the quantisation of `JpegTrellis` and the smallest of three scan scripts (libjpeg's
    /// default, one without successive approximation, one with a single bit of it).
    JpegProgressiveTrellis {
        quality: u8,
        subsampling: Subsampling,
    },
    /// Sequential Huffman JPEG with a restart marker (DRI) every `interval` MCUs, optionally with per-image tables;
    /// the same pixels as `Jpeg`.
    JpegRestart {
        quality: u8,
        subsampling: Subsampling,
        interval: u16,
        optimize: bool,
    },
    /// Progressive Huffman JPEG with a restart marker (DRI) every `interval` MCUs of the DC scans and every `interval`
    /// blocks of the AC scans; the same pixels as `JpegProgressive`.
    JpegProgressiveRestart {
        quality: u8,
        subsampling: Subsampling,
        interval: u16,
    },
    /// Arithmetic-coded JPEG (SOF9, or SOF10 with `progressive`) with a restart marker (DRI) every `interval` MCUs;
    /// the same pixels as `JpegArithmetic` / `JpegArithmeticProgressive`.
    JpegArithmeticRestart {
        quality: u8,
        subsampling: Subsampling,
        interval: u16,
        progressive: bool,
    },
    /// Sequential (SOF9) or, with `progressive`, SOF10 arithmetic JPEG with non-default DAC conditioning: DC thresholds 2^`dc_l` and
    /// 2^`dc_u` (0 <= l <= u <= 15) and the AC band split `ac_kx` (1 to 63) for the luma tables, and the same triple
    /// in `chroma` for the chroma tables (`None` = as luma); same pixels as `JpegArithmetic`.
    JpegArithmeticConditioned {
        quality: u8,
        subsampling: Subsampling,
        dc_l: u8,
        dc_u: u8,
        ac_kx: u8,
        chroma: Option<(u8, u8, u8)>,
        progressive: bool,
    },
    /// JPEG as YCCK (Adobe transform 2) of a [`ColorType::Cmyk`](crate::ColorType::Cmyk) image, or of any other image converted to CMYK: the inks go through YCbCr plus K, `subsampling` applies to Cb and Cr. Plain CMYK is `Encode::Jpeg` of a CMYK image.
    JpegYcck {
        quality: u8,
        subsampling: Subsampling,
    },
    /// 12-bit extended sequential JPEG (SOF1) with optimal Huffman tables; samples of any depth are scaled to 12 bits.
    Jpeg12 {
        quality: u8,
        subsampling: Subsampling,
    },
    /// Sequential arithmetic-coded JPEG (SOF9, default conditioning, no restart markers); same pixels as `Jpeg`,
    /// smaller file, but many viewers cannot read it.
    JpegArithmetic {
        quality: u8,
        subsampling: Subsampling,
    },
    /// Progressive arithmetic-coded JPEG (SOF10); the smallest JPEG we write, support in viewers is rare.
    JpegArithmeticProgressive {
        quality: u8,
        subsampling: Subsampling,
    },
    /// Progressive JPEG (spectral selection and successive approximation, libjpeg's default scan script) with per-scan
    /// optimal Huffman tables; the same pixels as `Jpeg`.
    JpegProgressive {
        quality: u8,
        subsampling: Subsampling,
    },
    /// T.81 process 14; predictor 1 is DICOM's SV1 (1.2.840.10008.1.2.4.70), 2-7 need 1.2.840.10008.1.2.4.57.
    JpegLossless {
        predictor: u8,
    },
    JpegLs,
    /// Near-lossless JPEG-LS: every sample differs from the original by at most `near` (1 to 255, below half the range).
    /// JPEG-LS with one scan per component (interleave mode none); `near` 0 is lossless.
    /// JPEG-LS with the three components of an RGB image interleaved sample by sample (interleave mode 2).
    JpegLsSample {
        near: u8,
    },
    JpegLsSeparate {
        near: u8,
    },
    JpegLsNear {
        near: u8,
    },
    /// JPEG-LS with a restart marker after every `rows` rows (`near` 0 is lossless).
    JpegLsRestart {
        near: u8,
        rows: u16,
    },
    /// Lossless JPEG-LS (`near` must be 0) of an RGB image with the HP1, HP2 or HP3 colour transform (`transform` 1 to
    /// 3), the `CharLS` extension outside T.87; `CharLS` reads it for 8 and 16 bits.
    JpegLsHp {
        near: u8,
        transform: u8,
    },
    /// PNG with level 1 compression for photo-like data (when a sample shows it is about as small) and level 4 otherwise.
    Png,
    /// PNG with the deflate level (0 to 11; 11 is an own deflate with an iterated shortest-path choice of the matches (about 5 percent smaller than 10 on drawings, several times slower, as small as Zopfli); 1 is fdeflate, several times faster than the others and about as small on photos) and a row filter strategy; palette reduction as in `Png`.
    PngWith {
        level: u8,
        filter: PngFilter,
    },
    /// Lossy PNG: an 8-bit image is reduced to at most `colors` (2 to 256) colours by median cut, with Floyd-Steinberg dithering when `dither`, and written as a palette PNG; alpha is kept, so partial transparency can still add palette entries.
    PngQuantized {
        colors: u16,
        dither: bool,
    },
    /// Lossy PNG with an error bound like pngquant's quality target: the palette gets the fewest colours (2 to `max_colors`, at most 256) whose root mean square error per sample, measured without dithering, stays within `max_error` (0 to 255); when even `max_colors` miss the bound, `max_colors` are used. Dithering and alpha as in `PngQuantized`.
    PngQuantizedTo {
        max_colors: u16,
        max_error: u8,
        dither: bool,
    },
    /// Like `PngQuantized`, with the palette chosen by `quantizer`.
    PngQuantizedWith {
        colors: u16,
        dither: bool,
        quantizer: Quantizer,
    },
    /// PNG with Adam7 interlacing (no palette reduction).
    PngInterlaced,
    Tiff,
    /// Classic TIFF with the chosen strip compression (`Tiff` is Deflate with the predictor).
    TiffWith {
        compression: TiffCompression,
    },
    /// `BigTIFF` (64-bit offsets, 4 GiB and more); strips, or square tiles when `tile` is set.
    BigTiff {
        compression: TiffCompression,
        tile: Option<u16>,
    },
    /// TIFF with square tiles of `tile` pixels (a multiple of 16) instead of strips.
    TiffTiled {
        compression: TiffCompression,
        tile: u16,
    },
    /// WebP lossless (VP8L).
    Webp,
    /// WebP lossless in a fast mode: subtract green and a predictor from four modes, one prefix code, no LZ77, colour cache or cross colour transform; about 10 times faster than `Webp` and a few percent larger.
    WebpFast,
    /// WebP lossy (VP8 key frame, alpha as a lossless plane); `quality` is 0 to 100.
    WebpLossy {
        quality: u8,
    },
    Jpeg2000 {
        resolutions: u8,
        codeblock: u8,
    },
    /// Lossless JPEG 2000 with code-block style bits of the COD marker (T.800 table A.19): 0x01 selective arithmetic
    /// bypass, 0x02 reset context probabilities, 0x04 terminate on each pass, 0x08 vertically causal contexts, 0x20
    /// segmentation symbols (0x10 predictable termination and 0x40 HT are refused), and square tiles of `tile` samples
    /// (0: one tile; any size for an image of at most 32768 pixels), and `layers` quality layers (0 and 1: one; the coding passes are spread over the layers by bit plane; refused with the bypass style), and the packet progression `order` (0 LRCP, 1 RLCP, 2 RPCL, 3 PCRL, 4 CPRL).
    Jpeg2000With {
        resolutions: u8,
        codeblock: u8,
        style: u8,
        tile: u32,
        layers: u8,
        order: u8,
    },
    /// Lossless JPEG 2000 with every tile split into `parts` tile-parts (1 to 255, the packets divided evenly in progression order), with `tile`, `layers` and `order` as in [`Self::Jpeg2000With`].
    Jpeg2000TileParts {
        resolutions: u8,
        codeblock: u8,
        tile: u32,
        layers: u8,
        order: u8,
        parts: u8,
    },
    /// [`Self::Jpeg2000Precincts`] with one precinct per resolution and the quality layers (at least 2) chosen by rate-distortion slope: every layer adds the coding passes that lower the squared error most per byte, so the first layers hold the picture at the best quality their size allows. [`Self::Jpeg2000With`] spreads the passes by bit plane instead.
    Jpeg2000Layered {
        resolutions: u8,
        codeblock: u8,
        tile: u32,
        layers: u8,
        order: u8,
        quality: Option<u8>,
    },
    /// [`Self::Jpeg2000TileParts`] with the tile-parts cut at resolution or layer boundaries ([`TilePartSplit`]); fails when that needs more than 255 tile-parts per tile.
    Jpeg2000TilePartsAt {
        resolutions: u8,
        codeblock: u8,
        tile: u32,
        layers: u8,
        order: u8,
        split: TilePartSplit,
    },
    /// JPEG 2000 with the irreversible 9/7 wavelet, the colour transform for three or more channels and one quality layer; `quality` is 0 to 100 and sets the error in the picture, the same for every wavelet band (a mean squared error of about 1/3 of a squared 8-bit level at 100, up to four times as much for every 15 less).
    Jpeg2000Lossy {
        quality: u8,
        resolutions: u8,
        codeblock: u8,
    },
    /// [`Self::Jpeg2000Lossy`] in square tiles of `tile` samples (any size, 0 for one tile, at most 32768 pixels of image), every tile split into `parts` tile-parts (1 to 255).
    Jpeg2000LossyTiled {
        quality: u8,
        resolutions: u8,
        codeblock: u8,
        tile: u32,
        parts: u8,
    },
    /// JPEG 2000 with precincts of `2^precinct` samples (1 to 15, in every resolution; code blocks shrink to fit), lossless when `quality` is `None` and the 9/7 wavelet as in [`Self::Jpeg2000Lossy`] otherwise, with `tile`, `layers` and `order` as in [`Self::Jpeg2000With`]. Precincts give packets that cover a part of the picture, so a decoder can fetch a region from a file or a server without the rest.
    Jpeg2000Precincts {
        resolutions: u8,
        codeblock: u8,
        precinct: u8,
        tile: u32,
        layers: u8,
        order: u8,
        quality: Option<u8>,
    },
    /// [`Self::Jpeg2000Lossy`] with the smallest squared error a file of at most `max_bytes` can have: quantised finely and coded once, then every code block keeps only the coding passes that lower the error most per byte. `InvalidArgument` when `max_bytes` does not even hold the headers.
    Jpeg2000Size {
        max_bytes: u64,
        resolutions: u8,
        codeblock: u8,
    },
    /// [`Self::Htj2kLossy`] at the highest quality whose file is at most `max_bytes` (bisection over the quality, about seven encodes); `InvalidArgument` when even quality 0 is larger.
    Htj2kSize {
        max_bytes: u64,
        decompositions: u8,
    },
    Htj2k {
        decompositions: u8,
        rpcl: bool,
    },
    /// HTJ2K in square tiles of `tile` samples (any size, 0 for one tile, at most 32768 pixels of image), every tile split into `parts` tile-parts (1 to 255), lossless when `quality` is `None`, otherwise as `Htj2kLossy`.
    Htj2kTiled {
        decompositions: u8,
        rpcl: bool,
        quality: Option<u8>,
        tile: u32,
        parts: u8,
    },
    /// HTJ2K with precincts of `2^precinct` samples (1 to 15, in every resolution; code blocks shrink to fit), lossless when `quality` is `None` and as [`Self::Htj2kLossy`] otherwise, with `tile` and `order` (0 to 4: LRCP, RLCP, RPCL, PCRL, CPRL) as in [`Self::Jpeg2000Precincts`]; one quality layer.
    Htj2kPrecincts {
        decompositions: u8,
        precinct: u8,
        tile: u32,
        order: u8,
        quality: Option<u8>,
    },
    /// HTJ2K with the irreversible 9/7 wavelet and the colour transform for three or more channels; `quality` is 0 to
    /// 100 with the step sizes of `Jpeg2000Lossy`.
    Htj2kLossy {
        quality: u8,
        decompositions: u8,
    },
    /// [`Encode::Htj2kLossy`] with the cleanup pass one bit plane higher plus one significance propagation and one magnitude refinement pass per block: smaller files, magnitudes of 1 without a significant neighbour become 0.
    Htj2kLossyRefined {
        quality: u8,
        decompositions: u8,
    },
    /// [`Encode::Htj2kLossyRefined`] in two quality layers: the cleanup passes in the first, the significance propagation and magnitude refinement passes in the second, so a decoder that stops after the first layer gets the coarser picture.
    Htj2kLossyRefinedLayers {
        quality: u8,
        decompositions: u8,
    },
    Jxl,
    /// Lossless JPEG XL with a `YCoCg` transform or a palette, predictors chosen by a context tree learned from the picture, repeated letters stored once, and rANS: smaller files than `Jxl`, slower.
    JxlLosslessWp,
    /// JPEG XL `VarDCT` (XYB colour, 8x8 to 32x32 transforms, adaptive quantiser, Gaborish and EPF, repeated letters stored once); alpha is stored exactly; `quality` is 0 to 100 as in cjxl.
    JxlLossy {
        quality: u8,
    },
    /// JPEG XL whose header names the colour primaries and transfer function by CICP code (primaries 1, 9, 11, 12; transfer 1, 8, 13, 16, 17, 18, the codes JPEG XL has; other codes fall back to sRGB); the samples are stored unchanged.
    JxlCicp {
        primaries: u8,
        transfer: u8,
    },
    Rle,
    Qoi,
    Pnm,
    /// Plain-text P1, P2 or P3 (gray and RGB; alpha is dropped).
    PnmAscii,
    /// Portable float map (32-bit float, samples divided by the maximum of their bit depth).
    Pfm,
    Bmp,
    /// 8-bit gray BMP with `BI_RLE8` compression.
    BmpRle,
    /// TGA with a colour map (type 1, or 9 with run-length packets) for gray and RGB images with at most 256 colours.
    TgaPalette {
        rle: bool,
    },
    /// BMP with a colour table: 1, 4 or 8 bits per pixel for gray and RGB images with at most 256 colours.
    BmpPalette,
    Tga,
    /// TGA with run-length packets per row (types 10 and 11).
    TgaRle,
    /// GIF with at most 256 colours; alpha below 128 is transparent, the rest opaque (no partial transparency).
    Gif,
    /// GIF of any image: over 256 colours are reduced by median cut, with Floyd-Steinberg dithering when `dither`; alpha below 128 is transparent.
    GifQuantized {
        dither: bool,
    },
    /// Like `GifQuantized`, with the palette chosen by `quantizer`.
    GifQuantizedWith {
        dither: bool,
        quantizer: Quantizer,
    },
    Ico,
    /// ICO whose single image is a PNG file (needs the `png` feature too), sides up to 256.
    IcoPng,
    /// Windows cursor (DIB payload) with the hotspot at pixel (`x`, `y`).
    Cur {
        x: u16,
        y: u16,
    },
    /// Photoshop PSD (merged image, `PackBits`).
    Psd,
    Icns,
    Hdr,
    Exr,
    Dpx,
    Dds,
    /// Uncompressed DDS with a full chain of box-filtered mip levels.
    DdsMips,
    /// DDS with block-compressed pixels (BC1 to BC5 or BC7 mode 6).
    DdsBlock {
        format: BlockFormat,
    },
    /// HEIF with the raw samples as an uncompressed `unci` item (lossless, 8 or 16 bits, no HEVC encoder needed).
    HeifUncompressed,
    /// AVIF: AV1 (vendored rav1e) in 4:4:4 or monochrome at full range, an alpha channel as a second monochrome AV1 item. `quality` and `alpha_quality` are 1 to 100, `speed` 1 (slowest, smallest) to 10, `bits` 8, 10 or 12 (the coded depth; 16-bit sources are scaled); needs the `avif-encode` feature.
    Avif {
        quality: u8,
        speed: u8,
        alpha_quality: u8,
        bits: u8,
    },
    /// AVIF like `Avif` with the chroma sampling and the treatment of transparent pixels; 4:2:0 at 8 or 10 bits is the Main profile, which hardware decoders read, 4:2:2 and 12 bits need the Professional one.
    AvifWith {
        quality: u8,
        speed: u8,
        alpha_quality: u8,
        bits: u8,
        subsampling: Subsampling,
        alpha: AvifAlpha,
    },
    /// DNG with the picture as a 16-bit RGGB mosaic (loses half of the colour samples); needs the `raw` feature.
    Dng,
    /// HEIF with the picture stored as a baseline JPEG item (no HEVC encoder); needs the `heif` feature.
    HeifJpeg {
        quality: u8,
        subsampling: Subsampling,
    },
}

impl Encode {
    pub const JPEG_DEFAULT: Self = Self::Jpeg {
        quality: 90,
        subsampling: Subsampling::S420,
    };
    pub const JPEG_LOSSLESS_SV1: Self = Self::JpegLossless { predictor: 1 };
    pub const JPEG2000_DEFAULT: Self = Self::Jpeg2000 {
        resolutions: 6,
        codeblock: 64,
    };
    pub const HTJ2K_DEFAULT: Self = Self::Htj2k {
        decompositions: 5,
        rpcl: true,
    };

    pub const fn format(self) -> Format {
        match self {
            Self::Jpeg { .. }
            | Self::JpegOptimized { .. }
            | Self::JpegTrellis { .. }
            | Self::JpegProgressiveTrellis { .. }
            | Self::JpegRestart { .. }
            | Self::JpegProgressiveRestart { .. }
            | Self::JpegArithmeticRestart { .. }
            | Self::JpegArithmeticConditioned { .. }
            | Self::Jpeg12 { .. }
            | Self::JpegYcck { .. }
            | Self::JpegProgressive { .. }
            | Self::JpegArithmetic { .. }
            | Self::JpegArithmeticProgressive { .. } => Format::Jpeg,
            Self::JpegLossless { .. } => Format::JpegLossless,
            Self::JpegLs
            | Self::JpegLsNear { .. }
            | Self::JpegLsSeparate { .. }
            | Self::JpegLsSample { .. }
            | Self::JpegLsRestart { .. }
            | Self::JpegLsHp { .. } => Format::JpegLs,
            Self::Png
            | Self::PngInterlaced
            | Self::PngWith { .. }
            | Self::PngQuantized { .. }
            | Self::PngQuantizedTo { .. }
            | Self::PngQuantizedWith { .. } => Format::Png,
            Self::Tiff | Self::TiffWith { .. } | Self::TiffTiled { .. } | Self::BigTiff { .. } => Format::Tiff,
            Self::Webp | Self::WebpFast | Self::WebpLossy { .. } => Format::Webp,
            Self::Jpeg2000 { .. }
            | Self::Jpeg2000With { .. }
            | Self::Jpeg2000Lossy { .. }
            | Self::Jpeg2000LossyTiled { .. }
            | Self::Jpeg2000Size { .. }
            | Self::Jpeg2000Precincts { .. }
            | Self::Jpeg2000TileParts { .. }
            | Self::Jpeg2000TilePartsAt { .. }
            | Self::Jpeg2000Layered { .. } => Format::Jpeg2000,
            Self::Htj2k { .. }
            | Self::Htj2kLossy { .. }
            | Self::Htj2kLossyRefined { .. }
            | Self::Htj2kLossyRefinedLayers { .. }
            | Self::Htj2kSize { .. }
            | Self::Htj2kPrecincts { .. }
            | Self::Htj2kTiled { .. } => Format::Htj2k,
            Self::Jxl | Self::JxlCicp { .. } | Self::JxlLossy { .. } | Self::JxlLosslessWp => Format::Jxl,
            Self::Rle => Format::Rle,
            Self::Qoi => Format::Qoi,
            Self::Pnm | Self::PnmAscii | Self::Pfm => Format::Pnm,
            Self::Bmp | Self::BmpRle | Self::BmpPalette => Format::Bmp,
            Self::Tga | Self::TgaRle | Self::TgaPalette { .. } => Format::Tga,
            Self::Gif | Self::GifQuantized { .. } | Self::GifQuantizedWith { .. } => Format::Gif,
            Self::Ico | Self::IcoPng | Self::Cur { .. } => Format::Ico,
            Self::Psd => Format::Psd,
            Self::Icns => Format::Icns,
            Self::Hdr => Format::Hdr,
            Self::Exr => Format::Exr,
            Self::Dpx => Format::Dpx,
            Self::Dds | Self::DdsMips | Self::DdsBlock { .. } => Format::Dds,
            Self::Avif { .. } | Self::AvifWith { .. } => Format::Avif,
            Self::Dng => Format::Raw,
            Self::HeifJpeg { .. } | Self::HeifUncompressed => Format::Heif,
        }
    }
}

impl Image {
    pub fn encode(&self, how: Encode) -> Result<Vec<u8>> {
        codecs::encode(self, how, 0)
    }

    /// Like `encode` with an upper bound on the threads one picture may use (PNG filtering and deflate, TIFF strips and tiles, JPEG with restart markers, WebP lossless, JPEG XL groups, DDS blocks); 0 picks the number of CPUs, 1 never spawns a thread.
    pub fn encode_threaded(&self, how: Encode, threads: usize) -> Result<Vec<u8>> {
        codecs::encode(self, how, threads)
    }

    /// `encode` followed by `embed_metadata` for the metadata of `options`: the formats that carry EXIF, ICC and XMP
    /// (JPEG, PNG, WebP, TIFF, JPEG XL, JPEG 2000, HEIF and AVIF; `OpenEXR` without ICC) get them written into the output.
    pub fn encode_with(&self, how: Encode, options: &EncodeOptions) -> Result<Vec<u8>> {
        let bytes = self.encode(how)?;
        match &options.metadata {
            Some(metadata) => crate::embed_metadata(&bytes, metadata),
            None => Ok(bytes),
        }
    }

    pub fn to_jpeg(&self, quality: u8) -> Result<Vec<u8>> {
        self.encode(Encode::Jpeg {
            quality,
            subsampling: Subsampling::S420,
        })
    }

    pub fn to_png(&self) -> Result<Vec<u8>> {
        self.encode(Encode::Png)
    }
}
